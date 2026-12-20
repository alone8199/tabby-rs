//! The application: state, tab bar, shortcuts, session polling, command palette.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Key as EguiKey, Modifiers, Pos2, Rect, RichText,
    Rounding, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use tabby_core::config::{Config, Profile, TerminalSettings};
use tabby_core::{Appearance, ProfileKind};

use crate::chrome::{self, Theme};
use crate::fonts;
use crate::model::{
    self, layout_remove, layout_set_ratio, layout_split, Layout as PaneLayout, PaneMap,
    SettingsPage, SplitDir, Tab, TabKind,
};
use crate::settings;
use crate::terminal_view::{self, PaneAction, ShowCtx};

/// Version shown on the start page / about page.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub until: f64,
    pub kind: ToastKind,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum PaletteCmd {
    NewTab(String),
    OpenSettings(SettingsPage),
    ToggleSearch,
    Split(SplitDir),
    ClosePane,
    CloseTab,
    NextTab,
    PrevTab,
    SelectTab(usize),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Copy,
    Paste,
    SelectAll,
    ClearScrollback,
    ResetTerminal,
    RestartPane,
    Quit,
}

pub struct PaletteState {
    pub query: String,
    pub index: usize,
    pub focus_pending: bool,
}

pub struct TabbyApp {
    pub ctx: egui::Context,
    pub config: Config,
    pub config_path: PathBuf,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub panes: PaneMap,
    pub focused_pane: Option<usize>,
    pub next_id: usize,
    pub toasts: Vec<Toast>,
    pub palette: Option<PaletteState>,
    pub settings_page: SettingsPage,
    pub settings_profile_index: usize,
    #[allow(dead_code)]
    pub settings_rename_buf: String,
    pub fonts_loaded: Vec<String>,
    pub config_dirty: bool,
    pub last_edit: f64,
    pub last_saved: f64,
    pub size_hint: (usize, usize),
    pub window_title: String,
    pub any_alive: bool,
    pub zoom_scroll_accum: f32,
    /// Derived Tabby theme for the active color scheme.
    pub theme: Theme,
    /// Inline tab rename: (tab index, buffer).
    pub renaming: Option<(usize, String)>,
    pub rename_focus: bool,
    /// Color scheme page state: "dark" or "light" tab.
    pub cs_tab_light: bool,
    pub cs_search: String,
    /// Color scheme being edited on the Color scheme page.
    pub cs_editing: Option<tabby_core::ColorScheme>,
    /// Profile edit modal state.
    pub profile_edit: Option<settings::ProfileEditState>,
}

#[derive(Debug)]
#[allow(dead_code)]
enum UiAction {
    NewTab(String),
    CloseTab(usize),
    SelectTab(usize),
    OpenSettings(SettingsPage),
    ToggleSearch,
    Split(SplitDir),
    SplitActive(SplitDir, bool),
    Palette,
    Zoom(f32),
    Quit,
    StartRename(usize),
    RenameCommit(usize, String),
    RenameCancel,
    DuplicateTab(usize),
    CloseOtherTabs(usize),
    CloseTabsToRight(usize),
}

enum AltKey {
    Digit(u8),
    Arrow(Dir),
}

#[derive(Clone, Copy, Debug)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

fn fuzzy_match(query: &str, text: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let mut chars = text.chars();
    for qc in query.chars() {
        if qc == ' ' {
            continue;
        }
        let mut found = false;
        for tc in chars.by_ref() {
            if tc == qc {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

impl TabbyApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        config_path: PathBuf,
        cli_profile: Option<String>,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        let fonts_loaded = fonts::install_fonts(&ctx, &config.appearance.font_family);
        let scheme = model::scheme_in_config(&config, model::ui_scheme_name(&config));
        let theme = Theme::from_scheme(&scheme, config.terminal.minimum_contrast_ratio);
        chrome::apply_style(&ctx, &theme);

        let mut app = TabbyApp {
            ctx,
            config,
            config_path,
            tabs: Vec::new(),
            active_tab: 0,
            panes: HashMap::new(),
            focused_pane: None,
            next_id: 1,
            toasts: Vec::new(),
            palette: None,
            settings_page: SettingsPage::Appearance,
            settings_profile_index: 0,
            settings_rename_buf: String::new(),
            fonts_loaded,
            config_dirty: false,
            last_edit: 0.0,
            last_saved: 0.0,
            size_hint: (110, 32),
            window_title: String::new(),
            any_alive: false,
            zoom_scroll_accum: 0.0,
            theme,
            renaming: None,
            rename_focus: false,
            cs_tab_light: false,
            cs_search: String::new(),
            cs_editing: None,
            profile_edit: None,
        };

        let to_open: Vec<String> = if let Some(p) = cli_profile {
            vec![p]
        } else if app.config.restore_tabs && !app.config.last_profiles.is_empty() {
            app.config.last_profiles.clone()
        } else {
            vec![app.config.default_profile.clone()]
        };
        for name in to_open {
            app.new_tab(&name);
        }
        if app.tabs.is_empty() {
            let d = app.config.default_profile.clone();
            app.new_tab(&d);
        }
        app
    }

    fn alloc_id(&mut self) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast_with(text, ToastKind::Info);
    }

    pub fn toast_with(&mut self, text: impl Into<String>, kind: ToastKind) {
        let now = self.ctx.input(|i| i.time);
        self.toasts.push(Toast {
            text: text.into(),
            until: now + 4.0,
            kind,
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn config_changed(&mut self) {
        self.config_dirty = true;
        let now = self.ctx.input(|i| i.time);
        self.last_edit = now;
    }

    // ----- tabs & panes ----------------------------------------------------

    pub fn new_tab(&mut self, profile_name: &str) -> usize {
        let profile = match self.config.profile(profile_name) {
            Some(p) => p.clone(),
            None => {
                self.toast(format!("Unknown profile: {profile_name}"));
                self.config.default_profile().clone()
            }
        };
        let (cols, rows) = self.size_hint;
        let tab_id = self.alloc_id();
        let pane_id = self.alloc_id();
        let pane = model::make_pane(pane_id, tab_id, &profile, &self.config, cols, rows);
        self.panes.insert(pane_id, pane);
        let tab = Tab {
            id: tab_id,
            kind: TabKind::Terminal,
            title: profile.name.clone(),
            profile_name: profile.name.clone(),
            layout: Some(PaneLayout::Leaf(pane_id)),
            zoomed: None,
            settings_page: SettingsPage::Appearance,
            bell_flash_until: 0.0,
        };
        self.tabs.push(tab);
        let idx = self.tabs.len() - 1;
        self.activate_tab(idx);
        idx
    }

    pub fn open_settings(&mut self, page: SettingsPage) {
        if let Some(idx) = self.tabs.iter().position(|t| t.kind == TabKind::Settings) {
            self.settings_page = page;
            self.tabs[idx].settings_page = page;
            self.activate_tab(idx);
            return;
        }
        let tab_id = self.alloc_id();
        self.tabs.push(Tab {
            id: tab_id,
            kind: TabKind::Settings,
            title: "Settings".into(),
            profile_name: String::new(),
            layout: None,
            zoomed: None,
            settings_page: page,
            bell_flash_until: 0.0,
        });
        self.settings_page = page;
        let idx = self.tabs.len() - 1;
        self.activate_settings_tab(idx);
    }

    fn activate_settings_tab(&mut self, idx: usize) {
        self.active_tab = idx;
        self.focused_pane = None;
        self.window_title.clear();
    }

    pub fn activate_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        self.active_tab = idx;
        if self.tabs[idx].kind == TabKind::Settings {
            self.focused_pane = None;
            return;
        }
        let target = self.tabs[idx].zoomed.or_else(|| {
            self.tabs[idx]
                .layout
                .as_ref()
                .and_then(|l| l.leaves().first().copied())
        });
        if let Some(id) = target {
            self.focus_pane(id);
        }
    }

    pub fn focus_pane(&mut self, id: usize) {
        if !self.panes.contains_key(&id) {
            return;
        }
        self.focused_pane = Some(id);
        self.ctx
            .memory_mut(|m| m.request_focus(Id::new(("pane", id))));
    }

    pub fn active_pane_id(&self) -> Option<usize> {
        let tab = self.tabs.get(self.active_tab)?;
        if tab.kind != TabKind::Terminal {
            return None;
        }
        let mut leaves = tab.layout.as_ref().map(|l| l.leaves()).unwrap_or_default();
        if let Some(z) = tab.zoomed {
            if leaves.contains(&z) {
                return Some(z);
            }
        }
        if let Some(f) = self.focused_pane {
            if leaves.contains(&f) {
                return Some(f);
            }
        }
        if leaves.is_empty() {
            None
        } else {
            Some(leaves.remove(0))
        }
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(idx);
        if let Some(layout) = &tab.layout {
            for id in layout.leaves() {
                self.panes.remove(&id);
            }
        }
        if self.tabs.is_empty() {
            self.active_tab = 0;
            self.focused_pane = None;
            self.window_title.clear();
            return;
        }
        if idx < self.active_tab {
            self.active_tab -= 1;
        } else if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        let idx = self.active_tab;
        if self.tabs[idx].kind == TabKind::Terminal {
            self.activate_tab(idx);
        } else {
            self.focused_pane = None;
        }
    }

    pub fn close_pane(&mut self, pane_id: usize) {
        let Some(tab_idx) = self.tabs.iter().position(|t| {
            t.layout
                .as_ref()
                .map(|l| l.contains(pane_id))
                .unwrap_or(false)
        }) else {
            return;
        };
        let leaves = self.tabs[tab_idx]
            .layout
            .as_ref()
            .map(|l| l.leaves())
            .unwrap_or_default();
        if leaves.len() <= 1 {
            self.close_tab(tab_idx);
            return;
        }
        let layout = self.tabs[tab_idx].layout.take().unwrap();
        let new_layout = layout_remove(layout, pane_id);
        self.panes.remove(&pane_id);
        if self.tabs[tab_idx].zoomed == Some(pane_id) {
            self.tabs[tab_idx].zoomed = None;
        }
        self.tabs[tab_idx].layout = new_layout;
        let remaining = self.tabs[tab_idx]
            .layout
            .as_ref()
            .map(|l| l.leaves())
            .unwrap_or_default();
        if let Some(next) = remaining.first().copied() {
            if self.active_tab == tab_idx {
                self.focus_pane(next);
            }
        }
    }

    pub fn split_pane(&mut self, pane_id: usize, dir: SplitDir) {
        self.split_pane_at(pane_id, dir, false);
    }

    /// Split a pane, optionally placing the new pane before (left/up of) the
    /// existing one.
    pub fn split_pane_at(&mut self, pane_id: usize, dir: SplitDir, new_first: bool) {
        let Some(tab_idx) = self.tabs.iter().position(|t| {
            t.layout
                .as_ref()
                .map(|l| l.contains(pane_id))
                .unwrap_or(false)
        }) else {
            return;
        };
        let Some(old) = self.panes.get(&pane_id) else {
            return;
        };
        let profile_name = old.profile_name.clone();
        let Some(mut profile) = self.config.profile(&profile_name).cloned() else {
            self.toast(format!("Unknown profile: {profile_name}"));
            return;
        };
        // New local panes inherit the current working directory of the source pane.
        if profile.kind == ProfileKind::Local && profile.cwd.is_none() {
            if let Some(cwd) = old.term.cwd.clone() {
                profile.cwd = Some(cwd);
            }
        }
        let (cols, rows) = (old.term.cols, old.term.rows);
        let new_cols = match dir {
            SplitDir::Horizontal => (cols / 2).max(10),
            SplitDir::Vertical => cols,
        };
        let new_tab_id = self.tabs[tab_idx].id;
        let new_id = self.alloc_id();
        let pane = model::make_pane(new_id, new_tab_id, &profile, &self.config, new_cols, rows);
        self.panes.insert(new_id, pane);
        let layout = self.tabs[tab_idx].layout.take().unwrap();
        self.tabs[tab_idx].layout = Some(layout_split(layout, pane_id, new_id, dir, new_first));
        self.tabs[tab_idx].zoomed = None;
        self.focus_pane(new_id);
    }

    pub fn restart_pane(&mut self, pane_id: usize) {
        let Some(pane) = self.panes.get(&pane_id) else {
            return;
        };
        let Some(profile) = self.config.profile(&pane.profile_name).cloned() else {
            let name = pane.profile_name.clone();
            self.toast(format!("Unknown profile: {name}"));
            return;
        };
        let cfg = &self.config;
        if let Some(pane) = self.panes.get_mut(&pane_id) {
            model::restart_pane_session(pane, &profile, cfg);
        }
        self.focus_pane(pane_id);
    }

    fn toggle_search(&mut self) {
        let Some(id) = self.active_pane_id() else {
            return;
        };
        if let Some(pane) = self.panes.get_mut(&id) {
            if pane.search.open {
                pane.search.open = false;
                pane.search.query.clear();
                pane.search.matches.clear();
                pane.search.last_query.clear();
                let ctx = self.ctx.clone();
                ctx.memory_mut(|m| m.request_focus(Id::new(("pane", id))));
            } else {
                pane.search.open = true;
                pane.search.focus_pending = true;
                pane.search.serial = u64::MAX;
            }
        }
    }

    fn adjust_font_size(&mut self, delta: f32, reset: bool) {
        let app = &mut self.config.appearance;
        let new_size = if reset {
            14.0
        } else {
            (app.font_size + delta).clamp(6.0, 72.0)
        };
        if (new_size - app.font_size).abs() > f32::EPSILON {
            app.font_size = new_size;
            self.config_changed();
            self.apply_config_to_panes();
        }
    }

    fn apply_config_to_panes(&mut self) {
        let appearance = self.config.appearance.clone();
        let ui_scheme = model::ui_scheme_name(&self.config).to_string();
        let scrollback = self.config.terminal.scrollback;
        let profiles: HashMap<String, Profile> = self
            .config
            .profiles
            .iter()
            .map(|p| (p.name.clone(), p.clone()))
            .collect();
        for pane in self.panes.values_mut() {
            let (scheme_name, font_size) = match profiles.get(&pane.profile_name) {
                Some(p) => (
                    p.color_scheme
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| ui_scheme.clone()),
                    p.font_size.unwrap_or(appearance.font_size),
                ),
                None => (ui_scheme.clone(), appearance.font_size),
            };
            let scheme = model::scheme_in_config(&self.config, &scheme_name);
            if pane.scheme != scheme {
                pane.scheme = scheme.clone();
            }
            pane.term.set_scheme(&pane.scheme);
            pane.font_size = font_size;
            pane.term.set_scrollback_limit(scrollback);
        }
    }

    // ----- session pumping -------------------------------------------------

    fn poll_sessions(&mut self, now: f64) {
        let mut clip_writes: Vec<String> = Vec::new();
        let mut any_alive = false;
        let bell_enabled = self.config.terminal.bell_mode == "visual";
        let mut bell_tabs: Vec<usize> = Vec::new();
        for pane in self.panes.values_mut() {
            let mut chunks: Vec<Vec<u8>> = Vec::new();
            let mut exit_now: Option<u32> = None;
            let mut alive = false;
            if let Some(s) = pane.session.as_mut() {
                chunks = s.poll();
                if let Some(code) = s.check_exit() {
                    exit_now = Some(code);
                } else if !s.exited {
                    alive = true;
                } else {
                    alive = false;
                }
            }
            if !chunks.is_empty() {
                for c in &chunks {
                    pane.term.feed(c);
                }
                pane.output_serial += 1;
            }
            let responses = pane.term.take_responses();
            if !responses.is_empty() {
                if let Some(s) = pane.session.as_mut() {
                    s.write(&responses);
                }
            }
            clip_writes.extend(pane.term.take_clipboard_writes());
            if let Some(code) = exit_now {
                pane.exited = true;
                pane.exit_code = Some(code);
                pane.exit_message = None;
                let msg = format!("\r\n\x1b[2m[Process exited with code {code}]\x1b[0m\r\n");
                pane.term.feed(msg.as_bytes());
                pane.output_serial += 1;
            }
            if pane.term.bell_count != pane.last_bell {
                pane.last_bell = pane.term.bell_count;
                if bell_enabled {
                    bell_tabs.push(pane.tab_id);
                }
            }
            if alive {
                any_alive = true;
            }
        }
        self.any_alive = any_alive;
        for text in clip_writes {
            self.ctx.copy_text(text);
        }
        for tab_id in bell_tabs {
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.bell_flash_until = now + 0.45;
            }
        }
        // Sync titles.
        for i in 0..self.tabs.len() {
            if self.tabs[i].kind != TabKind::Terminal {
                continue;
            }
            let leaves = self.tabs[i]
                .layout
                .as_ref()
                .map(|l| l.leaves())
                .unwrap_or_default();
            let primary = self
                .focused_pane
                .filter(|id| leaves.contains(id))
                .or_else(|| leaves.first().copied());
            if let Some(id) = primary {
                if let Some(pane) = self.panes.get(&id) {
                    let title = pane.title();
                    if !title.is_empty() {
                        self.tabs[i].title = title;
                    }
                }
            }
        }
    }

    fn save_config_now(&mut self, update_last_profiles: bool) {
        if update_last_profiles {
            let profiles: Vec<String> = self
                .tabs
                .iter()
                .filter(|t| t.kind == TabKind::Terminal)
                .map(|t| t.profile_name.clone())
                .collect();
            self.config.last_profiles = profiles;
        }
        self.config.normalize();
        match self.config.save(&self.config_path) {
            Ok(()) => {
                self.config_dirty = false;
                self.last_saved = self.ctx.input(|i| i.time);
            }
            Err(e) => {
                let now = self.ctx.input(|i| i.time);
                if now - self.last_saved > 5.0 {
                    self.last_saved = now;
                    self.toast_with(format!("Could not save config: {e}"), ToastKind::Error);
                }
            }
        }
    }

    // ----- shortcuts -------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.palette.is_some() {
            return;
        }
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers {
            shift: true,
            ..Modifiers::COMMAND
        };
        let ctrl = Modifiers::CTRL;
        let ctrl_shift = Modifiers {
            shift: true,
            ..Modifiers::CTRL
        };
        let alt = Modifiers::ALT;

        // Command palette is available even while typing in a widget.
        if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::P)) {
            self.open_palette();
            return;
        }
        // NOTE: do not bail out on `ctx.wants_keyboard_input()` here: the
        // terminal pane is a custom focusable widget, so a focused terminal
        // makes `wants_keyboard_input()` true and would swallow every
        // application shortcut. Shortcuts are consumed via `consume_key`,
        // which removes the key event so the terminal view never sees it.

        let mut handled = true;
        let mut new_tab: Option<String> = None;
        if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::T)) {
            new_tab = Some(self.config.default_profile.clone());
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::W)) {
            if !self.tabs.is_empty() {
                self.close_tab(self.active_tab);
            }
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::F)) {
            self.toggle_search();
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::D)) {
            if let Some(id) = self.active_pane_id() {
                self.split_pane(id, SplitDir::Horizontal);
            }
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::E)) {
            if let Some(id) = self.active_pane_id() {
                self.split_pane(id, SplitDir::Vertical);
            }
        } else if ctx.input_mut(|i| i.consume_key(cmd_shift, EguiKey::Q)) {
            if let Some(id) = self.active_pane_id() {
                self.close_pane(id);
            }
        } else if ctx.input_mut(|i| i.consume_key(cmd, EguiKey::Comma)) {
            self.open_settings(SettingsPage::Appearance);
        } else if ctx
            .input_mut(|i| i.consume_key(cmd, EguiKey::Equals) || i.consume_key(cmd, EguiKey::Plus))
        {
            self.adjust_font_size(1.0, false);
        } else if ctx.input_mut(|i| i.consume_key(cmd, EguiKey::Minus)) {
            self.adjust_font_size(-1.0, false);
        } else if ctx.input_mut(|i| i.consume_key(cmd, EguiKey::Num0)) {
            self.adjust_font_size(0.0, true);
        } else if ctx.input_mut(|i| i.consume_key(ctrl_shift, EguiKey::Tab)) {
            self.select_relative_tab(-1);
        } else if ctx.input_mut(|i| i.consume_key(ctrl, EguiKey::Tab)) {
            self.select_relative_tab(1);
        } else if let Some((n, _)) = self.consume_alt_digit_or_arrow(ctx) {
            match n {
                AltKey::Digit(d) => {
                    if (d as usize) <= self.tabs.len() {
                        self.activate_tab(d as usize - 1);
                    }
                }
                AltKey::Arrow(d) => self.move_focus(d),
            }
        } else {
            handled = false;
        }
        let _ = (alt, handled);

        if let Some(name) = new_tab {
            self.new_tab(&name);
        }
    }

    fn select_relative_tab(&mut self, delta: i32) {
        if self.tabs.is_empty() {
            return;
        }
        let n = self.tabs.len() as i32;
        let next = ((self.active_tab as i32 + delta) % n + n) % n;
        self.activate_tab(next as usize);
    }

    fn consume_alt_digit_or_arrow(&mut self, ctx: &egui::Context) -> Option<(AltKey, ())> {
        let alt = Modifiers::ALT;
        let digits = [
            EguiKey::Num1,
            EguiKey::Num2,
            EguiKey::Num3,
            EguiKey::Num4,
            EguiKey::Num5,
            EguiKey::Num6,
            EguiKey::Num7,
            EguiKey::Num8,
            EguiKey::Num9,
        ];
        for (i, k) in digits.iter().enumerate() {
            if ctx.input_mut(|inp| inp.consume_key(alt, *k)) {
                return Some((AltKey::Digit(i as u8 + 1), ()));
            }
        }
        // Pane focus movement only when the active tab is actually split.
        let split = self
            .tabs
            .get(self.active_tab)
            .and_then(|t| t.layout.as_ref())
            .map(|l| l.leaves().len() > 1)
            .unwrap_or(false);
        if split {
            for (key, dir) in [
                (EguiKey::ArrowLeft, Dir::Left),
                (EguiKey::ArrowRight, Dir::Right),
                (EguiKey::ArrowUp, Dir::Up),
                (EguiKey::ArrowDown, Dir::Down),
            ] {
                if ctx.input_mut(|inp| inp.consume_key(alt, key)) {
                    return Some((AltKey::Arrow(dir), ()));
                }
            }
        }
        None
    }

    fn move_focus(&mut self, dir: Dir) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if tab.kind != TabKind::Terminal {
            return;
        }
        let Some(layout) = tab.layout.as_ref() else {
            return;
        };
        let positions = layout.positions();
        if positions.len() < 2 {
            return;
        }
        let cur_id = match self.active_pane_id() {
            Some(id) => id,
            None => return,
        };
        let cur = positions
            .iter()
            .find(|(id, _)| *id == cur_id)
            .map(|(_, r)| *r);
        let Some(cur) = cur else { return };
        let cx = (cur[0] + cur[2]) / 2.0;
        let cy = (cur[1] + cur[3]) / 2.0;
        let mut best: Option<(usize, f32)> = None;
        for (id, r) in &positions {
            if *id == cur_id {
                continue;
            }
            let px = (r[0] + r[2]) / 2.0;
            let py = (r[1] + r[3]) / 2.0;
            let (along, across) = match dir {
                Dir::Left if px < cx - 0.01 => (cx - px, (py - cy).abs()),
                Dir::Right if px > cx + 0.01 => (px - cx, (py - cy).abs()),
                Dir::Up if py < cy - 0.01 => (cy - py, (px - cx).abs()),
                Dir::Down if py > cy + 0.01 => (py - cy, (px - cx).abs()),
                _ => continue,
            };
            let score = along + across * 2.5;
            if best.map(|(_, s)| score < s).unwrap_or(true) {
                best = Some((*id, score));
            }
        }
        if let Some((id, _)) = best {
            self.focus_pane(id);
        }
    }

    // ----- command palette -------------------------------------------------

    fn open_palette(&mut self) {
        self.palette = Some(PaletteState {
            query: String::new(),
            index: 0,
            focus_pending: true,
        });
    }

    fn palette_commands(&self) -> Vec<(PaletteCmd, String, String)> {
        let mut v: Vec<(PaletteCmd, String, String)> = vec![(
            PaletteCmd::NewTab(self.config.default_profile.clone()),
            "New Tab".into(),
            "Ctrl+Shift+T".into(),
        )];
        for p in &self.config.profiles {
            v.push((
                PaletteCmd::NewTab(p.name.clone()),
                format!("New Tab: {}", p.name),
                p.summary(),
            ));
        }
        v.extend([
            (
                PaletteCmd::ToggleSearch,
                "Find in Terminal".into(),
                "Ctrl+Shift+F".into(),
            ),
            (
                PaletteCmd::Split(SplitDir::Horizontal),
                "Split Pane Right".into(),
                "Ctrl+Shift+D".into(),
            ),
            (
                PaletteCmd::Split(SplitDir::Vertical),
                "Split Pane Down".into(),
                "Ctrl+Shift+E".into(),
            ),
            (
                PaletteCmd::ClosePane,
                "Close Pane".into(),
                "Ctrl+Shift+Q".into(),
            ),
            (
                PaletteCmd::CloseTab,
                "Close Tab".into(),
                "Ctrl+Shift+W".into(),
            ),
            (PaletteCmd::NextTab, "Next Tab".into(), "Ctrl+Tab".into()),
            (
                PaletteCmd::PrevTab,
                "Previous Tab".into(),
                "Ctrl+Shift+Tab".into(),
            ),
            (PaletteCmd::ZoomIn, "Zoom In".into(), "Ctrl+=".into()),
            (PaletteCmd::ZoomOut, "Zoom Out".into(), "Ctrl+-".into()),
            (PaletteCmd::ZoomReset, "Reset Zoom".into(), "Ctrl+0".into()),
            (
                PaletteCmd::Copy,
                "Copy Selection".into(),
                "Ctrl+Shift+C".into(),
            ),
            (PaletteCmd::Paste, "Paste".into(), "Ctrl+Shift+V".into()),
            (PaletteCmd::SelectAll, "Select All".into(), String::new()),
            (
                PaletteCmd::ClearScrollback,
                "Clear Scrollback".into(),
                String::new(),
            ),
            (
                PaletteCmd::ResetTerminal,
                "Reset Terminal".into(),
                String::new(),
            ),
            (
                PaletteCmd::RestartPane,
                "Restart Pane".into(),
                String::new(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::Appearance),
                "Settings: Appearance".into(),
                "Ctrl+,".into(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::ColorScheme),
                "Settings: Color Scheme".into(),
                String::new(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::Terminal),
                "Settings: Terminal".into(),
                String::new(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::Profiles),
                "Settings: Profiles".into(),
                String::new(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::Hotkeys),
                "Settings: Hotkeys".into(),
                String::new(),
            ),
            (
                PaletteCmd::OpenSettings(SettingsPage::About),
                "Settings: About".into(),
                String::new(),
            ),
            (PaletteCmd::Quit, "Quit Tabby".into(), String::new()),
        ]);
        for i in 0..self.tabs.len().min(9) {
            v.push((
                PaletteCmd::SelectTab(i),
                format!("Go to Tab {}", i + 1),
                format!("Alt+{}", i + 1),
            ));
        }
        v
    }

    fn run_palette_cmd(&mut self, cmd: PaletteCmd) {
        match cmd {
            PaletteCmd::NewTab(name) => {
                self.new_tab(&name);
            }
            PaletteCmd::OpenSettings(page) => self.open_settings(page),
            PaletteCmd::ToggleSearch => self.toggle_search(),
            PaletteCmd::Split(dir) => {
                if let Some(id) = self.active_pane_id() {
                    self.split_pane(id, dir);
                }
            }
            PaletteCmd::ClosePane => {
                if let Some(id) = self.active_pane_id() {
                    self.close_pane(id);
                }
            }
            PaletteCmd::CloseTab => self.close_tab(self.active_tab),
            PaletteCmd::NextTab => self.select_relative_tab(1),
            PaletteCmd::PrevTab => self.select_relative_tab(-1),
            PaletteCmd::SelectTab(i) => {
                if i < self.tabs.len() {
                    self.activate_tab(i);
                }
            }
            PaletteCmd::ZoomIn => self.adjust_font_size(1.0, false),
            PaletteCmd::ZoomOut => self.adjust_font_size(-1.0, false),
            PaletteCmd::ZoomReset => self.adjust_font_size(0.0, true),
            PaletteCmd::Copy => {
                if let Some(id) = self.active_pane_id() {
                    if let Some(p) = self.panes.get(&id) {
                        terminal_view::copy_pane_selection(&self.ctx, p);
                    }
                }
            }
            PaletteCmd::Paste => {
                if let Some(id) = self.active_pane_id() {
                    if let Some(p) = self.panes.get_mut(&id) {
                        p.paste_requested = true;
                    }
                    self.ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
                }
            }
            PaletteCmd::SelectAll => {
                if let Some(id) = self.active_pane_id() {
                    if let Some(p) = self.panes.get_mut(&id) {
                        p.term.select_all();
                    }
                }
            }
            PaletteCmd::ClearScrollback => {
                if let Some(id) = self.active_pane_id() {
                    if let Some(p) = self.panes.get_mut(&id) {
                        p.term.clear_scrollback();
                    }
                }
            }
            PaletteCmd::ResetTerminal => {
                if let Some(id) = self.active_pane_id() {
                    if let Some(p) = self.panes.get_mut(&id) {
                        p.term.feed(b"\x1bc");
                    }
                }
            }
            PaletteCmd::RestartPane => {
                if let Some(id) = self.active_pane_id() {
                    self.restart_pane(id);
                }
            }
            PaletteCmd::Quit => {
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn show_palette(&mut self, ctx: &egui::Context) {
        if self.palette.is_none() {
            return;
        }
        let theme = self.theme.clone();
        let screen = ctx.screen_rect();
        let width = 600.0f32;
        let pos = Pos2::new(screen.center().x - width / 2.0, screen.min.y + 84.0);
        let mut close = false;
        let mut run: Option<PaletteCmd> = None;

        // Backdrop.
        egui::Area::new(Id::new("palette-backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, Rounding::ZERO, Color32::from_black_alpha(110));
                if resp.clicked() {
                    close = true;
                }
            });

        let all = self.palette_commands();
        let query = self
            .palette
            .as_ref()
            .map(|p| p.query.clone())
            .unwrap_or_default();
        let q = query.to_lowercase();
        let filtered: Vec<&(PaletteCmd, String, String)> = all
            .iter()
            .filter(|(_, label, _)| fuzzy_match(&q, &label.to_lowercase()))
            .collect();

        egui::Area::new(Id::new("palette"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(theme.bg_more)
                    .rounding(Rounding::same(chrome::RADIUS))
                    .stroke(Stroke::new(1.0_f32, Color32::from_black_alpha(48)))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                        // Input field: Bootstrap form-control on bg-more-2.
                        egui::Frame::none()
                            .fill(theme.bg_more_2)
                            .rounding(Rounding::same(chrome::RADIUS))
                            .stroke(Stroke::new(2.0_f32, theme.bg_more_2))
                            .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                            .show(ui, |ui| {
                                ui.set_width(width - 20.0);
                                let state = self.palette.as_mut().unwrap();
                                let te = egui::TextEdit::singleline(&mut state.query)
                                    .id(Id::new("palette-input"))
                                    .hint_text(
                                        RichText::new("Type a command…")
                                            .color(theme.fg_more_2)
                                            .font(chrome::sans(14.0)),
                                    )
                                    .desired_width(f32::INFINITY)
                                    .frame(false)
                                    .margin(egui::Margin::same(0.0))
                                    .font(chrome::sans(14.0))
                                    .text_color(theme.fg);
                                let r = ui.add(te);
                                if state.focus_pending {
                                    r.request_focus();
                                    state.focus_pending = false;
                                }
                                let mut move_by: i32 = 0;
                                if r.has_focus() {
                                    if ui.input(|i| i.key_pressed(EguiKey::ArrowDown)) {
                                        move_by = 1;
                                    }
                                    if ui.input(|i| i.key_pressed(EguiKey::ArrowUp)) {
                                        move_by = -1;
                                    }
                                    if ui.input(|i| i.key_pressed(EguiKey::Enter))
                                        && !filtered.is_empty()
                                    {
                                        run = Some(
                                            filtered[state.index.min(filtered.len() - 1)].0.clone(),
                                        );
                                    }
                                    if ui.input(|i| i.key_pressed(EguiKey::Escape)) {
                                        close = true;
                                    }
                                }
                                let n = filtered.len().max(1) as i32;
                                if move_by != 0 {
                                    state.index =
                                        (((state.index as i32 + move_by) % n + n) % n) as usize;
                                } else {
                                    state.index = state.index.min(filtered.len().saturating_sub(1));
                                }
                            });
                        ui.add_space(8.0);
                        let sep = ui.available_rect_before_wrap();
                        ui.painter().rect_filled(
                            Rect::from_min_size(sep.min, Vec2::new(width, 1.0)),
                            Rounding::ZERO,
                            theme.bg_more_2,
                        );
                        ui.add_space(9.0);
                        if filtered.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("No matching commands")
                                    .font(chrome::sans(14.0))
                                    .color(theme.fg_more_2),
                            );
                            ui.add_space(6.0);
                        } else {
                            ScrollArea::vertical()
                                .max_height(360.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    for (i, (cmd, label, hint)) in filtered.iter().enumerate() {
                                        let selected = i == state_index(self);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(width, 32.0),
                                            Sense::click(),
                                        );
                                        if selected {
                                            ui.painter().rect_filled(
                                                rect,
                                                Rounding::same(4.0),
                                                theme.secondary_less,
                                            );
                                        } else if resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                Rounding::same(4.0),
                                                theme.bg_more_2,
                                            );
                                        }
                                        let p = ui.painter();
                                        let label_clip = Rect::from_min_max(
                                            Pos2::new(rect.left() + 12.0, rect.top()),
                                            Pos2::new(rect.right() - 130.0, rect.bottom()),
                                        );
                                        chrome::paint_text_clipped(
                                            p,
                                            label,
                                            label_clip,
                                            chrome::sans(14.0),
                                            if selected { theme.fg_less } else { theme.fg },
                                        );
                                        if !hint.is_empty() {
                                            p.text(
                                                Pos2::new(rect.right() - 12.0, rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                hint,
                                                chrome::sans(12.0),
                                                theme.fg_more_2,
                                            );
                                        }
                                        if resp.clicked() {
                                            run = Some(cmd.clone());
                                        }
                                    }
                                });
                        }
                    });
            });

        if let Some(cmd) = run {
            self.palette = None;
            self.run_palette_cmd(cmd);
            if let Some(id) = self.active_pane_id() {
                self.focus_pane(id);
            }
        } else if close {
            self.palette = None;
            if let Some(id) = self.active_pane_id() {
                self.focus_pane(id);
            }
        }
    }

    fn show_toasts(&mut self, ctx: &egui::Context, now: f64) {
        self.toasts.retain(|t| t.until > now);
        if self.toasts.is_empty() {
            return;
        }
        let theme = self.theme.clone();
        let toasts = self.toasts.clone();
        egui::Area::new(Id::new("toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, [-20.0, -20.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    for t in &toasts {
                        // ngx-toastr Bootstrap alert: bg = theme-*-fg, text =
                        // theme-*, border = theme-*-more.
                        let (bg, fg, border) = match t.kind {
                            ToastKind::Info => (theme.info_fg, theme.info, theme.info_more),
                            ToastKind::Error => (theme.danger_fg, theme.danger, theme.danger_more),
                        };
                        egui::Frame::none()
                            .fill(bg)
                            .rounding(Rounding::same(chrome::RADIUS))
                            .stroke(Stroke::new(1.0_f32, border))
                            .inner_margin(egui::Margin::symmetric(20.0, 14.0))
                            .show(ui, |ui| {
                                ui.set_max_width(420.0);
                                ui.label(RichText::new(&t.text).font(chrome::sans(14.0)).color(fg));
                            });
                    }
                });
            });
    }

    // ----- chrome: tab bar ------------------------------------------------

    fn show_tab_bar(&mut self, ctx: &egui::Context, now: f64) {
        let theme = self.theme.clone();
        let mut actions: Vec<UiAction> = Vec::new();
        let tabs_snapshot: Vec<Tab> = self.tabs.clone();
        let active = self.active_tab;
        let profiles: Vec<Profile> = self.config.profiles.clone();
        let default_profile = self.config.default_profile.clone();
        let settings_page = self.settings_page;
        let is_mac = cfg!(target_os = "macos");
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let mut start_drag = false;
        let mut toggle_max = false;
        let mut do_min = false;
        let mut do_max = false;
        let mut do_close = false;

        egui::TopBottomPanel::top("tab-bar")
            .exact_height(chrome::TAB_BAR_HEIGHT)
            .frame(egui::Frame::none().fill(theme.bg_more_2))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let painter = ui.painter().clone();
                let y = bar.top();
                let h = chrome::TAB_BAR_HEIGHT;

                // macOS: leave room for the native traffic lights (inset).
                let mut x = bar.left();
                if is_mac {
                    let inset_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(85.0, h));
                    let r = ui.interact(inset_rect, Id::new("mac-inset"), Sense::click_and_drag());
                    if r.drag_started() {
                        start_drag = true;
                    }
                    x += 85.0;
                }
                let x_tabs_start = x;
                let controls_w = if is_mac {
                    0.0
                } else {
                    WIN_CTRL_PAD + 3.0 * WIN_CTRL_W
                };
                let x_right_group = bar.right() - controls_w - TAB_BTN_W;
                let x_controls = bar.right() - controls_w;
                let left_group_w = 2.0 * TAB_BTN_W;
                // `.btn-space.persistent { min-width: 138px }`
                let tabs_avail =
                    (x_right_group - left_group_w - WIN_SPACER - x_tabs_start).max(0.0);
                let n = tabs_snapshot.len();
                // `.tab-header { flex: 1000 1 200px }` inside `.tabs { flex: 0 1 auto }`:
                // tabs are 200px wide and shrink evenly when space runs out.
                let tab_w = if n > 0 {
                    (tabs_avail / n as f32).min(200.0).max(0.0)
                } else {
                    0.0
                };
                let mut tx = x_tabs_start;
                for (i, tab) in tabs_snapshot.iter().enumerate() {
                    let rect = Rect::from_min_size(Pos2::new(tx, y), Vec2::new(tab_w, h));
                    if tab_w > 24.0 {
                        self.draw_tab(
                            ui,
                            i,
                            tab,
                            i == active,
                            now,
                            rect,
                            &profiles,
                            &default_profile,
                            &mut actions,
                        );
                    }
                    tx += tab_w;
                }
                let bx = x_tabs_start + tab_w * n as f32;

                // Left toolbar button group: New terminal (+), Profiles &
                // connections (browsers).
                let plus_rect = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(TAB_BTN_W, h));
                let plus_resp = ui.interact(plus_rect, Id::new("btn-new-tab"), Sense::click());
                paint_tab_bar_button(ui.ctx(), &painter, &theme, plus_rect, &plus_resp, "plus");
                if plus_resp.clicked() {
                    actions.push(UiAction::NewTab(default_profile.clone()));
                }
                let plus_resp = plus_resp.on_hover_text("New terminal");

                let prof_rect =
                    Rect::from_min_size(Pos2::new(bx + TAB_BTN_W, y), Vec2::new(TAB_BTN_W, h));
                let prof_resp = ui.interact(prof_rect, Id::new("btn-profiles"), Sense::click());
                paint_tab_bar_button(
                    ui.ctx(),
                    &painter,
                    &theme,
                    prof_rect,
                    &prof_resp,
                    "profiles",
                );
                let prof_id = Id::new("profiles-popup");
                if prof_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(prof_id));
                }
                let prof_resp = prof_resp.on_hover_text("Profiles & connections");
                egui::popup::popup_below_widget(
                    ui,
                    prof_id,
                    &prof_resp,
                    egui::popup::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(230.0);
                        ui.style_mut().spacing.item_spacing.y = 0.0;
                        for p in &profiles {
                            let icon = profile_icon(&p.kind);
                            if menu_item(ui, &theme, Some(icon), &p.name, Some(&p.summary()))
                                .clicked()
                            {
                                actions.push(UiAction::NewTab(p.name.clone()));
                                ui.close_menu();
                            }
                        }
                        popup_separator(ui, &theme, 230.0);
                        if menu_item(ui, &theme, Some("cog"), "Profiles & connections", None)
                            .clicked()
                        {
                            actions.push(UiAction::OpenSettings(SettingsPage::Profiles));
                            ui.close_menu();
                        }
                    },
                );
                let _ = plus_resp;

                // `.btn-space` — draggable window region (min 138px wide is
                // always reserved).
                let sp_rect = Rect::from_min_max(
                    Pos2::new(bx + left_group_w, y),
                    Pos2::new(x_right_group, y + h),
                );
                let sp_resp =
                    ui.interact(sp_rect, Id::new("tab-bar-spacer"), Sense::click_and_drag());
                if !is_mac {
                    if sp_resp.drag_started() || sp_resp.is_pointer_button_down_on() {
                        if ui.input(|i| i.pointer.primary_pressed()) {
                            start_drag = true;
                        }
                    }
                    if sp_resp.double_clicked() {
                        toggle_max = true;
                    }
                }

                // Right toolbar button group: Settings (cog).
                let set_rect =
                    Rect::from_min_size(Pos2::new(x_right_group, y), Vec2::new(TAB_BTN_W, h));
                let set_resp = ui.interact(set_rect, Id::new("btn-settings"), Sense::click());
                paint_tab_bar_button(ui.ctx(), &painter, &theme, set_rect, &set_resp, "cog");
                if set_resp.clicked() {
                    actions.push(UiAction::OpenSettings(settings_page));
                }
                let _ = set_resp.on_hover_text("Settings");

                // Self-drawn window controls on Linux / Windows (frameless
                // window, like Tabby's `frame: thin`).
                if !is_mac {
                    let cx0 = x_controls + WIN_CTRL_PAD;
                    for (kind, bx) in [
                        ("min", cx0),
                        ("max", cx0 + WIN_CTRL_W),
                        ("close", cx0 + 2.0 * WIN_CTRL_W),
                    ] {
                        let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(WIN_CTRL_W, h));
                        let resp = ui.interact(r, Id::new(("win-ctrl", kind)), Sense::click());
                        paint_window_control(&painter, &theme, r, &resp, kind, maximized);
                        if resp.clicked() {
                            match kind {
                                "min" => do_min = true,
                                "max" => do_max = true,
                                _ => do_close = true,
                            }
                        }
                    }
                }
            });

        if start_drag {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if toggle_max && !is_mac {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if do_min {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if do_max {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        }
        if do_close {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        for a in actions {
            self.apply_ui_action(a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab(
        &mut self,
        ui: &mut Ui,
        index: usize,
        tab: &Tab,
        active: bool,
        now: f64,
        rect: Rect,
        profiles: &[Profile],
        default_profile: &str,
        actions: &mut Vec<UiAction>,
    ) {
        let theme = self.theme.clone();
        let painter = ui.painter().clone();
        let bg = if active { theme.bg } else { theme.bg_more_2 };
        painter.rect_filled(rect, Rounding::ZERO, bg);
        // Visual bell: subtle flash.
        if now < tab.bell_flash_until {
            painter.rect_filled(rect, Rounding::ZERO, Color32::from_white_alpha(24));
        }
        // `.current-tab-indicator`: 2px bar at the very top of the active tab.
        if active {
            painter.rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0)),
                Rounding::ZERO,
                theme.bs_light,
            );
        }

        let resp = ui.interact(rect, Id::new(("tab", tab.id)), Sense::click());
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        let hovering = hover_pos.map(|p| rect.contains(p)).unwrap_or(false);

        let title_full = if tab.title.is_empty() {
            match tab.kind {
                TabKind::Terminal => "Terminal".to_string(),
                TabKind::Settings => "Settings".to_string(),
            }
        } else {
            tab.title.clone()
        };

        // Hover buttons: tab options ("...") then close ("×"), 26×26 each,
        // right: 3px, top: 2px (vertically centred in the remaining height).
        let btn_cy = rect.top() + 2.0 + (chrome::TAB_BAR_HEIGHT - 2.0) * 0.5;
        let close_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 3.0 - 13.0, btn_cy),
            Vec2::splat(26.0),
        );
        let opt_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 3.0 - 39.0, btn_cy),
            Vec2::splat(26.0),
        );
        let show_buttons = (hovering || self.renaming.as_ref().is_some_and(|(i, _)| *i == index))
            && rect.width() > 90.0;

        // Index number: 22px wide, bold, opacity .4.
        let idx_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.top()),
            Vec2::new(22.0, chrome::TAB_BAR_HEIGHT),
        );
        let idx_color = Theme::with_alpha_on(theme.body_color, 0.4, bg);

        let renaming_this = self.renaming.as_ref().is_some_and(|(i, _)| *i == index);
        if renaming_this {
            painter.text(
                idx_rect.center(),
                Align2::CENTER_CENTER,
                (index + 1).to_string(),
                chrome::sans_bold(14.0),
                idx_color,
            );
            let name_left = rect.left() + 42.0;
            let edit_rect = Rect::from_min_max(
                Pos2::new(name_left - 4.0, rect.top() + 5.0),
                Pos2::new(
                    (rect.right() - 10.0).max(name_left + 80.0),
                    rect.bottom() - 5.0,
                ),
            );
            let mut committed: Option<Option<String>> = None;
            if let Some((_, buf)) = self.renaming.as_mut() {
                let te = egui::TextEdit::singleline(buf)
                    .id(Id::new(("tab-rename", tab.id)))
                    .frame(false)
                    .font(chrome::sans(14.0))
                    .text_color(theme.fg)
                    .margin(egui::Margin::symmetric(4.0, 2.0))
                    .desired_width(edit_rect.width());
                ui.painter()
                    .rect_filled(edit_rect, Rounding::same(3.0), theme.bg_more_2);
                let r = ui.put(edit_rect, te);
                if self.rename_focus {
                    r.request_focus();
                    self.rename_focus = false;
                }
                let esc = ui.input(|i| i.key_pressed(EguiKey::Escape));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(EguiKey::Enter));
                if esc {
                    committed = Some(None);
                } else if enter {
                    let t = buf.trim().to_string();
                    committed = Some(if t.is_empty() { None } else { Some(t) });
                } else if r.lost_focus() {
                    let t = buf.trim().to_string();
                    committed = Some(if t.is_empty() { None } else { Some(t) });
                }
            }
            if let Some(c) = committed {
                self.renaming = None;
                match c {
                    Some(t) => actions.push(UiAction::RenameCommit(index, t)),
                    None => actions.push(UiAction::RenameCancel),
                }
            }
        } else {
            painter.text(
                idx_rect.center(),
                Align2::CENTER_CENTER,
                (index + 1).to_string(),
                chrome::sans_bold(14.0),
                idx_color,
            );
            // Name: margin-left 10px after the index.
            let name_left = rect.left() + 10.0 + 22.0 + 10.0;
            let name_right = if show_buttons {
                opt_rect.left() - 4.0
            } else {
                rect.right() - 10.0
            };
            let name_rect = Rect::from_min_max(
                Pos2::new(name_left, rect.top()),
                Pos2::new(name_right.max(name_left + 4.0), rect.bottom()),
            );
            chrome::paint_text_clipped(
                &painter,
                &title_full,
                name_rect,
                chrome::sans(14.0),
                if active { theme.fg } else { theme.fg_more_2 },
            );
        }

        // Hover buttons.
        if show_buttons && !renaming_this {
            let opt_resp = ui.interact(opt_rect, Id::new(("tab-opt", tab.id)), Sense::click());
            let close_resp =
                ui.interact(close_rect, Id::new(("tab-close", tab.id)), Sense::click());
            let btn_radius = Rounding::same(26.0 / 6.0);
            if opt_resp.hovered() || opt_resp.is_pointer_button_down_on() {
                painter.rect_filled(opt_rect, btn_radius, theme.bg_more_2);
            }
            chrome::paint_icon_at(
                &painter,
                ui.ctx(),
                "tab-options",
                opt_rect.center(),
                Vec2::new(16.0, 16.0),
                theme.body_color,
            );
            if close_resp.hovered() || close_resp.is_pointer_button_down_on() {
                painter.rect_filled(close_rect, btn_radius, theme.bg_more_2);
            }
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "×",
                chrome::sans(20.0),
                theme.body_color,
            );
            let opt_id = Id::new(("tab-options-popup", tab.id));
            if opt_resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(opt_id));
            }
            egui::popup::popup_below_widget(
                ui,
                opt_id,
                &opt_resp,
                egui::popup::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    tab_context_menu(ui, &theme, index, profiles, default_profile, actions);
                },
            );
            if close_resp.clicked() {
                actions.push(UiAction::CloseTab(index));
            }
        }

        // Interactions.
        if resp.middle_clicked() {
            actions.push(UiAction::CloseTab(index));
        } else if resp.clicked() {
            actions.push(UiAction::SelectTab(index));
        } else if resp.double_clicked() {
            actions.push(UiAction::StartRename(index));
        }
        resp.context_menu(|ui| {
            tab_context_menu(ui, &theme, index, profiles, default_profile, actions);
        });
    }

    fn apply_ui_action(&mut self, action: UiAction) {
        match action {
            UiAction::NewTab(name) => {
                self.new_tab(&name);
            }
            UiAction::CloseTab(i) => self.close_tab(i),
            UiAction::SelectTab(i) => self.activate_tab(i),
            UiAction::OpenSettings(page) => self.open_settings(page),
            UiAction::ToggleSearch => self.toggle_search(),
            UiAction::Split(dir) => {
                if let Some(id) = self.active_pane_id() {
                    self.split_pane(id, dir);
                }
            }
            UiAction::SplitActive(dir, first) => {
                if let Some(id) = self.active_pane_id() {
                    self.split_pane_at(id, dir, first);
                }
            }
            UiAction::Palette => self.open_palette(),
            UiAction::Zoom(delta) => self.adjust_font_size(delta, false),
            UiAction::Quit => self.ctx.send_viewport_cmd(ViewportCommand::Close),
            UiAction::StartRename(i) => {
                if let Some(tab) = self.tabs.get(i) {
                    self.renaming = Some((i, tab.title.clone()));
                    self.rename_focus = true;
                }
            }
            UiAction::RenameCommit(i, title) => {
                if let Some(tab) = self.tabs.get_mut(i) {
                    tab.title = title.clone();
                    let leaves = tab.layout.as_ref().map(|l| l.leaves()).unwrap_or_default();
                    for id in leaves {
                        if let Some(p) = self.panes.get_mut(&id) {
                            p.title_override = Some(title.clone());
                        }
                    }
                }
            }
            UiAction::RenameCancel => {}
            UiAction::DuplicateTab(i) => {
                if let Some(tab) = self.tabs.get(i).cloned() {
                    if tab.kind == TabKind::Terminal {
                        self.new_tab(&tab.profile_name);
                    }
                }
            }
            UiAction::CloseOtherTabs(i) => {
                if i < self.tabs.len() {
                    let keep_id = self.tabs[i].id;
                    let mut j = self.tabs.len();
                    while j > 0 {
                        j -= 1;
                        if self.tabs[j].id != keep_id {
                            self.close_tab(j);
                        }
                    }
                    if let Some(idx) = self.tabs.iter().position(|t| t.id == keep_id) {
                        self.activate_tab(idx);
                    }
                }
            }
            UiAction::CloseTabsToRight(i) => {
                let mut j = self.tabs.len();
                while j > i + 1 {
                    j -= 1;
                    self.close_tab(j);
                }
            }
        }
    }

    // ----- terminal tab ----------------------------------------------------

    fn show_terminal_tab(&mut self, ui: &mut Ui, tab: &Tab, now: f64) {
        let Some(full_layout) = tab.layout.clone() else {
            return;
        };
        let layout = match tab.zoomed {
            Some(z) if full_layout.contains(z) => PaneLayout::Leaf(z),
            _ => full_layout,
        };
        let multi = layout.leaves().len() > 1;
        let full = ui.available_rect_before_wrap();
        let blink_on = self.blink_on(now);
        let appearance: Appearance = self.config.appearance.clone();
        let term_settings: TerminalSettings = self.config.terminal.clone();
        let theme = self.theme.clone();
        let focused = self.focused_pane;
        let default_profile = self.config.default_profile.clone();
        let mut actions: Vec<PaneAction> = Vec::new();
        render_layout(
            ui,
            &layout,
            full,
            multi,
            focused,
            blink_on,
            &appearance,
            &term_settings,
            &theme,
            &default_profile,
            &mut self.panes,
            &mut actions,
        );
        for action in actions {
            self.apply_pane_action(action);
        }
        if let Some(id) = self.focused_pane {
            if let Some(p) = self.panes.get(&id) {
                self.size_hint = (p.term.cols, p.term.rows);
            }
        }
    }

    fn apply_pane_action(&mut self, action: PaneAction) {
        match action {
            PaneAction::Focus(id) => self.focused_pane = Some(id),
            PaneAction::Split {
                pane,
                dir,
                new_first,
            } => self.split_pane_at(pane, dir, new_first),
            PaneAction::Close(id) => self.close_pane(id),
            PaneAction::Restart(id) => self.restart_pane(id),
            PaneAction::NewTab(name) => {
                self.new_tab(&name);
            }
            PaneAction::CloseTab => self.close_tab(self.active_tab),
            PaneAction::SetRatio {
                first,
                second,
                ratio,
            } => {
                for tab in self.tabs.iter_mut() {
                    if let Some(layout) = tab.layout.as_mut() {
                        layout_set_ratio(layout, first, second, ratio);
                    }
                }
            }
        }
    }

    pub fn blink_on(&self, now: f64) -> bool {
        let interval = self.config.terminal.blink_interval.max(0.1);
        ((now / interval) as i64) % 2 == 0
    }

    // ----- empty state: Tabby start page ------------------------------------

    fn show_empty_state(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let rect = ui.available_rect_before_wrap();
        let painter = ui.painter().clone();
        painter.rect_filled(rect, Rounding::ZERO, theme.bg_more_2);
        let mut actions: Vec<UiAction> = Vec::new();
        let col_w = 300.0f32;
        let cx = rect.center().x;
        let x0 = cx - col_w / 2.0;
        let mut y = rect.top() + (rect.height() * 0.16).max(40.0);

        // Logo (120px) + title "Tabby α".
        let logo_rect = Rect::from_center_size(Pos2::new(cx, y + 60.0), Vec2::splat(120.0));
        chrome::paint_icon(&painter, ui.ctx(), "tabby-logo", logo_rect, Color32::WHITE);
        y += 120.0 + 20.0;
        let title = "Tabby";
        let tf = chrome::sans(32.0);
        let tw = chrome::text_width(&painter, title, tf.clone());
        let alpha_f = chrome::sans(18.0);
        let aw = chrome::text_width(&painter, "α", alpha_f.clone());
        let total_w = tw + 2.0 + aw;
        let tx = cx - total_w / 2.0;
        painter.text(
            Pos2::new(tx, y),
            Align2::LEFT_TOP,
            title,
            tf,
            Color32::from_rgb(0xa1, 0xc5, 0xe4),
        );
        painter.text(
            Pos2::new(tx + tw + 2.0, y + 2.0),
            Align2::LEFT_TOP,
            "α",
            alpha_f,
            Color32::from_rgb(0x84, 0x2f, 0xe0),
        );
        y += 60.0;

        // Start page commands (list-group).
        let default_profile = self.config.default_profile.clone();
        let entries: [(&str, &str); 4] = [
            ("New tab", "plus"),
            ("New tab with profile", "profiles"),
            ("Open settings", "cog"),
            ("Command palette", "keyboard"),
        ];
        let item_h = 46.0f32;
        let mut profiles_popup_resp: Option<(Id, egui::Response)> = None;
        let mut popup_toggled_now = false;
        for (i, (label, icon)) in entries.iter().enumerate() {
            let r = Rect::from_min_size(
                Pos2::new(x0, y + i as f32 * item_h),
                Vec2::new(col_w, item_h),
            );
            let rounding = if i == 0 {
                Rounding {
                    nw: chrome::RADIUS,
                    ne: chrome::RADIUS,
                    sw: 0.0,
                    se: 0.0,
                }
            } else if i == entries.len() - 1 {
                Rounding {
                    nw: 0.0,
                    ne: 0.0,
                    sw: chrome::RADIUS,
                    se: chrome::RADIUS,
                }
            } else {
                Rounding::ZERO
            };
            let resp = ui.interact(r, Id::new(("start-item", i)), Sense::click());
            let fill = if resp.hovered() {
                theme.bg_more_2
            } else {
                theme.bg_more
            };
            painter.rect_filled(r, rounding, fill);
            if i > 0 {
                painter.rect_filled(
                    Rect::from_min_size(r.min, Vec2::new(r.width(), 1.0)),
                    Rounding::ZERO,
                    theme.bg_more_2,
                );
            }
            chrome::paint_icon_at(
                &painter,
                ui.ctx(),
                icon,
                Pos2::new(r.left() + 22.0, r.center().y),
                Vec2::splat(16.0),
                theme.fg,
            );
            painter.text(
                Pos2::new(r.left() + 46.0, r.center().y),
                Align2::LEFT_CENTER,
                *label,
                chrome::sans(14.0),
                if resp.hovered() {
                    theme.fg_less
                } else {
                    theme.fg
                },
            );
            match i {
                0 => {
                    if resp.clicked() {
                        actions.push(UiAction::NewTab(default_profile.clone()));
                    }
                }
                1 => {
                    let pid = Id::new("start-profiles-popup");
                    if resp.clicked() {
                        let cur: bool = ui.memory(|m| m.data.get_temp(pid).unwrap_or(false));
                        ui.memory_mut(|m| m.data.insert_temp(pid, !cur));
                        popup_toggled_now = true;
                    }
                    profiles_popup_resp = Some((pid, resp));
                }
                2 => {
                    if resp.clicked() {
                        actions.push(UiAction::OpenSettings(SettingsPage::Application));
                    }
                }
                _ => {
                    if resp.clicked() {
                        actions.push(UiAction::Palette);
                    }
                }
            }
        }
        if let Some((pid, presp)) = profiles_popup_resp {
            let profiles = self.config.profiles.clone();
            let open: bool = ui.memory(|m| m.data.get_temp(pid).unwrap_or(false));
            if open {
                let mut close = false;
                let area = egui::Area::new(pid)
                    .order(egui::Order::Foreground)
                    .fixed_pos(Pos2::new(presp.rect.left(), presp.rect.bottom() + 4.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme.bg_more)
                            .rounding(Rounding::same(4.0))
                            .stroke(Stroke::new(1.0_f32, theme.bg_more_2))
                            .inner_margin(egui::Margin::same(4.0))
                            .show(ui, |ui| {
                                ui.set_min_width(280.0);
                                ui.style_mut().spacing.item_spacing.y = 0.0;
                                for p in &profiles {
                                    if menu_item(
                                        ui,
                                        &theme,
                                        Some(profile_icon(&p.kind)),
                                        &p.name,
                                        Some(&p.summary()),
                                    )
                                    .clicked()
                                    {
                                        actions.push(UiAction::NewTab(p.name.clone()));
                                        close = true;
                                    }
                                }
                            });
                    });
                let click_any = ui.input(|i| i.pointer.any_click());
                let over_popup = area.response.contains_pointer();
                let over_btn = presp.contains_pointer();
                if close || (!popup_toggled_now && click_any && !over_popup && !over_btn) {
                    ui.memory_mut(|m| m.data.insert_temp(pid, false));
                }
            }
        }
        let _ = &mut self.cs_search;

        // Footer.
        let foot_h = 64.0f32;
        let foot = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - foot_h), rect.max);
        painter.rect_filled(foot, Rounding::ZERO, theme.over(theme.bg_more_2, 0.5));
        let mut lx = foot.left() + 20.0;
        for (label, icon, url) in [
            ("GitHub", "github", "https://github.com/alone8199/tabby-rs"),
            (
                "Report a problem",
                "bug",
                "https://github.com/alone8199/tabby-rs/issues",
            ),
        ] {
            let fw = chrome::text_width(&painter, label, chrome::sans(14.0));
            let bw = 12.6 * 2.0 + 16.0 + 6.0 + fw;
            let br =
                Rect::from_min_size(Pos2::new(lx, foot.center().y - 15.0), Vec2::new(bw, 30.0));
            let resp = ui.interact(br, Id::new(("start-link", label)), Sense::click());
            let col = if resp.hovered() {
                Color32::WHITE
            } else {
                theme.link_color
            };
            chrome::paint_icon_at(
                &painter,
                ui.ctx(),
                icon,
                Pos2::new(br.left() + 12.6 + 8.0, br.center().y),
                Vec2::splat(15.0),
                col,
            );
            painter.text(
                Pos2::new(br.left() + 12.6 + 16.0 + 6.0, br.center().y),
                Align2::LEFT_CENTER,
                label,
                chrome::sans(14.0),
                col,
            );
            if resp.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
            lx += bw + 4.0;
        }
        painter.text(
            Pos2::new(foot.right() - 30.0, foot.center().y),
            Align2::RIGHT_CENTER,
            format!("Version: {APP_VERSION}"),
            chrome::sans(14.0),
            theme.fg,
        );

        for a in actions {
            self.apply_ui_action(a);
        }
    }
}

fn state_index(app: &TabbyApp) -> usize {
    app.palette.as_ref().map(|p| p.index).unwrap_or(0)
}

fn profile_icon(kind: &ProfileKind) -> &'static str {
    match kind {
        ProfileKind::Local => "terminal",
        ProfileKind::Ssh => "globe",
    }
}

/// A Bootstrap-style dropdown item (padding .5rem 1.5rem, hover bg-more-2).
pub(crate) fn menu_item(
    ui: &mut Ui,
    theme: &Theme,
    icon: Option<&str>,
    label: &str,
    sub: Option<&str>,
) -> egui::Response {
    let width = ui.available_width().clamp(200.0, 240.0);
    let h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, h), Sense::click());
    let fill = if resp.hovered() || resp.is_pointer_button_down_on() {
        theme.bg_more_2
    } else {
        theme.bg_more
    };
    ui.painter().rect_filled(rect, Rounding::ZERO, fill);
    let col = if resp.hovered() {
        theme.fg_less
    } else {
        theme.fg
    };
    let mut tx = rect.left() + 21.0;
    if let Some(ic) = icon {
        chrome::paint_icon_at(
            ui.painter(),
            ui.ctx(),
            ic,
            Pos2::new(tx + 8.0, rect.center().y),
            Vec2::splat(15.0),
            col,
        );
        tx += 16.0 + 10.0;
    }
    ui.painter().text(
        Pos2::new(tx, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        chrome::sans(14.0),
        col,
    );
    if let Some(s) = sub {
        let lw = chrome::text_width(ui.painter(), label, chrome::sans(14.0));
        let clip = Rect::from_min_max(
            Pos2::new(tx + lw + 12.0, rect.top()),
            Pos2::new(rect.right() - 12.0, rect.bottom()),
        );
        chrome::paint_text_clipped(ui.painter(), s, clip, chrome::sans(12.0), theme.fg_more_2);
    }
    resp
}

pub(crate) fn popup_separator(ui: &mut Ui, theme: &Theme, width: f32) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 9.0), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.center().y),
            Vec2::new(rect.width(), 1.0),
        ),
        Rounding::ZERO,
        theme.bg_more_2,
    );
    ui.add_space(4.0);
}

fn tab_context_menu(
    ui: &mut Ui,
    theme: &Theme,
    index: usize,
    profiles: &[Profile],
    default_profile: &str,
    actions: &mut Vec<UiAction>,
) {
    ui.set_min_width(220.0);
    ui.style_mut().spacing.button_padding = Vec2::new(21.0, 7.0);
    ui.style_mut().spacing.item_spacing.y = 0.0;
    if menu_item(ui, theme, Some("plus"), "New terminal", None).clicked() {
        actions.push(UiAction::NewTab(default_profile.to_string()));
        ui.close_menu();
    }
    ui.menu_button("New with profile", |ui| {
        for p in profiles {
            if ui.button(&p.name).clicked() {
                actions.push(UiAction::NewTab(p.name.clone()));
                ui.close_menu();
            }
        }
    });
    popup_separator(ui, theme, 220.0);
    for (label, dir, first) in [
        ("Split right", SplitDir::Horizontal, false),
        ("Split down", SplitDir::Vertical, false),
        ("Split left", SplitDir::Horizontal, true),
        ("Split up", SplitDir::Vertical, true),
    ] {
        if menu_item(ui, theme, None, label, None).clicked() {
            actions.push(UiAction::SplitActive(dir, first));
            ui.close_menu();
        }
    }
    popup_separator(ui, theme, 220.0);
    if menu_item(ui, theme, Some("pen"), "Rename tab", None).clicked() {
        actions.push(UiAction::StartRename(index));
        ui.close_menu();
    }
    if menu_item(ui, theme, Some("copy"), "Duplicate tab", None).clicked() {
        actions.push(UiAction::DuplicateTab(index));
        ui.close_menu();
    }
    popup_separator(ui, theme, 220.0);
    if menu_item(ui, theme, Some("xmark"), "Close tab", None).clicked() {
        actions.push(UiAction::CloseTab(index));
        ui.close_menu();
    }
    if menu_item(ui, theme, None, "Close other tabs", None).clicked() {
        actions.push(UiAction::CloseOtherTabs(index));
        ui.close_menu();
    }
    if menu_item(ui, theme, None, "Close tabs to the right", None).clicked() {
        actions.push(UiAction::CloseTabsToRight(index));
        ui.close_menu();
    }
}

// ----- tab bar drawing helpers ---------------------------------------------

const TAB_BTN_W: f32 = 46.0; // 12px padding + 22px svg + 12px padding
const WIN_CTRL_W: f32 = 40.0;
const WIN_CTRL_PAD: f32 = 10.0;
const WIN_SPACER: f32 = 138.0;

/// `.btn-tab-bar`: transparent, hover rgba(0,0,0,.125), active rgba(0,0,0,.25),
/// icon 22×16 with fill-opacity .75.
fn paint_tab_bar_button(
    ctx: &egui::Context,
    painter: &egui::Painter,
    theme: &Theme,
    rect: Rect,
    resp: &egui::Response,
    icon: &str,
) {
    if resp.is_pointer_button_down_on() {
        painter.rect_filled(rect, Rounding::ZERO, theme.over(theme.bg_more_2, 0.25));
    } else if resp.hovered() {
        painter.rect_filled(rect, Rounding::ZERO, theme.over(theme.bg_more_2, 0.125));
    }
    let tint = Color32::from_rgba_unmultiplied(
        theme.body_color.r(),
        theme.body_color.g(),
        theme.body_color.b(),
        191,
    );
    chrome::paint_icon_at(
        painter,
        ctx,
        icon,
        rect.center(),
        Vec2::new(22.0, 16.0),
        tint,
    );
    if resp.hovered() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
}

/// Custom-drawn window controls (10×10 glyphs, 40px wide hit areas).
fn paint_window_control(
    painter: &egui::Painter,
    theme: &Theme,
    rect: Rect,
    resp: &egui::Response,
    kind: &str,
    maximized: bool,
) {
    let close = kind == "close";
    let bg = if resp.is_pointer_button_down_on() {
        if close {
            theme.danger
        } else {
            theme.dark
        }
    } else if resp.hovered() {
        if close {
            theme.danger_less
        } else {
            theme.dark_less
        }
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, Rounding::ZERO, bg);
    }
    let c = rect.center();
    let ink = theme.fg;
    let stroke = Stroke::new(1.15_f32, ink);
    match kind {
        "min" => {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(c.x - 5.0, c.y - 0.55), Vec2::new(10.0, 1.1)),
                Rounding::ZERO,
                ink,
            );
        }
        "max" => {
            if maximized {
                // Restore: two overlapping squares.
                painter.rect_stroke(
                    Rect::from_min_max(
                        Pos2::new(c.x - 3.5, c.y - 1.5),
                        Pos2::new(c.x + 4.5, c.y + 5.5),
                    ),
                    Rounding::ZERO,
                    stroke,
                );
                let p = [
                    Pos2::new(c.x - 1.5, c.y - 1.5),
                    Pos2::new(c.x - 1.5, c.y - 3.5),
                    Pos2::new(c.x + 4.5, c.y - 3.5),
                    Pos2::new(c.x + 4.5, c.y + 2.5),
                ];
                painter.add(egui::Shape::line(p.to_vec(), stroke));
            } else {
                painter.rect_stroke(
                    Rect::from_min_max(
                        Pos2::new(c.x - 5.0, c.y - 5.0),
                        Pos2::new(c.x + 5.0, c.y + 5.0),
                    ),
                    Rounding::ZERO,
                    stroke,
                );
            }
        }
        _ => {
            let d = 5.0;
            painter.line_segment(
                [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                stroke,
            );
        }
    }
    let _ = painter;
}
#[allow(clippy::too_many_arguments)]
fn render_layout(
    ui: &mut Ui,
    layout: &PaneLayout,
    rect: Rect,
    multi: bool,
    focused: Option<usize>,
    blink_on: bool,
    appearance: &Appearance,
    term_settings: &TerminalSettings,
    theme: &Theme,
    default_profile: &str,
    panes: &mut PaneMap,
    actions: &mut Vec<PaneAction>,
) {
    match layout {
        PaneLayout::Leaf(id) => {
            if let Some(pane) = panes.get_mut(id) {
                let ctx = ui.ctx().clone();
                let sc = ShowCtx {
                    focused: focused == Some(*id),
                    blink_on,
                    appearance,
                    copy_on_select: term_settings.copy_on_select,
                    right_click: &term_settings.right_click,
                    cursor_blink_setting: term_settings.cursor_blink,
                    cursor_style: &term_settings.cursor,
                    line_padding: term_settings.line_padding,
                    draw_bold_bright: term_settings.draw_bold_text_in_bright_colors,
                    multi_pane: multi,
                    theme,
                    default_profile,
                };
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                terminal_view::show(&mut child, pane, &ctx, &sc, actions);
            }
        }
        PaneLayout::Split {
            dir,
            ratio,
            first,
            second,
        } => {
            let t = 5.0f32;
            let r = ratio.clamp(0.08, 0.92);
            let (a_rect, split_rect, b_rect) = match dir {
                SplitDir::Horizontal => {
                    let avail = (rect.width() - t).max(1.0);
                    let xm = rect.left() + avail * r;
                    (
                        Rect::from_min_max(rect.min, Pos2::new(xm, rect.max.y)),
                        Rect::from_min_max(
                            Pos2::new(xm, rect.min.y),
                            Pos2::new(xm + t, rect.max.y),
                        ),
                        Rect::from_min_max(Pos2::new(xm + t, rect.min.y), rect.max),
                    )
                }
                SplitDir::Vertical => {
                    let avail = (rect.height() - t).max(1.0);
                    let ym = rect.top() + avail * r;
                    (
                        Rect::from_min_max(rect.min, Pos2::new(rect.max.x, ym)),
                        Rect::from_min_max(
                            Pos2::new(rect.min.x, ym),
                            Pos2::new(rect.max.x, ym + t),
                        ),
                        Rect::from_min_max(Pos2::new(rect.min.x, ym + t), rect.max),
                    )
                }
            };
            render_layout(
                ui,
                first,
                a_rect,
                multi,
                focused,
                blink_on,
                appearance,
                term_settings,
                theme,
                default_profile,
                panes,
                actions,
            );
            render_layout(
                ui,
                second,
                b_rect,
                multi,
                focused,
                blink_on,
                appearance,
                term_settings,
                theme,
                default_profile,
                panes,
                actions,
            );

            let fl = first.leaves();
            let sl = second.leaves();
            let first_leaf = fl.first().copied().unwrap_or(0);
            let second_leaf = sl.first().copied().unwrap_or(0);
            let split_id = Id::new(("splitter", first_leaf, second_leaf));
            let sresp = ui.interact(split_rect, split_id, Sense::drag());
            let ctx = ui.ctx().clone();
            if sresp.hovered() || sresp.dragged() {
                match dir {
                    SplitDir::Horizontal => ctx.set_cursor_icon(CursorIcon::ResizeHorizontal),
                    SplitDir::Vertical => ctx.set_cursor_icon(CursorIcon::ResizeVertical),
                }
            }
            let color = if sresp.dragged() || sresp.hovered() {
                theme.primary
            } else {
                theme.bg_more_2
            };
            let total = match dir {
                SplitDir::Horizontal => (rect.width() - t).max(1.0),
                SplitDir::Vertical => (rect.height() - t).max(1.0),
            };
            let mut new_ratio = r;
            if sresp.dragged() {
                let d = sresp.drag_delta();
                let delta = match dir {
                    SplitDir::Horizontal => d.x,
                    SplitDir::Vertical => d.y,
                };
                new_ratio = (r + delta / total).clamp(0.08, 0.92);
            }
            let line_rect = match dir {
                SplitDir::Horizontal => Rect::from_min_size(
                    Pos2::new(split_rect.center().x - 0.5, split_rect.min.y),
                    Vec2::new(1.0, split_rect.height()),
                ),
                SplitDir::Vertical => Rect::from_min_size(
                    Pos2::new(split_rect.min.x, split_rect.center().y - 0.5),
                    Vec2::new(split_rect.width(), 1.0),
                ),
            };
            ui.painter().rect_filled(line_rect, Rounding::ZERO, color);
            if sresp.dragged() {
                actions.push(PaneAction::SetRatio {
                    first: first_leaf,
                    second: second_leaf,
                    ratio: new_ratio,
                });
            }
        }
    }
}

/// Invisible resize grips along the window edges for the frameless window on

/// Linux / Windows (macOS uses the native title bar).
fn frameless_resize_edges(ctx: &egui::Context) {
    if cfg!(target_os = "macos") {
        return;
    }
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    use egui::viewport::ResizeDirection as RD;
    let s = ctx.screen_rect();
    let e = 5.0f32;
    let c = 10.0f32;
    let zones: [(Rect, RD, CursorIcon); 8] = [
        (
            Rect::from_min_max(
                Pos2::new(s.min.x, s.min.y + c),
                Pos2::new(s.min.x + e, s.max.y - c),
            ),
            RD::West,
            CursorIcon::ResizeWest,
        ),
        (
            Rect::from_min_max(
                Pos2::new(s.max.x - e, s.min.y + c),
                Pos2::new(s.max.x, s.max.y - c),
            ),
            RD::East,
            CursorIcon::ResizeEast,
        ),
        (
            Rect::from_min_max(
                Pos2::new(s.min.x + c, s.min.y),
                Pos2::new(s.max.x - c, s.min.y + e),
            ),
            RD::North,
            CursorIcon::ResizeNorth,
        ),
        (
            Rect::from_min_max(
                Pos2::new(s.min.x + c, s.max.y - e),
                Pos2::new(s.max.x - c, s.max.y),
            ),
            RD::South,
            CursorIcon::ResizeSouth,
        ),
        (
            Rect::from_min_max(s.min, Pos2::new(s.min.x + c, s.min.y + c)),
            RD::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            Rect::from_min_max(
                Pos2::new(s.max.x - c, s.min.y),
                Pos2::new(s.max.x, s.min.y + c),
            ),
            RD::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            Rect::from_min_max(
                Pos2::new(s.min.x, s.max.y - c),
                Pos2::new(s.min.x + c, s.max.y),
            ),
            RD::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            Rect::from_min_max(Pos2::new(s.max.x - c, s.max.y - c), s.max),
            RD::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
    ];
    for (i, (rect, dir, cursor)) in zones.into_iter().enumerate() {
        let size = rect.size();
        egui::Area::new(Id::new(("resize-grip", i)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .constrain(false)
            .interactable(true)
            .show(ctx, |ui| {
                // Allocate relative to the area origin: passing the absolute
                // screen rect here would union it with the area's phantom
                // default rect and make the grip cover a huge part of the
                // window (blocking clicks on the start page items).
                ui.set_max_size(size);
                let (_, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                if resp.hovered() || resp.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                if resp.hovered() && ui.input(|inp| inp.pointer.primary_pressed()) {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::BeginResize(dir));
                }
            });
    }
}

impl eframe::App for TabbyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);

        // Recompute the Tabby theme for the active color scheme every frame
        // (cheap: a dozen HSL conversions) so palette / settings changes are
        // reflected immediately.
        let scheme = model::scheme_in_config(&self.config, model::ui_scheme_name(&self.config));
        self.theme = Theme::from_scheme(&scheme, self.config.terminal.minimum_contrast_ratio);
        chrome::apply_style(ctx, &self.theme);

        // Ctrl + mouse wheel zoom.
        let zoom_scroll = ctx.input(|i| {
            if i.modifiers.ctrl {
                i.smooth_scroll_delta.y
            } else {
                0.0
            }
        });
        if zoom_scroll != 0.0 {
            self.zoom_scroll_accum += zoom_scroll / 50.0;
            let steps = self.zoom_scroll_accum.trunc();
            if steps != 0.0 {
                self.zoom_scroll_accum -= steps;
                self.adjust_font_size(steps, false);
            }
        }

        self.poll_sessions(now);
        self.handle_shortcuts(ctx);

        self.show_tab_bar(ctx, now);

        let bg = if self.tabs.is_empty() {
            self.theme.bg_more_2
        } else {
            self.theme.bg
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(bg))
            .show(ctx, |ui| {
                if self.tabs.is_empty() {
                    self.show_empty_state(ui);
                } else if let Some(tab) = self.tabs.get(self.active_tab).cloned() {
                    match tab.kind {
                        TabKind::Terminal => self.show_terminal_tab(ui, &tab, now),
                        TabKind::Settings => settings::show(ui, self, now),
                    }
                }
            });

        self.show_palette(ctx);
        self.show_toasts(ctx, now);
        frameless_resize_edges(ctx);

        // Keep pane styling in sync with the config.
        if self.config_dirty {
            self.apply_config_to_panes();
            if now - self.last_edit > 0.7 {
                self.save_config_now(false);
            }
        }

        // Window title (Tabby uses the plain application name).
        if self.window_title != "Tabby" {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title("Tabby".into()));
            self.window_title = "Tabby".into();
        }

        // Scheduling.
        let blink = self.config.terminal.blink_interval.max(0.1);
        if self.any_alive {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if let Some(id) = self.active_pane_id() {
            if self
                .panes
                .get(&id)
                .map(|p| p.term.cursor_visible())
                .unwrap_or(false)
            {
                ctx.request_repaint_after(Duration::from_secs_f64((blink / 2.0).max(0.05)));
            }
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_config_now(true);
    }
}
