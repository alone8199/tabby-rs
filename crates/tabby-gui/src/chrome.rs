#![allow(dead_code)]
//! Visual style of the app chrome — modeled after Tabby's dark UI.

use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};

pub const CHROME_BG: Color32 = Color32::from_rgb(0x1b, 0x1e, 0x26);
pub const CHROME_BG_DARK: Color32 = Color32::from_rgb(0x17, 0x19, 0x1f);
pub const TAB_INACTIVE: Color32 = Color32::from_rgb(0x22, 0x26, 0x31);
pub const TAB_HOVER: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x3c);
pub const TAB_ACTIVE: Color32 = Color32::from_rgb(0x30, 0x37, 0x47);
pub const PANEL_BG: Color32 = Color32::from_rgb(0x20, 0x24, 0x2e);
pub const SIDEBAR_BG: Color32 = Color32::from_rgb(0x1b, 0x1e, 0x26);
pub const INPUT_BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1d);
pub const BORDER: Color32 = Color32::from_rgb(0x2e, 0x34, 0x42);
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe8, 0xef);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x8a, 0x93, 0xa5);
pub const ACCENT: Color32 = Color32::from_rgb(0x4c, 0x8b, 0xf5);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x5d, 0xa9, 0xf6);
pub const DANGER: Color32 = Color32::from_rgb(0xff, 0x61, 0x5a);
pub const SUCCESS: Color32 = Color32::from_rgb(0xb1, 0xe9, 0x69);
pub const WARNING: Color32 = Color32::from_rgb(0xeb, 0xd9, 0x9c);
pub const HOVER_OVERLAY: Color32 = Color32::from_rgba_premultiplied(0x30, 0x34, 0x2b, 0x2b);

pub const TAB_BAR_HEIGHT: f32 = 40.0;
pub const TAB_HEIGHT: f32 = 32.0;

/// Tabby-like accent colors used for tab icons.
pub const TAB_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xff, 0x61, 0x5a),
    Color32::from_rgb(0x5d, 0xa9, 0xf6),
    Color32::from_rgb(0xb1, 0xe9, 0x69),
    Color32::from_rgb(0xe8, 0x6a, 0xff),
    Color32::from_rgb(0xeb, 0xd9, 0x9c),
    Color32::from_rgb(0x82, 0xff, 0xf7),
    Color32::from_rgb(0xf5, 0x8c, 0x80),
    Color32::from_rgb(0xa5, 0xc7, 0xff),
];

/// Apply the dark chrome visuals to the egui context.
pub fn apply_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = PANEL_BG;
    visuals.window_fill = PANEL_BG;
    visuals.extreme_bg_color = INPUT_BG;
    visuals.faint_bg_color = Color32::from_rgb(0x26, 0x2b, 0x37);
    visuals.widgets.noninteractive.bg_fill = PANEL_BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x2a, 0x2f, 0x3c);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2a, 0x2f, 0x3c);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x36, 0x3d, 0x4d);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x36, 0x3d, 0x4d);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0x3f, 0x48, 0x5c);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0x3f, 0x48, 0x5c);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.selection.bg_fill = Color32::from_rgb(0x2f, 0x4a, 0x7a);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_SOFT);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_rounding = Rounding::same(8.0);
    visuals.menu_rounding = Rounding::same(6.0);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(10.0);
    style.interaction.selectable_labels = false;
    ctx.set_style(style);
}

/// Paint a simple line icon centered in `rect`.
#[derive(Clone, Copy)]
pub enum Icon {
    Menu,
    Plus,
    Close,
    Search,
    Gear,
    SplitHorizontal,
    SplitVertical,
    ChevronDown,
    Terminal,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.11).clamp(1.2, 2.0), color);
    match icon {
        Icon::Menu => {
            let w = s * 0.34;
            for i in -1..=1 {
                let y = c.y + i as f32 * s * 0.18;
                painter.line_segment([Pos2::new(c.x - w, y), Pos2::new(c.x + w, y)], stroke);
            }
        }
        Icon::Plus => {
            let w = s * 0.30;
            painter.line_segment([Pos2::new(c.x - w, c.y), Pos2::new(c.x + w, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - w), Pos2::new(c.x, c.y + w)], stroke);
        }
        Icon::Close => {
            let w = s * 0.26;
            painter.line_segment(
                [Pos2::new(c.x - w, c.y - w), Pos2::new(c.x + w, c.y + w)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(c.x + w, c.y - w), Pos2::new(c.x - w, c.y + w)],
                stroke,
            );
        }
        Icon::Search => {
            let r = s * 0.24;
            let cc = Pos2::new(c.x - s * 0.06, c.y - s * 0.06);
            painter.circle_stroke(cc, r, stroke);
            painter.line_segment(
                [
                    Pos2::new(cc.x + r * 0.75, cc.y + r * 0.75),
                    Pos2::new(c.x + s * 0.30, c.y + s * 0.30),
                ],
                stroke,
            );
        }
        Icon::Gear => {
            let outer = s * 0.28;
            let inner = s * 0.12;
            painter.circle_stroke(c, inner, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + dir * outer * 0.82, c + dir * outer * 1.25], stroke);
            }
            painter.circle_stroke(c, outer * 0.82, Stroke::new(stroke.width * 0.8, color));
        }
        Icon::SplitHorizontal => {
            // Rect divided by a vertical line (panes side by side).
            let r = Rect::from_center_size(c, Vec2::new(s * 0.62, s * 0.52));
            painter.rect_stroke(r, Rounding::same(2.0), stroke);
            painter.line_segment([Pos2::new(c.x, r.min.y), Pos2::new(c.x, r.max.y)], stroke);
        }
        Icon::SplitVertical => {
            let r = Rect::from_center_size(c, Vec2::new(s * 0.52, s * 0.62));
            painter.rect_stroke(r, Rounding::same(2.0), stroke);
            painter.line_segment([Pos2::new(r.min.x, c.y), Pos2::new(r.max.x, c.y)], stroke);
        }
        Icon::ChevronDown => {
            let w = s * 0.22;
            let p = [
                Pos2::new(c.x - w, c.y - w * 0.5),
                Pos2::new(c.x, c.y + w * 0.5),
                Pos2::new(c.x + w, c.y - w * 0.5),
            ];
            painter.line_segment([p[0], p[1]], stroke);
            painter.line_segment([p[1], p[2]], stroke);
        }
        Icon::Terminal => {
            let r = Rect::from_center_size(c, Vec2::new(s * 0.62, s * 0.52));
            painter.rect_stroke(r, Rounding::same(2.5), stroke);
            let p1 = Pos2::new(c.x - s * 0.17, c.y - s * 0.08);
            let p2 = Pos2::new(c.x - s * 0.06, c.y + s * 0.02);
            let p3 = Pos2::new(c.x - s * 0.17, c.y + s * 0.12);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.02, c.y + s * 0.12),
                    Pos2::new(c.x + s * 0.17, c.y + s * 0.12),
                ],
                stroke,
            );
        }
    }
}

/// A frameless hoverable icon button. Returns the response.
pub fn icon_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    size: f32,
    icon: Icon,
    tooltip: &str,
    active: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let resp = resp.on_hover_text(tooltip);
    let hovered = resp.hovered();
    if hovered || active {
        let bg = if active {
            Color32::from_rgb(0x2f, 0x36, 0x46)
        } else {
            Color32::from_rgb(0x2a, 0x2f, 0x3b)
        };
        ui.painter()
            .rect_filled(rect.shrink(2.0), Rounding::same(6.0), bg);
    }
    let color = if hovered || active { TEXT } else { TEXT_MUTED };
    paint_icon(ui.painter(), rect.shrink(size * 0.27), icon, color);
    let _ = id;
    resp
}

/// Draw a rounded card background (used by toasts / overlays).
pub fn card_frame(fill: Color32) -> egui::Frame {
    egui::Frame::none()
        .fill(fill)
        .rounding(Rounding::same(8.0))
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
}
