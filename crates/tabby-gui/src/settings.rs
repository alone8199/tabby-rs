//! Settings tab UI (Appearance, Color Scheme, Terminal, Profiles, Hotkeys, About).

use eframe::egui::{
    self, Align2, Color32, ComboBox, FontId, Pos2, Rect, RichText, Rounding, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};
use tabby_core::builtin_schemes;
use tabby_core::config::{Profile, ProfileKind};

use crate::app::{TabbyApp, ToastKind};
use crate::chrome;
use crate::model::SettingsPage;

const CONTENT_MAX_W: f32 = 760.0;

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(22.0).strong().color(chrome::TEXT));
    ui.add_space(2.0);
}

fn sub(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(chrome::TEXT_MUTED));
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).size(14.0).strong().color(chrome::TEXT));
    ui.add_space(4.0);
}

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_sized(
            [190.0, 24.0],
            egui::Label::new(RichText::new(label).color(chrome::TEXT)),
        );
        changed = add(ui);
    });
    changed
}

pub fn show(ui: &mut Ui, app: &mut TabbyApp, now: f64) {
    let page = app.settings_page;
    egui::SidePanel::left("settings-sidebar")
        .resizable(false)
        .exact_width(216.0)
        .frame(
            egui::Frame::none()
                .fill(chrome::SIDEBAR_BG)
                .inner_margin(egui::Margin::symmetric(12.0, 16.0)),
        )
        .show_inside(ui, |ui| {
            ui.label(
                RichText::new("Settings")
                    .size(19.0)
                    .strong()
                    .color(chrome::TEXT),
            );
            ui.add_space(12.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for p in SettingsPage::ALL {
                let selected = p == page;
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                if selected {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(6.0),
                        Color32::from_rgb(0x2b, 0x36, 0x4b),
                    );
                    let bar = Rect::from_min_size(
                        Pos2::new(rect.left(), rect.top() + 7.0),
                        Vec2::new(3.0, rect.height() - 14.0),
                    );
                    ui.painter()
                        .rect_filled(bar, Rounding::same(2.0), chrome::ACCENT);
                } else if resp.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(6.0),
                        Color32::from_rgb(0x25, 0x2a, 0x36),
                    );
                }
                ui.painter().text(
                    Pos2::new(rect.left() + 14.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    p.label(),
                    FontId::proportional(13.5),
                    if selected {
                        chrome::TEXT
                    } else {
                        Color32::from_rgb(0xb5, 0xbd, 0xcc)
                    },
                );
                if resp.clicked() {
                    app.settings_page = p;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    RichText::new(app.config_path.display().to_string())
                        .size(10.5)
                        .color(Color32::from_rgb(0x64, 0x6d, 0x7e)),
                );
                ui.label(
                    RichText::new("Config file")
                        .size(10.5)
                        .color(Color32::from_rgb(0x64, 0x6d, 0x7e)),
                );
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::none()
                .fill(chrome::PANEL_BG)
                .inner_margin(egui::Margin::symmetric(28.0, 22.0)),
        )
        .show_inside(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(CONTENT_MAX_W);
                    let page = app.settings_page;
                    match page {
                        SettingsPage::Appearance => appearance_page(ui, app),
                        SettingsPage::ColorScheme => color_scheme_page(ui, app),
                        SettingsPage::Terminal => terminal_page(ui, app),
                        SettingsPage::Profiles => profiles_page(ui, app),
                        SettingsPage::Hotkeys => hotkeys_page(ui),
                        SettingsPage::About => about_page(ui, app),
                    }
                    ui.add_space(24.0);
                });
        });
    let _ = now;
}

fn appearance_page(ui: &mut Ui, app: &mut TabbyApp) {
    heading(ui, "Appearance");
    sub(ui, "Font, sizing and interaction preferences. Changes are applied immediately and saved to config.toml.");

    section(ui, "Font");
    let mut font_changed = false;
    let mut dirty = false;
    {
        let a = &mut app.config.appearance;
        dirty |= row(ui, "Font family", |ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut a.font_family)
                    .hint_text("Automatic (system default)")
                    .desired_width(260.0),
            );
            r.changed()
        });
        sub(ui, "Optional. Searched in the system font folders, e.g. \"JetBrains Mono\", \"Consolas\", \"Menlo\", \"DejaVu Sans Mono\".");
        ui.add_space(6.0);
        dirty |= row(ui, "Font size", |ui| {
            let r1 = ui.add(
                egui::Slider::new(&mut a.font_size, 8.0..=32.0)
                    .step_by(0.5)
                    .suffix(" pt"),
            );
            r1.changed()
        });
        dirty |= row(ui, "Line height", |ui| {
            ui.add(
                egui::Slider::new(&mut a.line_height, 1.0..=2.0)
                    .step_by(0.01)
                    .fixed_decimals(2),
            )
            .changed()
        });
        dirty |= row(ui, "Padding", |ui| {
            ui.add(
                egui::Slider::new(&mut a.padding, 0.0..=24.0)
                    .step_by(1.0)
                    .suffix(" px"),
            )
            .changed()
        });
        if ui.button("Reload fonts now").clicked() {
            font_changed = true;
        }
    }
    if dirty {
        app.config_changed();
    }
    if font_changed {
        let family = app.config.appearance.font_family.clone();
        let ctx = app.ctx.clone();
        app.fonts_loaded = crate::fonts::install_fonts(&ctx, &family);
        app.toast(format!("Loaded {} system font(s)", app.fonts_loaded.len()));
        app.config_changed();
    }

    section(ui, "Cursor & interaction");
    let mut dirty2 = false;
    {
        let t = &mut app.config.terminal;
        dirty2 |= row(ui, "Blinking cursor", |ui| {
            ui.checkbox(&mut t.cursor_blink, "Blink the terminal cursor")
                .changed()
        });
        dirty2 |= row(ui, "Copy on select", |ui| {
            ui.checkbox(
                &mut t.copy_on_select,
                "Copy automatically when a selection is made",
            )
            .changed()
        });
        dirty2 |= row(ui, "Right click paste", |ui| {
            ui.checkbox(&mut t.right_click_paste, "Right click pastes the clipboard")
                .changed()
        });
        dirty2 |= row(ui, "Terminal bell", |ui| {
            ui.checkbox(&mut t.bell, "Flash the tab when a bell is received")
                .changed()
        });
    }
    if dirty2 {
        app.config_changed();
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "Fonts loaded at startup: {}",
            if app.fonts_loaded.is_empty() {
                "only built-in".into()
            } else {
                app.fonts_loaded.join(", ")
            }
        ))
        .size(11.5)
        .color(chrome::TEXT_MUTED),
    );
}

fn color_scheme_page(ui: &mut Ui, app: &mut TabbyApp) {
    heading(ui, "Color Scheme");
    sub(ui, "The default palette is identical to Tabby's \"Tabby Default\" scheme. Click a scheme to apply it.");
    ui.add_space(10.0);
    let current = app.config.appearance.color_scheme.clone();
    let schemes = builtin_schemes();
    let mut chosen: Option<String> = None;
    for scheme in &schemes {
        let selected = scheme.name.eq_ignore_ascii_case(&current);
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(CONTENT_MAX_W.min(ui.available_width()), 78.0),
            Sense::click(),
        );
        let bg = if selected {
            Color32::from_rgb(0x2b, 0x36, 0x4b)
        } else if resp.hovered() {
            Color32::from_rgb(0x26, 0x2c, 0x39)
        } else {
            Color32::from_rgb(0x1c, 0x20, 0x29)
        };
        let painter = ui.painter().clone();
        painter.rect_filled(rect, Rounding::same(8.0), bg);
        if selected {
            painter.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.5, chrome::ACCENT));
        }
        // Preview swatch: terminal background with fg text and first 8 ANSI colors.
        let preview = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.top() + 10.0),
            Vec2::new(180.0, 58.0),
        );
        let to_c32 = |c: tabby_core::Rgb| Color32::from_rgb(c.0, c.1, c.2);
        painter.rect_filled(preview, Rounding::same(5.0), to_c32(scheme.background));
        painter.text(
            Pos2::new(preview.left() + 8.0, preview.center().y),
            Align2::LEFT_CENTER,
            "Aa ~ $",
            FontId::monospace(13.0),
            to_c32(scheme.foreground),
        );
        for i in 0..8 {
            let r = Rect::from_min_size(
                Pos2::new(
                    preview.left() + 62.0 + i as f32 * 11.0,
                    preview.center().y - 4.0,
                ),
                Vec2::new(9.0, 8.0),
            );
            painter.rect_filled(r, Rounding::same(1.5), to_c32(scheme.colors[i]));
        }
        painter.text(
            Pos2::new(rect.left() + 210.0, rect.top() + 26.0),
            Align2::LEFT_CENTER,
            &scheme.name,
            FontId::proportional(15.0),
            chrome::TEXT,
        );
        painter.text(
            Pos2::new(rect.left() + 210.0, rect.top() + 50.0),
            Align2::LEFT_CENTER,
            format!(
                "bg {}   fg {}   cursor {}",
                scheme.background, scheme.foreground, scheme.cursor
            ),
            FontId::proportional(11.5),
            chrome::TEXT_MUTED,
        );
        if selected {
            painter.text(
                Pos2::new(rect.right() - 16.0, rect.center().y),
                Align2::RIGHT_CENTER,
                "Active",
                FontId::proportional(12.0),
                chrome::ACCENT_SOFT,
            );
        }
        if resp.clicked() {
            chosen = Some(scheme.name.clone());
        }
        ui.add_space(6.0);
    }
    if let Some(name) = chosen {
        app.config.appearance.color_scheme = name.clone();
        app.config_changed();
        app.toast(format!("Color scheme: {name}"));
    }
}

fn terminal_page(ui: &mut Ui, app: &mut TabbyApp) {
    heading(ui, "Terminal");
    sub(
        ui,
        "Shell defaults and scrollback. Profile-specific settings override these values.",
    );
    let mut dirty = false;
    section(ui, "Shell");
    {
        let t = &mut app.config.terminal;
        dirty |= row(ui, "Default shell", |ui| {
            ui.add(
                egui::TextEdit::singleline(t.shell.get_or_insert_with(String::new))
                    .hint_text("Detect automatically")
                    .desired_width(300.0),
            )
            .changed()
        });
        if t.shell.as_deref() == Some("") {
            t.shell = None;
        }
        dirty |= row(ui, "Working directory", |ui| {
            ui.add(
                egui::TextEdit::singleline(t.working_directory.get_or_insert_with(String::new))
                    .hint_text("Home directory")
                    .desired_width(300.0),
            )
            .changed()
        });
        if t.working_directory.as_deref() == Some("") {
            t.working_directory = None;
        }
        ui.add_space(6.0);
        dirty |= row(ui, "Scrollback lines", |ui| {
            ui.add(
                egui::DragValue::new(&mut t.scrollback)
                    .range(100..=1_000_000)
                    .speed(200.0),
            )
            .changed()
        });
    }
    if dirty {
        app.config_changed();
    }
    sub(ui, "SSH profiles launch the system OpenSSH client (ssh) inside a PTY tab, so your ~/.ssh/config, ssh-agent and ProxyJump settings work as usual.");

    section(ui, "Session");
    let mut dirty2 = false;
    {
        dirty2 |= row(ui, "Restore tabs on start", |ui| {
            ui.checkbox(
                &mut app.config.restore_tabs,
                "Reopen the tabs that were open on the last exit",
            )
            .changed()
        });
    }
    if dirty2 {
        app.config_changed();
    }
}

fn hotkeys_page(ui: &mut Ui) {
    heading(ui, "Hotkeys");
    sub(ui, "Keyboard shortcuts. Ctrl means Cmd on macOS.");
    ui.add_space(10.0);
    let rows: [(&str, &str); 22] = [
        ("New tab", "Ctrl+Shift+T"),
        ("New tab with profile", "Menu → New Tab with Profile"),
        ("Close tab", "Ctrl+Shift+W"),
        ("Next / previous tab", "Ctrl+Tab / Ctrl+Shift+Tab"),
        ("Select tab 1–9", "Alt+1 … Alt+9"),
        ("Split pane right", "Ctrl+Shift+D"),
        ("Split pane down", "Ctrl+Shift+E"),
        ("Close pane", "Ctrl+Shift+Q"),
        ("Move focus between panes", "Alt+Arrow keys"),
        ("Command palette", "Ctrl+Shift+P"),
        ("Find in terminal", "Ctrl+Shift+F"),
        ("Settings", "Ctrl+,"),
        ("Zoom in / out / reset", "Ctrl+=  /  Ctrl+-  /  Ctrl+0"),
        ("Zoom with mouse", "Ctrl+Mouse wheel"),
        ("Copy selection", "Ctrl+Shift+C"),
        ("Paste", "Ctrl+Shift+V"),
        ("Interrupt (SIGINT)", "Ctrl+C"),
        (
            "Scroll viewport",
            "Shift+PageUp / Shift+PageDown  or  mouse wheel",
        ),
        ("Select word / line", "Double-click / triple-click"),
        ("Select all", "Context menu → Select All"),
        ("Open link", "Ctrl+Click a URL in the terminal"),
        ("Context menu", "Right click"),
    ];
    for (name, keys) in rows {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().min(CONTENT_MAX_W), 30.0),
            Sense::hover(),
        );
        if (rect.top() as i64 / 30) % 2 == 0 {
            ui.painter().rect_filled(
                rect,
                Rounding::same(4.0),
                Color32::from_rgb(0x24, 0x29, 0x35),
            );
        }
        ui.painter().text(
            Pos2::new(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(13.0),
            chrome::TEXT,
        );
        ui.painter().text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            keys,
            FontId::monospace(12.0),
            chrome::ACCENT_SOFT,
        );
    }
}

fn about_page(ui: &mut Ui, app: &TabbyApp) {
    heading(ui, "About Tabby RS");
    ui.add_space(6.0);
    ui.label(
        RichText::new("A lightweight, native terminal emulator written in Rust — a Rust rewrite of Tabby with no Electron.")
            .size(13.5)
            .color(chrome::TEXT),
    );
    ui.add_space(12.0);
    egui::Grid::new("about-grid")
        .num_columns(2)
        .spacing([24.0, 8.0])
        .show(ui, |ui| {
            ui.label(RichText::new("Version").color(chrome::TEXT_MUTED));
            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).color(chrome::TEXT));
            ui.end_row();
            ui.label(RichText::new("Repository").color(chrome::TEXT_MUTED));
            ui.label(RichText::new("github.com/alone8199/tabby-rs").color(chrome::ACCENT_SOFT));
            ui.end_row();
            ui.label(RichText::new("License").color(chrome::TEXT_MUTED));
            ui.label(RichText::new("MIT").color(chrome::TEXT));
            ui.end_row();
            ui.label(RichText::new("Terminal engine").color(chrome::TEXT_MUTED));
            ui.label(
                RichText::new("tabby-core (VT parser + PTY, no browser runtime)")
                    .color(chrome::TEXT),
            );
            ui.end_row();
            ui.label(RichText::new("UI toolkit").color(chrome::TEXT_MUTED));
            ui.label(
                RichText::new("egui / eframe — immediate-mode native rendering")
                    .color(chrome::TEXT),
            );
            ui.end_row();
            ui.label(RichText::new("Config file").color(chrome::TEXT_MUTED));
            ui.label(RichText::new(app.config_path.display().to_string()).color(chrome::TEXT));
            ui.end_row();
            ui.label(RichText::new("Default color scheme").color(chrome::TEXT_MUTED));
            ui.label(RichText::new("Tabby Default (same palette as Tabby)").color(chrome::TEXT));
            ui.end_row();
        });
    ui.add_space(14.0);
    ui.label(RichText::new("Supported features").size(14.0).strong());
    let features = [
        "Tabs, split panes (horizontal / vertical) with draggable dividers, zoom and command palette",
        "Full-screen apps via alternate screen, scroll regions, wide (CJK) characters",
        "16 / 256 / 24-bit color, bold, dim, italic, underline, strike-through, reverse video",
        "Scrollback with search (highlighting + next/prev), word / line selection, copy & paste",
        "Local profiles (shell, args, cwd, env) and SSH profiles (system OpenSSH, keys, ports)",
        "Bracketed paste, OSC 52 clipboard, OSC 7 working-directory tracking, mouse reporting",
        "Mouse: drag select, double/triple click, wheel scrollback, Ctrl+wheel zoom",
    ];
    for f in features {
        ui.label(
            RichText::new(format!("•  {f}"))
                .color(Color32::from_rgb(0xc3, 0xca, 0xd7))
                .size(13.0),
        );
    }
}

// ---------------------------------------------------------------------------
// Profiles page
// ---------------------------------------------------------------------------

enum ProfileListAction {
    Add(ProfileKind),
    Delete(usize),
    MakeDefault(usize),
    Rename(usize, String),
}

fn apply_profile_action(app: &mut TabbyApp, action: ProfileListAction) {
    match action {
        ProfileListAction::Add(kind) => {
            let n = app.config.profiles.len() + 1;
            let p = match kind {
                ProfileKind::Local => Profile::local(format!("Local {n}")),
                ProfileKind::Ssh => Profile::ssh(format!("SSH {n}"), "root", "", 22),
            };
            app.config.profiles.push(p);
            app.settings_profile_index = app.config.profiles.len() - 1;
            app.config_dirty = true;
        }
        ProfileListAction::Delete(i) => {
            if app.config.profiles.len() > 1 && i < app.config.profiles.len() {
                let removed = app.config.profiles.remove(i);
                app.settings_profile_index = app
                    .settings_profile_index
                    .min(app.config.profiles.len().saturating_sub(1));
                if app.config.default_profile == removed.name {
                    app.config.default_profile = app.config.profiles[0].name.clone();
                }
                app.config_dirty = true;
            }
        }
        ProfileListAction::MakeDefault(i) => {
            if let Some(p) = app.config.profiles.get(i) {
                app.config.default_profile = p.name.clone();
                app.config_dirty = true;
            }
        }
        ProfileListAction::Rename(i, new_name) => {
            let new_name = new_name.trim().to_string();
            if new_name.is_empty() {
                app.toast_with("Profile name cannot be empty", ToastKind::Error);
            } else if app
                .config
                .profiles
                .iter()
                .enumerate()
                .any(|(j, p)| j != i && p.name == new_name)
            {
                app.toast_with(
                    format!("A profile named \"{new_name}\" already exists"),
                    ToastKind::Error,
                );
            } else if let Some(p) = app.config.profiles.get_mut(i) {
                let old = p.name.clone();
                p.name = new_name.clone();
                if app.config.default_profile == old {
                    app.config.default_profile = new_name.clone();
                }
                for tab in app.tabs.iter_mut() {
                    if tab.profile_name == old {
                        tab.profile_name = new_name.clone();
                    }
                }
                for pane in app.panes.values_mut() {
                    if pane.profile_name == old {
                        pane.profile_name = new_name.clone();
                    }
                }
                app.config_dirty = true;
            }
        }
    }
    app.config_changed();
}

fn profiles_page(ui: &mut Ui, app: &mut TabbyApp) {
    heading(ui, "Profiles");
    sub(ui, "A profile describes how to start a tab: a local shell or an SSH connection. The default profile is used for new tabs.");
    ui.add_space(8.0);

    if app.settings_profile_index >= app.config.profiles.len() {
        app.settings_profile_index = 0;
    }
    let mut list_action: Option<ProfileListAction> = None;
    let mut select_index: Option<usize> = None;

    // ----- list -----------------------------------------------------------
    ui.horizontal_wrapped(|ui| {
        for (i, p) in app.config.profiles.iter().enumerate() {
            let selected = i == app.settings_profile_index;
            let is_default = p.name == app.config.default_profile;
            let label = format!("{}{}", if is_default { "★ " } else { "" }, p.name);
            let btn = egui::Button::new(RichText::new(label).size(13.0))
                .fill(if selected {
                    Color32::from_rgb(0x31, 0x45, 0x68)
                } else {
                    Color32::from_rgb(0x26, 0x2b, 0x37)
                })
                .stroke(Stroke::new(
                    1.0,
                    if selected {
                        chrome::ACCENT
                    } else {
                        chrome::BORDER
                    },
                ));
            if ui.add(btn).clicked() {
                select_index = Some(i);
            }
        }
        if ui.button("+ Local").clicked() {
            list_action = Some(ProfileListAction::Add(ProfileKind::Local));
        }
        if ui.button("+ SSH").clicked() {
            list_action = Some(ProfileListAction::Add(ProfileKind::Ssh));
        }
    });
    if let Some(i) = select_index {
        if i != app.settings_profile_index {
            app.settings_profile_index = i;
            app.settings_rename_buf = app.config.profiles[i].name.clone();
        }
    }
    if let Some(action) = list_action.take() {
        apply_profile_action(app, action);
        app.settings_rename_buf = app
            .config
            .profiles
            .get(app.settings_profile_index)
            .map(|p| p.name.clone())
            .unwrap_or_default();
    }
    if app.settings_rename_buf.is_empty() {
        app.settings_rename_buf = app
            .config
            .profiles
            .get(app.settings_profile_index)
            .map(|p| p.name.clone())
            .unwrap_or_default();
    }
    ui.add_space(12.0);

    // ----- editor ----------------------------------------------------------
    let idx = app
        .settings_profile_index
        .min(app.config.profiles.len().saturating_sub(1));
    let mut dirty = false;
    let mut rename_apply: Option<String> = None;
    let mut delete_clicked = false;
    let mut default_clicked = false;
    let mut rename_buf = app.settings_rename_buf.clone();
    let is_default = app.config.profiles[idx].name == app.config.default_profile;
    let can_delete = app.config.profiles.len() > 1;
    let default_name = app.config.default_profile.clone();

    {
        let p = &mut app.config.profiles[idx];
        egui::Frame::none()
            .fill(Color32::from_rgb(0x1c, 0x20, 0x29))
            .rounding(Rounding::same(8.0))
            .stroke(Stroke::new(1.0, chrome::BORDER))
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(CONTENT_MAX_W.min(ui.available_width()) - 4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Name").color(chrome::TEXT));
                    ui.add(egui::TextEdit::singleline(&mut rename_buf).desired_width(200.0));
                    let pending = rename_buf.trim() != p.name && !rename_buf.trim().is_empty();
                    if ui.add_enabled(pending, egui::Button::new("Rename")).clicked() {
                        rename_apply = Some(rename_buf.trim().to_string());
                    }
                    ui.add_space(10.0);
                    let mut kind = p.kind;
                    ui.radio_value(&mut kind, ProfileKind::Local, "Local");
                    ui.radio_value(&mut kind, ProfileKind::Ssh, "SSH");
                    if kind != p.kind {
                        p.kind = kind;
                        dirty = true;
                    }
                });
                ui.add_space(8.0);
                match p.kind {
                    ProfileKind::Local => {
                        let mut shell = p.shell.clone().unwrap_or_default();
                        let mut args_text = p.args.join("\n");
                        let mut cwd = p.cwd.clone().unwrap_or_default();
                        let mut env_text: String = p
                            .env
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        dirty |= row(ui, "Shell", |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut shell)
                                    .hint_text("Detect automatically (e.g. /bin/bash, pwsh.exe)")
                                    .desired_width(340.0),
                            );
                            if r.changed() {
                                p.shell = if shell.trim().is_empty() { None } else { Some(shell.clone()) };
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Arguments", |ui| {
                            let r = ui.add(
                                egui::TextEdit::multiline(&mut args_text)
                                    .desired_rows(2)
                                    .desired_width(340.0)
                                    .hint_text("One argument per line"),
                            );
                            if r.changed() {
                                p.args = args_text
                                    .lines()
                                    .map(|l| l.trim().to_string())
                                    .filter(|l| !l.is_empty())
                                    .collect();
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Working directory", |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut cwd)
                                    .hint_text("Home directory")
                                    .desired_width(340.0),
                            );
                            if r.changed() {
                                p.cwd = if cwd.trim().is_empty() { None } else { Some(cwd.clone()) };
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Environment", |ui| {
                            let r = ui.add(
                                egui::TextEdit::multiline(&mut env_text)
                                    .desired_rows(3)
                                    .desired_width(340.0)
                                    .hint_text("KEY=VALUE, one per line"),
                            );
                            if r.changed() {
                                let mut next = std::collections::BTreeMap::new();
                                for line in env_text.lines() {
                                    let line = line.trim();
                                    if line.is_empty() {
                                        continue;
                                    }
                                    if let Some((k, v)) = line.split_once('=') {
                                        next.insert(k.trim().to_string(), v.trim().to_string());
                                    }
                                }
                                p.env = next;
                                true
                            } else {
                                false
                            }
                        });
                    }
                    ProfileKind::Ssh => {
                        let mut host = p.host.clone().unwrap_or_default();
                        let mut user = p.user.clone().unwrap_or_default();
                        let mut port = p.port.unwrap_or(22);
                        let mut identity = p.identity_file.clone().unwrap_or_default();
                        let mut extra_text = p.extra_args.join("\n");
                        dirty |= row(ui, "Host", |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut host)
                                    .hint_text("example.com or an ~/.ssh/config host alias")
                                    .desired_width(340.0),
                            );
                            if r.changed() {
                                p.host = if host.trim().is_empty() { None } else { Some(host.trim().to_string()) };
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "User", |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut user)
                                    .hint_text("root")
                                    .desired_width(340.0),
                            );
                            if r.changed() {
                                p.user = if user.trim().is_empty() { None } else { Some(user.trim().to_string()) };
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Port", |ui| {
                            let r = ui.add(egui::DragValue::new(&mut port).range(1..=65535).speed(1));
                            if r.changed() {
                                p.port = Some(port);
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Identity file", |ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut identity)
                                    .hint_text("~/.ssh/id_ed25519 (optional)")
                                    .desired_width(340.0),
                            );
                            if r.changed() {
                                p.identity_file = if identity.trim().is_empty() { None } else { Some(identity.trim().to_string()) };
                                true
                            } else {
                                false
                            }
                        });
                        dirty |= row(ui, "Extra ssh args", |ui| {
                            let r = ui.add(
                                egui::TextEdit::multiline(&mut extra_text)
                                    .desired_rows(2)
                                    .desired_width(340.0)
                                    .hint_text("e.g. -J jump-host   (one argument per line)"),
                            );
                            if r.changed() {
                                p.extra_args = extra_text
                                    .lines()
                                    .map(|l| l.trim().to_string())
                                    .filter(|l| !l.is_empty())
                                    .collect();
                                true
                            } else {
                                false
                            }
                        });
                        sub(ui, "Connections use the system OpenSSH client inside this PTY, with full interactive authentication (password, key passphrase, 2FA).");
                    }
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Overrides for this profile").size(13.0).strong());
                ui.add_space(4.0);
                let schemes = builtin_schemes();
                dirty |= row(ui, "Color scheme", |ui| {
                    let current = p.color_scheme.clone().unwrap_or_else(|| "Use global".into());
                    let mut changed = false;
                    ComboBox::from_id_salt(("profile-scheme", idx))
                        .selected_text(current.clone())
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(current == "Use global", "Use global").clicked() && current != "Use global" {
                                p.color_scheme = None;
                                changed = true;
                            }
                            for sc in &schemes {
                                if ui.selectable_label(current == sc.name, &sc.name).clicked() && current != sc.name {
                                    p.color_scheme = Some(sc.name.clone());
                                    changed = true;
                                }
                            }
                        });
                    changed
                });
                dirty |= row(ui, "Font size", |ui| {
                    let mut enabled = p.font_size.is_some();
                    let mut changed = false;
                    if ui.checkbox(&mut enabled, "Override").changed() {
                        p.font_size = if enabled { Some(14.0) } else { None };
                        changed = true;
                    }
                    if let Some(size) = p.font_size.as_mut() {
                        if ui.add(egui::Slider::new(size, 8.0..=32.0).step_by(0.5)).changed() {
                            changed = true;
                        }
                    }
                    changed
                });
            });
    }
    app.settings_rename_buf = rename_buf;

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if is_default {
            ui.label(RichText::new("★ This is the default profile").color(chrome::SUCCESS));
        } else if ui.button("Set as default").clicked() {
            default_clicked = true;
        }
        ui.add_space(10.0);
        if ui
            .add_enabled(
                can_delete,
                egui::Button::new(RichText::new("Delete profile").color(chrome::DANGER)),
            )
            .clicked()
        {
            delete_clicked = true;
        }
        ui.label(
            RichText::new(format!(
                "  ·  {}  ·  {}",
                default_name,
                app.config.profiles[idx].summary()
            ))
            .color(chrome::TEXT_MUTED)
            .size(12.0),
        );
    });

    if dirty {
        app.config_changed();
    }
    if let Some(name) = rename_apply {
        apply_profile_action(app, ProfileListAction::Rename(idx, name));
        app.settings_rename_buf = new_name_after_rename(app, idx);
    } else if delete_clicked {
        apply_profile_action(app, ProfileListAction::Delete(idx));
        app.settings_rename_buf = app
            .config
            .profiles
            .get(app.settings_profile_index)
            .map(|p| p.name.clone())
            .unwrap_or_default();
    } else if default_clicked {
        apply_profile_action(app, ProfileListAction::MakeDefault(idx));
    }
}

fn new_name_after_rename(app: &TabbyApp, idx: usize) -> String {
    app.config
        .profiles
        .get(idx)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}
