//! The application: state, tab bar, shortcuts, session polling, command palette.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Id, Key as EguiKey, Layout, Modifiers, Pos2,
    Rect, RichText, Rounding, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use tabby_core::config::{Config, Profile, TerminalSettings};
use tabby_core::{Appearance, ProfileKind};

use crate::chrome::{self, Icon};
use crate::fonts;
use crate::model::{
    self, layout_remove, layout_set_ratio, layout_split, Layout as PaneLayout, PaneMap,
    SettingsPage, SplitDir, Tab, TabKind,
};
use crate::settings;
use crate::terminal_view::{self, PaneAction, ShowCtx};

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
    pub settings_rename_buf: String,
    pub fonts_loaded: Vec<String>,
    pub config_dirty: bool,
    pub last_edit: f64,
    pub last_saved: f64,
    pub size_hint: (usize, usize),
    pub window_title: String,
    pub any_alive: bool,
    pub zoom_scroll_accum: f32,
    pub color_counter: usize,
}

#[derive(Debug)]
enum UiAction {
    NewTab(String),
    CloseTab(usize),
    SelectTab(usize),
    OpenSettings(SettingsPage),
    ToggleSearch,
    Split(SplitDir),
    Palette,
    Zoom(f32),
    Quit,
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
        chrome::apply_style(&ctx);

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
            color_counter: 0,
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
        let color_idx = self.color_counter % chrome::TAB_COLORS.len();
        self.color_counter += 1;
        let tab = Tab {
            id: tab_id,
            kind: TabKind::Terminal,
            title: profile.name.clone(),
            profile_name: profile.name.clone(),
            color_idx,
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
            color_idx: 0,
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
        self.tabs[tab_idx].layout = Some(layout_split(layout, pane_id, new_id, dir, false));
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
                        .unwrap_or_else(|| appearance.color_scheme.clone()),
                    p.font_size.unwrap_or(appearance.font_size),
                ),
                None => (appearance.color_scheme.clone(), appearance.font_size),
            };
            let scheme = tabby_core::scheme_by_name(&scheme_name);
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
        let bell_enabled = self.config.terminal.bell;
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
            (PaletteCmd::Quit, "Quit Tabby RS".into(), String::new()),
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
        let screen = ctx.screen_rect();
        let width = 580.0f32;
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
                    .fill(Color32::from_rgb(0x20, 0x24, 0x2e))
                    .rounding(Rounding::same(10.0))
                    .stroke(Stroke::new(1.0, chrome::BORDER))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let state = self.palette.as_mut().unwrap();
                        let te = egui::TextEdit::singleline(&mut state.query)
                            .id(Id::new("palette-input"))
                            .hint_text("Type a command…")
                            .desired_width(f32::INFINITY)
                            .frame(false)
                            .margin(egui::Margin::symmetric(8.0, 7.0))
                            .font(FontId::proportional(15.0));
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
                            if ui.input(|i| i.key_pressed(EguiKey::Enter)) {
                                if !filtered.is_empty() {
                                    run = Some(
                                        filtered[state.index.min(filtered.len() - 1)].0.clone(),
                                    );
                                }
                            }
                            if ui.input(|i| i.key_pressed(EguiKey::Escape)) {
                                close = true;
                            }
                        }
                        let n = filtered.len().max(1) as i32;
                        if move_by != 0 {
                            state.index = (((state.index as i32 + move_by) % n + n) % n) as usize;
                        } else {
                            state.index = state.index.min(filtered.len().saturating_sub(1));
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        if filtered.is_empty() {
                            ui.label(
                                RichText::new("No matching commands").color(chrome::TEXT_MUTED),
                            );
                        } else {
                            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                                for (i, (cmd, label, hint)) in filtered.iter().enumerate() {
                                    let selected = i == state.index;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 30.0),
                                        Sense::click(),
                                    );
                                    if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(6.0),
                                            Color32::from_rgb(0x2f, 0x3a, 0x4f),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            Rounding::same(6.0),
                                            Color32::from_rgb(0x26, 0x2c, 0x39),
                                        );
                                    }
                                    let p = ui.painter();
                                    p.text(
                                        Pos2::new(rect.left() + 10.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(13.5),
                                        if selected {
                                            chrome::TEXT
                                        } else {
                                            Color32::from_rgb(0xc5, 0xcc, 0xd8)
                                        },
                                    );
                                    if !hint.is_empty() {
                                        p.text(
                                            Pos2::new(rect.right() - 10.0, rect.center().y),
                                            Align2::RIGHT_CENTER,
                                            hint,
                                            FontId::proportional(11.5),
                                            chrome::TEXT_MUTED,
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
        let toasts = self.toasts.clone();
        egui::Area::new(Id::new("toasts"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, [-18.0, -18.0])
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    for t in &toasts {
                        let accent = match t.kind {
                            ToastKind::Info => chrome::ACCENT_SOFT,
                            ToastKind::Error => chrome::DANGER,
                        };
                        egui::Frame::none()
                            .fill(Color32::from_rgb(0x20, 0x24, 0x2e))
                            .rounding(Rounding::same(8.0))
                            .stroke(Stroke::new(1.0, accent))
                            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_max_width(420.0);
                                ui.label(RichText::new(&t.text).color(chrome::TEXT).size(12.5));
                            });
                    }
                });
            });
    }

    // ----- chrome: tab bar ------------------------------------------------

    fn show_tab_bar(&mut self, ctx: &egui::Context, now: f64) {
        let mut actions: Vec<UiAction> = Vec::new();
        let tabs_snapshot: Vec<Tab> = self.tabs.clone();
        let active = self.active_tab;
        let profiles: Vec<Profile> = self.config.profiles.clone();
        let default_profile = self.config.default_profile.clone();

        egui::TopBottomPanel::top("tab-bar")
            .exact_height(chrome::TAB_BAR_HEIGHT)
            .frame(
                egui::Frame::none()
                    .fill(chrome::CHROME_BG)
                    .inner_margin(egui::Margin::symmetric(6.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    // Hamburger menu.
                    let menu_id = Id::new("main-menu-popup");
                    let menu_btn = chrome::icon_button(
                        ui,
                        Id::new("main-menu-button"),
                        32.0,
                        Icon::Menu,
                        "Menu",
                        false,
                    );
                    if menu_btn.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(menu_id));
                    }
                    egui::popup::popup_below_widget(
                        ui,
                        menu_id,
                        &menu_btn,
                        egui::popup::PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            ui.set_min_width(260.0);
                            if ui.button("New Tab").clicked() {
                                actions.push(UiAction::NewTab(default_profile.clone()));
                                ui.close_menu();
                            }
                            ui.menu_button("New Tab with Profile", |ui| {
                                for p in &profiles {
                                    if ui
                                        .button(format!("{}    {}", p.name, p.summary()))
                                        .clicked()
                                    {
                                        actions.push(UiAction::NewTab(p.name.clone()));
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.button("Command Palette…    Ctrl+Shift+P").clicked() {
                                actions.push(UiAction::Palette);
                                ui.close_menu();
                            }
                            if ui.button("Settings…    Ctrl+,").clicked() {
                                actions.push(UiAction::OpenSettings(SettingsPage::Appearance));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("About Tabby RS").clicked() {
                                actions.push(UiAction::OpenSettings(SettingsPage::About));
                                ui.close_menu();
                            }
                            if ui.button("Quit").clicked() {
                                actions.push(UiAction::Quit);
                                ui.close_menu();
                            }
                        },
                    );

                    // Tabs + "+" button.
                    let right_w = 4.0 * 34.0 + 16.0;
                    let tabs_area_w = (ui.available_width() - right_w).max(90.0);
                    ScrollArea::horizontal()
                        .id_salt("tab-scroll")
                        .max_width(tabs_area_w)
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for (i, tab) in tabs_snapshot.iter().enumerate() {
                                    draw_tab(ui, i, tab, i == active, now, &mut actions);
                                }
                                if chrome::icon_button(
                                    ui,
                                    Id::new("new-tab-button"),
                                    30.0,
                                    Icon::Plus,
                                    "New tab (Ctrl+Shift+T)",
                                    false,
                                )
                                .clicked()
                                {
                                    actions.push(UiAction::NewTab(default_profile.clone()));
                                }
                            });
                        });

                    // Right toolbar.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if chrome::icon_button(
                            ui,
                            Id::new("btn-settings"),
                            32.0,
                            Icon::Gear,
                            "Settings (Ctrl+,)",
                            false,
                        )
                        .clicked()
                        {
                            actions.push(UiAction::OpenSettings(SettingsPage::Appearance));
                        }
                        if chrome::icon_button(
                            ui,
                            Id::new("btn-split-v"),
                            32.0,
                            Icon::SplitVertical,
                            "Split pane down (Ctrl+Shift+E)",
                            false,
                        )
                        .clicked()
                        {
                            actions.push(UiAction::Split(SplitDir::Vertical));
                        }
                        if chrome::icon_button(
                            ui,
                            Id::new("btn-split-h"),
                            32.0,
                            Icon::SplitHorizontal,
                            "Split pane right (Ctrl+Shift+D)",
                            false,
                        )
                        .clicked()
                        {
                            actions.push(UiAction::Split(SplitDir::Horizontal));
                        }
                        if chrome::icon_button(
                            ui,
                            Id::new("btn-search"),
                            32.0,
                            Icon::Search,
                            "Find in terminal (Ctrl+Shift+F)",
                            false,
                        )
                        .clicked()
                        {
                            actions.push(UiAction::ToggleSearch);
                        }
                    });
                });
            });

        for a in actions {
            self.apply_ui_action(a);
        }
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
            UiAction::Palette => self.open_palette(),
            UiAction::Zoom(delta) => self.adjust_font_size(delta, false),
            UiAction::Quit => self.ctx.send_viewport_cmd(ViewportCommand::Close),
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
        let focused = self.focused_pane;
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
            PaneAction::Split { pane, dir } => self.split_pane(pane, dir),
            PaneAction::Close(id) => self.close_pane(id),
            PaneAction::Restart(id) => self.restart_pane(id),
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
        let interval = self.config.terminal.blink_interval.max(0.1) as f64;
        ((now / interval) as i64) % 2 == 0
    }

    // ----- empty state -----------------------------------------------------

    fn show_empty_state(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.28).max(40.0));
                ui.label(
                    RichText::new("Tabby RS")
                        .size(30.0)
                        .strong()
                        .color(chrome::TEXT),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("A lightweight native terminal — no Electron.")
                        .size(13.0)
                        .color(chrome::TEXT_MUTED),
                );
                ui.add_space(18.0);
                let default_name = self.config.default_profile.clone();
                if ui.button(RichText::new("  New Tab  ").size(14.0)).clicked() {
                    self.new_tab(&default_name);
                }
                ui.add_space(6.0);
                if ui.button("Open Settings").clicked() {
                    self.open_settings(SettingsPage::Appearance);
                }
            });
        });
    }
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

fn draw_tab(
    ui: &mut Ui,
    index: usize,
    tab: &Tab,
    active: bool,
    now: f64,
    actions: &mut Vec<UiAction>,
) {
    let title_full = if tab.title.is_empty() {
        match tab.kind {
            TabKind::Terminal => "Terminal".to_string(),
            TabKind::Settings => "Settings".to_string(),
        }
    } else {
        tab.title.clone()
    };
    let title: String = if title_full.chars().count() > 26 {
        let mut s: String = title_full.chars().take(25).collect();
        s.push('…');
        s
    } else {
        title_full
    };
    let font_id = FontId::proportional(13.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(title.clone(), font_id.clone(), chrome::TEXT)
        .size()
        .x;
    let w = (12.0 + 20.0 + text_w + 28.0 + 12.0).clamp(120.0, 240.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, chrome::TAB_HEIGHT), Sense::click());

    let rounding = Rounding {
        nw: 7.0,
        ne: 7.0,
        sw: 3.0,
        se: 3.0,
    };
    let flashing = now < tab.bell_flash_until;
    let mut bg = if active {
        chrome::TAB_ACTIVE
    } else if resp.hovered() {
        chrome::TAB_HOVER
    } else {
        chrome::TAB_INACTIVE
    };
    if flashing {
        let phase = ((now - (tab.bell_flash_until - 0.45)) * 14.0) as i64 % 2 == 0;
        bg = if phase {
            Color32::from_rgb(0x4a, 0x3f, 0x55)
        } else {
            bg
        };
    }
    let painter = ui.painter().clone();
    let painter = &painter;
    painter.rect_filled(rect, rounding, bg);
    if active {
        let bar = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.bottom() - 2.0),
            Vec2::new(rect.width() - 20.0, 2.0),
        );
        painter.rect_filled(bar, Rounding::same(1.0), chrome::ACCENT);
    }

    // Tab icon.
    let icon_center = Pos2::new(rect.left() + 12.0 + 6.0, rect.center().y - 1.0);
    match tab.kind {
        TabKind::Terminal => {
            let color = chrome::TAB_COLORS[tab.color_idx % chrome::TAB_COLORS.len()];
            painter.rect_filled(
                Rect::from_center_size(icon_center, Vec2::splat(11.0)),
                Rounding::same(3.0),
                color,
            );
        }
        TabKind::Settings => {
            chrome::paint_icon(
                painter,
                Rect::from_center_size(icon_center, Vec2::splat(14.0)),
                Icon::Gear,
                chrome::TEXT_MUTED,
            );
        }
    }

    // Title.
    let text_color = if active {
        chrome::TEXT
    } else {
        Color32::from_rgb(0x9a, 0xa3, 0xb4)
    };
    let text_clip = Rect::from_min_max(
        Pos2::new(rect.left() + 32.0, rect.top()),
        Pos2::new(rect.right() - 26.0, rect.bottom()),
    );
    painter.with_clip_rect(text_clip).text(
        Pos2::new(rect.left() + 32.0, rect.center().y - 1.0),
        Align2::LEFT_CENTER,
        title,
        font_id,
        text_color,
    );

    // Close button.
    let close_center = Pos2::new(rect.right() - 15.0, rect.center().y - 1.0);
    let close_rect = Rect::from_center_size(close_center, Vec2::splat(18.0));
    let close_resp = ui.interact(close_rect, Id::new(("tab-close", tab.id)), Sense::click());
    let show_close = active || resp.hovered() || close_resp.hovered();
    if show_close {
        if close_resp.hovered() {
            ui.painter()
                .circle_filled(close_center, 9.0, Color32::from_rgb(0x4a, 0x53, 0x66));
        }
        chrome::paint_icon(
            ui.painter(),
            close_rect.shrink(4.0),
            Icon::Close,
            if close_resp.hovered() {
                chrome::TEXT
            } else {
                Color32::from_rgb(0xb0, 0xb8, 0xc8)
            },
        );
    }
    let close_resp = close_resp.on_hover_text("Close tab (Ctrl+Shift+W)");

    if close_resp.clicked() {
        actions.push(UiAction::CloseTab(index));
    } else if resp.middle_clicked() {
        actions.push(UiAction::CloseTab(index));
    } else if resp.clicked() {
        actions.push(UiAction::SelectTab(index));
    }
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
                    right_click_paste: term_settings.right_click_paste,
                    cursor_blink_setting: term_settings.cursor_blink,
                    multi_pane: multi,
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
            let color = if sresp.dragged() {
                chrome::ACCENT
            } else if sresp.hovered() {
                Color32::from_rgb(0x5d, 0xa9, 0xf6)
            } else {
                Color32::from_rgb(0x2e, 0x34, 0x42)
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

impl eframe::App for TabbyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);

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

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(chrome::PANEL_BG))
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

        // Keep pane styling in sync with the config.
        if self.config_dirty {
            self.apply_config_to_panes();
            if now - self.last_edit > 0.7 {
                self.save_config_now(false);
            }
        }

        // Window title.
        let title = self
            .tabs
            .get(self.active_tab)
            .map(|t| format!("{} — Tabby RS", t.title))
            .unwrap_or_else(|| "Tabby RS".into());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        // Scheduling.
        let blink = self.config.terminal.blink_interval.max(0.1) as f64;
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
