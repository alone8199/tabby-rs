//! Terminal emulation engine: VT parser (via `vte`), screen grid, scrollback,
//! alternate screen, SGR attributes, selection, search and viewport scrolling.

use std::collections::VecDeque;

use unicode_width::UnicodeWidthChar;
use vte::{Params, Perform};

use crate::color::Rgb;
use crate::theme::ColorScheme;

pub const DEFAULT_SCROLLBACK: usize = 10_000;

/// 16 / 256 / 24-bit terminal colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TermColor {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// Text attributes (SGR).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Attrs {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub blink: bool,
    pub reverse: bool,
    pub hidden: bool,
    pub strikethrough: bool,
}

impl Attrs {
    pub fn any(self) -> bool {
        self.bold
            || self.dim
            || self.italic
            || self.underline
            || self.blink
            || self.reverse
            || self.hidden
            || self.strikethrough
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: TermColor,
    pub bg: TermColor,
    pub attrs: Attrs,
    /// True for the trailing half of a double-width character.
    pub wide: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            fg: TermColor::Default,
            bg: TermColor::Default,
            attrs: Attrs::default(),
            wide: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

/// Mouse reporting mode requested by applications (DECSET 1000/1002/1003).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MouseModeKind {
    #[default]
    None,
    /// 1000: press/release only.
    Normal,
    /// 1002: press/release + drag while a button is held.
    Button,
    /// 1003: all motion.
    Any,
}

#[derive(Clone, Debug, Default)]
pub struct Modes {
    pub app_cursor_keys: bool,
    pub app_keypad: bool,
    pub bracketed_paste: bool,
    pub mouse_mode: MouseModeKind,
    pub mouse_sgr: bool,
    pub focus_events: bool,
    pub newline_mode: bool,
    pub cursor_blink: bool,
    pub cursor_shape: CursorShape,
    pub cursor_visible: bool,
    pub insert_mode: bool,
    pub origin_mode: bool,
    pub auto_wrap: bool,
    pub reverse_video: bool,
}

/// A highlighted match across a line (absolute line index + cell columns).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchRange {
    pub abs: usize,
    pub start_col: usize,
    /// Exclusive.
    pub end_col: usize,
}

/// A cursor position in absolute line coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    /// Absolute line index: scrollback lines first, then screen rows.
    pub abs: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub start: Pos,
    pub end: Pos,
}

#[derive(Clone, Debug)]
struct SavedCursor {
    row: usize,
    col: usize,
    fg: TermColor,
    bg: TermColor,
    attrs: Attrs,
    pending_wrap: bool,
    origin_mode: bool,
    #[allow(dead_code)]
    graphics: bool,
}

#[derive(Clone, Debug)]
struct Grid {
    cols: usize,
    rows: usize,
    /// Exactly `rows` lines, top to bottom.
    screen: Vec<Vec<Cell>>,
    /// Lines scrolled off the top (never populated for the alternate screen).
    scrollback: VecDeque<Vec<Cell>>,
    max_scrollback: usize,
    cursor: (usize, usize),
    saved: Option<SavedCursor>,
    /// Scroll region, inclusive, screen-relative.
    scroll_top: usize,
    scroll_bottom: usize,
    pending_wrap: bool,
    insert_mode: bool,
    origin_mode: bool,
    wrap: bool,
    cursor_visible: bool,
    tab_stops: Vec<bool>,
}

impl Grid {
    fn new(cols: usize, rows: usize, max_scrollback: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let mut tab_stops = vec![false; cols];
        let mut i = 8;
        while i < cols {
            tab_stops[i] = true;
            i += 8;
        }
        Grid {
            cols,
            rows,
            screen: vec![vec![Cell::default(); cols]; rows],
            scrollback: VecDeque::new(),
            max_scrollback,
            cursor: (0, 0),
            saved: None,
            scroll_top: 0,
            scroll_bottom: rows - 1,
            pending_wrap: false,
            insert_mode: false,
            origin_mode: false,
            wrap: true,
            cursor_visible: true,
            tab_stops,
        }
    }

    fn blank_line(&self) -> Vec<Cell> {
        vec![Cell::default(); self.cols]
    }

    fn linefeed(&mut self) {
        self.pending_wrap = false;
        if self.cursor.0 == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor.0 + 1 < self.rows {
            self.cursor.0 += 1;
        }
    }

    /// Scroll the scroll region up by `n` lines. When the region is the whole
    /// screen, scrolled-off lines are pushed into the scrollback buffer.
    fn scroll_up(&mut self, n: usize) {
        let region = self.scroll_bottom.saturating_sub(self.scroll_top) + 1;
        let n = n.min(region);
        let full = self.scroll_top == 0 && self.scroll_bottom == self.rows - 1;
        for _ in 0..n {
            if full {
                let line = self.screen.remove(0);
                if self.max_scrollback > 0 {
                    self.scrollback.push_back(line);
                    while self.scrollback.len() > self.max_scrollback {
                        self.scrollback.pop_front();
                    }
                }
                self.screen.push(self.blank_line());
            } else {
                self.screen.remove(self.scroll_top);
                self.screen.insert(self.scroll_bottom, self.blank_line());
            }
        }
    }

    fn scroll_down(&mut self, n: usize) {
        let region = self.scroll_bottom.saturating_sub(self.scroll_top) + 1;
        let n = n.min(region);
        for _ in 0..n {
            self.screen.remove(self.scroll_bottom);
            self.screen.insert(self.scroll_top, self.blank_line());
        }
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        // Width first.
        for line in self.screen.iter_mut().chain(self.scrollback.iter_mut()) {
            line.resize(cols, Cell::default());
        }
        let old_tabs = self.tab_stops.len();
        self.tab_stops.resize(cols, false);
        if cols > old_tabs {
            for (i, stop) in self.tab_stops.iter_mut().enumerate().skip(old_tabs) {
                if (i + 1) % 8 == 0 {
                    *stop = true;
                }
            }
        }
        // Height.
        if rows > self.rows {
            for _ in 0..(rows - self.rows) {
                self.screen.push(vec![Cell::default(); cols]);
            }
        } else {
            let remove = self.rows - rows;
            // Keep the cursor row visible: push top lines into scrollback as needed.
            let push = if self.cursor.0 >= rows {
                (self.cursor.0 + 1 - rows).min(remove)
            } else {
                0
            };
            for _ in 0..push {
                let line = self.screen.remove(0);
                if self.max_scrollback > 0 {
                    self.scrollback.push_back(line);
                    while self.scrollback.len() > self.max_scrollback {
                        self.scrollback.pop_front();
                    }
                }
            }
            for _ in 0..(remove - push) {
                self.screen.pop();
            }
            self.cursor.0 = self.cursor.0.saturating_sub(push).min(rows - 1);
        }
        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor.0 = self.cursor.0.min(rows - 1);
        self.cursor.1 = self.cursor.1.min(cols - 1);
        self.pending_wrap = false;
        self.saved = None;
    }
}

/// DEC Special Graphics (line drawing) character mapping.
fn dec_graphics(c: char) -> char {
    match c {
        '`' => '◆',
        'a' => '▒',
        'b' => '␉',
        'c' => '␌',
        'd' => '␍',
        'e' => '␊',
        'f' => '°',
        'g' => '±',
        'h' => '␤',
        'i' => '␋',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        other => other,
    }
}

/// The terminal state machine: grid(s) + parser + modes.
pub struct Terminal {
    pub cols: usize,
    pub rows: usize,
    main: Grid,
    alt: Option<Grid>,
    in_alt: bool,
    parser: vte::Parser,
    pub modes: Modes,

    cur_fg: TermColor,
    cur_bg: TermColor,
    cur_attrs: Attrs,

    /// G0 / G1 charset: true = DEC special graphics.
    charset: [bool; 2],
    active_charset: usize,
    last_char: char,

    pub title: String,
    pub cwd: Option<String>,
    pub bell_count: u64,
    /// Lines scrolled back from the live view (0 = following output).
    pub view_offset: usize,
    pub selection: Option<Selection>,

    responses: Vec<u8>,
    clipboard_writes: Vec<String>,
    /// Colors used to answer OSC 10/11/12 queries.
    palette_hints: (Rgb, Rgb, Rgb),
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal")
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .field("in_alt", &self.in_alt)
            .field("title", &self.title)
            .finish()
    }
}

impl Terminal {
    pub fn new(cols: usize, rows: usize, scrollback: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let mut modes = Modes::default();
        modes.cursor_visible = true;
        modes.auto_wrap = true;
        Terminal {
            cols,
            rows,
            main: Grid::new(cols, rows, scrollback),
            alt: None,
            in_alt: false,
            parser: vte::Parser::new(),
            modes,
            cur_fg: TermColor::Default,
            cur_bg: TermColor::Default,
            cur_attrs: Attrs::default(),
            charset: [false, false],
            active_charset: 0,
            last_char: ' ',
            title: String::new(),
            cwd: None,
            bell_count: 0,
            view_offset: 0,
            selection: None,
            responses: Vec::new(),
            clipboard_writes: Vec::new(),
            palette_hints: (
                Rgb(0xca, 0xca, 0xca),
                Rgb(0x17, 0x17, 0x17),
                Rgb(0xbb, 0xbb, 0xbb),
            ),
        }
    }

    pub fn set_scrollback_limit(&mut self, limit: usize) {
        self.main.max_scrollback = limit;
        while self.main.scrollback.len() > limit {
            self.main.scrollback.pop_front();
        }
        self.view_offset = self.view_offset.min(self.main.scrollback.len());
    }

    pub fn set_palette_hints(&mut self, fg: Rgb, bg: Rgb, cursor: Rgb) {
        self.palette_hints = (fg, bg, cursor);
    }

    pub fn set_scheme(&mut self, scheme: &ColorScheme) {
        self.set_palette_hints(scheme.foreground, scheme.background, scheme.cursor);
    }

    /// Resolve a cell color to RGB.
    pub fn resolve(&self, color: TermColor, scheme: &ColorScheme, is_fg: bool, bold: bool) -> Rgb {
        match color {
            TermColor::Default => {
                if is_fg {
                    scheme.foreground
                } else {
                    scheme.background
                }
            }
            TermColor::Indexed(i) => scheme.indexed(i, is_fg && bold),
            TermColor::Rgb(r, g, b) => Rgb(r, g, b),
        }
    }

    fn active_graphics(&self) -> bool {
        self.charset[self.active_charset]
    }

    fn grid_ref(&self) -> &Grid {
        if self.in_alt {
            self.alt.as_ref().expect("alt grid")
        } else {
            &self.main
        }
    }

    fn grid_mut(&mut self) -> &mut Grid {
        if self.in_alt {
            self.alt.as_mut().expect("alt grid")
        } else {
            &mut self.main
        }
    }

    /// Number of lines currently in the scrollback buffer (0 on the alt screen).
    pub fn scrollback_len(&self) -> usize {
        if self.in_alt {
            0
        } else {
            self.main.scrollback.len()
        }
    }

    pub fn total_lines(&self) -> usize {
        self.scrollback_len() + self.rows
    }

    pub fn in_alt_screen(&self) -> bool {
        self.in_alt
    }

    /// Cells of an absolute line (scrollback first, then screen rows).
    pub fn line_cells(&self, abs: usize) -> Option<&[Cell]> {
        if abs >= self.total_lines() {
            return None;
        }
        let sb = self.scrollback_len();
        if abs < sb {
            self.main.scrollback.get(abs).map(|l| l.as_slice())
        } else {
            self.grid_ref().screen.get(abs - sb).map(|l| l.as_slice())
        }
    }

    /// Absolute index of the first visible line for the current view offset.
    pub fn view_top_abs(&self) -> usize {
        self.total_lines()
            .saturating_sub(self.rows + self.view_offset.min(self.scrollback_len()))
    }

    pub fn cursor(&self) -> (usize, usize) {
        self.grid_ref().cursor
    }

    /// Cursor position in absolute line coordinates.
    pub fn cursor_abs(&self) -> Pos {
        Pos {
            abs: self.scrollback_len() + self.grid_ref().cursor.0,
            col: self.grid_ref().cursor.1,
        }
    }

    pub fn cursor_visible(&self) -> bool {
        self.grid_ref().cursor_visible
    }

    pub fn scroll_view_up(&mut self, n: usize) {
        if self.in_alt {
            return;
        }
        let max = self.main.scrollback.len();
        self.view_offset = (self.view_offset + n).min(max);
    }

    pub fn scroll_view_down(&mut self, n: usize) {
        self.view_offset = self.view_offset.saturating_sub(n);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.view_offset = 0;
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::take(&mut self.parser);
        for &b in bytes {
            parser.advance(self, b);
        }
        self.parser = parser;
    }

    /// Drop all lines in the scrollback buffer (keeps the visible screen).
    pub fn clear_scrollback(&mut self) {
        if !self.in_alt {
            self.main.scrollback.clear();
            self.view_offset = 0;
            self.selection = None;
        }
    }

    pub fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    pub fn take_clipboard_writes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.clipboard_writes)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.main.resize(cols, rows);
        if let Some(alt) = self.alt.as_mut() {
            alt.resize(cols, rows);
        }
        self.view_offset = self.view_offset.min(self.main.scrollback.len());
        self.selection = None;
    }

    // ----- cursor helpers -------------------------------------------------

    fn cursor_up(&mut self, n: usize) {
        let g = self.grid_mut();
        let top = if g.cursor.0 >= g.scroll_top {
            g.scroll_top
        } else {
            0
        };
        g.cursor.0 = g.cursor.0.saturating_sub(n).max(top);
        g.pending_wrap = false;
    }

    fn cursor_down(&mut self, n: usize) {
        let g = self.grid_mut();
        let bottom = if g.cursor.0 <= g.scroll_bottom {
            g.scroll_bottom
        } else {
            g.rows - 1
        };
        g.cursor.0 = (g.cursor.0 + n).min(bottom);
        g.pending_wrap = false;
    }

    fn cursor_forward(&mut self, n: usize) {
        let g = self.grid_mut();
        g.cursor.1 = (g.cursor.1 + n).min(g.cols - 1);
        g.pending_wrap = false;
    }

    fn cursor_back(&mut self, n: usize) {
        let g = self.grid_mut();
        g.cursor.1 = g.cursor.1.saturating_sub(n);
        g.pending_wrap = false;
    }

    fn cursor_home(&mut self, col: usize) {
        let g = self.grid_mut();
        g.cursor.0 = if g.origin_mode { g.scroll_top } else { 0 };
        g.cursor.1 = col.min(g.cols - 1);
        g.pending_wrap = false;
    }

    fn goto_xy(&mut self, row: usize, col: usize) {
        let g = self.grid_mut();
        let (min_r, max_r) = if g.origin_mode {
            (g.scroll_top, g.scroll_bottom)
        } else {
            (0, g.rows - 1)
        };
        let r = if g.origin_mode {
            row + g.scroll_top
        } else {
            row
        };
        g.cursor.0 = r.clamp(min_r, max_r);
        g.cursor.1 = col.min(g.cols - 1);
        g.pending_wrap = false;
    }

    fn save_cursor(&mut self) {
        let saved = {
            let g = self.grid_ref();
            SavedCursor {
                row: g.cursor.0,
                col: g.cursor.1,
                fg: self.cur_fg,
                bg: self.cur_bg,
                attrs: self.cur_attrs,
                pending_wrap: g.pending_wrap,
                origin_mode: g.origin_mode,
                graphics: self.active_graphics(),
            }
        };
        self.grid_mut().saved = Some(saved);
    }

    fn restore_cursor(&mut self) {
        let saved = self.grid_ref().saved.clone();
        if let Some(s) = saved {
            self.cur_fg = s.fg;
            self.cur_bg = s.bg;
            self.cur_attrs = s.attrs;
            let g = self.grid_mut();
            g.cursor.0 = s.row.min(g.rows - 1);
            g.cursor.1 = s.col.min(g.cols - 1);
            g.pending_wrap = s.pending_wrap;
            g.origin_mode = s.origin_mode;
        }
    }

    fn enter_alt(&mut self, save_cursor: bool, _clear: bool) {
        if self.in_alt {
            return;
        }
        if save_cursor {
            self.save_cursor();
        }
        self.main.pending_wrap = false;
        self.alt = Some(Grid::new(self.cols, self.rows, 0));
        self.in_alt = true;
        self.view_offset = 0;
    }

    fn leave_alt(&mut self, restore: bool) {
        if !self.in_alt {
            self.in_alt = false;
            return;
        }
        self.in_alt = false;
        self.alt = None;
        self.view_offset = 0;
        if restore {
            let saved = self.main.saved.clone();
            if let Some(s) = saved {
                self.cur_fg = s.fg;
                self.cur_bg = s.bg;
                self.cur_attrs = s.attrs;
                self.main.cursor.0 = s.row.min(self.main.rows - 1);
                self.main.cursor.1 = s.col.min(self.main.cols - 1);
                self.main.pending_wrap = s.pending_wrap;
                self.main.origin_mode = s.origin_mode;
            }
        }
    }

    fn reset_attrs(&mut self) {
        self.cur_fg = TermColor::Default;
        self.cur_bg = TermColor::Default;
        self.cur_attrs = Attrs::default();
    }

    fn soft_reset(&mut self) {
        self.reset_attrs();
        let (cols, rows) = (self.cols, self.rows);
        for g in std::iter::once(&mut self.main).chain(self.alt.as_mut()) {
            g.insert_mode = false;
            g.origin_mode = false;
            g.wrap = true;
            g.cursor_visible = true;
            g.scroll_top = 0;
            g.scroll_bottom = rows - 1;
            g.pending_wrap = false;
            g.saved = None;
        }
        self.modes.cursor_visible = true;
        self.modes.insert_mode = false;
        self.modes.origin_mode = false;
        self.modes.auto_wrap = true;
        self.modes.app_cursor_keys = false;
        self.modes.app_keypad = false;
        self.modes.bracketed_paste = false;
        self.charset = [false, false];
        self.active_charset = 0;
        let _ = cols;
        self.selection = None;
    }

    fn full_reset(&mut self) {
        let (cols, rows, sb) = (self.cols, self.rows, self.main.max_scrollback);
        self.main = Grid::new(cols, rows, sb);
        self.alt = None;
        self.in_alt = false;
        self.modes = Modes::default();
        self.modes.cursor_visible = true;
        self.modes.auto_wrap = true;
        self.reset_attrs();
        self.charset = [false, false];
        self.active_charset = 0;
        self.view_offset = 0;
        self.selection = None;
    }

    fn erase_cell(&self) -> Cell {
        Cell {
            ch: ' ',
            fg: self.cur_fg,
            bg: self.cur_bg,
            attrs: Attrs::default(),
            wide: false,
        }
    }

    fn put_char(&mut self, ch: char) {
        let ch = if self.active_graphics() {
            dec_graphics(ch)
        } else {
            ch
        };
        let width = ch.width().unwrap_or(0);
        if width == 0 {
            // Zero-width (combining) characters are not stored on the grid.
            return;
        }
        let width = width.min(2);
        self.last_char = ch;
        let (fg, bg, attrs) = (self.cur_fg, self.cur_bg, self.cur_attrs);
        let cols = self.cols;

        {
            let g = self.grid_mut();
            if g.pending_wrap && g.wrap {
                g.cursor.1 = 0;
                g.pending_wrap = false;
                g.linefeed();
            }
            if g.cursor.1 + width > g.cols {
                if g.wrap {
                    let c = g.cursor.1.min(g.cols - 1);
                    let r = g.cursor.0;
                    g.screen[r][c] = Cell {
                        bg,
                        ..Cell::default()
                    };
                    g.cursor.1 = 0;
                    g.pending_wrap = false;
                    g.linefeed();
                } else {
                    g.cursor.1 = g.cols.saturating_sub(width);
                }
            }
        }

        let g = self.grid_mut();
        let (r, c) = (g.cursor.0.min(g.rows - 1), g.cursor.1.min(g.cols - 1));
        let c = if width == 2 && c + 1 >= cols {
            cols.saturating_sub(2)
        } else {
            c
        };
        if g.insert_mode && width < cols {
            let line = &mut g.screen[r];
            line.truncate(cols - width);
            let at = c.min(line.len());
            for _ in 0..width {
                line.insert(at, Cell::default());
            }
        }
        g.screen[r][c] = Cell {
            ch,
            fg,
            bg,
            attrs,
            wide: false,
        };
        if width == 2 && c + 1 < cols {
            g.screen[r][c + 1] = Cell {
                ch: ' ',
                fg,
                bg,
                attrs,
                wide: true,
            };
        }
        let next = c + width;
        if next >= cols {
            g.cursor.1 = cols.saturating_sub(width).min(cols - 1);
            g.pending_wrap = g.wrap;
        } else {
            g.cursor.1 = next;
            g.pending_wrap = false;
        }
    }

    fn tab_forward(&mut self, n: usize) {
        let g = self.grid_mut();
        for _ in 0..n.max(1) {
            let mut c = (g.cursor.1 + 1).min(g.cols - 1);
            while c < g.cols - 1 && !g.tab_stops[c] {
                c += 1;
            }
            g.cursor.1 = c;
        }
        g.pending_wrap = false;
    }

    fn tab_backward(&mut self, n: usize) {
        let g = self.grid_mut();
        for _ in 0..n.max(1) {
            let mut c = g.cursor.1;
            while c > 0 {
                c -= 1;
                if g.tab_stops[c] {
                    break;
                }
            }
            g.cursor.1 = c;
        }
        g.pending_wrap = false;
    }

    fn reverse_index(&mut self) {
        let g = self.grid_mut();
        g.pending_wrap = false;
        if g.cursor.0 == g.scroll_top {
            g.scroll_down(1);
        } else if g.cursor.0 > 0 {
            g.cursor.0 -= 1;
        }
    }

    fn erase_display(&mut self, mode: u16) {
        let erase = self.erase_cell();
        let g = self.grid_mut();
        match mode {
            0 => {
                let (r, c) = g.cursor;
                for col in c..g.cols {
                    g.screen[r][col] = erase;
                }
                for row in (r + 1)..g.rows {
                    for cell in g.screen[row].iter_mut() {
                        *cell = erase;
                    }
                }
            }
            1 => {
                let (r, c) = g.cursor;
                for row in 0..r {
                    for cell in g.screen[row].iter_mut() {
                        *cell = erase;
                    }
                }
                for col in 0..=c.min(g.cols - 1) {
                    g.screen[r][col] = erase;
                }
            }
            2 => {
                for row in g.screen.iter_mut() {
                    for cell in row.iter_mut() {
                        *cell = erase;
                    }
                }
            }
            3 => {
                for row in g.screen.iter_mut() {
                    for cell in row.iter_mut() {
                        *cell = erase;
                    }
                }
                g.scrollback.clear();
            }
            _ => {}
        }
        if mode == 3 && !self.in_alt {
            self.view_offset = 0;
        }
    }

    fn erase_line(&mut self, mode: u16) {
        let erase = self.erase_cell();
        let g = self.grid_mut();
        let (r, c) = g.cursor;
        match mode {
            0 => {
                for col in c..g.cols {
                    g.screen[r][col] = erase;
                }
            }
            1 => {
                for col in 0..=c.min(g.cols - 1) {
                    g.screen[r][col] = erase;
                }
            }
            2 => {
                for col in 0..g.cols {
                    g.screen[r][col] = erase;
                }
            }
            _ => {}
        }
    }

    fn erase_chars(&mut self, n: usize) {
        let erase = self.erase_cell();
        let g = self.grid_mut();
        let (r, c) = g.cursor;
        for col in c..(c + n).min(g.cols) {
            g.screen[r][col] = erase;
        }
    }

    fn insert_chars(&mut self, n: usize) {
        let g = self.grid_mut();
        let (r, c) = g.cursor;
        let cols = g.cols;
        let n = n.min(cols - c);
        if n == 0 {
            return;
        }
        let line = &mut g.screen[r];
        for _ in 0..n {
            line.insert(c, Cell::default());
        }
        line.truncate(cols);
    }

    fn delete_chars(&mut self, n: usize) {
        let g = self.grid_mut();
        let (r, c) = g.cursor;
        let cols = g.cols;
        let n = n.min(cols - c);
        let line = &mut g.screen[r];
        for _ in 0..n {
            line.remove(c);
        }
        line.resize(cols, Cell::default());
    }

    fn insert_lines(&mut self, n: usize) {
        let g = self.grid_mut();
        if g.cursor.0 < g.scroll_top || g.cursor.0 > g.scroll_bottom {
            return;
        }
        let region = g.scroll_bottom - g.cursor.0 + 1;
        let n = n.min(region);
        for _ in 0..n {
            g.screen.remove(g.scroll_bottom);
            g.screen.insert(g.cursor.0, vec![Cell::default(); g.cols]);
        }
    }

    fn delete_lines(&mut self, n: usize) {
        let g = self.grid_mut();
        if g.cursor.0 < g.scroll_top || g.cursor.0 > g.scroll_bottom {
            return;
        }
        let region = g.scroll_bottom - g.cursor.0 + 1;
        let n = n.min(region);
        for _ in 0..n {
            g.screen.remove(g.cursor.0);
            g.screen
                .insert(g.scroll_bottom, vec![Cell::default(); g.cols]);
        }
    }

    fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let g = self.grid_mut();
        let top = top.min(g.rows.saturating_sub(1));
        let bottom = bottom.min(g.rows.saturating_sub(1));
        if top < bottom {
            g.scroll_top = top;
            g.scroll_bottom = bottom;
        } else {
            g.scroll_top = 0;
            g.scroll_bottom = g.rows - 1;
        }
        g.cursor.0 = if g.origin_mode { g.scroll_top } else { 0 };
        g.cursor.1 = 0;
        g.pending_wrap = false;
    }

    fn set_private_mode(&mut self, mode: u16, on: bool) {
        match mode {
            1 => self.modes.app_cursor_keys = on,
            6 => {
                self.modes.origin_mode = on;
                self.grid_mut().origin_mode = on;
                self.cursor_home(0);
            }
            7 => {
                self.modes.auto_wrap = on;
                self.grid_mut().wrap = on;
            }
            12 => self.modes.cursor_blink = on,
            25 => {
                self.modes.cursor_visible = on;
                self.grid_mut().cursor_visible = on;
            }
            47 | 1047 => {
                if on {
                    self.enter_alt(false, mode == 1047);
                } else {
                    self.leave_alt(false);
                }
            }
            1048 => {
                if on {
                    self.save_cursor();
                } else {
                    self.restore_cursor();
                }
            }
            1049 => {
                if on {
                    self.enter_alt(true, true);
                } else {
                    self.leave_alt(true);
                }
            }
            1000 => {
                self.modes.mouse_mode = if on {
                    MouseModeKind::Normal
                } else {
                    MouseModeKind::None
                }
            }
            1002 => {
                self.modes.mouse_mode = if on {
                    MouseModeKind::Button
                } else {
                    MouseModeKind::None
                }
            }
            1003 => {
                self.modes.mouse_mode = if on {
                    MouseModeKind::Any
                } else {
                    MouseModeKind::None
                }
            }
            1006 => self.modes.mouse_sgr = on,
            1004 => self.modes.focus_events = on,
            2004 => self.modes.bracketed_paste = on,
            2026 => {} // synchronized output: accepted and ignored
            _ => {}
        }
    }

    fn set_mode(&mut self, mode: u16, on: bool) {
        match mode {
            4 => {
                self.modes.insert_mode = on;
                self.grid_mut().insert_mode = on;
            }
            20 => self.modes.newline_mode = on,
            _ => {}
        }
    }

    fn sgr(&mut self, rows: &[Vec<u16>]) {
        if rows.is_empty() {
            self.reset_attrs();
            return;
        }
        let mut i = 0;
        while i < rows.len() {
            let p = &rows[i];
            let code = p[0];
            match code {
                0 => self.reset_attrs(),
                1 => self.cur_attrs.bold = true,
                2 => self.cur_attrs.dim = true,
                3 => self.cur_attrs.italic = true,
                4 => {
                    if p.len() > 1 && p[1] == 0 {
                        self.cur_attrs.underline = false;
                    } else {
                        self.cur_attrs.underline = true;
                    }
                }
                5 | 6 => self.cur_attrs.blink = true,
                7 => self.cur_attrs.reverse = true,
                8 => self.cur_attrs.hidden = true,
                9 => self.cur_attrs.strikethrough = true,
                21 => self.cur_attrs.underline = true,
                22 => {
                    self.cur_attrs.bold = false;
                    self.cur_attrs.dim = false;
                }
                23 => self.cur_attrs.italic = false,
                24 => self.cur_attrs.underline = false,
                25 => self.cur_attrs.blink = false,
                27 => self.cur_attrs.reverse = false,
                28 => self.cur_attrs.hidden = false,
                29 => self.cur_attrs.strikethrough = false,
                30..=37 => self.cur_fg = TermColor::Indexed((code - 30) as u8),
                39 => self.cur_fg = TermColor::Default,
                40..=47 => self.cur_bg = TermColor::Indexed((code - 40) as u8),
                49 => self.cur_bg = TermColor::Default,
                90..=97 => self.cur_fg = TermColor::Indexed((code - 90 + 8) as u8),
                100..=107 => self.cur_bg = TermColor::Indexed((code - 100 + 8) as u8),
                38 | 48 | 58 => {
                    let mut color = None;
                    if p.len() > 1 {
                        // Colon sub-parameter form: 38:5:N or 38:2:cs:R:G:B / 38:2:R:G:B.
                        let mode = p[1];
                        if mode == 5 && p.len() >= 3 {
                            color = Some(TermColor::Indexed(p[2] as u8));
                        } else if mode == 2 {
                            if p.len() >= 6 {
                                color = Some(TermColor::Rgb(p[3] as u8, p[4] as u8, p[5] as u8));
                            } else if p.len() >= 5 {
                                color = Some(TermColor::Rgb(p[2] as u8, p[3] as u8, p[4] as u8));
                            }
                        }
                    } else if i + 1 < rows.len() {
                        let mode = rows[i + 1][0];
                        if mode == 5 && i + 2 < rows.len() {
                            color = Some(TermColor::Indexed(rows[i + 2][0].min(255) as u8));
                            i += 2;
                        } else if mode == 2 && i + 4 < rows.len() {
                            color = Some(TermColor::Rgb(
                                rows[i + 2][0].min(255) as u8,
                                rows[i + 3][0].min(255) as u8,
                                rows[i + 4][0].min(255) as u8,
                            ));
                            i += 4;
                        } else {
                            i += 1;
                        }
                    }
                    if let Some(c) = color {
                        match code {
                            38 => self.cur_fg = c,
                            48 => self.cur_bg = c,
                            _ => {} // underline color: ignored
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    fn report_query(&mut self, idx: u8) {
        let rgb = match idx {
            10 => self.palette_hints.0,
            11 => self.palette_hints.1,
            _ => self.palette_hints.2,
        };
        let s = format!(
            "\x1b]{};rgb:{:02x}{:02x}/{:02x}{:02x}/{:02x}{:02x}\x1b\\",
            idx, rgb.0, rgb.0, rgb.1, rgb.1, rgb.2, rgb.2
        );
        self.responses.extend_from_slice(s.as_bytes());
    }

    fn handle_osc(&mut self, params: &[&[u8]]) {
        if params.is_empty() {
            return;
        }
        let code = String::from_utf8_lossy(params[0]);
        match code.as_ref() {
            "0" | "2" => {
                let title = params[1..]
                    .iter()
                    .map(|p| String::from_utf8_lossy(p))
                    .collect::<Vec<_>>()
                    .join(";");
                if !title.is_empty() {
                    self.title = title;
                }
            }
            "7" => {
                // file://host/path
                if let Some(rest) = params.get(1) {
                    let s = String::from_utf8_lossy(rest);
                    if let Some(without_scheme) = s.strip_prefix("file://") {
                        let path = match without_scheme.find('/') {
                            Some(i) => &without_scheme[i..],
                            None => without_scheme,
                        };
                        self.cwd = Some(percent_decode(path));
                    }
                }
            }
            "10" | "11" | "12" => {
                if let Ok(idx) = code.parse::<u8>() {
                    self.report_query(idx);
                }
            }
            "52" => {
                if params.len() >= 3 {
                    let payload = String::from_utf8_lossy(params[2]);
                    if !payload.starts_with('?') {
                        if let Some(bytes) = base64_decode(payload.as_ref()) {
                            if let Ok(text) = String::from_utf8(bytes) {
                                self.clipboard_writes.push(text);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // ----- selection & search --------------------------------------------

    fn line_string_and_cols(cells: &[Cell]) -> (String, Vec<usize>) {
        let mut s = String::with_capacity(cells.len());
        let mut cols = Vec::with_capacity(cells.len());
        for (i, cell) in cells.iter().enumerate() {
            if cell.wide {
                continue;
            }
            s.push(cell.ch);
            cols.push(i);
        }
        (s, cols)
    }

    pub fn set_selection(&mut self, a: Pos, b: Pos) {
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        let max_abs = self.total_lines().saturating_sub(1);
        let max_col = self.cols.saturating_sub(1);
        self.selection = Some(Selection {
            start: Pos {
                abs: start.abs.min(max_abs),
                col: start.col.min(max_col),
            },
            end: Pos {
                abs: end.abs.min(max_abs),
                col: end.col.min(max_col),
            },
        });
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// Select the whitespace-delimited token at (abs, col).
    pub fn select_word(&mut self, abs: usize, col: usize) {
        let Some(cells) = self.line_cells(abs) else {
            return;
        };
        let (text, cols) = Self::line_string_and_cols(cells);
        if text.is_empty() {
            return;
        }
        // Map the clicked column to a char index (wide continuation cells are skipped).
        let ci = match cols.binary_search(&col) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let chars: Vec<char> = text.chars().collect();
        let is_word = |c: char| !c.is_whitespace();
        if !is_word(chars[ci]) {
            return;
        }
        let mut a = ci;
        while a > 0 && is_word(chars[a - 1]) {
            a -= 1;
        }
        let mut b = ci;
        while b + 1 < chars.len() && is_word(chars[b + 1]) {
            b += 1;
        }
        let start_col = cols[a];
        let w = chars[b].width().unwrap_or(1).max(1);
        let end_col = (cols[b] + w - 1).min(cells.len().saturating_sub(1));
        self.set_selection(
            Pos {
                abs,
                col: start_col,
            },
            Pos { abs, col: end_col },
        );
    }

    /// Select the entire line at `abs`, trimming trailing blanks.
    pub fn select_line(&mut self, abs: usize) {
        let Some(cells) = self.line_cells(abs) else {
            return;
        };
        let mut end = cells.len().saturating_sub(1);
        while end > 0 && cells[end].ch == ' ' && !cells[end].wide {
            end -= 1;
        }
        self.set_selection(Pos { abs, col: 0 }, Pos { abs, col: end });
    }

    pub fn select_all(&mut self) {
        let total = self.total_lines();
        if total == 0 {
            return;
        }
        self.set_selection(
            Pos { abs: 0, col: 0 },
            Pos {
                abs: total - 1,
                col: self.cols.saturating_sub(1),
            },
        );
    }

    /// Text of the current selection (trailing blanks trimmed per line).
    pub fn selection_text(&self) -> Option<String> {
        let sel = self.selection?;
        if sel.start.abs == sel.end.abs && sel.start.col == sel.end.col {
            return None;
        }
        let mut out = String::new();
        for abs in sel.start.abs..=sel.end.abs {
            let Some(cells) = self.line_cells(abs) else {
                break;
            };
            let from = if abs == sel.start.abs {
                sel.start.col
            } else {
                0
            };
            let to = if abs == sel.end.abs {
                sel.end.col.min(cells.len().saturating_sub(1))
            } else {
                cells.len().saturating_sub(1)
            };
            let mut line = String::new();
            let mut col = from;
            while col <= to && col < cells.len() {
                let cell = &cells[col];
                if cell.wide {
                    col += 1;
                    continue;
                }
                line.push(cell.ch);
                col += 1;
            }
            while line.ends_with(' ') {
                line.pop();
            }
            if abs > sel.start.abs {
                out.push('\n');
            }
            out.push_str(&line);
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// Find all non-overlapping occurrences of `query` (case-insensitive) in
    /// scrollback + screen. Empty queries yield no matches.
    pub fn find_matches(&self, query: &str) -> Vec<MatchRange> {
        let needle = query.to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for abs in 0..self.total_lines() {
            let Some(cells) = self.line_cells(abs) else {
                continue;
            };
            let (text, cols) = Self::line_string_and_cols(cells);
            let hay = text.to_lowercase();
            if hay.len() != text.len() {
                // Lowercasing changed byte lengths (rare unicode); fall back to ASCII search.
                let mut from = 0;
                while let Some(idx) = text[from..].find(query) {
                    let b = from + idx;
                    let e = b + query.len();
                    let ci0 = text[..b].chars().count();
                    let ci1 = text[..e].chars().count();
                    if ci1 > ci0 && ci1 <= cols.len() {
                        let start_col = cols[ci0];
                        let last = ci1 - 1;
                        let w = cells
                            .get(cols[last])
                            .and_then(|c| c.ch.width())
                            .unwrap_or(1)
                            .max(1);
                        out.push(MatchRange {
                            abs,
                            start_col,
                            end_col: cols[last] + w,
                        });
                    }
                    from = e;
                }
                continue;
            }
            let mut from = 0;
            while let Some(idx) = hay[from..].find(&needle) {
                let b = from + idx;
                let e = b + needle.len();
                let ci0 = text[..b].chars().count();
                let ci1 = text[..e].chars().count();
                if ci1 > ci0 && ci1 <= cols.len() {
                    let start_col = cols[ci0];
                    let last = ci1 - 1;
                    let w = cells
                        .get(cols[last])
                        .and_then(|c| c.ch.width())
                        .unwrap_or(1)
                        .max(1);
                    out.push(MatchRange {
                        abs,
                        start_col,
                        end_col: cols[last] + w,
                    });
                }
                from = e.max(from + 1);
                if from >= hay.len() {
                    break;
                }
            }
        }
        out
    }

    /// Plain text of an absolute line, trimmed of trailing spaces.
    pub fn line_text(&self, abs: usize) -> String {
        let Some(cells) = self.line_cells(abs) else {
            return String::new();
        };
        let (mut s, _) = Self::line_string_and_cols(cells);
        while s.ends_with(' ') {
            s.pop();
        }
        s
    }

    /// Plain text of the visible screen (used by tests and `--dump`).
    pub fn screen_text(&self) -> String {
        let mut out = String::new();
        for i in 0..self.rows {
            let abs = self.scrollback_len() + i;
            let (mut s, _) = match self.line_cells(abs) {
                Some(c) => Self::line_string_and_cols(c),
                None => (String::new(), Vec::new()),
            };
            while s.ends_with(' ') {
                s.pop();
            }
            out.push_str(&s);
            if i + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// VTE callbacks
// ---------------------------------------------------------------------------

fn to_rows(params: &Params) -> Vec<Vec<u16>> {
    params.iter().map(|p| p.to_vec()).collect()
}

fn p(rows: &[Vec<u16>], i: usize, default: u16) -> u16 {
    match rows.get(i).and_then(|r| r.first()) {
        Some(&0) | None => default,
        Some(&v) => v,
    }
}

fn p_raw(rows: &[Vec<u16>], i: usize) -> u16 {
    rows.get(i).and_then(|r| r.first()).copied().unwrap_or(0)
}

impl Perform for Terminal {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x07 => self.bell_count = self.bell_count.wrapping_add(1),
            0x08 => {
                let g = self.grid_mut();
                g.cursor.1 = g.cursor.1.saturating_sub(1);
                g.pending_wrap = false;
            }
            0x09 => self.tab_forward(1),
            0x0a | 0x0b | 0x0c => {
                if self.modes.newline_mode {
                    self.grid_mut().cursor.1 = 0;
                }
                self.grid_mut().linefeed();
            }
            0x0d => {
                let g = self.grid_mut();
                g.cursor.1 = 0;
                g.pending_wrap = false;
            }
            0x0e => self.active_charset = 1,
            0x0f => self.active_charset = 0,
            _ => {}
        }
    }

    fn hook(&mut self, _params: &Params, _intermediates: &[u8], _ignore: bool, _action: char) {
        // DCS sequences (sixel, tmux passthrough, ...) are consumed and ignored.
    }

    fn put(&mut self, _byte: u8) {}

    fn unhook(&mut self) {}

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        self.handle_osc(params);
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if ignore {
            return;
        }
        let rows = to_rows(params);
        let private = intermediates.contains(&b'?');
        let gt = intermediates.contains(&b'>');
        let bang = intermediates.contains(&b'!');
        let space = intermediates.contains(&b' ');

        match action {
            'A' => self.cursor_up(p(&rows, 0, 1) as usize),
            'B' | 'e' => self.cursor_down(p(&rows, 0, 1) as usize),
            'C' | 'a' => self.cursor_forward(p(&rows, 0, 1) as usize),
            'D' => self.cursor_back(p(&rows, 0, 1) as usize),
            'E' => {
                self.cursor_down(p(&rows, 0, 1) as usize);
                self.grid_mut().cursor.1 = 0;
            }
            'F' => {
                self.cursor_up(p(&rows, 0, 1) as usize);
                self.grid_mut().cursor.1 = 0;
            }
            'G' | '`' => {
                let col = (p(&rows, 0, 1) as usize).saturating_sub(1);
                let g = self.grid_mut();
                g.cursor.1 = col.min(g.cols - 1);
                g.pending_wrap = false;
            }
            'H' | 'f' => {
                let row = (p(&rows, 0, 1) as usize).saturating_sub(1);
                let col = (p(&rows, 1, 1) as usize).saturating_sub(1);
                self.goto_xy(row, col);
            }
            'I' => self.tab_forward(p(&rows, 0, 1) as usize),
            'Z' => self.tab_backward(p(&rows, 0, 1) as usize),
            'J' => self.erase_display(p_raw(&rows, 0)),
            'K' => self.erase_line(p_raw(&rows, 0)),
            'L' => self.insert_lines(p(&rows, 0, 1) as usize),
            'M' => self.delete_lines(p(&rows, 0, 1) as usize),
            'P' => self.delete_chars(p(&rows, 0, 1) as usize),
            '@' => self.insert_chars(p(&rows, 0, 1) as usize),
            'X' => self.erase_chars(p(&rows, 0, 1) as usize),
            'S' => {
                let n = p(&rows, 0, 1) as usize;
                self.grid_mut().scroll_up(n);
            }
            'T' => {
                let n = p(&rows, 0, 1) as usize;
                self.grid_mut().scroll_down(n);
            }
            'd' => {
                let row = (p(&rows, 0, 1) as usize).saturating_sub(1);
                let col = self.grid_ref().cursor.1;
                self.goto_xy(row, col);
            }
            'm' => {
                if bang {
                    self.soft_reset();
                } else if !private && !gt {
                    self.sgr(&rows);
                }
            }
            'n' => match p_raw(&rows, 0) {
                5 => self.responses.extend_from_slice(b"\x1b[0n"),
                6 => {
                    let (r, c) = self.cursor();
                    let s = format!("\x1b[{};{}R", r + 1, c + 1);
                    self.responses.extend_from_slice(s.as_bytes());
                }
                _ => {}
            },
            'c' => {
                if gt {
                    self.responses.extend_from_slice(b"\x1b[>0;10;1c");
                } else if p_raw(&rows, 0) == 0 {
                    self.responses.extend_from_slice(b"\x1b[?1;2c");
                }
            }
            'g' => {
                let g = self.grid_mut();
                match p_raw(&rows, 0) {
                    0 => {
                        let c = g.cursor.1.min(g.cols - 1);
                        g.tab_stops[c] = false;
                    }
                    3 => g.tab_stops.iter_mut().for_each(|t| *t = false),
                    _ => {}
                }
            }
            'h' => {
                for row in &rows {
                    if let Some(&m) = row.first() {
                        if private {
                            self.set_private_mode(m, true);
                        } else {
                            self.set_mode(m, true);
                        }
                    }
                }
            }
            'l' => {
                for row in &rows {
                    if let Some(&m) = row.first() {
                        if private {
                            self.set_private_mode(m, false);
                        } else {
                            self.set_mode(m, false);
                        }
                    }
                }
            }
            'r' => {
                let top = (p(&rows, 0, 1) as usize).saturating_sub(1);
                let bottom = (p(&rows, 1, self.rows as u16) as usize).saturating_sub(1);
                self.set_scroll_region(top, bottom);
            }
            's' => self.save_cursor(),
            'u' => self.restore_cursor(),
            't' => {
                if p_raw(&rows, 0) == 18 {
                    let s = format!("\x1b[8;{};{}t", self.rows, self.cols);
                    self.responses.extend_from_slice(s.as_bytes());
                }
            }
            'q' if space => {
                // DECSCUSR
                let ps = p_raw(&rows, 0);
                let (shape, blink) = match ps {
                    0 | 1 => (CursorShape::Block, true),
                    2 => (CursorShape::Block, false),
                    3 => (CursorShape::Underline, true),
                    4 => (CursorShape::Underline, false),
                    5 => (CursorShape::Bar, true),
                    6 => (CursorShape::Bar, false),
                    _ => (CursorShape::Block, true),
                };
                self.modes.cursor_shape = shape;
                self.modes.cursor_blink = blink;
            }
            'b' => {
                let n = p(&rows, 0, 1) as usize;
                let ch = self.last_char;
                for _ in 0..n {
                    self.put_char(ch);
                }
            }
            'p' if bang => self.soft_reset(),
            'p' if intermediates.contains(&b'"') => {} // DECSCL: ignored
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], ignore: bool, byte: u8) {
        if ignore {
            return;
        }
        if let Some(&designator) = intermediates.first() {
            // Charset designation: ESC ( 0 / ESC ) 0 / ESC ( B ...
            let graphics = match byte {
                b'0' => true,
                b'B' | b'A' | b'U' | b'K' => false,
                _ => return,
            };
            match designator {
                b'(' => self.charset[0] = graphics,
                b')' | b'*' | b'+' => self.charset[1] = graphics,
                _ => {}
            }
            return;
        }
        match byte {
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'D' => self.grid_mut().linefeed(),
            b'E' => {
                self.grid_mut().cursor.1 = 0;
                self.grid_mut().linefeed();
            }
            b'M' => self.reverse_index(),
            b'H' => {
                let g = self.grid_mut();
                let c = g.cursor.1.min(g.cols - 1);
                g.tab_stops[c] = true;
            }
            b'c' => self.full_reset(),
            b'=' => self.modes.app_keypad = true,
            b'>' => self.modes.app_keypad = false,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Small helpers: percent decoding (OSC 7) and base64 (OSC 52)
// ---------------------------------------------------------------------------

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for b in s.bytes() {
        if b == b'=' || b == b'\r' || b == b'\n' || b == b' ' {
            continue;
        }
        let v = val(b)? as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(cols: usize, rows: usize) -> Terminal {
        Terminal::new(cols, rows, 100)
    }

    #[test]
    fn prints_plain_text() {
        let mut t = term(10, 3);
        t.feed(b"hello");
        assert_eq!(t.line_text(0), "hello");
        assert_eq!(t.cursor(), (0, 5));
    }

    #[test]
    fn wraps_at_last_column() {
        let mut t = term(5, 3);
        t.feed(b"abcdefg");
        assert_eq!(t.line_text(0), "abcde");
        assert_eq!(t.line_text(1), "fg");
        assert_eq!(t.cursor(), (1, 2));
    }

    #[test]
    fn cr_lf_and_cursor_address() {
        let mut t = term(10, 4);
        t.feed(b"one\r\ntwo");
        assert_eq!(t.line_text(0), "one");
        assert_eq!(t.line_text(1), "two");
        t.feed(b"\x1b[1;1HX");
        assert_eq!(t.line_text(0), "Xne");
        t.feed(b"\x1b[3;4H@");
        assert_eq!(t.line_text(2), "   @");
    }

    #[test]
    fn sgr_colors_and_attributes() {
        let mut t = term(10, 2);
        t.feed(b"\x1b[1;31;44mR\x1b[0;38;5;196;48;2;1;2;3mT\x1b[0m");
        let c0 = t.line_cells(0).unwrap()[0];
        assert!(c0.attrs.bold);
        assert_eq!(c0.fg, TermColor::Indexed(1));
        assert_eq!(c0.bg, TermColor::Indexed(4));
        let c1 = t.line_cells(0).unwrap()[1];
        assert_eq!(c1.fg, TermColor::Indexed(196));
        assert_eq!(c1.bg, TermColor::Rgb(1, 2, 3));
        assert!(!c1.attrs.bold);
    }

    #[test]
    fn sgr_colon_subparams() {
        let mut t = term(10, 2);
        t.feed(b"\x1b[38:2:10:20:30;48:5:200mX");
        let c = t.line_cells(0).unwrap()[0];
        assert_eq!(c.fg, TermColor::Rgb(10, 20, 30));
        assert_eq!(c.bg, TermColor::Indexed(200));
    }

    #[test]
    fn sgr_underline_strike_reverse() {
        let mut t = term(10, 2);
        t.feed(b"\x1b[4;9;7mA\x1b[24;29;27mB");
        let a = t.line_cells(0).unwrap()[0];
        assert!(a.attrs.underline && a.attrs.strikethrough && a.attrs.reverse);
        let b = t.line_cells(0).unwrap()[1];
        assert!(!b.attrs.underline && !b.attrs.strikethrough && !b.attrs.reverse);
    }

    #[test]
    fn erase_display_and_line() {
        let mut t = term(6, 3);
        t.feed(b"abcdef\r\nghijkl\r\nmnopqr");
        t.feed(b"\x1b[2;3H\x1b[K");
        assert_eq!(t.line_text(1), "gh");
        t.feed(b"\x1b[1;1H\x1b[1K");
        assert_eq!(t.line_text(0), " bcdef");
        t.feed(b"\x1b[2J");
        assert_eq!(t.line_text(0), "");
        assert_eq!(t.line_text(2), "");
    }

    #[test]
    fn scroll_region_and_scrollback() {
        let mut t = term(6, 3);
        t.feed(b"1\r\n2\r\n3\r\n4");
        // "1" scrolled off into scrollback.
        assert_eq!(t.scrollback_len(), 1);
        assert_eq!(t.line_text(0), "1");
        assert_eq!(t.screen_text(), "2\n3\n4");
        // Scroll region: only rows 2..3 scroll.
        t.feed(b"\x1b[2;3r\x1b[3;1H\nX");
        assert_eq!(t.screen_text(), "2\n4\nX");
        assert_eq!(t.scrollback_len(), 1);
    }

    #[test]
    fn reverse_index_and_insert_delete_lines() {
        let mut t = term(5, 4);
        t.feed(b"a\r\nb\r\nc\r\nd");
        t.feed(b"\x1b[1;1H\x1bM");
        assert_eq!(t.screen_text(), "\na\nb\nc");
        t.feed(b"\x1b[2;1H\x1b[L");
        assert_eq!(t.screen_text(), "\n\na\nb");
        t.feed(b"\x1b[2;1H\x1b[M");
        assert_eq!(t.screen_text(), "\na\nb\n");
    }

    #[test]
    fn insert_and_delete_chars() {
        let mut t = term(6, 1);
        t.feed(b"abcdef\x1b[1;2H\x1b[2@");
        assert_eq!(t.line_text(0), "a  bcd");
        t.feed(b"\x1b[1;1H\x1b[3P");
        assert_eq!(t.line_text(0), "bcd");
    }

    #[test]
    fn alt_screen_roundtrip() {
        let mut t = term(6, 2);
        t.feed(b"main");
        t.feed(b"\x1b[?1049h");
        assert!(t.in_alt_screen());
        t.feed(b"alt");
        assert_eq!(t.screen_text(), "alt\n");
        t.feed(b"\x1b[?1049l");
        assert!(!t.in_alt_screen());
        assert_eq!(t.screen_text(), "main\n");
        assert_eq!(t.cursor(), (0, 4));
    }

    #[test]
    fn wide_chars_and_selection() {
        let mut t = term(8, 2);
        t.feed("你好ab".as_bytes());
        let cells = t.line_cells(0).unwrap();
        assert_eq!(cells[0].ch, '你');
        assert!(cells[1].wide);
        assert_eq!(cells[2].ch, '好');
        assert_eq!(cells[4].ch, 'a');
        assert_eq!(t.cursor(), (0, 6));
        t.set_selection(Pos { abs: 0, col: 0 }, Pos { abs: 0, col: 5 });
        assert_eq!(t.selection_text().as_deref(), Some("你好ab"));
        t.select_word(0, 0);
        assert_eq!(t.selection_text().as_deref(), Some("你好ab"));
        assert_eq!(t.line_text(0), "你好ab");
    }

    #[test]
    fn scrollback_view_and_selection_text() {
        let mut t = term(5, 2);
        t.feed(b"l1\r\nl2\r\nl3\r\nl4");
        // scrollback: l1, l2 ; screen: l3, l4
        assert_eq!(t.scrollback_len(), 2);
        assert_eq!(t.screen_text(), "l3\nl4");
        t.scroll_view_up(10);
        assert_eq!(t.view_offset, 2);
        assert_eq!(t.view_top_abs(), 0);
        t.scroll_view_down(1);
        assert_eq!(t.view_offset, 1);
        t.scroll_to_bottom();
        assert_eq!(t.view_offset, 0);
        t.set_selection(Pos { abs: 0, col: 0 }, Pos { abs: 3, col: 1 });
        assert_eq!(t.selection_text().as_deref(), Some("l1\nl2\nl3\nl4"));
    }

    #[test]
    fn find_matches_are_case_insensitive() {
        let mut t = term(20, 3);
        t.feed(b"Hello world hello\r\nfoo HELLO bar");
        let m = t.find_matches("hello");
        assert_eq!(m.len(), 3);
        assert_eq!(
            m[0],
            MatchRange {
                abs: 0,
                start_col: 0,
                end_col: 5
            }
        );
        assert_eq!(
            m[1],
            MatchRange {
                abs: 0,
                start_col: 12,
                end_col: 17
            }
        );
        assert_eq!(
            m[2],
            MatchRange {
                abs: 1,
                start_col: 4,
                end_col: 9
            }
        );
        assert!(t.find_matches("").is_empty());
    }

    #[test]
    fn title_cwd_and_responses() {
        let mut t = term(10, 2);
        t.feed(b"\x1b]2;my-title\x07\x1b]7;file://host/tmp/a%20b\x1b\\");
        assert_eq!(t.title, "my-title");
        assert_eq!(t.cwd.as_deref(), Some("/tmp/a b"));
        t.feed(b"\x1b[6n");
        assert_eq!(t.take_responses(), b"\x1b[1;1R".to_vec());
        t.feed(b"\x1b[c");
        assert_eq!(t.take_responses(), b"\x1b[?1;2c".to_vec());
    }

    #[test]
    fn osc52_clipboard_write() {
        let mut t = term(10, 2);
        t.feed(b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(t.take_clipboard_writes(), vec!["hello".to_string()]);
    }

    #[test]
    fn dec_line_drawing_charset() {
        let mut t = term(10, 2);
        t.feed(b"\x1b(0lqk\x1b(B ok");
        assert_eq!(t.line_text(0), "┌─┐ ok");
    }

    #[test]
    fn cursor_style_and_blink() {
        let mut t = term(10, 2);
        t.feed(b"\x1b[5 q");
        assert_eq!(t.modes.cursor_shape, CursorShape::Bar);
        assert!(t.modes.cursor_blink);
        t.feed(b"\x1b[2 q");
        assert_eq!(t.modes.cursor_shape, CursorShape::Block);
        assert!(!t.modes.cursor_blink);
    }

    #[test]
    fn resize_preserves_content_and_scrolls_when_shrinking() {
        let mut t = term(6, 4);
        t.feed(b"a\r\nb\r\nc\r\nd");
        t.resize(8, 2);
        // Cursor was on row 3; shrinking to 2 rows pushes two lines into scrollback.
        assert_eq!(t.scrollback_len(), 2);
        assert_eq!(t.screen_text(), "c\nd");
        t.resize(8, 3);
        assert_eq!(t.screen_text(), "c\nd\n");
        assert_eq!(t.line_cells(0).unwrap().len(), 8);
    }

    #[test]
    fn modes_bracketed_paste_and_app_cursor() {
        let mut t = term(10, 2);
        t.feed(b"\x1b[?2004h\x1b[?1h\x1b[?25l");
        assert!(t.modes.bracketed_paste);
        assert!(t.modes.app_cursor_keys);
        assert!(!t.cursor_visible());
        t.feed(b"\x1b[?25h");
        assert!(t.cursor_visible());
    }

    #[test]
    fn rep_repeats_last_char() {
        let mut t = term(10, 1);
        t.feed(b"x\x1b[4b");
        assert_eq!(t.line_text(0), "xxxxx");
    }

    #[test]
    fn full_reset_clears_screen() {
        let mut t = term(6, 2);
        t.feed(b"junk\x1b[31m\x1bc");
        assert_eq!(t.screen_text(), "\n");
        assert_eq!(t.cur_fg, TermColor::Default);
    }
}
