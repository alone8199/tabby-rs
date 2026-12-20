#![allow(clippy::too_many_arguments)]
//! Settings tab, replicating the original Tabby settings UI:
//! `tabby-settings/src/components/settingsTab.component.*` plus the pages
//! provided by tabby-terminal (Appearance, Terminal, Color schemes),
//! tabby-settings (Profiles & connections, Hotkeys) and the Application page.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Id, Layout, Pos2, Rect, RichText, Rounding,
    ScrollArea, Sense, Stroke, Ui, Vec2,
};
use tabby_core::builtin_schemes;
use tabby_core::config::{Profile, ProfileKind};
use tabby_core::{ColorScheme, Rgb};

use crate::app::{TabbyApp, APP_VERSION};
use crate::chrome::{self, Theme};
use crate::fonts;
use crate::model::{self, SettingsPage};

const HEADING_COLOR: Color32 = Color32::from_rgb(0xce, 0xd9, 0xe2);
const NAV_W: f32 = 222.0;
const ROW_H_SINGLE: f32 = 30.0;

// ---------------------------------------------------------------------------
// Entry
// ---------------------------------------------------------------------------

pub fn show(ui: &mut Ui, app: &mut TabbyApp, _now: f64) {
    let theme = app.theme.clone();
    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, Rounding::ZERO, theme.bg);
    let nav_rect = Rect::from_min_size(full.min, Vec2::new(NAV_W, full.height()));
    let content_rect = Rect::from_min_max(Pos2::new(full.min.x + NAV_W, full.min.y), full.max);

    // ----- left navigation (nav-pills, 222px, padding 20px 10px) -----------
    {
        let mut nav_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(nav_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        egui::Frame::none()
            .fill(theme.bg)
            .inner_margin(egui::Margin {
                left: 10.0,
                right: 10.0,
                top: 20.0,
                bottom: 20.0,
            })
            .show(&mut nav_ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("settings-nav-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        let w = ui.available_width();
                        for page in SettingsPage::ALL {
                            let active = app.settings_page == page;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(w, 37.0), Sense::click());
                            let fill = if active {
                                theme.primary
                            } else if resp.hovered() {
                                theme.bg_less
                            } else {
                                Color32::TRANSPARENT
                            };
                            if fill != Color32::TRANSPARENT {
                                ui.painter().rect_filled(
                                    rect,
                                    Rounding::same(chrome::RADIUS),
                                    fill,
                                );
                            }
                            let col = if active {
                                theme.primary_fg
                            } else if resp.hovered() {
                                theme.fg_less
                            } else {
                                theme.fg_more
                            };
                            let icon_c = Pos2::new(rect.left() + 16.0 + 7.5, rect.center().y);
                            chrome::paint_icon_at(
                                ui.painter(),
                                ui.ctx(),
                                page.icon(),
                                icon_c,
                                Vec2::splat(15.0),
                                col,
                            );
                            ui.painter().text(
                                Pos2::new(rect.left() + 16.0 + 15.0 + 9.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                page.label(),
                                chrome::sans(14.0),
                                col,
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                app.settings_page = page;
                                if let Some(t) = app.tabs.get_mut(app.active_tab) {
                                    t.settings_page = page;
                                }
                            }
                        }
                    });
            });
    }

    // ----- right content (padding 20px 0, panes padding 0 30px) ------------
    {
        let mut cui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        egui::Frame::none()
            .fill(theme.bg)
            .inner_margin(egui::Margin {
                left: 30.0,
                right: 30.0,
                top: 20.0,
                bottom: 20.0,
            })
            .show(&mut cui, |ui| {
                ScrollArea::vertical()
                    .id_salt(("settings-content", app.settings_page.label()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                        match app.settings_page {
                            SettingsPage::Application => page_application(ui, app, &theme),
                            SettingsPage::Appearance => page_appearance(ui, app, &theme),
                            SettingsPage::Terminal => page_terminal(ui, app, &theme),
                            SettingsPage::Profiles => page_profiles(ui, app, &theme),
                            SettingsPage::ColorScheme => page_color_schemes(ui, app, &theme),
                            SettingsPage::Hotkeys => page_hotkeys(ui, app, &theme),
                            SettingsPage::About => page_about(ui, app, &theme),
                        }
                        ui.add_space(30.0);
                    });
            });
    }

    profile_edit_modal(ui.ctx(), app, &theme);
}

// ---------------------------------------------------------------------------
// Small building blocks
// ---------------------------------------------------------------------------

fn heading(ui: &mut Ui, theme: &Theme, text: &str) {
    // Original: h3 inherits `--bs-body-color` (the scheme foreground), so in
    // light mode headings are dark. Dark mode uses the slightly blue-tinted
    // tone verified against the reference screenshots.
    let col = if theme.is_dark {
        HEADING_COLOR
    } else {
        theme.fg
    };
    ui.label(
        RichText::new(text)
            .font(chrome::sans_light(24.5))
            .color(col),
    );
    ui.add_space(10.0);
}

fn muted_col(theme: &Theme, alpha: f32) -> Color32 {
    Theme::with_alpha_on(theme.fg, alpha, theme.bg)
}

fn hr_line(ui: &mut Ui, theme: &Theme) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 17.0), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(Pos2::new(rect.left(), rect.center().y), Vec2::new(w, 1.0)),
        Rounding::ZERO,
        theme.bg_more_2,
    );
}

/// `.form-line`: title/description on the left, control right-aligned,
/// min-height 64px (10px padding + 44px content).
fn form_line(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    desc: Option<&str>,
    add: impl FnOnce(&mut Ui, f32) -> bool,
) -> bool {
    let row_w = ui.available_width();
    let start_y = ui.cursor().top();
    ui.add_space(8.0);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                RichText::new(title)
                    .font(chrome::sans(14.0))
                    .color(theme.fg),
            );
            if let Some(d) = desc {
                ui.label(
                    RichText::new(d)
                        .font(chrome::sans(13.0))
                        .color(muted_col(theme, 0.5)),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = add(ui, row_w);
        });
    });
    let used = ui.cursor().top() - start_y;
    if used < 64.0 {
        ui.add_space(64.0 - used);
    }
    changed
}

/// Allocate a right-aligned `w × h` slot (RTL parent aware) with a child ui in
/// left-to-right layout.
fn right_slot<R>(ui: &mut Ui, w: f32, h: f32, add: impl FnOnce(&mut Ui, Rect) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(rect.expand(8.0)));
    add(&mut child, rect)
}

/// Bootstrap `.form-control` text input: bg-more-2, 2px border, radius .4rem,
/// focus border `--theme-fg-more-2`.
fn text_field(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    text: &mut String,
    placeholder: &str,
    w: f32,
    focusable_salt: &str,
) -> egui::Response {
    right_slot(ui, w, ROW_H_SINGLE, |ui, rect| {
        let p = ui.painter().clone();
        p.rect_filled(rect, Rounding::same(chrome::RADIUS), theme.bg_more_2);
        let inner = rect.shrink2(Vec2::new(10.0, 0.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let resp = child.add(
            egui::TextEdit::singleline(text)
                .id(Id::new(("field", id_salt)))
                .frame(false)
                .font(chrome::sans(14.0))
                .text_color(theme.fg)
                .hint_text(
                    RichText::new(placeholder)
                        .font(chrome::sans(14.0))
                        .color(theme.fg_more_2),
                )
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(0.0, 4.0)),
        );
        if resp.has_focus() {
            p.rect_stroke(
                rect,
                Rounding::same(chrome::RADIUS),
                Stroke::new(2.0_f32, theme.fg_more_2),
            );
        }
        let _ = focusable_salt;
        resp
    })
}

fn fmt_num(v: f32) -> String {
    if (v.fract()).abs() < 1e-6 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Number input backed by persistent text state (so partial input like
/// "1." or "" stays editable).
fn number_field(ui: &mut Ui, theme: &Theme, salt: &str, value: &mut f32, w: f32) -> bool {
    let id = Id::new(("num-buf", salt));
    let mut buf: String = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| fmt_num(*value));
    let resp = text_field(ui, theme, &format!("num-{salt}"), &mut buf, "", w, salt);
    let mut changed = false;
    if resp.changed() {
        if let Ok(v) = buf.trim().parse::<f32>() {
            if v.is_finite() && (v - *value).abs() > f32::EPSILON {
                *value = v;
                changed = true;
            }
        }
    }
    if !resp.has_focus() {
        buf = fmt_num(*value);
    }
    ui.data_mut(|d| d.insert_temp(id, buf));
    changed
}

fn toggle_ctl(ui: &mut Ui, theme: &Theme, value: &mut bool) -> bool {
    right_slot(ui, 35.0, 20.0, |ui, rect| {
        let resp = ui.allocate_rect(rect, Sense::click());
        let mut changed = false;
        if resp.clicked() {
            *value = !*value;
            changed = true;
        }
        let track = Rect::from_center_size(rect.center(), Vec2::new(35.0, 19.6));
        let radius = Rounding::same(10.0);
        if *value {
            ui.painter().rect_filled(track, radius, theme.primary);
            ui.painter()
                .rect_stroke(track, radius, Stroke::new(1.0_f32, theme.primary_more));
        } else {
            ui.painter().rect_filled(track, radius, theme.bg_more_2);
            ui.painter()
                .rect_stroke(track, radius, Stroke::new(1.0_f32, theme.bg_more));
        }
        let r = 7.0;
        let cx = if *value {
            track.right() - 2.5 - r
        } else {
            track.left() + 2.5 + r
        };
        ui.painter().circle_filled(
            Pos2::new(cx, track.center().y),
            r,
            if *value {
                Color32::WHITE
            } else {
                theme.switch_knob
            },
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        changed
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum BtnKind {
    Secondary,
    Primary,
    Danger,
    Warning,
    Info,
    Link,
}

fn kind_colors(theme: &Theme, kind: BtnKind) -> (Color32, Color32, Color32, Color32) {
    match kind {
        BtnKind::Secondary => (
            theme.secondary,
            theme.secondary_less,
            theme.secondary_less_2,
            theme.secondary_fg,
        ),
        BtnKind::Primary => (
            theme.primary,
            theme.primary_less,
            theme.primary_less_2,
            theme.primary_fg,
        ),
        BtnKind::Danger => (
            theme.danger,
            theme.danger_less,
            theme.primary_active_bg,
            theme.danger_fg,
        ),
        BtnKind::Warning => (
            theme.warning,
            theme.warning_less,
            Color32::WHITE,
            theme.warning_fg,
        ),
        BtnKind::Info => (
            theme.info,
            theme.info_less,
            theme.info_active_bg,
            theme.info_fg,
        ),
        BtnKind::Link => (
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            theme.link_color,
        ),
    }
}

/// Bootstrap `.btn` (radius .4rem, padding .3rem .9rem, optional icon).
fn button_ctl(
    ui: &mut Ui,
    theme: &Theme,
    kind: BtnKind,
    icon: Option<&str>,
    label: &str,
) -> egui::Response {
    let f = chrome::sans(14.0);
    let tw = chrome::text_width(ui.painter(), label, f.clone());
    let iw = if icon.is_some() { 16.0 + 6.0 } else { 0.0 };
    let w = chrome::BTN_PAD_X * 2.0 + iw + tw;
    let h = 30.0;
    let colors = kind_colors(theme, kind);
    right_slot(ui, w, h, |ui, rect| {
        let resp = ui.allocate_rect(rect, Sense::click());
        let (bg, hover, press, mut fg) = colors;
        let fill = if resp.is_pointer_button_down_on() {
            press
        } else if resp.hovered() {
            hover
        } else {
            bg
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, Rounding::same(chrome::RADIUS), fill);
        }
        if kind == BtnKind::Link && (resp.hovered() || resp.is_pointer_button_down_on()) {
            fg = Color32::WHITE;
        }
        let mut tx = rect.left() + chrome::BTN_PAD_X;
        if let Some(ic) = icon {
            chrome::paint_icon_at(
                ui.painter(),
                ui.ctx(),
                ic,
                Pos2::new(tx + 8.0, rect.center().y),
                Vec2::splat(14.0),
                fg,
            );
            tx += 16.0 + 6.0;
        }
        ui.painter().text(
            Pos2::new(tx, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            f,
            fg,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        resp.on_hover_cursor(CursorIcon::PointingHand)
    })
}

/// Bootstrap `.btn-group` of radio buttons (`btn-secondary`, checked uses
/// `--theme-secondary-active-bg/-fg`).
fn btn_group_ctl(ui: &mut Ui, theme: &Theme, options: &[&str], selected: &mut usize) -> bool {
    let f = chrome::sans(14.0);
    let widths: Vec<f32> = options
        .iter()
        .map(|o| chrome::text_width(ui.painter(), o, f.clone()) + chrome::BTN_PAD_X * 2.0)
        .collect();
    let total: f32 = widths.iter().sum();
    let h = 30.0;
    right_slot(ui, total.max(1.0), h, |ui, _| {
        let mut x = ui.max_rect().left();
        let mut changed = false;
        for (i, opt) in options.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, ui.max_rect().top()), Vec2::new(widths[i], h));
            let id = ui.id().with(("btn-group", i));
            let resp = ui.interact(r, id, Sense::click());
            let first = i == 0;
            let last = i + 1 == options.len();
            let rounding = Rounding {
                nw: if first { chrome::RADIUS } else { 0.0 },
                sw: if first { chrome::RADIUS } else { 0.0 },
                ne: if last { chrome::RADIUS } else { 0.0 },
                se: if last { chrome::RADIUS } else { 0.0 },
            };
            let (bg, fg) = if *selected == i {
                (theme.secondary_active_bg, theme.secondary_active_fg)
            } else if resp.is_pointer_button_down_on() {
                (theme.secondary_less_2, theme.secondary_fg)
            } else if resp.hovered() {
                (theme.secondary_less, theme.secondary_fg)
            } else {
                (theme.secondary, theme.secondary_fg)
            };
            ui.painter().rect_filled(r, rounding, bg);
            ui.painter()
                .text(r.center(), Align2::CENTER_CENTER, *opt, f.clone(), fg);
            if resp.clicked() && *selected != i {
                *selected = i;
                changed = true;
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            x += widths[i];
        }
        changed
    })
}

/// Bootstrap `.form-select`-lookalike custom dropdown.
fn select_ctl(
    ui: &mut Ui,
    theme: &Theme,
    salt: &str,
    selected: &mut usize,
    options: &[&str],
    w: f32,
) -> bool {
    let _ = salt;
    right_slot(ui, w, ROW_H_SINGLE, |ui, rect| {
        let resp = ui.allocate_rect(rect, Sense::click());
        let p = ui.painter().clone();
        p.rect_filled(rect, Rounding::same(chrome::RADIUS), theme.bg_more_2);
        if resp.has_focus() {
            p.rect_stroke(
                rect,
                Rounding::same(chrome::RADIUS),
                Stroke::new(2.0_f32, theme.fg_more_2),
            );
        }
        let label = options.get(*selected).copied().unwrap_or("");
        p.text(
            Pos2::new(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            chrome::sans(14.0),
            theme.fg,
        );
        let cx = rect.right() - 14.0;
        let cy = rect.center().y;
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx - 4.0, cy - 2.0),
                Pos2::new(cx + 4.0, cy - 2.0),
                Pos2::new(cx, cy + 2.5),
            ],
            theme.fg_more,
            Stroke::NONE,
        ));
        let popup_id = Id::new(("select-popup", salt));
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }
        let mut changed = false;
        egui::popup::popup_below_widget(
            ui,
            popup_id,
            &resp,
            egui::popup::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(rect.width());
                ui.style_mut().spacing.item_spacing.y = 0.0;
                for (i, opt) in options.iter().enumerate() {
                    let icon = if i == *selected { Some("check") } else { None };
                    if crate::app::menu_item(ui, theme, icon, opt, None).clicked() {
                        *selected = i;
                        changed = true;
                        ui.close_menu();
                    }
                }
            },
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        changed
    })
}

/// Multi-line Bootstrap `.form-control` textarea.
fn textarea_ctl(ui: &mut Ui, theme: &Theme, salt: &str, text: &mut String, w: f32, h: f32) -> bool {
    right_slot(ui, w, h, |ui, rect| {
        let p = ui.painter().clone();
        p.rect_filled(rect, Rounding::same(chrome::RADIUS), theme.bg_more_2);
        let inner = rect.shrink2(Vec2::new(10.0, 8.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::LEFT)),
        );
        let resp = child.add(
            egui::TextEdit::multiline(text)
                .id(Id::new(("textarea", salt)))
                .frame(false)
                .font(chrome::mono(12.0))
                .text_color(theme.fg)
                .desired_width(f32::INFINITY)
                .desired_rows(6)
                .margin(egui::Margin::same(0.0)),
        );
        if resp.has_focus() {
            p.rect_stroke(
                rect,
                Rounding::same(chrome::RADIUS),
                Stroke::new(2.0_f32, theme.fg_more_2),
            );
        }
        resp.changed()
    })
}

/// `.nav-tabs`: bold uppercase links with a 2px active underline.
/// Returns the index of a clicked tab.
fn nav_tabs_ctl(
    ui: &mut Ui,
    theme: &Theme,
    salt: &str,
    tabs: &[&str],
    selected: usize,
) -> Option<usize> {
    let f = chrome::sans_bold(14.0);
    let labels: Vec<String> = tabs.iter().map(|t| t.to_uppercase()).collect();
    let widths: Vec<f32> = labels
        .iter()
        .map(|t| chrome::text_width(ui.painter(), t, f.clone()))
        .collect();
    let row_w = ui.available_width();
    let h = 36.0;
    let (row, _) = ui.allocate_exact_size(Vec2::new(row_w, h + 10.0), Sense::hover());
    let mut x = row.left();
    let mut clicked = None;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(widths[i], h));
        let id = ui.id().with(("nav-tab", salt, i));
        let resp = ui.interact(r, id, Sense::click());
        let col = if i == selected {
            theme.fg
        } else if resp.hovered() {
            theme.fg_less
        } else {
            theme.fg_more
        };
        ui.painter().text(
            Pos2::new(r.left(), r.top() + 5.0),
            Align2::LEFT_TOP,
            label,
            f.clone(),
            col,
        );
        if i == selected {
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.left(), r.bottom() - 2.0),
                    Vec2::new(r.width(), 2.0),
                ),
                Rounding::ZERO,
                theme.fg,
            );
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        x += widths[i] + 20.0;
    }
    clicked
}

/// `.input-group` search field: addon with magnifying-glass + form-control.
fn search_field(
    ui: &mut Ui,
    theme: &Theme,
    salt: &str,
    text: &mut String,
    placeholder: &str,
) -> egui::Response {
    let row_w = ui.available_width();
    let h = ROW_H_SINGLE;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, h), Sense::hover());
    let p = ui.painter().clone();
    // Addon part (left) and input part share the bg.
    p.rect_filled(rect, Rounding::same(chrome::RADIUS), theme.bg_more_2);
    let addon_w = 38.0;
    p.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(addon_w, h)),
        Rounding {
            nw: chrome::RADIUS,
            sw: chrome::RADIUS,
            ne: 0.0,
            se: 0.0,
        },
        theme.bg_more_2,
    );
    chrome::paint_icon_at(
        &p,
        ui.ctx(),
        "magnifying-glass",
        Pos2::new(rect.left() + addon_w * 0.5, rect.center().y),
        Vec2::splat(14.0),
        theme.fg_more,
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(rect.left() + addon_w, rect.top()),
            Vec2::new(1.0, h),
        ),
        Rounding::ZERO,
        theme.bg_more,
    );
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + addon_w + 10.0, rect.top()),
        Pos2::new(rect.right() - 10.0, rect.bottom()),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp = child.add(
        egui::TextEdit::singleline(text)
            .id(Id::new(("search", salt)))
            .frame(false)
            .font(chrome::sans(14.0))
            .text_color(theme.fg)
            .hint_text(
                RichText::new(placeholder)
                    .font(chrome::sans(14.0))
                    .color(theme.fg_more_2),
            )
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(0.0, 4.0)),
    );
    if resp.has_focus() {
        p.rect_stroke(
            rect,
            Rounding::same(chrome::RADIUS),
            Stroke::new(2.0_f32, theme.fg_more_2),
        );
    }
    resp
}

/// `.badge.text-bg-*`
#[allow(dead_code)]
fn badge(ui: &mut Ui, theme: &Theme, kind: BtnKind, label: &str) {
    let f = chrome::sans_bold(11.0);
    let tw = chrome::text_width(ui.painter(), label, f.clone());
    let (bg, _, _, fg) = kind_colors(theme, kind);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(tw + 10.0, 19.0), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, f, fg);
}

// ---------------------------------------------------------------------------
// Color scheme preview (colorSchemePreview.component)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Span<'a> {
    text: &'a str,
    fg: Option<usize>,
    bg: Option<usize>,
    bold: bool,
}

fn c_scheme(s: &ColorScheme, idx: usize) -> Color32 {
    let c = if idx == 100 {
        s.foreground
    } else {
        s.colors[idx.min(15)]
    };
    Color32::from_rgb(c.0, c.1, c.2)
}

fn paint_spans(
    painter: &egui::Painter,
    font: &FontId,
    x0: f32,
    y0: f32,
    lh: f32,
    scheme: &ColorScheme,
    spans: &[Span],
) {
    let mut x = x0;
    for sp in spans {
        let col = match sp.fg {
            Some(i) => c_scheme(scheme, i),
            None => Color32::from_rgb(
                scheme.foreground.0,
                scheme.foreground.1,
                scheme.foreground.2,
            ),
        };
        let g = painter.layout_no_wrap(sp.text.to_string(), font.clone(), col);
        let w = g.size().x;
        if let Some(bi) = sp.bg {
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x, y0), Vec2::new(w, lh)),
                Rounding::ZERO,
                c_scheme(scheme, bi),
            );
        }
        let pos = Pos2::new(x, y0 + (lh - g.size().y) * 0.5);
        if sp.bold {
            // Fake bold for the monospace preview (egui has no synthetic bold).
            painter.galley(pos, g.clone(), col);
            painter.galley(Pos2::new(pos.x + 0.6, pos.y), g, col);
        } else {
            painter.galley(pos, g, col);
        }
        x += w;
    }
}

/// Paint the Tabby color scheme preview inside the given rect.
fn paint_scheme_preview(
    painter: &egui::Painter,
    rect: Rect,
    scheme: &ColorScheme,
    font_preview: bool,
    font_size: f32,
) {
    let bg = Color32::from_rgb(
        scheme.background.0,
        scheme.background.1,
        scheme.background.2,
    );
    painter.rect_filled(rect, Rounding::same(4.0), bg);
    let fs = if font_preview { font_size } else { 11.0 };
    let lh = (fs * 1.5).max(12.0);
    let font = chrome::mono(fs);
    let x0 = rect.left() + 10.0;
    let mut y = rect.top() + 5.0;
    macro_rules! line {
        ($spans:expr) => {{
            paint_spans(painter, &font, x0, y, lh, scheme, $spans);
            y += lh;
        }};
    }
    // 1: user@host $ ls + cursor
    line!(&[
        Span {
            text: "john",
            fg: Some(2),
            bg: None,
            bold: false
        },
        Span {
            text: "@",
            fg: Some(6),
            bg: None,
            bold: false
        },
        Span {
            text: "doe-pc",
            fg: Some(4),
            bg: None,
            bold: false
        },
        Span {
            text: " $",
            fg: Some(1),
            bg: None,
            bold: true
        },
        Span {
            text: " ls",
            fg: None,
            bg: None,
            bold: false
        },
    ]);
    // Cursor block after " ls".
    {
        let prefix_w = chrome::text_width(painter, "john@doe-pc $ ls", font.clone());
        let cur = Color32::from_rgb(scheme.cursor.0, scheme.cursor.1, scheme.cursor.2);
        let cw = chrome::text_width(painter, "M", font.clone());
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(x0 + prefix_w, y - lh), Vec2::new(cw, lh)),
            Rounding::ZERO,
            cur,
        );
    }
    line!(&[
        Span {
            text: "-rwxr-xr-x  1 root",
            fg: None,
            bg: None,
            bold: false
        },
        Span {
            text: " Documents",
            fg: Some(3),
            bg: None,
            bold: true
        },
    ]);
    line!(&[
        Span {
            text: "-rwxr-xr-x  1 root ",
            fg: None,
            bg: None,
            bold: false
        },
        Span {
            text: "Downloads",
            fg: Some(0),
            bg: Some(2),
            bold: true
        },
    ]);
    line!(&[
        Span {
            text: "-rwxr-xr-x  1 root ",
            fg: None,
            bg: None,
            bold: false
        },
        Span {
            text: "Pictures",
            fg: Some(0),
            bg: Some(8),
            bold: true
        },
    ]);
    line!(&[
        Span {
            text: "-rwxr-xr-x  1 root",
            fg: None,
            bg: None,
            bold: false
        },
        Span {
            text: " Music",
            fg: Some(12),
            bg: None,
            bold: true
        },
    ]);
    if font_preview {
        line!(&[
            Span {
                text: "-rwxr-xr-x  1 root",
                fg: None,
                bg: None,
                bold: false
            },
            Span {
                text: "  実行可能ファイル",
                fg: Some(2),
                bg: None,
                bold: false
            },
        ]);
        line!(&[
            Span {
                text: "-rwxr-xr-x  1 root",
                fg: None,
                bg: None,
                bold: false
            },
            Span {
                text: " sym",
                fg: Some(6),
                bg: None,
                bold: false
            },
            Span {
                text: "->",
                fg: None,
                bg: None,
                bold: false
            },
            Span {
                text: " link",
                fg: Some(1),
                bg: None,
                bold: false
            },
        ]);
        line!(&[
            Span {
                text: "Icons:",
                fg: None,
                bg: None,
                bold: true
            },
            Span {
                text: " ",
                fg: None,
                bg: None,
                bold: false
            },
            Span {
                text: " Powerline ",
                fg: Some(0),
                bg: Some(1),
                bold: false
            },
        ]);
    }
    let _ = y;
}

fn scheme_preview_height(font_preview: bool, font_size: f32) -> f32 {
    let fs = if font_preview { font_size } else { 11.0 };
    let lh = (fs * 1.5).max(12.0);
    let n = if font_preview { 8.0 } else { 6.0 };
    10.0 + n * lh
}

/// Block-level preview: occupies layout space with a top/left margin.
fn scheme_preview_block(
    ui: &mut Ui,
    scheme: &ColorScheme,
    font_preview: bool,
    font_size: f32,
    ml: f32,
    mt: f32,
) {
    let avail = ui.available_width();
    let h = scheme_preview_height(font_preview, font_size);
    let (outer, _) = ui.allocate_exact_size(Vec2::new(avail, h + mt), Sense::hover());
    let rect = Rect::from_min_size(
        Pos2::new(outer.left() + ml, outer.top() + mt),
        Vec2::new((avail - ml).max(40.0), h),
    );
    paint_scheme_preview(ui.painter(), rect, scheme, font_preview, font_size);
}

// ---------------------------------------------------------------------------
// Application page
// ---------------------------------------------------------------------------

fn link_card(ui: &mut Ui, theme: &Theme, icon: &str, title: &str, sub: &str) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::click());
    let fill = if resp.hovered() {
        theme.bg_less
    } else {
        theme.bg
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(chrome::RADIUS), fill);
    let col = if resp.hovered() {
        theme.fg_less
    } else {
        theme.fg
    };
    chrome::paint_icon_at(
        ui.painter(),
        ui.ctx(),
        icon,
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Vec2::splat(16.0),
        theme.fg,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 46.0, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        chrome::sans(14.0),
        col,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 46.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        sub,
        chrome::sans(12.3),
        muted_col(theme, 0.5),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp
}

fn page_application(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    let row_w = ui.available_width();
    let col_w = ((row_w - 24.0) * 0.5).max(200.0);
    let mut changed = false;
    ui.horizontal_top(|ui| {
        // Left column: logo area + version + update check.
        ui.vertical(|ui| {
            ui.set_width(col_w);
            ui.add_space(16.0);
            let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, 60.0), Sense::hover());
            let logo_rect = Rect::from_min_size(Pos2::new(lr.left(), lr.top()), Vec2::splat(60.0));
            chrome::paint_icon(
                ui.painter(),
                ui.ctx(),
                "tabby-logo",
                logo_rect,
                Color32::WHITE,
            );
            ui.label(
                RichText::new("Tabby")
                    .font(chrome::sans(32.0))
                    .color(Color32::from_rgb(0xa1, 0xc5, 0xe4)),
            );
            ui.label(
                RichText::new(APP_VERSION)
                    .font(chrome::sans(14.0))
                    .color(muted_col(theme, 0.5)),
            );
            ui.add_space(12.0);
            if button_ctl(
                ui,
                theme,
                BtnKind::Secondary,
                Some("arrows-rotate"),
                "Check for updates",
            )
            .clicked()
            {
                app.toast(format!("Tabby RS {APP_VERSION} is up to date"));
            }
        });
        ui.add_space(24.0);
        // Right column: community link cards in a list-group.
        ui.vertical(|ui| {
            ui.set_width(col_w);
            ui.add_space(4.0);
            let (bg_rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 0.0), Sense::hover());
            let _ = bg_rect;
            egui::Frame::none()
                .fill(theme.bg)
                .rounding(Rounding::same(chrome::RADIUS))
                .show(ui, |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if link_card(
                        ui,
                        theme,
                        "bug",
                        "Report a problem",
                        "Generate a pre-filled GitHub issue",
                    )
                    .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs/issues/new",
                        ));
                    }
                    if link_card(ui, theme, "discord", "Community", "On Discord").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs/discussions",
                        ));
                    }
                    if link_card(ui, theme, "github", "GitHub", "Source code").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs",
                        ));
                    }
                    if link_card(ui, theme, "book", "What's new", "Show release notes").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs/releases",
                        ));
                    }
                });
        });
    });
    ui.add_space(24.0);

    heading(ui, theme, "Application settings");
    changed |= form_line(ui, theme, "Language", None, |ui, w| {
        select_ctl(
            ui,
            theme,
            "app-language",
            &mut 0usize,
            &["Automatic"],
            (w * 0.3333).max(160.0),
        )
    });
    changed |= form_line(
        ui,
        theme,
        "Enable analytics",
        Some("We're only tracking your Tabby and OS versions."),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.enable_analytics),
    );
    changed |= form_line(
        ui,
        theme,
        "Automatic Updates",
        Some("Enable automatic installation of updates when they become available."),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.enable_automatic_updates),
    );
    changed |= form_line(ui, theme, "Debugging", None, |ui, _| {
        if button_ctl(ui, theme, BtnKind::Secondary, Some("bug"), "Open DevTools").clicked() {
            app.toast("DevTools are not available in the native build");
        }
        false
    });

    ui.add_space(16.0);
    heading(ui, theme, "Accessibility");
    changed |= form_line(ui, theme, "Enable animations", None, |ui, _| {
        toggle_ctl(ui, theme, &mut app.config.animations)
    });
    changed |= form_line(ui, theme, "Minimum contrast ratio", None, |ui, _| {
        number_field(
            ui,
            theme,
            "app-contrast",
            &mut app.config.terminal.minimum_contrast_ratio,
            120.0,
        )
    });

    if changed {
        app.config_changed();
    }
}

// ---------------------------------------------------------------------------
// Appearance page
// ---------------------------------------------------------------------------

fn page_appearance(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    heading(ui, theme, "Appearance");
    let mut changed = false;

    // Font family + font size (input-group w-75).
    let family_before = app.config.appearance.font_family.clone();
    changed |= form_line(ui, theme, "Font", None, |ui, row_w| {
        let total = (row_w * 0.75).max(260.0);
        let num_w = 96.0;
        let fam_w = (total - num_w).max(120.0);
        let mut c = false;
        // RTL parent: the first allocated widget sits rightmost — font size
        // goes right of the font family field, like the original input-group.
        if number_field(
            ui,
            theme,
            "appearance-size",
            &mut app.config.appearance.font_size,
            num_w,
        ) {
            app.config.appearance.font_size = app.config.appearance.font_size.clamp(6.0, 48.0);
            c = true;
        }
        ui.add_space(4.0);
        let r = text_field(
            ui,
            theme,
            "appearance-font",
            &mut app.config.appearance.font_family,
            fonts::platform_default_family(),
            fam_w,
            "",
        );
        if r.changed() {
            c = true;
        }
        c
    });

    // Two columns: font options (left) + font preview (right).
    let row_w = ui.available_width();
    let col_w = ((row_w - 24.0) * 0.5).max(200.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(col_w);
            changed |= form_line(ui, theme, "Enable font ligatures", None, |ui, _| {
                toggle_ctl(ui, theme, &mut app.config.terminal.ligatures)
            });
            changed |= form_line(ui, theme, "Normal font weight", None, |ui, w| {
                let mut v = app.config.terminal.font_weight as f32;
                if number_field(ui, theme, "appearance-fw", &mut v, (w * 0.33).max(90.0)) {
                    app.config.terminal.font_weight = v.round().clamp(100.0, 900.0) as u16;
                    true
                } else {
                    false
                }
            });
            changed |= form_line(ui, theme, "Bold font weight", None, |ui, w| {
                let mut v = app.config.terminal.font_weight_bold as f32;
                if number_field(ui, theme, "appearance-fwb", &mut v, (w * 0.33).max(90.0)) {
                    app.config.terminal.font_weight_bold = v.round().clamp(100.0, 900.0) as u16;
                    true
                } else {
                    false
                }
            });
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.set_width(col_w);
            let scheme = model::scheme_in_config(&app.config, model::ui_scheme_name(&app.config));
            scheme_preview_block(
                ui,
                &scheme,
                true,
                app.config.appearance.font_size,
                10.0,
                10.0,
            );
            ui.add_space(10.0);
        });
    });

    // Cursor shape (btn-group with █ | ▁).
    changed |= form_line(ui, theme, "Cursor shape", None, |ui, _| {
        let mut sel = match app.config.terminal.cursor.as_str() {
            "beam" => 1usize,
            "underline" => 2,
            _ => 0,
        };
        if btn_group_ctl(ui, theme, &["█", "|", "▁"], &mut sel) {
            app.config.terminal.cursor = ["block", "beam", "underline"][sel].to_string();
            true
        } else {
            false
        }
    });
    changed |= form_line(ui, theme, "Blink cursor", None, |ui, _| {
        toggle_ctl(ui, theme, &mut app.config.terminal.cursor_blink)
    });
    changed |= form_line(ui, theme, "Minimum contrast ratio", None, |ui, w| {
        number_field(
            ui,
            theme,
            "appearance-contrast",
            &mut app.config.terminal.minimum_contrast_ratio,
            (w * 0.33).max(90.0),
        )
    });
    changed |= form_line(
        ui,
        theme,
        "Fallback font",
        Some("A second font family used to display characters missing in the main font"),
        |ui, w| {
            let mut fb = app
                .config
                .terminal
                .fallback_font
                .clone()
                .unwrap_or_default();
            let r = text_field(
                ui,
                theme,
                "appearance-fallback",
                &mut fb,
                "",
                (w * 0.33).max(120.0),
                "",
            );
            if r.changed() {
                app.config.terminal.fallback_font =
                    if fb.trim().is_empty() { None } else { Some(fb) };
                true
            } else {
                false
            }
        },
    );
    changed |= form_line(
        ui,
        theme,
        "Line padding",
        Some("Additional space between lines"),
        |ui, w| {
            number_field(
                ui,
                theme,
                "appearance-linepad",
                &mut app.config.terminal.line_padding,
                (w * 0.33).max(90.0),
            )
        },
    );
    changed |= form_line(ui, theme, "Custom CSS", None, |ui, w| {
        textarea_ctl(
            ui,
            theme,
            "appearance-css",
            &mut app.config.appearance.css,
            (w * 0.3333).max(160.0),
            120.0,
        )
    });
    ui.add_space(24.0);

    if changed {
        app.config_changed();
    }
    if app.config.appearance.font_family != family_before {
        app.fonts_loaded = fonts::install_fonts(&app.ctx, &app.config.appearance.font_family);
    }
}

// ---------------------------------------------------------------------------
// Terminal page
// ---------------------------------------------------------------------------

fn page_terminal(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    let mut changed = false;

    heading(ui, theme, "Rendering");
    changed |= form_line(
        ui,
        theme,
        "Frontend",
        Some("Switches terminal frontend implementation (experimental)"),
        |ui, w| {
            let mut sel = if app.config.terminal.frontend == "xterm" {
                1usize
            } else {
                0usize
            };
            if select_ctl(
                ui,
                theme,
                "term-frontend",
                &mut sel,
                &["xterm (WebGL)", "xterm (DOM)"],
                (w * 0.3333).max(140.0),
            ) {
                app.config.terminal.frontend =
                    if sel == 0 { "xterm-webgl" } else { "xterm" }.to_string();
                true
            } else {
                false
            }
        },
    );
    changed |= form_line(
        ui,
        theme,
        "Scrollback",
        Some("Number of lines kept in the buffer"),
        |ui, w| {
            let mut v = app.config.terminal.scrollback as f32;
            if number_field(ui, theme, "term-scrollback", &mut v, (w * 0.3333).max(90.0)) {
                app.config.terminal.scrollback = v.max(0.0).round() as usize;
                true
            } else {
                false
            }
        },
    );
    changed |= form_line(
        ui,
        theme,
        "Draw bold text in bright colors",
        None,
        |ui, _| {
            toggle_ctl(
                ui,
                theme,
                &mut app.config.terminal.draw_bold_text_in_bright_colors,
            )
        },
    );
    changed |= form_line(
        ui,
        theme,
        "Sixel graphics support (experimental)",
        Some("Display images via Sixel escape sequences"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.sixel),
    );

    ui.add_space(16.0);
    heading(ui, theme, "Keyboard");
    let alt_name = if cfg!(target_os = "macos") {
        "Option"
    } else {
        "Alt"
    };
    changed |= form_line(
        ui,
        theme,
        &format!("Use {alt_name} as the Meta key"),
        Some("Lets the shell handle Meta key instead of OS"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.alt_is_meta),
    );
    changed |= form_line(
        ui,
        theme,
        "Scroll on input",
        Some("Scrolls the terminal to the bottom on user input"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.scroll_on_input),
    );

    ui.add_space(16.0);
    heading(ui, theme, "Mouse");
    let rc_paste = app.config.terminal.right_click == "paste";
    changed |= form_line(
        ui,
        theme,
        "Right click",
        if rc_paste {
            Some("Long-click for context menu")
        } else {
            None
        },
        |ui, w| {
            let modes = ["off", "menu", "paste", "clipboard"];
            let mut sel = modes
                .iter()
                .position(|m| *m == app.config.terminal.right_click)
                .unwrap_or(1);
            if select_ctl(
                ui,
                theme,
                "term-rightclick",
                &mut sel,
                &[
                    "Off",
                    "Context menu",
                    "Paste",
                    "Paste if no selection, else copy",
                ],
                (w * 0.5).max(180.0),
            ) {
                app.config.terminal.right_click = modes[sel].to_string();
                true
            } else {
                false
            }
        },
    );
    changed |= form_line(ui, theme, "Paste on middle-click", None, |ui, _| {
        toggle_ctl(ui, theme, &mut app.config.terminal.paste_on_middle_click)
    });
    changed |= form_line(
        ui,
        theme,
        "Word separators",
        Some("Double-click selection will stop at these characters"),
        |ui, w| {
            let mut buf = app.config.terminal.word_separator.clone();
            let r = text_field(
                ui,
                theme,
                "term-wordsep",
                &mut buf,
                " ()[]{}\"'",
                (w * 0.3333).max(140.0),
                "",
            );
            if r.changed() {
                app.config.terminal.word_separator = buf;
                true
            } else {
                false
            }
        },
    );

    ui.add_space(16.0);
    heading(ui, theme, "Clipboard");
    changed |= form_line(ui, theme, "Copy on select", None, |ui, _| {
        toggle_ctl(ui, theme, &mut app.config.terminal.copy_on_select)
    });
    changed |= form_line(ui, theme, "Copy with formatting", None, |ui, _| {
        toggle_ctl(ui, theme, &mut app.config.terminal.copy_as_html)
    });
    changed |= form_line(
        ui,
        theme,
        "Bracketed paste (requires shell support)",
        Some("Prevents accidental execution of pasted commands"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.bracketed_paste),
    );
    changed |= form_line(
        ui,
        theme,
        "Warn on multi-line paste",
        Some("Show a confirmation box when pasting multiple lines"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.warn_on_multiline_paste),
    );
    changed |= form_line(
        ui,
        theme,
        "Replace line breaks with spaces",
        Some("Flatten pasted text into a single line for terminals that do not support multiline paste"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.replace_newlines_with_spaces_on_paste),
    );
    changed |= form_line(
        ui,
        theme,
        "Trim whitespace and newlines",
        Some("Remove whitespace and newlines around the copied text"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.trim_whitespace_on_paste),
    );

    ui.add_space(16.0);
    heading(ui, theme, "Sound");
    changed |= form_line(ui, theme, "Terminal bell", None, |ui, _| {
        let modes = ["off", "visual", "audible"];
        let mut sel = modes
            .iter()
            .position(|m| *m == app.config.terminal.bell_mode)
            .unwrap_or(0);
        if btn_group_ctl(ui, theme, &["Off", "Visual", "Audible"], &mut sel) {
            app.config.terminal.bell_mode = modes[sel].to_string();
            true
        } else {
            false
        }
    });
    changed |= form_line(
        ui,
        theme,
        "Flash taskbar",
        Some("Flash the taskbar or dock icon when the terminal bell rings and the window is not focused"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.bell_flash_frame),
    );
    changed |= form_line(
        ui,
        theme,
        "Desktop notifications",
        Some("Show notifications sent by programs (OSC 9, 777 and 99) when their terminal is not focused"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.desktop_notifications),
    );

    ui.add_space(16.0);
    heading(ui, theme, "Startup");
    changed |= form_line(
        ui,
        theme,
        "Auto-open a terminal on app start",
        None,
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.auto_open),
    );
    changed |= form_line(
        ui,
        theme,
        "Restore terminal tabs on app start",
        None,
        |ui, _| toggle_ctl(ui, theme, &mut app.config.restore_tabs),
    );

    if changed {
        app.config_changed();
    }
}

// ---------------------------------------------------------------------------
// Profiles & connections page
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ProfileEditState {
    pub index: Option<usize>,
    pub name: String,
    pub kind: ProfileKind,
    pub shell: String,
    pub cwd: String,
    pub host: String,
    pub port: String,
    pub user: String,
    pub identity: String,
    pub color_scheme: String,
    pub font_size: String,
}

impl ProfileEditState {
    fn from_profile(index: Option<usize>, p: &Profile) -> Self {
        ProfileEditState {
            index,
            name: p.name.clone(),
            kind: p.kind,
            shell: p.shell.clone().unwrap_or_default(),
            cwd: p.cwd.clone().unwrap_or_default(),
            host: p.host.clone().unwrap_or_default(),
            port: p.port.map(|p| p.to_string()).unwrap_or_default(),
            user: p.user.clone().unwrap_or_default(),
            identity: p.identity_file.clone().unwrap_or_default(),
            color_scheme: p.color_scheme.clone().unwrap_or_default(),
            font_size: p.font_size.map(|f| f.to_string()).unwrap_or_default(),
        }
    }

    fn to_profile(&self) -> Profile {
        let mut p = match self.kind {
            ProfileKind::Local => Profile::local(self.name.trim()),
            ProfileKind::Ssh => Profile::ssh(
                self.name.trim(),
                self.user.trim(),
                self.host.trim(),
                self.port.trim().parse::<u16>().unwrap_or(22),
            ),
        };
        p.shell = non_empty(&self.shell);
        p.cwd = non_empty(&self.cwd);
        p.host = non_empty(&self.host);
        p.user = non_empty(&self.user);
        p.identity_file = non_empty(&self.identity);
        p.color_scheme = non_empty(&self.color_scheme);
        p.font_size = self.font_size.trim().parse::<f32>().ok();
        if self.kind == ProfileKind::Local {
            p.port = None;
            p.user = None;
            p.identity_file = None;
        }
        p
    }
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn type_label(kind: &ProfileKind) -> (&'static str, BtnKind) {
    match kind {
        ProfileKind::Local => ("Local", BtnKind::Secondary),
        ProfileKind::Ssh => ("SSH", BtnKind::Warning),
    }
}

fn page_profiles(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    heading(ui, theme, "Profiles");
    let tab = app.settings_profile_index;
    if let Some(clicked) = nav_tabs_ctl(ui, theme, "profiles-tabs", &["Profiles", "Advanced"], tab)
    {
        app.settings_profile_index = clicked;
    }
    ui.add_space(2.0);
    if app.settings_profile_index == 0 {
        profiles_list(ui, app, theme);
    } else {
        let mut changed = false;
        changed |= form_line(
            ui,
            theme,
            "Show recent profiles in selector",
            Some("Set to 0 to disable recent profiles"),
            |ui, w| {
                let mut v = app.config.terminal.show_recent_profiles as f32;
                if number_field(ui, theme, "prof-recent", &mut v, (w * 0.3333).max(90.0)) {
                    app.config.terminal.show_recent_profiles = v.max(0.0).round() as u32;
                    true
                } else {
                    false
                }
            },
        );
        changed |= form_line(
            ui,
            theme,
            "Show built-in profiles in selector",
            Some("If disabled, only custom profiles will show up in the profile selector"),
            |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.show_builtin_profiles),
        );
        if changed {
            app.config_changed();
        }
    }
}

fn profiles_list(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    let mut changed = false;
    let profiles = app.config.profiles.clone();
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
    let mut def_sel = profiles
        .iter()
        .position(|p| p.name == app.config.default_profile)
        .unwrap_or(0);
    let row_w = ui.available_width();
    changed |= form_line(ui, theme, "Default profile for new tabs", None, |ui, _| {
        if select_ctl(
            ui,
            theme,
            "default-profile",
            &mut def_sel,
            &names,
            (row_w * 0.5).max(200.0),
        ) {
            app.config.default_profile = profiles[def_sel].name.clone();
            true
        } else {
            false
        }
    });

    // Filter + "New" dropdown (mb-3 row).
    ui.horizontal(|ui| {
        let btn_w =
            30.0 + chrome::text_width(ui.painter(), "New", chrome::sans(14.0)) + 16.0 + 6.0 + 12.0;
        let filter_w = (ui.available_width() - btn_w - 12.0).max(120.0);
        ui.allocate_ui_with_layout(
            Vec2::new(filter_w, ROW_H_SINGLE),
            Layout::left_to_right(Align::Center),
            |ui| {
                search_field(ui, theme, "profile-filter", &mut app.cs_search, "Filter");
            },
        );
        ui.add_space(12.0);
        if button_ctl(ui, theme, BtnKind::Primary, Some("plus"), "New").clicked() {
            // New profile → edit modal (created on save).
            let mut np = Profile::local(format!("Profile {}", profiles.len() + 1));
            np.name = unique_profile_name(&profiles, &np.name);
            app.profile_edit = Some(ProfileEditState::from_profile(None, &np));
        }
    });
    ui.add_space(12.0);

    // Collapse container: bg-less, radius .375rem, padding 8px.
    egui::Frame::none()
        .fill(theme.bg_less)
        .rounding(Rounding::same(6.0))
        .inner_margin(egui::Margin::same(8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            // Group header "Ungrouped".
            let w = ui.available_width();
            let (gr, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
            let p = ui.painter();
            chrome::paint_icon_at(
                p,
                ui.ctx(),
                "folder-open",
                Pos2::new(gr.left() + 4.0 + 8.0, gr.center().y),
                Vec2::splat(16.0),
                theme.fg,
            );
            p.text(
                Pos2::new(gr.left() + 4.0 + 16.0 + 12.0, gr.center().y),
                Align2::LEFT_CENTER,
                "Ungrouped",
                chrome::sans_semi(14.0),
                theme.fg,
            );
            for (idx, prof) in profiles.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
                let fill = if resp.hovered() {
                    theme.bg_less_2
                } else {
                    theme.bg_less
                };
                ui.painter().rect_filled(rect, Rounding::same(4.2), fill);
                let x0 = rect.left() + 24.0 + 4.0;
                let icon = match prof.kind {
                    ProfileKind::Local => "terminal",
                    ProfileKind::Ssh => "globe",
                };
                chrome::paint_icon_at(
                    ui.painter(),
                    ui.ctx(),
                    icon,
                    Pos2::new(x0 + 8.0, rect.center().y),
                    Vec2::splat(15.0),
                    theme.fg,
                );
                let name_x = x0 + 16.0 + 12.0;
                ui.painter().text(
                    Pos2::new(name_x, rect.center().y),
                    Align2::LEFT_CENTER,
                    &prof.name,
                    chrome::sans(14.0),
                    theme.fg,
                );
                let name_w = chrome::text_width(ui.painter(), &prof.name, chrome::sans(14.0));
                // Description (dimmer): summary e.g. "Local · default shell".
                let desc_x = name_x + name_w + 8.0;
                // Right side: badge, then hover-revealed buttons.
                let (tlabel, tkind) = type_label(&prof.kind);
                let badge_w =
                    chrome::text_width(ui.painter(), tlabel, chrome::sans_bold(11.0)) + 10.0;
                let badge_rect = Rect::from_min_size(
                    Pos2::new(rect.right() - 4.0 - badge_w, rect.center().y - 9.5),
                    Vec2::new(badge_w, 19.0),
                );
                {
                    let (bg, _, _, fg) = kind_colors(theme, tkind);
                    ui.painter()
                        .rect_filled(badge_rect, Rounding::same(4.0), bg);
                    ui.painter().text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        tlabel,
                        chrome::sans_bold(11.0),
                        fg,
                    );
                }
                let hovered = resp.hovered();
                let mut right_x = badge_rect.left() - 4.0;
                // "..." dropdown button.
                let ell_rect = Rect::from_center_size(
                    Pos2::new(right_x - 13.0, rect.center().y),
                    Vec2::new(26.0, 26.0),
                );
                right_x = ell_rect.left() - 2.0;
                // Play (launch) button.
                let play_rect = Rect::from_center_size(
                    Pos2::new(right_x - 13.0, rect.center().y),
                    Vec2::new(26.0, 26.0),
                );
                let ell_resp = ui.interact(
                    ell_rect,
                    Id::new(("prof-ell", prof.name.clone(), idx)),
                    Sense::click(),
                );
                let play_resp = ui.interact(
                    play_rect,
                    Id::new(("prof-play", prof.name.clone(), idx)),
                    Sense::click(),
                );
                if hovered || ell_resp.hovered() || play_resp.hovered() {
                    chrome::paint_icon_at(
                        ui.painter(),
                        ui.ctx(),
                        "play",
                        play_rect.center(),
                        Vec2::splat(13.0),
                        theme.link_color,
                    );
                    chrome::paint_icon_at(
                        ui.painter(),
                        ui.ctx(),
                        "ellipsis-vertical",
                        ell_rect.center(),
                        Vec2::splat(13.0),
                        theme.link_color,
                    );
                }
                // Description text clipped between name and buttons.
                let desc_clip = Rect::from_min_max(
                    Pos2::new(desc_x, rect.top()),
                    Pos2::new(right_x - 28.0, rect.bottom()),
                );
                chrome::paint_text_clipped(
                    ui.painter(),
                    &prof.summary(),
                    desc_clip,
                    chrome::sans(13.0),
                    muted_col(theme, 0.5),
                );
                if play_resp.clicked() {
                    app.new_tab(&prof.name);
                }
                let pop_id = Id::new(("prof-menu", prof.name.clone(), idx));
                if ell_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(pop_id));
                }
                egui::popup::popup_below_widget(
                    ui,
                    pop_id,
                    &ell_resp,
                    egui::popup::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(180.0);
                        ui.style_mut().spacing.item_spacing.y = 0.0;
                        if crate::app::menu_item(ui, theme, Some("copy"), "Duplicate", None)
                            .clicked()
                        {
                            let mut dup = prof.clone();
                            dup.name =
                                unique_profile_name(&profiles, &format!("{} (copy)", prof.name));
                            app.config.profiles.push(dup);
                            app.config_changed();
                            ui.close_menu();
                        }
                        if crate::app::menu_item(ui, theme, Some("trash-can"), "Delete", None)
                            .clicked()
                        {
                            if profiles.len() > 1 {
                                app.config.profiles.remove(idx);
                                if app.config.default_profile == prof.name {
                                    app.config.default_profile =
                                        app.config.profiles[0].name.clone();
                                }
                                app.config_changed();
                            } else {
                                app.toast("Cannot delete the only profile");
                            }
                            ui.close_menu();
                        }
                    },
                );
                if resp.clicked() && !play_resp.clicked() && !ell_resp.clicked() {
                    app.profile_edit = Some(ProfileEditState::from_profile(Some(idx), prof));
                }
                if hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
            }
        });

    if changed {
        app.config_changed();
    }
}

fn unique_profile_name(existing: &[Profile], base: &str) -> String {
    if !existing.iter().any(|p| p.name == base) {
        return base.to_string();
    }
    for i in 2..1000 {
        let cand = format!("{base} {i}");
        if !existing.iter().any(|p| p.name == cand) {
            return cand;
        }
    }
    format!("{base} {}", existing.len() + 1)
}

/// Bootstrap-style modal dialog for editing a profile.
fn profile_edit_modal(ctx: &egui::Context, app: &mut TabbyApp, theme: &Theme) {
    if app.profile_edit.is_none() {
        return;
    }
    let screen = ctx.screen_rect();
    // Backdrop.
    egui::Area::new(Id::new("profile-modal-backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(r, Rounding::ZERO, Color32::from_black_alpha(130));
            let _ = resp;
        });

    let mut save = false;
    let mut cancel = false;
    let width = 520.0f32;
    let mut state_opt = app.profile_edit.take();
    let mut app_back = None;
    egui::Area::new(Id::new("profile-modal"))
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(theme.bg_more)
                .rounding(Rounding::same(chrome::RADIUS))
                .stroke(Stroke::new(1.0_f32, theme.bg_more_2))
                .inner_margin(egui::Margin::same(20.0))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let title = if state_opt.as_ref().and_then(|s| s.index).is_some() {
                        "Edit profile"
                    } else {
                        "New profile"
                    };
                    ui.label(
                        RichText::new(title)
                            .font(chrome::sans(21.0))
                            .color(theme.fg),
                    );
                    ui.add_space(6.0);
                    let s = state_opt.as_mut().unwrap();
                    let label = |ui: &mut Ui, text: &str| {
                        ui.label(RichText::new(text).font(chrome::sans(14.0)).color(theme.fg));
                    };
                    label(ui, "Name");
                    modal_field(ui, theme, "pf-name", &mut s.name, "Profile name", false);
                    label(ui, "Type");
                    let mut kind_sel = if s.kind == ProfileKind::Ssh {
                        1usize
                    } else {
                        0usize
                    };
                    ui.horizontal(|ui| {
                        if btn_group_ctl(ui, theme, &["Local", "SSH"], &mut kind_sel) {
                            s.kind = if kind_sel == 0 {
                                ProfileKind::Local
                            } else {
                                ProfileKind::Ssh
                            };
                        }
                    });
                    match s.kind {
                        ProfileKind::Local => {
                            label(ui, "Shell");
                            modal_field(
                                ui,
                                theme,
                                "pf-shell",
                                &mut s.shell,
                                "Default shell",
                                false,
                            );
                            label(ui, "Working directory");
                            modal_field(ui, theme, "pf-cwd", &mut s.cwd, "Home directory", false);
                        }
                        ProfileKind::Ssh => {
                            label(ui, "Host");
                            modal_field(ui, theme, "pf-host", &mut s.host, "example.com", false);
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    label(ui, "User");
                                    modal_field(ui, theme, "pf-user", &mut s.user, "root", false);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    label(ui, "Port");
                                    modal_field(ui, theme, "pf-port", &mut s.port, "22", false);
                                });
                                ui.add_space(12.0);
                                ui.vertical(|ui| {
                                    label(ui, "Identity file");
                                    modal_field(
                                        ui,
                                        theme,
                                        "pf-identity",
                                        &mut s.identity,
                                        "~/.ssh/id_rsa",
                                        false,
                                    );
                                });
                            });
                        }
                    }
                    label(ui, "Color scheme override (optional)");
                    modal_field(
                        ui,
                        theme,
                        "pf-scheme",
                        &mut s.color_scheme,
                        "Tabby Default",
                        false,
                    );
                    label(ui, "Font size override (optional)");
                    modal_field(ui, theme, "pf-fontsize", &mut s.font_size, "", false);

                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button_ctl(ui, theme, BtnKind::Primary, None, "Save").clicked() {
                            save = true;
                        }
                        ui.add_space(8.0);
                        if button_ctl(ui, theme, BtnKind::Secondary, None, "Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
        });

    if save {
        if let Some(s) = state_opt {
            let name = s.name.trim().to_string();
            if name.is_empty() {
                app_back = Some((Some(s), "Profile name cannot be empty".to_string()));
            } else {
                let clash = app
                    .config
                    .profiles
                    .iter()
                    .enumerate()
                    .any(|(i, p)| p.name == name && Some(i) != s.index);
                if clash {
                    app_back = Some((
                        Some(s),
                        format!("A profile named \"{name}\" already exists"),
                    ));
                } else {
                    let prof = s.to_profile();
                    match s.index {
                        Some(i) if i < app.config.profiles.len() => {
                            let old_name = app.config.profiles[i].name.clone();
                            app.config.profiles[i] = prof;
                            if app.config.default_profile == old_name {
                                app.config.default_profile = name.clone();
                            }
                        }
                        _ => app.config.profiles.push(prof),
                    }
                    app.config_changed();
                    app_back = None;
                }
            }
        }
    } else if cancel {
        app_back = None;
    } else {
        app_back = Some((state_opt, String::new()));
    }
    match app_back {
        Some((st, err)) => {
            app.profile_edit = st;
            if !err.is_empty() {
                app.toast(err);
            }
        }
        None => app.profile_edit = None,
    }
}

fn modal_field(
    ui: &mut Ui,
    theme: &Theme,
    salt: &str,
    text: &mut String,
    placeholder: &str,
    _mono: bool,
) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(w, ROW_H_SINGLE),
        Layout::left_to_right(Align::Center),
        |ui| {
            let _ = text_field(ui, theme, salt, text, placeholder, w, "");
        },
    );
    ui.add_space(2.0);
}

// ---------------------------------------------------------------------------
// Color schemes page
// ---------------------------------------------------------------------------

fn page_color_schemes(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    heading(ui, theme, "Color schemes");
    let mut changed = false;

    changed |= form_line(ui, theme, "Switch color scheme", None, |ui, _| {
        let modes = ["auto", "dark", "light"];
        let mut sel = modes
            .iter()
            .position(|m| *m == app.config.appearance.color_scheme_mode)
            .unwrap_or(1);
        if btn_group_ctl(
            ui,
            theme,
            &["From system", "Always dark", "Always light"],
            &mut sel,
        ) {
            app.config.appearance.color_scheme_mode = modes[sel].to_string();
            true
        } else {
            false
        }
    });
    changed |= form_line(
        ui,
        theme,
        "Generate 256-color palette",
        Some("Generate extended 256-color palette from your base 16 colors"),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.palette_generate),
    );
    changed |= form_line(
        ui,
        theme,
        "Harmonious palette",
        Some("Whether to invert generated light theme colors. This helps give the 256-color palette more semantic meaning."),
        |ui, _| toggle_ctl(ui, theme, &mut app.config.terminal.palette_harmonious),
    );

    if let Some(clicked) = nav_tabs_ctl(
        ui,
        theme,
        "cs-tabs",
        &["Dark mode", "Light mode"],
        app.cs_tab_light as usize,
    ) {
        app.cs_tab_light = clicked == 1;
    }
    ui.add_space(6.0);

    // Current scheme for this tab (may be a custom scheme being edited).
    let mut schemes: Vec<ColorScheme> = app.config.custom_color_schemes.clone();
    schemes.extend(builtin_schemes());
    let current_name = if app.cs_tab_light {
        app.config.appearance.light_color_scheme.clone()
    } else {
        app.config.appearance.color_scheme.clone()
    };
    let current = app
        .cs_editing
        .clone()
        .unwrap_or_else(|| model::scheme_in_config(&app.config, &current_name));

    let editing = app.cs_editing.is_some();
    if !editing {
        // .head: "Current color scheme" + name ... Edit (and Delete for custom)
        let is_custom = app
            .config
            .custom_color_schemes
            .iter()
            .any(|s| s.name == current_name);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
        let p = ui.painter().clone();
        let label = "Current color scheme";
        p.text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            label,
            chrome::sans_bold(14.0),
            theme.fg,
        );
        let lw = chrome::text_width(&p, label, chrome::sans_bold(14.0));
        p.text(
            Pos2::new(rect.left() + lw + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            &current.name,
            chrome::sans(14.0),
            theme.fg,
        );
        // Right-aligned buttons via a child RTL ui.
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        if button_ctl(&mut child, theme, BtnKind::Secondary, Some("pen"), "Edit").clicked() {
            let mut copy = current.clone();
            // Editing a stock scheme creates a custom copy (like Tabby).
            if !is_custom {
                let mut base = format!("{} (Custom)", copy.name);
                let all = &app.config.custom_color_schemes;
                let mut n = 2;
                while all.iter().any(|s| s.name == base) {
                    base = format!("{} (Custom {n})", copy.name);
                    n += 1;
                }
                copy.name = base;
            }
            app.cs_editing = Some(copy);
        }
        if is_custom {
            child.add_space(4.0);
            if button_ctl(&mut child, theme, BtnKind::Danger, Some("trash"), "Delete").clicked() {
                app.config
                    .custom_color_schemes
                    .retain(|s| s.name != current_name);
                let fallback = if app.cs_tab_light {
                    "Tabby Default Light"
                } else {
                    "Tabby Default"
                };
                if app.cs_tab_light {
                    app.config.appearance.light_color_scheme = fallback.into();
                } else {
                    app.config.appearance.color_scheme = fallback.into();
                }
                app.config_changed();
            }
        }
    } else {
        // Editing form (Name + color pickers).
        let mut s = app.cs_editing.clone().unwrap();
        let mut picker_changed = false;
        ui.label(
            RichText::new("Name")
                .font(chrome::sans(14.0))
                .color(theme.fg),
        );
        ui.add_space(4.0);
        modal_field(ui, theme, "cs-name", &mut s.name, "Scheme name", false);
        ui.add_space(8.0);
        let items: [(&str, &str, &mut Rgb); 3] = [
            ("FG", "Foreground", &mut s.foreground),
            ("BG", "Background", &mut s.background),
            ("CU", "Cursor color", &mut s.cursor),
        ];
        ui.horizontal_wrapped(|ui| {
            for (title, hint, color) in items {
                let mut rgb = [color.0, color.1, color.2];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    *color = Rgb(rgb[0], rgb[1], rgb[2]);
                    picker_changed = true;
                }
                ui.label(
                    RichText::new(title)
                        .font(chrome::sans_bold(12.0))
                        .color(theme.fg),
                )
                .on_hover_text(hint);
                ui.add_space(8.0);
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for idx in 0..16 {
                let mut rgb = [s.colors[idx].0, s.colors[idx].1, s.colors[idx].2];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    s.colors[idx] = Rgb(rgb[0], rgb[1], rgb[2]);
                    picker_changed = true;
                }
                ui.label(
                    RichText::new(idx.to_string())
                        .font(chrome::sans_bold(11.0))
                        .color(muted_col(theme, 0.6)),
                )
                .on_hover_text(format!("ANSI color {idx}"));
            }
        });
        ui.add_space(8.0);
        let mut save = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if button_ctl(ui, theme, BtnKind::Primary, Some("check"), "Save").clicked() {
                save = true;
            }
            ui.add_space(6.0);
            if button_ctl(ui, theme, BtnKind::Secondary, Some("xmark"), "Cancel").clicked() {
                cancel = true;
            }
        });
        if save {
            let name = s.name.trim().to_string();
            if name.is_empty() {
                app.toast("Color scheme name cannot be empty");
                app.cs_editing = Some(s);
            } else {
                s.name = name.clone();
                if let Some(existing) = app
                    .config
                    .custom_color_schemes
                    .iter_mut()
                    .find(|c| c.name == name)
                {
                    *existing = s;
                } else {
                    app.config.custom_color_schemes.push(s);
                }
                if app.cs_tab_light {
                    app.config.appearance.light_color_scheme = name;
                } else {
                    app.config.appearance.color_scheme = name;
                }
                app.cs_editing = None;
                app.config_changed();
            }
        } else if cancel {
            app.cs_editing = None;
        } else if picker_changed {
            app.cs_editing = Some(s);
        } else {
            app.cs_editing = Some(s);
        }
        // Preview of the scheme being edited.
        let editing_s = app.cs_editing.clone().unwrap_or(current.clone());
        scheme_preview_block(
            ui,
            &editing_s,
            false,
            app.config.appearance.font_size,
            10.0,
            10.0,
        );
    }

    if !editing {
        scheme_preview_block(
            ui,
            &current,
            false,
            app.config.appearance.font_size,
            10.0,
            10.0,
        );
    }
    ui.add_space(6.0);
    hr_line(ui, theme);

    // Search field.
    search_field(
        ui,
        theme,
        "cs-search",
        &mut app.cs_search,
        "Search color schemes",
    );
    ui.add_space(12.0);

    // List group (list-group-light): every item shows name, swatches & preview.
    let filter = app.cs_search.to_lowercase();
    let list: Vec<ColorScheme> = schemes
        .iter()
        .filter(|s| filter.is_empty() || s.name.to_lowercase().contains(&filter))
        .cloned()
        .collect();
    let mut clicked_name: Option<String> = None;
    egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .rounding(Rounding::same(chrome::RADIUS))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for scheme in &list {
                let selected = scheme.name == current.name;
                let is_custom = app
                    .config
                    .custom_color_schemes
                    .iter()
                    .any(|c| c.name == scheme.name);
                let rows = scheme_preview_height(false, 11.0) + 10.0;
                let item_h = 11.2 + 24.0 + rows + 11.2;
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, item_h), Sense::click());
                let fill = if selected {
                    theme.list_active_bg
                } else if resp.hovered() {
                    theme.bg_less
                } else {
                    Color32::TRANSPARENT
                };
                if fill != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, Rounding::ZERO, fill);
                }
                let fg = if selected {
                    theme.list_active_fg
                } else {
                    theme.fg
                };
                let mut x = rect.left() + 14.0;
                if selected {
                    chrome::paint_icon_at(
                        ui.painter(),
                        ui.ctx(),
                        "check",
                        Pos2::new(x + 7.5, rect.top() + 11.2 + 12.0),
                        Vec2::splat(15.0),
                        fg,
                    );
                }
                x += 15.0 + 8.0;
                ui.painter().text(
                    Pos2::new(x, rect.top() + 11.2 + 12.0),
                    Align2::LEFT_CENTER,
                    &scheme.name,
                    chrome::sans(14.0),
                    fg,
                );
                if is_custom {
                    let nw = chrome::text_width(ui.painter(), &scheme.name, chrome::sans(14.0));
                    let bx = x + nw + 8.0;
                    let f = chrome::sans_bold(11.0);
                    let tw = chrome::text_width(ui.painter(), "Custom", f.clone());
                    let br = Rect::from_min_size(
                        Pos2::new(bx, rect.top() + 11.2 + 12.0 - 9.5),
                        Vec2::new(tw + 10.0, 19.0),
                    );
                    ui.painter()
                        .rect_filled(br, Rounding::same(4.0), theme.info);
                    ui.painter().text(
                        br.center(),
                        Align2::CENTER_CENTER,
                        "Custom",
                        f,
                        theme.info_fg,
                    );
                }
                // Swatches: 2 rows × 8 circles, 10px diameter, 3px spacing.
                let grid_w = 8.0 * 13.0 - 3.0;
                let gx = rect.right() - 14.0 - grid_w;
                let gy = rect.top() + 11.2 + 1.0;
                for i in 0..16 {
                    let col_i = i % 8;
                    let row_i = i / 8;
                    let c = c_scheme(scheme, i);
                    ui.painter().circle_filled(
                        Pos2::new(
                            gx + col_i as f32 * 13.0 + 5.0,
                            gy + row_i as f32 * 13.0 + 5.0,
                        ),
                        5.0,
                        c,
                    );
                }
                // Preview (margin-left 14px, margin-top 10px).
                let prev_rect = Rect::from_min_size(
                    Pos2::new(rect.left() + 14.0, rect.top() + 11.2 + 24.0 + 10.0),
                    Vec2::new(w - 14.0 - 24.0, scheme_preview_height(false, 11.0)),
                );
                paint_scheme_preview(ui.painter(), prev_rect, scheme, false, 11.0);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    clicked_name = Some(scheme.name.clone());
                }
            }
        });
    ui.add_space(16.0);

    if let Some(name) = clicked_name {
        if app.cs_tab_light {
            if app.config.appearance.light_color_scheme != name {
                app.config.appearance.light_color_scheme = name;
                changed = true;
            }
        } else if app.config.appearance.color_scheme != name {
            app.config.appearance.color_scheme = name;
            changed = true;
        }
        app.cs_editing = None;
    }
    if changed {
        app.config_changed();
    }
}

// ---------------------------------------------------------------------------
// Hotkeys page
// ---------------------------------------------------------------------------

fn hotkey_rows() -> Vec<(&'static str, Vec<Vec<&'static str>>)> {
    let modkey = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    };
    vec![
        ("New tab", vec![vec![modkey, "Shift", "T"]]),
        ("Close tab", vec![vec![modkey, "Shift", "W"]]),
        ("Close pane", vec![vec![modkey, "Shift", "Q"]]),
        ("Next tab", vec![vec![modkey, "Tab"]]),
        ("Previous tab", vec![vec![modkey, "Shift", "Tab"]]),
        ("Switch to tab 1", vec![vec!["Alt", "1"]]),
        ("Switch to tab 2", vec![vec!["Alt", "2"]]),
        ("Switch to tab 3", vec![vec!["Alt", "3"]]),
        ("Split pane right", vec![vec![modkey, "Shift", "D"]]),
        ("Split pane down", vec![vec![modkey, "Shift", "E"]]),
        ("Focus pane left", vec![vec!["Alt", "←"]]),
        ("Focus pane right", vec![vec!["Alt", "→"]]),
        ("Focus pane up", vec![vec!["Alt", "↑"]]),
        ("Focus pane down", vec![vec!["Alt", "↓"]]),
        ("Find in terminal", vec![vec![modkey, "Shift", "F"]]),
        ("Command palette", vec![vec![modkey, "Shift", "P"]]),
        ("Settings", vec![vec![modkey, ","]]),
        ("Zoom in", vec![vec![modkey, "="]]),
        ("Zoom out", vec![vec![modkey, "-"]]),
        ("Reset zoom", vec![vec![modkey, "0"]]),
        ("Copy selection", vec![vec![modkey, "Shift", "C"]]),
        ("Paste", vec![vec![modkey, "Shift", "V"]]),
    ]
}

fn paint_hotkey_item(ui: &mut Ui, theme: &Theme, hotkey: &[&str], x: f32, cy: f32) -> f32 {
    // multi-hotkey-input .item: bg-more, 1px border primary, radius 3px.
    let h = 25.0;
    let f = chrome::sans(13.0);
    let mut strokes_w = 0.0;
    let mut widths = Vec::new();
    for k in hotkey {
        let w = chrome::text_width(ui.painter(), k, f.clone()) + 12.0;
        widths.push(w);
        strokes_w += w;
    }
    let item_w = strokes_w + 22.0;
    let rect = Rect::from_min_size(Pos2::new(x, cy - h * 0.5), Vec2::new(item_w, h));
    ui.painter()
        .rect_filled(rect, Rounding::same(3.0), theme.bg_more);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, theme.primary),
    );
    let mut kx = rect.left();
    for (i, k) in hotkey.iter().enumerate() {
        let inner = Rect::from_min_size(Pos2::new(kx, rect.top()), Vec2::new(widths[i], h));
        ui.painter().text(
            inner.center(),
            Align2::CENTER_CENTER,
            *k,
            f.clone(),
            theme.fg,
        );
        kx += widths[i];
        if i + 1 < hotkey.len() {
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(kx, rect.top() + 3.0), Vec2::new(1.0, h - 6.0)),
                Rounding::ZERO,
                theme.body_bg,
            );
        }
    }
    ui.painter().text(
        Pos2::new(rect.right() - 11.0, cy),
        Align2::CENTER_CENTER,
        "×",
        chrome::sans(15.0),
        theme.fg,
    );
    item_w + 5.0
}

fn page_hotkeys(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    heading(ui, theme, "Hotkeys");
    search_field(
        ui,
        theme,
        "hotkey-filter",
        &mut app.cs_search,
        "Search hotkeys",
    );
    ui.add_space(16.0);
    let filter = app.cs_search.to_lowercase();
    let rows = hotkey_rows();
    let w = ui.available_width();
    let col_left = w * (2.0 / 3.0);
    for (name, combos) in rows {
        if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
            continue;
        }
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
        ui.painter().text(
            Pos2::new(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            name,
            chrome::sans(14.0),
            theme.fg,
        );
        let mut x = rect.left() + col_left;
        for combo in &combos {
            x += paint_hotkey_item(ui, theme, combo, x, rect.center().y);
        }
    }
}

// ---------------------------------------------------------------------------
// About page (native-build specific)
// ---------------------------------------------------------------------------

fn page_about(ui: &mut Ui, app: &mut TabbyApp, theme: &Theme) {
    heading(ui, theme, "About");
    let row_w = ui.available_width();
    let col_w = ((row_w - 24.0) * 0.5).max(200.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(col_w);
            ui.add_space(16.0);
            let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, 60.0), Sense::hover());
            let logo_rect = Rect::from_min_size(Pos2::new(lr.left(), lr.top()), Vec2::splat(60.0));
            chrome::paint_icon(
                ui.painter(),
                ui.ctx(),
                "tabby-logo",
                logo_rect,
                Color32::WHITE,
            );
            ui.label(
                RichText::new("Tabby")
                    .font(chrome::sans(32.0))
                    .color(Color32::from_rgb(0xa1, 0xc5, 0xe4)),
            );
            ui.label(
                RichText::new(format!("Version {APP_VERSION} — native Rust build"))
                    .font(chrome::sans(14.0))
                    .color(muted_col(theme, 0.5)),
            );
            ui.add_space(12.0);
            if button_ctl(
                ui,
                theme,
                BtnKind::Primary,
                Some("github"),
                "Open GitHub repository",
            )
            .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(
                    "https://github.com/alone8199/tabby-rs",
                ));
            }
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.set_width(col_w);
            ui.add_space(4.0);
            egui::Frame::none()
                .fill(theme.bg)
                .rounding(Rounding::same(chrome::RADIUS))
                .show(ui, |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if link_card(
                        ui,
                        theme,
                        "bug",
                        "Report a problem",
                        "Generate a pre-filled GitHub issue",
                    )
                    .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs/issues/new",
                        ));
                    }
                    if link_card(ui, theme, "book", "What's new", "Show release notes").clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                            "https://github.com/alone8199/tabby-rs/releases",
                        ));
                    }
                });
        });
    });
    ui.add_space(24.0);
    heading(ui, theme, "Application settings");
    let changed = form_line(ui, theme, "Minimum contrast ratio", None, |ui, _| {
        number_field(
            ui,
            theme,
            "about-contrast",
            &mut app.config.terminal.minimum_contrast_ratio,
            120.0,
        )
    });
    if changed {
        app.config_changed();
    }
}
