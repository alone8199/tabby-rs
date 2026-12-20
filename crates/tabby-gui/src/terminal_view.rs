//! Terminal pane rendering, input handling, selection, search bar and mouse
//! reporting.

use eframe::egui::{
    self, Color32, Event, FontFamily, FontId, Key as EguiKey, PointerButton, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use tabby_core::input::{
    encode_key, encode_mouse_sgr, encode_paste, Key as TKey, KeyContext, Mods,
};
use tabby_core::term::{CursorShape, MouseModeKind};
use tabby_core::Appearance;
use unicode_width::UnicodeWidthChar;

use crate::chrome;
use crate::chrome::Theme;
use crate::model::{Pane, SplitDir};

pub const SELECTION_BG: Color32 = Color32::from_rgba_premultiplied(0x32, 0x50, 0x82, 0xc0);
pub const MATCH_BG: Color32 = Color32::from_rgb(0x4a, 0x3f, 0x1c);
pub const CURRENT_MATCH_BG: Color32 = Color32::from_rgb(0x9a, 0x6b, 0x12);

#[derive(Debug)]
pub enum PaneAction {
    Focus(usize),
    Split {
        pane: usize,
        dir: SplitDir,
        new_first: bool,
    },
    Close(usize),
    Restart(usize),
    NewTab(String),
    CloseTab,
    SetRatio {
        first: usize,
        second: usize,
        ratio: f32,
    },
}

pub struct ShowCtx<'a> {
    pub focused: bool,
    pub blink_on: bool,
    pub appearance: &'a Appearance,
    pub copy_on_select: bool,
    /// `terminal.rightClick`: "off" | "menu" | "paste" | "clipboard"
    pub right_click: &'a str,
    pub cursor_blink_setting: bool,
    /// `terminal.cursor`: "block" | "beam" | "underline"
    pub cursor_style: &'a str,
    pub line_padding: f32,
    pub draw_bold_bright: bool,
    /// Draw a subtle focus ring (used when the tab has multiple panes).
    pub multi_pane: bool,
    /// Theme derived from the active color scheme (used by overlay widgets).
    pub theme: &'a chrome::Theme,
    pub default_profile: &'a str,
}

fn c32(rgb: tabby_core::Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

fn map_special_key(k: EguiKey) -> Option<TKey> {
    Some(match k {
        EguiKey::Enter => TKey::Enter,
        EguiKey::Backspace => TKey::Backspace,
        EguiKey::Tab => TKey::Tab,
        EguiKey::Escape => TKey::Escape,
        EguiKey::ArrowUp => TKey::Up,
        EguiKey::ArrowDown => TKey::Down,
        EguiKey::ArrowLeft => TKey::Left,
        EguiKey::ArrowRight => TKey::Right,
        EguiKey::Home => TKey::Home,
        EguiKey::End => TKey::End,
        EguiKey::PageUp => TKey::PageUp,
        EguiKey::PageDown => TKey::PageDown,
        EguiKey::Insert => TKey::Insert,
        EguiKey::Delete => TKey::Delete,
        EguiKey::F1 => TKey::F(1),
        EguiKey::F2 => TKey::F(2),
        EguiKey::F3 => TKey::F(3),
        EguiKey::F4 => TKey::F(4),
        EguiKey::F5 => TKey::F(5),
        EguiKey::F6 => TKey::F(6),
        EguiKey::F7 => TKey::F(7),
        EguiKey::F8 => TKey::F(8),
        EguiKey::F9 => TKey::F(9),
        EguiKey::F10 => TKey::F(10),
        EguiKey::F11 => TKey::F(11),
        EguiKey::F12 => TKey::F(12),
        _ => return None,
    })
}

/// Character produced by a key (used for Ctrl/Alt combos, where no Text event
/// is delivered). Uses the unshifted base character.
fn map_char_key(k: EguiKey) -> Option<char> {
    Some(match k {
        EguiKey::A => 'a',
        EguiKey::B => 'b',
        EguiKey::C => 'c',
        EguiKey::D => 'd',
        EguiKey::E => 'e',
        EguiKey::F => 'f',
        EguiKey::G => 'g',
        EguiKey::H => 'h',
        EguiKey::I => 'i',
        EguiKey::J => 'j',
        EguiKey::K => 'k',
        EguiKey::L => 'l',
        EguiKey::M => 'm',
        EguiKey::N => 'n',
        EguiKey::O => 'o',
        EguiKey::P => 'p',
        EguiKey::Q => 'q',
        EguiKey::R => 'r',
        EguiKey::S => 's',
        EguiKey::T => 't',
        EguiKey::U => 'u',
        EguiKey::V => 'v',
        EguiKey::W => 'w',
        EguiKey::X => 'x',
        EguiKey::Y => 'y',
        EguiKey::Z => 'z',
        EguiKey::Num0 => '0',
        EguiKey::Num1 => '1',
        EguiKey::Num2 => '2',
        EguiKey::Num3 => '3',
        EguiKey::Num4 => '4',
        EguiKey::Num5 => '5',
        EguiKey::Num6 => '6',
        EguiKey::Num7 => '7',
        EguiKey::Num8 => '8',
        EguiKey::Num9 => '9',
        EguiKey::Space => ' ',
        EguiKey::Colon => ':',
        EguiKey::Comma => ',',
        EguiKey::Backslash => '\\',
        EguiKey::Slash => '/',
        EguiKey::Pipe => '|',
        EguiKey::Questionmark => '?',
        EguiKey::OpenBracket => '[',
        EguiKey::CloseBracket => ']',
        EguiKey::Backtick => '`',
        EguiKey::Minus => '-',
        EguiKey::Period => '.',
        EguiKey::Plus => '+',
        EguiKey::Equals => '=',
        EguiKey::Semicolon => ';',
        EguiKey::Quote => '\'',
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn flush_run(
    painter: &egui::Painter,
    x: f32,
    y: f32,
    row_h: f32,
    cell_w: f32,
    run: &str,
    run_cells: usize,
    fg: Color32,
    attrs: tabby_core::Attrs,
    bold: bool,
    font_id: &FontId,
    blink_on: bool,
) {
    if run.is_empty() {
        return;
    }
    let visible = !attrs.hidden && !(attrs.blink && !blink_on);
    let has_line = attrs.underline || attrs.strikethrough;
    if visible && (!run.trim().is_empty() || has_line) {
        let galley = painter.layout_no_wrap(run.to_string(), font_id.clone(), fg);
        if bold {
            // Fake a bold weight by double-striking with a sub-pixel offset.
            painter.galley(Pos2::new(x, y), galley.clone(), fg);
            painter.galley(Pos2::new(x + 0.6, y), galley, fg);
        } else {
            painter.galley(Pos2::new(x, y), galley, fg);
        }
        let w = cell_w * run_cells as f32;
        if attrs.underline {
            let ly = y + row_h - 2.0;
            painter.line_segment(
                [Pos2::new(x, ly), Pos2::new(x + w, ly)],
                Stroke::new(1.0_f32, fg),
            );
        }
        if attrs.strikethrough {
            let ly = y + row_h * 0.55;
            painter.line_segment(
                [Pos2::new(x, ly), Pos2::new(x + w, ly)],
                Stroke::new(1.0_f32, fg),
            );
        }
    }
}

fn jump_to_match(pane: &mut Pane, idx: usize) {
    let len = pane.search.matches.len();
    if len == 0 {
        return;
    }
    let idx = idx % len;
    pane.search.index = idx;
    let m = pane.search.matches[idx];
    let total = pane.term.total_lines();
    let rows = pane.term.rows;
    let top = total.saturating_sub(rows);
    let view_top = pane.term.view_top_abs();
    if m.abs < view_top || m.abs >= view_top + rows {
        let want_top = m.abs.saturating_sub(rows / 2).min(top);
        let offset = top.saturating_sub(want_top).min(pane.term.scrollback_len());
        pane.term.view_offset = offset;
    }
}

fn copy_selection(ctx: &egui::Context, pane: &Pane) {
    if let Some(text) = pane.term.selection_text() {
        ctx.copy_text(text);
    }
}

/// Copy the current terminal selection to the clipboard (used by the palette).
pub fn copy_pane_selection(ctx: &egui::Context, pane: &Pane) {
    copy_selection(ctx, pane);
}

fn send_mouse(pane: &mut Pane, button: u8, col: usize, row: usize, pressed: bool, mods: Mods) {
    let bytes = if pane.term.modes.mouse_sgr {
        encode_mouse_sgr(button, col, row, pressed, mods)
    } else {
        // Legacy X10 encoding (button + 32, coordinates + 33, capped at 255).
        let cb =
            button + ((mods.shift as u8) * 4) + ((mods.alt as u8) * 8) + ((mods.ctrl as u8) * 16);
        let cx = (col + 33).min(255) as u8;
        let cy = (row + 33).min(255) as u8;
        vec![0x1b, b'[', b'M', 32 + cb, cx, cy]
    };
    pane.write(&bytes);
}

pub fn show(
    ui: &mut egui::Ui,
    pane: &mut Pane,
    ctx: &egui::Context,
    sc: &ShowCtx<'_>,
    actions: &mut Vec<PaneAction>,
) {
    let full = ui.available_rect_before_wrap();
    if full.width() < 4.0 || full.height() < 4.0 {
        return;
    }
    let id = egui::Id::new(("pane", pane.id));
    let resp = ui.interact(full, id, Sense::click_and_drag());
    let has_focus = ctx.memory(|m| m.has_focus(id));
    let default_bg = c32(pane.scheme.background);
    ui.painter().rect_filled(full, Rounding::ZERO, default_bg);

    // ----- font metrics & grid size -------------------------------------
    let font_size = pane.font_size;
    let font_id = FontId::new(font_size, FontFamily::Monospace);
    let (cell_w, base_row_h) = ctx.fonts(|f| {
        (
            f.glyph_width(&font_id, 'M').max(1.0),
            f.row_height(&font_id).max(1.0),
        )
    });
    let row_h = ((font_size * sc.appearance.line_height).max(4.0) + sc.line_padding * 2.0).max(4.0);
    let pad = sc.appearance.padding;
    let usable_w = (full.width() - pad * 2.0).max(1.0);
    let usable_h = (full.height() - pad * 2.0).max(1.0);
    let cols = ((usable_w / cell_w).floor() as usize).max(2);
    let rows = ((usable_h / row_h).floor() as usize).max(1);

    if (cols, rows) != (pane.term.cols, pane.term.rows) {
        pane.term.resize(cols, rows);
        if let Some(session) = pane.session.as_mut() {
            session.resize(cols, rows);
        }
        pane.last_size = (cols, rows);
    }
    let origin = full.min + Vec2::splat(pad);
    let text_y_offset = ((row_h - base_row_h) * 0.5).clamp(-3.0, 12.0);

    // ----- refresh search matches ----------------------------------------
    let search_changed = pane.search.open
        && (pane.search.query != pane.search.last_query
            || pane.search.serial != pane.output_serial);
    if search_changed {
        let mut found = if pane.search.query.is_empty() {
            Vec::new()
        } else {
            pane.term.find_matches(&pane.search.query)
        };
        if !found.is_empty() && (pane.search.case_sensitive || pane.search.whole_word) {
            let exact = pane.search.case_sensitive;
            let word = pane.search.whole_word;
            let q = pane.search.query.clone();
            found.retain(|m| {
                let line = pane.term.line_text(m.abs);
                let chars: Vec<char> = line.chars().collect();
                if m.start_col >= chars.len() {
                    return false;
                }
                let end = (m.start_col + q.chars().count()).min(chars.len());
                let seg: String = chars[m.start_col..end].iter().collect();
                if exact && seg != q {
                    return false;
                }
                if word {
                    let before = if m.start_col > 0 {
                        Some(chars[m.start_col - 1])
                    } else {
                        None
                    };
                    let after = chars.get(end).copied();
                    let is_word = |c: char| c.is_alphanumeric() || c == '_';
                    if before.is_some_and(is_word) || after.is_some_and(is_word) {
                        return false;
                    }
                }
                true
            });
        }
        pane.search.matches = found;
        pane.search.last_query = pane.search.query.clone();
        pane.search.serial = pane.output_serial;
        if pane.search.matches.is_empty() {
            pane.search.index = 0;
        } else {
            pane.search.index = pane.search.index.min(pane.search.matches.len() - 1);
        }
    }

    // ----- paint the grid -------------------------------------------------
    {
        let painter = ui.painter_at(full);
        let top_abs = pane.term.view_top_abs();
        let selection = pane.term.selection;
        let search_on = pane.search.open && !pane.search.query.is_empty();
        let match_count = pane.search.matches.len();
        let current_match = if search_on && match_count > 0 {
            Some(pane.search.matches[pane.search.index % match_count])
        } else {
            None
        };
        let scheme = &pane.scheme;
        let blink_on = sc.blink_on;

        for v in 0..rows {
            let abs = top_abs + v;
            let Some(cells) = pane.term.line_cells(abs) else {
                continue;
            };
            let y = origin.y + v as f32 * row_h;
            let row_matches: Vec<tabby_core::MatchRange> = if search_on {
                pane.search
                    .matches
                    .iter()
                    .filter(|m| m.abs == abs)
                    .copied()
                    .collect()
            } else {
                Vec::new()
            };

            let mut run = String::new();
            let mut run_start = 0usize;
            let mut run_cells = 0usize;
            let mut run_fg = Color32::WHITE;
            let mut run_attrs = tabby_core::Attrs::default();
            let mut run_bold = false;

            let mut c = 0usize;
            while c < cols && c < cells.len() {
                let cell = &cells[c];
                if cell.wide {
                    c += 1;
                    continue;
                }
                let cw: usize = if cell.ch.width().unwrap_or(1) >= 2 {
                    2
                } else {
                    1
                };

                // Resolve effective colors.
                let mut fg_rgb =
                    pane.term
                        .resolve(cell.fg, scheme, sc.draw_bold_bright, cell.attrs.bold);
                let mut bg_rgb = pane.term.resolve(cell.bg, scheme, false, false);
                if cell.attrs.reverse {
                    std::mem::swap(&mut fg_rgb, &mut bg_rgb);
                }
                if cell.attrs.dim && !cell.attrs.reverse {
                    fg_rgb = fg_rgb.scale(0.62);
                }
                let fg = c32(fg_rgb);
                let mut bg = c32(bg_rgb);

                if let Some(sel) = selection {
                    if (abs, c) >= (sel.start.abs, sel.start.col)
                        && (abs, c) <= (sel.end.abs, sel.end.col)
                    {
                        bg = SELECTION_BG;
                    }
                }
                for m in &row_matches {
                    if c < m.end_col && c + cw > m.start_col {
                        let is_current = current_match
                            .map(|cm| cm.abs == m.abs && cm.start_col == m.start_col)
                            .unwrap_or(false);
                        bg = if is_current {
                            CURRENT_MATCH_BG
                        } else {
                            MATCH_BG
                        };
                    }
                }

                if bg != default_bg {
                    let r = Rect::from_min_size(
                        Pos2::new(origin.x + c as f32 * cell_w, y),
                        Vec2::new(cell_w * cw as f32, row_h),
                    );
                    painter.rect_filled(r, Rounding::ZERO, bg);
                }

                if cw == 2 {
                    // Wide glyph: draw on its own so grid alignment never drifts.
                    flush_run(
                        &painter,
                        origin.x + run_start as f32 * cell_w,
                        y + text_y_offset,
                        row_h,
                        cell_w,
                        &run,
                        run_cells,
                        run_fg,
                        run_attrs,
                        run_bold,
                        &font_id,
                        blink_on,
                    );
                    run.clear();
                    run_cells = 0;
                    if !cell.attrs.hidden && !(cell.attrs.blink && !blink_on) {
                        let galley =
                            painter.layout_no_wrap(cell.ch.to_string(), font_id.clone(), fg);
                        painter.galley(
                            Pos2::new(origin.x + c as f32 * cell_w, y + text_y_offset),
                            galley,
                            fg,
                        );
                        if cell.attrs.underline {
                            let ly = y + row_h - 2.0;
                            painter.line_segment(
                                [
                                    Pos2::new(origin.x + c as f32 * cell_w, ly),
                                    Pos2::new(origin.x + (c + 2) as f32 * cell_w, ly),
                                ],
                                Stroke::new(1.0_f32, fg),
                            );
                        }
                    }
                    c += 2;
                    run_start = c;
                    continue;
                }

                // Single-width cell: extend or start a text run.
                if run_cells > 0 && (fg != run_fg || cell.attrs != run_attrs) {
                    flush_run(
                        &painter,
                        origin.x + run_start as f32 * cell_w,
                        y + text_y_offset,
                        row_h,
                        cell_w,
                        &run,
                        run_cells,
                        run_fg,
                        run_attrs,
                        run_bold,
                        &font_id,
                        blink_on,
                    );
                    run.clear();
                    run_cells = 0;
                }
                if run_cells == 0 {
                    run_start = c;
                    run_fg = fg;
                    run_attrs = cell.attrs;
                    run_bold = cell.attrs.bold;
                }
                run.push(cell.ch);
                run_cells += 1;
                c += 1;
            }
            flush_run(
                &painter,
                origin.x + run_start as f32 * cell_w,
                y + text_y_offset,
                row_h,
                cell_w,
                &run,
                run_cells,
                run_fg,
                run_attrs,
                run_bold,
                &font_id,
                blink_on,
            );
        }

        // Cursor.
        let cursor_visible = pane.term.cursor_visible();
        let should_blink = pane.term.modes.cursor_blink && sc.cursor_blink_setting;
        let show_cursor =
            sc.focused && cursor_visible && (!should_blink || blink_on) && !pane.exited;
        if show_cursor {
            let cur = pane.term.cursor();
            let cur_abs = pane.term.scrollback_len() + cur.0;
            if cur_abs >= top_abs && cur_abs < top_abs + rows && cur.1 < cols {
                let v = cur_abs - top_abs;
                let cx = origin.x + cur.1 as f32 * cell_w;
                let cy = origin.y + v as f32 * row_h;
                let cursor_color = c32(pane.scheme.cursor);
                let cursor_shape = match sc.cursor_style {
                    "beam" => CursorShape::Bar,
                    "underline" => CursorShape::Underline,
                    _ => pane.term.modes.cursor_shape,
                };
                match cursor_shape {
                    CursorShape::Block => {
                        let r = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(cell_w, row_h));
                        painter.rect_filled(r, Rounding::ZERO, cursor_color);
                        if let Some(cells) = pane.term.line_cells(cur_abs) {
                            if let Some(cell) = cells.get(cur.1) {
                                if !cell.wide && cell.ch != ' ' {
                                    let cw = if cell.ch.width().unwrap_or(1) >= 2 {
                                        2
                                    } else {
                                        1
                                    };
                                    let galley = painter.layout_no_wrap(
                                        cell.ch.to_string(),
                                        font_id.clone(),
                                        default_bg,
                                    );
                                    painter.galley(
                                        Pos2::new(cx, cy + text_y_offset),
                                        galley,
                                        default_bg,
                                    );
                                    let _ = cw;
                                }
                            }
                        }
                    }
                    CursorShape::Underline => {
                        let r = Rect::from_min_size(
                            Pos2::new(cx, cy + row_h - 2.5),
                            Vec2::new(cell_w, 2.0),
                        );
                        painter.rect_filled(r, Rounding::ZERO, cursor_color);
                    }
                    CursorShape::Bar => {
                        let r = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(2.0, row_h));
                        painter.rect_filled(r, Rounding::ZERO, cursor_color);
                    }
                }
            }
        }
    }

    // Focus ring when multiple panes are visible.
    if sc.multi_pane && sc.focused {
        ui.painter().rect_stroke(
            full.shrink(0.5),
            Rounding::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgb(0x3d, 0x63, 0xa8)),
        );
    }

    // ----- pointer geometry ----------------------------------------------
    let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
    let pointer_latest = ctx.input(|i| i.pointer.latest_pos());
    let cursor_pos_for_cells = pointer_pos.or(pointer_latest);
    let cell_at = |pos: Pos2, top_abs: usize| -> tabby_core::Pos {
        let col = (((pos.x - origin.x) / cell_w).floor() as i64).clamp(0, cols as i64 - 1) as usize;
        let row = (((pos.y - origin.y) / row_h).floor() as i64).clamp(0, rows as i64 - 1) as usize;
        tabby_core::Pos {
            abs: top_abs + row,
            col,
        }
    };
    let screen_cell_at = |pos: Pos2| -> (usize, usize) {
        let col = (((pos.x - origin.x) / cell_w).floor() as i64).clamp(0, cols as i64 - 1) as usize;
        let row = (((pos.y - origin.y) / row_h).floor() as i64).clamp(0, rows as i64 - 1) as usize;
        (col, row)
    };

    let mods_now = ctx.input(|i| i.modifiers);
    let tm = Mods {
        ctrl: mods_now.ctrl,
        alt: mods_now.alt,
        shift: mods_now.shift,
    };
    let mouse_mode = pane.term.modes.mouse_mode;
    let mouse_reporting = mouse_mode != MouseModeKind::None && !mods_now.shift;

    // Focus on click (inside the terminal, not on overlays).
    let pressed_here =
        resp.contains_pointer() && ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    if pressed_here
        || resp.clicked()
        || ctx.input(|i| {
            i.pointer.button_pressed(PointerButton::Secondary) && resp.contains_pointer()
        })
    {
        ctx.memory_mut(|m| m.request_focus(id));
        actions.push(PaneAction::Focus(pane.id));
    }

    // ----- mouse reporting (apps like vim/tmux asking for mouse) -----------
    if mouse_reporting {
        if let Some(pos) = cursor_pos_for_cells {
            if resp.contains_pointer() || pane.drag_anchor.is_some() {
                let (mc, mr) = screen_cell_at(pos);
                let (p_left, r_left, p_right, r_right, p_mid, r_mid) = ctx.input(|i| {
                    (
                        i.pointer.button_pressed(PointerButton::Primary),
                        i.pointer.button_released(PointerButton::Primary),
                        i.pointer.button_pressed(PointerButton::Secondary),
                        i.pointer.button_released(PointerButton::Secondary),
                        i.pointer.button_pressed(PointerButton::Middle),
                        i.pointer.button_released(PointerButton::Middle),
                    )
                });
                if p_left {
                    send_mouse(pane, 0, mc, mr, true, tm);
                    pane.drag_anchor = Some(tabby_core::Pos { abs: 0, col: 0 });
                    // marker: button held
                }
                if r_left && pane.drag_anchor.take().is_some() {
                    send_mouse(pane, 0, mc, mr, false, tm);
                }
                if p_right {
                    send_mouse(pane, 2, mc, mr, true, tm);
                }
                if r_right {
                    send_mouse(pane, 2, mc, mr, false, tm);
                }
                if p_mid {
                    send_mouse(pane, 1, mc, mr, true, tm);
                }
                if r_mid {
                    send_mouse(pane, 1, mc, mr, false, tm);
                }
                if (mouse_mode == MouseModeKind::Button || mouse_mode == MouseModeKind::Any)
                    && pane.drag_anchor.is_some()
                    && ctx.input(|i| i.pointer.primary_down())
                    && ctx.input(|i| i.pointer.is_decidedly_dragging())
                {
                    send_mouse(pane, 32, mc, mr, true, tm);
                }
                if mouse_mode == MouseModeKind::Any && !pane.term.modes.mouse_sgr {
                    // no-op: high-frequency motion only supported for SGR
                }
            }
        }
    } else {
        // ----- text selection -------------------------------------------
        let now = ctx.input(|i| i.time);
        // Ctrl+Click (Cmd+Click on macOS) on a URL opens it in the browser.
        let link_modifier = mods_now.ctrl || (cfg!(target_os = "macos") && mods_now.mac_cmd);
        let mut opened_link = false;
        if pressed_here && link_modifier {
            if let Some(pos) = cursor_pos_for_cells {
                let cp = cell_at(pos, pane.term.view_top_abs());
                let line = pane.term.line_text(cp.abs);
                if let Some(url) = url_at(&line, cp.col) {
                    open_url(&url);
                    pane.click_state = None;
                    pane.drag_anchor = None;
                    opened_link = true;
                }
            }
        }
        if link_modifier && resp.contains_pointer() {
            if let Some(pos) = cursor_pos_for_cells {
                let cp = cell_at(pos, pane.term.view_top_abs());
                let line = pane.term.line_text(cp.abs);
                if url_at(&line, cp.col).is_some() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }
        if pressed_here && !opened_link {
            if let Some(pos) = cursor_pos_for_cells {
                let cp = cell_at(pos, pane.term.view_top_abs());
                let streak = match pane.click_state {
                    Some((t, p, n))
                        if now - t < 0.45
                            && p.abs == cp.abs
                            && (p.col as i64 - cp.col as i64).abs() <= 1 =>
                    {
                        (n % 3) + 1
                    }
                    _ => 1,
                };
                pane.click_state = Some((now, cp, streak));
                pane.term.clear_selection();
                pane.drag_anchor = Some(cp);
                match streak {
                    1 => {
                        // Anchor set; selection grows while dragging.
                    }
                    2 => {
                        pane.term.select_word(cp.abs, cp.col);
                        pane.drag_anchor = None;
                    }
                    _ => {
                        pane.term.select_line(cp.abs);
                        pane.drag_anchor = None;
                    }
                }
            }
        }
        if pane.drag_anchor.is_some() && ctx.input(|i| i.pointer.primary_down()) {
            if let Some(pos) = cursor_pos_for_cells {
                let cp = cell_at(pos, pane.term.view_top_abs());
                if let Some(anchor) = pane.drag_anchor {
                    pane.term.set_selection(anchor, cp);
                }
            }
        }
        if ctx.input(|i| i.pointer.primary_released()) && pane.drag_anchor.is_some() {
            pane.drag_anchor = None;
            if sc.copy_on_select {
                copy_selection(ctx, pane);
                pane.term.clear_selection();
            }
        }

        // Right click behaviour (`terminal.rightClick`): "paste" pastes,
        // "clipboard" copies the selection if any (else pastes), "menu"
        // opens the context menu below and "off" ignores it.
        if resp.contains_pointer()
            && ctx.input(|i| i.pointer.button_clicked(PointerButton::Secondary))
        {
            match sc.right_click {
                "paste" => {
                    pane.paste_requested = true;
                    ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
                }
                "clipboard" => {
                    if pane.term.selection_text().is_some() {
                        copy_selection(ctx, pane);
                        pane.term.clear_selection();
                    } else {
                        pane.paste_requested = true;
                        ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
                    }
                }
                _ => {}
            }
        }
    }

    // Scroll wheel.
    {
        let delta_y = ctx.input(|i| {
            if i.modifiers.ctrl {
                0.0
            } else {
                i.smooth_scroll_delta.y
            }
        });
        if resp.contains_pointer() && delta_y != 0.0 {
            if mouse_reporting {
                if let Some(pos) = cursor_pos_for_cells {
                    let (mc, mr) = screen_cell_at(pos);
                    let notches = (delta_y.abs() / 40.0).round().max(1.0) as usize;
                    let btn = if delta_y > 0.0 { 64 } else { 65 };
                    for _ in 0..notches.min(10) {
                        send_mouse(pane, btn, mc, mr, true, tm);
                    }
                }
            } else {
                pane.scroll_accum += delta_y;
                let lines = (pane.scroll_accum / row_h).trunc();
                if lines != 0.0 {
                    pane.scroll_accum -= lines * row_h;
                    if lines > 0.0 {
                        pane.term.scroll_view_up(lines as usize);
                    } else {
                        pane.term.scroll_view_down((-lines) as usize);
                    }
                }
            }
        }
    }

    // ----- keyboard input -----------------------------------------------
    if has_focus && !pane.exited {
        let (events, mods, insert_down) =
            ctx.input(|i| (i.events.clone(), i.modifiers, i.key_down(EguiKey::Insert)));
        let kctx = KeyContext {
            app_cursor: pane.term.modes.app_cursor_keys,
            newline_mode: pane.term.modes.newline_mode,
        };
        let mut to_send: Vec<u8> = Vec::new();
        for ev in events {
            match ev {
                Event::Text(text) => {
                    if mods.ctrl || mods.alt || (cfg!(target_os = "macos") && mods.mac_cmd) {
                        continue;
                    }
                    to_send.extend_from_slice(text.as_bytes());
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if cfg!(target_os = "macos") && modifiers.mac_cmd && !modifiers.ctrl {
                        continue;
                    }
                    if modifiers.ctrl && modifiers.alt {
                        continue; // AltGr produces text
                    }
                    // Shift+PageUp/PageDown scroll the viewport (xterm convention).
                    if modifiers.shift && !modifiers.ctrl && !modifiers.alt {
                        match key {
                            EguiKey::PageUp => {
                                pane.term.scroll_view_up((pane.term.rows / 2).max(1));
                                continue;
                            }
                            EguiKey::PageDown => {
                                pane.term.scroll_view_down((pane.term.rows / 2).max(1));
                                continue;
                            }
                            _ => {}
                        }
                    }
                    let m = Mods {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                    };
                    if let Some(tk) = map_special_key(key) {
                        if let Some(bytes) = encode_key(tk, m, kctx) {
                            to_send.extend(bytes);
                        }
                    } else if modifiers.ctrl || modifiers.alt || modifiers.shift {
                        // Character keys only arrive here for modified presses
                        // (plain typing is delivered through Event::Text).
                        if modifiers.ctrl || modifiers.alt {
                            if let Some(ch) = map_char_key(key) {
                                if let Some(bytes) = encode_key(TKey::Char(ch), m, kctx) {
                                    to_send.extend(bytes);
                                }
                            }
                        }
                    }
                }
                Event::Copy => {
                    let copy_intent = mods.shift
                        || (cfg!(target_os = "macos") && mods.mac_cmd)
                        || (cfg!(target_os = "windows") && insert_down);
                    if copy_intent {
                        copy_selection(ctx, pane);
                    } else {
                        to_send.push(0x03); // Ctrl+C -> SIGINT
                    }
                }
                Event::Cut => to_send.push(0x18), // Ctrl+X
                Event::Paste(text) => {
                    let paste_intent = pane.paste_requested
                        || mods.shift
                        || (cfg!(target_os = "macos") && mods.mac_cmd);
                    pane.paste_requested = false;
                    if paste_intent {
                        to_send.extend_from_slice(&encode_paste(
                            &text,
                            pane.term.modes.bracketed_paste,
                        ));
                    } else {
                        to_send.push(0x16); // Ctrl+V
                    }
                }
                _ => {}
            }
        }
        if !to_send.is_empty() {
            pane.write(&to_send);
        }
    } else if pane.paste_requested && has_focus {
        pane.paste_requested = false;
    }

    // ----- context menu ----------------------------------------------------
    if sc.right_click == "menu" {
        let theme = sc.theme;
        let default_profile = sc.default_profile.to_string();
        resp.context_menu(|ui| {
            use crate::app::{menu_item, popup_separator};
            ui.set_min_width(220.0);
            ui.style_mut().spacing.button_padding = Vec2::new(21.0, 7.0);
            ui.style_mut().spacing.item_spacing.y = 0.0;
            if menu_item(ui, theme, Some("plus"), "New terminal", None).clicked() {
                actions.push(PaneAction::NewTab(default_profile.clone()));
                ui.close_menu();
            }
            popup_separator(ui, theme, 220.0);
            let has_sel = pane.term.selection_text().is_some();
            if menu_item(ui, theme, Some("copy"), "Copy", None).clicked() && has_sel {
                copy_selection(ui.ctx(), pane);
                ui.close_menu();
            }
            if menu_item(ui, theme, Some("folder-open"), "Paste", None).clicked() {
                pane.paste_requested = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                ui.close_menu();
            }
            if menu_item(ui, theme, None, "Select all", None).clicked() {
                pane.term.select_all();
                ui.close_menu();
            }
            popup_separator(ui, theme, 220.0);
            for (label, dir, first) in [
                ("Split right", SplitDir::Horizontal, false),
                ("Split down", SplitDir::Vertical, false),
                ("Split left", SplitDir::Horizontal, true),
                ("Split up", SplitDir::Vertical, true),
            ] {
                if menu_item(ui, theme, None, label, None).clicked() {
                    actions.push(PaneAction::Split {
                        pane: pane.id,
                        dir,
                        new_first: first,
                    });
                    ui.close_menu();
                }
            }
            popup_separator(ui, theme, 220.0);
            if menu_item(ui, theme, None, "Clear scrollback", None).clicked() {
                pane.term.clear_scrollback();
                ui.close_menu();
            }
            if menu_item(ui, theme, None, "Reset terminal", None).clicked() {
                pane.term.feed(b"\x1bc");
                ui.close_menu();
            }
            if menu_item(ui, theme, Some("arrows-rotate"), "Restart pane", None).clicked() {
                actions.push(PaneAction::Restart(pane.id));
                ui.close_menu();
            }
            popup_separator(ui, theme, 220.0);
            if menu_item(ui, theme, Some("xmark"), "Close pane", None).clicked() {
                actions.push(PaneAction::Close(pane.id));
                ui.close_menu();
            }
            if menu_item(ui, theme, None, "Close tab", None).clicked() {
                actions.push(PaneAction::CloseTab);
                ui.close_menu();
            }
        });
    }

    // ----- search bar overlay ---------------------------------------------
    // Tabby's `.search-panel`: pinned to the top edge of the terminal, 600px
    // wide (max 80vw), 40px from the right, black translucent background,
    // square top corners, rounded bottom corners.
    if pane.search.open {
        let theme = sc.theme;
        let bar_w = (full.width() * 0.8).min(600.0).max(300.0);
        let bar_pos = Pos2::new((full.max.x - 40.0 - bar_w).max(full.min.x), full.min.y);
        let focus_id = id;
        let mut close_search = false;
        let mut move_by: i32 = 0;
        let len = pane.search.matches.len();
        egui::Area::new(egui::Id::new(("search-bar", pane.id)))
            .order(egui::Order::Foreground)
            .fixed_pos(bar_pos)
            .show(ctx, |ui| {
                let rounding = Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: 5.0,
                    se: 5.0,
                };
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 242))
                    .rounding(rounding)
                    .stroke(Stroke::new(1.0_f32, Color32::from_black_alpha(128)))
                    .inner_margin(egui::Margin::same(0.0))
                    .show(ui, |ui| {
                        ui.set_width(bar_w);
                        ui.set_height(38.0);
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
                        ui.horizontal_centered(|ui| {
                            let counter_w = if len > 0 { 52.0 } else { 0.0 };
                            let toggles_w = 3.0 * 28.0 + 8.0;
                            let nav_w = if len > 0 { 2.0 * 28.0 + 8.0 } else { 0.0 };
                            let close_w = 28.0 + 10.0;
                            let input_w =
                                (bar_w - counter_w - toggles_w - nav_w - close_w - 8.0).max(80.0);
                            // Search input (input-group > .form-control, square).
                            egui::Frame::none()
                                .fill(theme.bg_more_2)
                                .rounding(Rounding::ZERO)
                                .inner_margin(egui::Margin::symmetric(12.0, 0.0))
                                .show(ui, |ui| {
                                    ui.set_width(input_w - 24.0);
                                    ui.set_height(38.0);
                                    let edit = egui::TextEdit::singleline(&mut pane.search.query)
                                        .id(egui::Id::new(("search-input", pane.id)))
                                        .hint_text(
                                            RichText::new("Search")
                                                .font(chrome::sans(14.0))
                                                .color(theme.fg_more_2),
                                        )
                                        .desired_width(f32::INFINITY)
                                        .frame(false)
                                        .margin(egui::Margin::symmetric(0.0, 9.0))
                                        .font(chrome::sans(14.0))
                                        .text_color(theme.fg);
                                    let r = ui.add(edit);
                                    if pane.search.focus_pending {
                                        r.request_focus();
                                        pane.search.focus_pending = false;
                                    }
                                    if r.has_focus() {
                                        if ui.input(|i| i.key_pressed(EguiKey::Enter)) {
                                            move_by = if ui.input(|i| i.modifiers.shift) {
                                                -1
                                            } else {
                                                1
                                            };
                                        }
                                        if ui.input(|i| i.key_pressed(EguiKey::Escape)) {
                                            close_search = true;
                                        }
                                    }
                                });
                            // Input-group-text: result counter.
                            if len > 0 {
                                let counter =
                                    format!("{}/{}", pane.search.index.min(len - 1) + 1, len);
                                let (cr, _) = ui.allocate_exact_size(
                                    Vec2::new(counter_w, 38.0),
                                    Sense::hover(),
                                );
                                let col = Theme::with_alpha_on(
                                    theme.fg,
                                    0.55,
                                    Color32::from_rgb(3, 3, 3),
                                );
                                ui.painter().text(
                                    cr.center(),
                                    egui::Align2::CENTER_CENTER,
                                    counter,
                                    chrome::sans(11.0),
                                    col,
                                );
                            }
                            // Icon buttons inside the panel.
                            let mk_btn = |ui: &mut Ui,
                                          id_salt: (&'static str, usize),
                                          icon: &str,
                                          active: bool,
                                          enabled: bool|
                             -> bool {
                                ui.add_space(2.0);
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(26.0, 28.0), Sense::click());
                                let fill = if active {
                                    theme.info
                                } else if resp.hovered() && enabled {
                                    Color32::from_white_alpha(14)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if fill != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(r, Rounding::same(2.0), fill);
                                }
                                let tint = if !enabled {
                                    Theme::with_alpha_on(theme.link_color, 0.4, Color32::BLACK)
                                } else if active {
                                    theme.info_fg
                                } else {
                                    theme.link_color
                                };
                                chrome::paint_icon_at(
                                    ui.painter(),
                                    ui.ctx(),
                                    icon,
                                    r.center(),
                                    Vec2::new(15.0, 15.0),
                                    tint,
                                );
                                let _ = id_salt;
                                resp.clicked() && enabled
                            };
                            if len > 0 {
                                if mk_btn(ui, ("prev", pane.id), "arrow-up", false, true) {
                                    move_by = -1;
                                }
                                if mk_btn(ui, ("next", pane.id), "arrow-down", false, true) {
                                    move_by = 1;
                                }
                                ui.add_space(8.0);
                            }
                            let cs = pane.search.case_sensitive;
                            let rx = pane.search.regex;
                            let ww = pane.search.whole_word;
                            if mk_btn(ui, ("case", pane.id), "case", cs, true) {
                                pane.search.case_sensitive = !cs;
                                pane.search.serial = u64::MAX;
                            }
                            if mk_btn(ui, ("regex", pane.id), "regexp", rx, true) {
                                pane.search.regex = !rx;
                                pane.search.serial = u64::MAX;
                            }
                            if mk_btn(ui, ("word", pane.id), "whole-word", ww, true) {
                                pane.search.whole_word = !ww;
                                pane.search.serial = u64::MAX;
                            }
                            ui.add_space(6.0);
                            if mk_btn(ui, ("close", pane.id), "close", false, true) {
                                close_search = true;
                            }
                        });
                    });
            });
        if move_by != 0 && !pane.search.matches.is_empty() {
            let len = pane.search.matches.len();
            let next = if move_by > 0 {
                (pane.search.index + 1) % len
            } else {
                (pane.search.index + len - 1) % len
            };
            jump_to_match(pane, next);
        }
        if close_search {
            pane.search.open = false;
            pane.search.query.clear();
            pane.search.matches.clear();
            pane.search.last_query.clear();
            ctx.memory_mut(|m| m.request_focus(focus_id));
        }
    }

    // ----- process exited banner -------------------------------------------
    if pane.exited {
        let label = match (&pane.exit_message, pane.exit_code) {
            (Some(_), _) => "Failed to start".to_string(),
            (None, Some(code)) => format!("Process exited with code {code}"),
            _ => "Process exited".to_string(),
        };
        egui::Area::new(egui::Id::new(("exited-banner", pane.id)))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -18.0])
            .show(ctx, |ui| {
                let theme = sc.theme;
                egui::Frame::none()
                    .fill(theme.bg_more)
                    .rounding(Rounding::same(chrome::RADIUS))
                    .stroke(Stroke::new(1.0_f32, theme.bg_more_2))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(label)
                                    .font(chrome::sans(14.0))
                                    .color(theme.fg),
                            );
                            if ui.button("Restart").clicked() {
                                actions.push(PaneAction::Restart(pane.id));
                            }
                            if ui.button("Close").clicked() {
                                actions.push(PaneAction::Close(pane.id));
                            }
                        });
                    });
            });
    }
}

/// Find a URL token in `line` that covers the character column `col`.
/// Recognises http(s)://, ftp://, file:// and bare `www.` links, and strips
/// common trailing punctuation the same way terminal emulators do.
pub fn url_at(line: &str, col: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        let end = i;
        if col < start || col >= end {
            continue;
        }
        let mut token: String = chars[start..end].iter().collect();
        // Trim surrounding brackets/quotes and trailing sentence punctuation.
        loop {
            let before = token.len();
            let trimmed = token
                .trim_start_matches(['(', '[', '{', '<', '"', '\''])
                .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'']);
            token = trimmed.to_string();
            if token.len() == before {
                break;
            }
        }
        let lower = token.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("ftp://")
            || lower.starts_with("file://")
        {
            if token.contains("://") && token.len() > 8 {
                return Some(token);
            }
        } else if lower.starts_with("www.") && token.len() > 5 && token[4..].contains('.') {
            return Some(format!("https://{token}"));
        }
    }
    None
}

/// Open `url` with the platform's default handler without blocking the UI.
pub fn open_url(url: &str) {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "linux")]
    let spawned = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(target_os = "macos")]
    let spawned = Command::new("open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(target_os = "windows")]
    let spawned = Command::new("cmd")
        .args(["/C", "start", "", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let spawned: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no URL opener for this platform",
    ));
    let _ = spawned;
}

#[cfg(test)]
mod tests {
    use super::url_at;

    #[test]
    fn detects_urls_under_cursor() {
        let line = "see https://example.com/path?q=1 and www.tabby.sh, ok";
        let start = line.find("https://").unwrap();
        assert_eq!(
            url_at(line, start),
            Some("https://example.com/path?q=1".into())
        );
        assert_eq!(
            url_at(line, start + 10).as_deref(),
            Some("https://example.com/path?q=1")
        );
        assert_eq!(url_at(line, 2), None);
        let w = line.find("www.").unwrap();
        assert_eq!(url_at(line, w + 2).as_deref(), Some("https://www.tabby.sh"));
    }

    #[test]
    fn ignores_non_urls() {
        assert_eq!(url_at("foo.bar baz", 0), None);
        assert_eq!(url_at("http://", 1), None);
        assert_eq!(url_at("", 0), None);
    }
}
