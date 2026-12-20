//! UI data model: tabs, panes and split layouts.

use std::collections::HashMap;

use tabby_core::config::Profile;
use tabby_core::{ColorScheme, Config, MatchRange, Pos, PtySession, Terminal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitDir {
    /// Side by side, divided by a vertical line.
    Horizontal,
    /// Stacked, divided by a horizontal line.
    Vertical,
}

#[derive(Clone, Debug)]
pub enum Layout {
    Leaf(usize),
    Split {
        dir: SplitDir,
        ratio: f32,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

impl Layout {
    pub fn leaves(&self) -> Vec<usize> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves(&self, out: &mut Vec<usize>) {
        match self {
            Layout::Leaf(id) => out.push(*id),
            Layout::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    pub fn contains(&self, id: usize) -> bool {
        match self {
            Layout::Leaf(i) => *i == id,
            Layout::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }

    /// Fractional position (0..1) of a pane along the x axis within `rect`.
    /// Used for directional focus movement.
    pub fn positions(&self) -> Vec<(usize, [f32; 4])> {
        let mut out = Vec::new();
        self.collect_positions([0.0, 0.0, 1.0, 1.0], &mut out);
        out
    }

    fn collect_positions(&self, area: [f32; 4], out: &mut Vec<(usize, [f32; 4])>) {
        match self {
            Layout::Leaf(id) => out.push((*id, area)),
            Layout::Split {
                dir,
                ratio,
                first,
                second,
            } => {
                let r = ratio.clamp(0.1, 0.9);
                let [x0, y0, x1, y1] = area;
                match dir {
                    SplitDir::Horizontal => {
                        let xm = x0 + (x1 - x0) * r;
                        first.collect_positions([x0, y0, xm, y1], out);
                        second.collect_positions([xm, y0, x1, y1], out);
                    }
                    SplitDir::Vertical => {
                        let ym = y0 + (y1 - y0) * r;
                        first.collect_positions([x0, y0, x1, ym], out);
                        second.collect_positions([x0, ym, x1, y1], out);
                    }
                }
            }
        }
    }
}

/// Replace `target` leaf with a split of `target` and `new_id`.
pub fn layout_split(
    layout: Layout,
    target: usize,
    new_id: usize,
    dir: SplitDir,
    new_first: bool,
) -> Layout {
    match layout {
        Layout::Leaf(id) if id == target => {
            let leaf_target = Layout::Leaf(id);
            let leaf_new = Layout::Leaf(new_id);
            let (first, second) = if new_first {
                (leaf_new, leaf_target)
            } else {
                (leaf_target, leaf_new)
            };
            Layout::Split {
                dir,
                ratio: 0.5,
                first: Box::new(first),
                second: Box::new(second),
            }
        }
        Layout::Split {
            dir: d,
            ratio,
            first,
            second,
        } => Layout::Split {
            dir: d,
            ratio,
            first: Box::new(layout_split(*first, target, new_id, dir, new_first)),
            second: Box::new(layout_split(*second, target, new_id, dir, new_first)),
        },
        other => other,
    }
}

/// Update the ratio of the split whose first child contains `first_leaf` and
/// whose second child contains `second_leaf`.
pub fn layout_set_ratio(
    layout: &mut Layout,
    first_leaf: usize,
    second_leaf: usize,
    new_ratio: f32,
) -> bool {
    match layout {
        Layout::Leaf(_) => false,
        Layout::Split {
            ratio,
            first,
            second,
            ..
        } => {
            if first.contains(first_leaf) && second.contains(second_leaf) {
                *ratio = new_ratio.clamp(0.08, 0.92);
                true
            } else {
                layout_set_ratio(first, first_leaf, second_leaf, new_ratio)
                    || layout_set_ratio(second, first_leaf, second_leaf, new_ratio)
            }
        }
    }
}

/// Remove `target` from the layout; returns None when the tree becomes empty.
pub fn layout_remove(layout: Layout, target: usize) -> Option<Layout> {
    match layout {
        Layout::Leaf(id) => {
            if id == target {
                None
            } else {
                Some(Layout::Leaf(id))
            }
        }
        Layout::Split {
            dir,
            ratio,
            first,
            second,
        } => {
            let a = layout_remove(*first, target);
            let b = layout_remove(*second, target);
            match (a, b) {
                (Some(a), Some(b)) => Some(Layout::Split {
                    dir,
                    ratio,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (Some(x), None) | (None, Some(x)) => Some(x),
                (None, None) => None,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Application,
    Appearance,
    Terminal,
    Profiles,
    ColorScheme,
    Hotkeys,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 7] = [
        SettingsPage::Application,
        SettingsPage::Appearance,
        SettingsPage::Terminal,
        SettingsPage::Profiles,
        SettingsPage::ColorScheme,
        SettingsPage::Hotkeys,
        SettingsPage::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsPage::Application => "Application",
            SettingsPage::Appearance => "Appearance",
            SettingsPage::Terminal => "Terminal",
            SettingsPage::Profiles => "Profiles & connections",
            SettingsPage::ColorScheme => "Color scheme",
            SettingsPage::Hotkeys => "Hotkeys",
            SettingsPage::About => "About",
        }
    }

    /// FontAwesome icon names (same ones as the original settings providers).
    pub fn icon(self) -> &'static str {
        match self {
            SettingsPage::Application => "window-maximize",
            SettingsPage::Appearance => "swatchbook",
            SettingsPage::Terminal => "terminal",
            SettingsPage::Profiles => "window-restore",
            SettingsPage::ColorScheme => "palette",
            SettingsPage::Hotkeys => "keyboard",
            SettingsPage::About => "circle-info",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabKind {
    Terminal,
    Settings,
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: usize,
    pub kind: TabKind,
    pub title: String,
    pub profile_name: String,
    pub layout: Option<Layout>,
    pub zoomed: Option<usize>,
    pub settings_page: SettingsPage,
    /// Wall-clock time (egui seconds) until which the tab flashes for a bell.
    pub bell_flash_until: f64,
}

pub struct SearchState {
    pub open: bool,
    pub query: String,
    pub focus_pending: bool,
    pub matches: Vec<MatchRange>,
    pub index: usize,
    /// Serial of the terminal content the matches were computed for.
    pub serial: u64,
    pub last_query: String,
    pub case_sensitive: bool,
    pub regex: bool,
    pub whole_word: bool,
}

impl SearchState {
    pub fn new() -> Self {
        SearchState {
            open: false,
            query: String::new(),
            focus_pending: false,
            matches: Vec::new(),
            index: 0,
            serial: 0,
            last_query: String::new(),
            case_sensitive: false,
            regex: false,
            whole_word: false,
        }
    }
}

pub struct Pane {
    pub id: usize,
    pub tab_id: usize,
    pub session: Option<PtySession>,
    pub term: Terminal,
    pub profile_name: String,
    pub scheme: ColorScheme,
    pub font_size: f32,
    pub title_override: Option<String>,
    pub exited: bool,
    pub exit_code: Option<u32>,
    pub exit_message: Option<String>,
    pub last_size: (usize, usize),
    pub search: SearchState,
    /// Incremented whenever new output is fed into the terminal.
    pub output_serial: u64,
    /// Selection drag anchor.
    pub drag_anchor: Option<Pos>,
    /// (time, pos, streak) for multi-click selection.
    pub click_state: Option<(f64, Pos, u8)>,
    pub scroll_accum: f32,
    /// Set when we asked the platform for clipboard contents; the next
    /// `Event::Paste` is treated as an explicit paste.
    pub paste_requested: bool,
    pub last_bell: u64,
}

impl Pane {
    pub fn title(&self) -> String {
        if let Some(t) = &self.title_override {
            if !t.trim().is_empty() {
                return t.clone();
            }
        }
        if !self.term.title.trim().is_empty() {
            return self.term.title.trim().to_string();
        }
        self.profile_name.clone()
    }

    pub fn write(&mut self, data: &[u8]) {
        if let Some(s) = self.session.as_mut() {
            let ok = s.write(data);
            if !ok {
                self.exited = true;
            }
            self.term.scroll_to_bottom();
        }
    }

    #[allow(dead_code)]
    pub fn paste(&mut self, text: &str) {
        let encoded = tabby_core::input::encode_paste(text, self.term.modes.bracketed_paste);
        self.write(&encoded);
    }
}

/// Create a pane from a profile, spawning its PTY session.
pub fn make_pane(
    id: usize,
    tab_id: usize,
    profile: &Profile,
    config: &Config,
    cols: usize,
    rows: usize,
) -> Pane {
    let scheme_name = profile
        .color_scheme
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::model::ui_scheme_name(config).to_string());
    let scheme = crate::model::scheme_in_config(config, &scheme_name);
    let font_size = profile.font_size.unwrap_or(config.appearance.font_size);
    let mut term = Terminal::new(cols, rows, config.terminal.scrollback);
    term.set_scheme(&scheme);
    let mut pane = Pane {
        id,
        tab_id,
        session: None,
        term,
        profile_name: profile.name.clone(),
        scheme,
        font_size,
        title_override: None,
        exited: false,
        exit_code: None,
        exit_message: None,
        last_size: (cols, rows),
        search: SearchState::new(),
        output_serial: 0,
        drag_anchor: None,
        click_state: None,
        scroll_accum: 0.0,
        paste_requested: false,
        last_bell: 0,
    };
    spawn_into(&mut pane, profile, config, cols, rows);
    pane
}

/// (Re)start the session for a pane with a fresh terminal.
pub fn restart_pane_session(pane: &mut Pane, profile: &Profile, config: &Config) {
    let cols = pane.term.cols;
    let rows = pane.term.rows;
    let scheme_name = profile
        .color_scheme
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::model::ui_scheme_name(config).to_string());
    pane.scheme = crate::model::scheme_in_config(config, &scheme_name);
    pane.font_size = profile.font_size.unwrap_or(config.appearance.font_size);
    let mut term = Terminal::new(cols, rows, config.terminal.scrollback);
    term.set_scheme(&pane.scheme);
    pane.term = term;
    pane.exited = false;
    pane.exit_code = None;
    pane.exit_message = None;
    pane.last_bell = 0;
    pane.output_serial += 1;
    pane.search = SearchState::new();
    pane.drag_anchor = None;
    spawn_into(pane, profile, config, cols, rows);
}

fn spawn_into(pane: &mut Pane, profile: &Profile, config: &Config, cols: usize, rows: usize) {
    match PtySession::spawn_profile(profile, &config.terminal, cols, rows) {
        Ok(session) => {
            pane.session = Some(session);
            pane.exited = false;
            pane.exit_message = None;
        }
        Err(err) => {
            pane.session = None;
            pane.exited = true;
            pane.exit_code = None;
            pane.exit_message = Some(err.clone());
            let msg = format!(
                "\r\n\x1b[1;31mFailed to start profile \"{}\"\x1b[0m\r\n  {}\r\n\r\n\x1b[2mUse the Restart button below (or the command palette) after fixing the profile.\x1b[0m\r\n",
                profile.name, err
            );
            pane.term.feed(msg.as_bytes());
        }
    }
}

/// Mutable container for all panes keyed by id.
pub type PaneMap = HashMap<usize, Pane>;

/// Resolve a scheme name against custom schemes in the config first, then the
/// built-in Tabby schemes, falling back to `Tabby Default`.
pub fn scheme_in_config(config: &Config, name: &str) -> ColorScheme {
    if let Some(s) = config
        .custom_color_schemes
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
    {
        return s.clone();
    }
    tabby_core::scheme_by_name(name)
}

/// Name of the color scheme currently used for the UI chrome and as the
/// default terminal scheme ("always dark" / "always light" / auto -> dark).
pub fn ui_scheme_name(config: &Config) -> &str {
    if config.appearance.color_scheme_mode == "light" {
        &config.appearance.light_color_scheme
    } else {
        &config.appearance.color_scheme
    }
}
