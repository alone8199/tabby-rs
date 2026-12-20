#![allow(dead_code)]
//! Visual system replicating the original Tabby UI (Eugeny/tabby):
//!
//! * Theme variables are derived from the active terminal color scheme with the
//!   exact formulas of `themes.service.ts` (`more()`/`less()`/`mix()` + WCAG
//!   contrast correction), so the chrome colors match Tabby's "Follow the color
//!   scheme" theme pixel for pixel.
//! * Icons are the original SVG files (tabby-core / tabby-settings /
//!   tabby-terminal / FontAwesome) rasterized to small embedded RGBA bitmaps.
//! * Typography uses the fonts Tabby bundles: Source Sans Pro (UI) and
//!   Source Code Pro (monospace fallback).

use std::collections::HashMap;

use eframe::egui::{
    self, Color32, ColorImage, FontFamily, FontId, Pos2, Rect, Rounding, Stroke, TextureHandle,
    TextureOptions, Vec2,
};
use tabby_core::{ColorScheme, Rgb};

/// Logical height of the tab bar (`$tabs-height: 38px` * spaciness 1).
pub const TAB_BAR_HEIGHT: f32 = 38.0;
/// Base UI font size (html font-size: 14px).
pub const UI_FONT_SIZE: f32 = 14.0;
/// Bootstrap border radius (.4rem at 14px root).
pub const RADIUS: f32 = 5.6;
/// Bootstrap input/button padding.
pub const BTN_PAD_Y: f32 = 4.2;
pub const BTN_PAD_X: f32 = 12.6;

// ---------------------------------------------------------------------------
// Color math (mirrors the npm `color` package used by Tabby's ThemesService)
// ---------------------------------------------------------------------------

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb_luminance(c: Rgb) -> f32 {
    0.2126 * srgb_to_linear(c.0 as f32 / 255.0)
        + 0.7152 * srgb_to_linear(c.1 as f32 / 255.0)
        + 0.0722 * srgb_to_linear(c.2 as f32 / 255.0)
}

/// WCAG contrast ratio between two colors.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (l1, l2) = {
        let x = rgb_luminance(a);
        let y = rgb_luminance(b);
        if x > y {
            (x, y)
        } else {
            (y, x)
        }
    };
    (l1 + 0.05) / (l2 + 0.05)
}

fn rgb_to_hsl(c: Rgb) -> (f32, f32, f32) {
    let r = c.0 as f32 / 255.0;
    let g = c.1 as f32 / 255.0;
    let b = c.2 as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d.abs() < 1e-9 {
        return (0.0, 0.0, l * 100.0);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    (h * 360.0, s * 100.0, l * 100.0)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Rgb {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    let s = (s / 100.0).clamp(0.0, 1.0);
    let l = (l / 100.0).clamp(0.0, 1.0);
    if s.abs() < 1e-9 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return Rgb(v, v, v);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let f = |t: f32| -> f32 {
        let t = if t < 0.0 {
            t + 1.0
        } else if t > 1.0 {
            t - 1.0
        } else {
            t
        };
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let to_u8 = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb(
        to_u8(f(h + 1.0 / 3.0)),
        to_u8(f(h)),
        to_u8(f(h - 1.0 / 3.0)),
    )
}

/// `color.darken(ratio)`: HSL lightness *= (1 - ratio).
fn darken(c: Rgb, ratio: f32) -> Rgb {
    let (h, s, l) = rgb_to_hsl(c);
    hsl_to_rgb(h, s, (l - l * ratio).max(0.0))
}

/// `color.lighten(ratio)`: HSL lightness += l * ratio (multiplicative, the
/// same as `darken(-ratio)` in the npm `color` package).
fn lighten(c: Rgb, ratio: f32) -> Rgb {
    let (h, s, l) = rgb_to_hsl(c);
    hsl_to_rgb(h, s, (l + l * ratio).min(100.0))
}

/// Linear RGB mix: fraction `w` (0..1) of `b` mixed into `a`.
fn mix(a: Rgb, b: Rgb, w: f32) -> Rgb {
    let f = |x: u8, y: u8| -> u8 {
        (x as f32 * (1.0 - w) + y as f32 * w)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgb(f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// `ThemesService.increaseContrast`
fn increase_contrast(color: Rgb, against: Rgb, target: f32, step: f32) -> Rgb {
    let (h, s, mut l) = rgb_to_hsl(color);
    l = l.max(0.01);
    let mut cur = hsl_to_rgb(h, s, l);
    while contrast(cur, against) < target {
        let next = l * step;
        if step > 1.0 && next >= 99.0 {
            l = 99.0;
            cur = hsl_to_rgb(h, s, l);
            break;
        }
        if step < 1.0 && next <= 1.0 {
            l = 1.0;
            cur = hsl_to_rgb(h, s, l);
            break;
        }
        l = next;
        cur = hsl_to_rgb(h, s, l);
    }
    cur
}

/// `ensureContrast` operating on an HSL color (keeps hue/saturation when
/// raising lightness, which is how original light-theme text colors get
/// their tint).
fn increase_contrast_hsl(c0: Hsl, against: Rgb, target: f32, step: f32) -> Rgb {
    let mut l = c0.l.max(0.01);
    let mut cur = hsl_to_rgb(c0.h, c0.s, l);
    while contrast(cur, against) < target {
        let ok = if step < 1.0 { l > 1.0 } else { l < 99.0 };
        if !ok {
            break;
        }
        l = (l * step).clamp(0.0, 100.0);
        cur = hsl_to_rgb(c0.h, c0.s, l);
    }
    cur
}

fn ensure_contrast_hsl(c: Hsl, against: Rgb, target: f32) -> Rgb {
    let a = increase_contrast_hsl(c, against, target, 1.1);
    let b = increase_contrast_hsl(c, against, target, 0.9);
    if contrast(a, against) > contrast(b, against) {
        a
    } else {
        b
    }
}

fn ensure_contrast(color: Rgb, against: Rgb, target: f32) -> Rgb {
    let a = increase_contrast(color, against, target, 1.1);
    let b = increase_contrast(color, against, target, 0.9);
    if contrast(a, against) > contrast(b, against) {
        a
    } else {
        b
    }
}

pub fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

/// Hex helper for theme constants / tests.
pub fn hex(s: &str) -> Rgb {
    Rgb::from_hex(s).unwrap_or(Rgb(0, 0, 0))
}

// ---------------------------------------------------------------------------
// Theme
// ---------------------------------------------------------------------------

/// All CSS custom properties Tabby derives from the active color scheme.
#[derive(Clone, Debug)]
pub struct Theme {
    pub is_dark: bool,
    pub bg: Color32,
    pub bg_more: Color32,
    pub bg_more_2: Color32,
    pub bg_less: Color32,
    pub bg_less_2: Color32,
    pub fg: Color32,
    pub fg_more: Color32,
    pub fg_more_2: Color32,
    pub fg_less: Color32,
    pub fg_less_2: Color32,
    pub body_color: Color32,
    pub body_bg: Color32,
    pub primary: Color32,
    pub primary_less: Color32,
    pub primary_less_2: Color32,
    pub primary_fg: Color32,
    pub primary_more: Color32,
    pub primary_active_bg: Color32,
    pub primary_active_fg: Color32,
    pub secondary: Color32,
    pub secondary_less: Color32,
    pub secondary_less_2: Color32,
    pub secondary_fg: Color32,
    pub secondary_active_bg: Color32,
    pub secondary_active_fg: Color32,
    pub tertiary: Color32,
    pub tertiary_fg: Color32,
    pub danger: Color32,
    pub danger_less: Color32,
    pub danger_fg: Color32,
    pub danger_more: Color32,
    pub warning: Color32,
    pub warning_fg: Color32,
    pub warning_less: Color32,
    pub warning_more: Color32,
    pub success: Color32,
    pub success_fg: Color32,
    pub info: Color32,
    pub info_fg: Color32,
    pub info_more: Color32,
    pub info_less: Color32,
    pub info_active_bg: Color32,
    pub info_active_fg: Color32,
    pub dark: Color32,
    pub dark_less: Color32,
    pub dark_fg: Color32,
    pub light: Color32,
    pub light_less: Color32,
    pub light_fg: Color32,
    pub link: Color32,
    pub link_fg: Color32,
    /// `--bs-light` (used for the active tab's top indicator).
    pub bs_light: Color32,
    /// `--bs-primary-bg` / `--bs-primary-color` (active list-group item).
    pub list_active_bg: Color32,
    pub list_active_fg: Color32,
    /// Switch knob color (`--bs-form-switch-bg`).
    pub switch_knob: Color32,
    /// Bootstrap link color (`$link-color: $gray-400`).
    pub link_color: Color32,
}

/// HSL color mirroring the npm `color` object Tabby's ThemesService uses.
/// Values are kept as floats; `.q()` reproduces `Color.string()`, which
/// serializes to `hsl(h, s%, l%)` rounded to one decimal place — the lossy
/// round-trip the original theme variables all go through.
#[derive(Clone, Copy, Debug)]
struct Hsl {
    h: f32,
    s: f32,
    l: f32,
}

fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

impl Hsl {
    fn from_rgb(c: Rgb) -> Hsl {
        let (h, s, l) = rgb_to_hsl(c);
        Hsl { h, s, l }
    }
    /// `Color(c).string()` → parse → the 1-decimal quantized HSL.
    fn q(self) -> Hsl {
        Hsl {
            h: round1(self.h),
            s: round1(self.s),
            l: round1(self.l),
        }
    }
    fn rgb(self) -> Rgb {
        hsl_to_rgb(self.h, self.s, self.l)
    }
    fn darken(self, ratio: f32) -> Hsl {
        Hsl {
            l: (self.l - self.l * ratio).max(0.0),
            ..self
        }
    }
    fn lighten(self, ratio: f32) -> Hsl {
        Hsl {
            l: (self.l + self.l * ratio).min(100.0),
            ..self
        }
    }
}

impl Theme {
    pub fn from_scheme(scheme: &ColorScheme, min_contrast: f32) -> Theme {
        let is_dark = rgb_luminance(scheme.background) < rgb_luminance(scheme.foreground);
        let more = |c: Hsl, f: f32| if is_dark { c.darken(f) } else { c.lighten(f) };
        let less = |c: Hsl, f: f32| if is_dark { c.lighten(f) } else { c.darken(f) };
        let target = if min_contrast.is_finite() {
            min_contrast.clamp(1.0, 21.0)
        } else {
            4.0
        };
        let bg_h = Hsl::from_rgb(scheme.background);
        let fg_h = Hsl::from_rgb(scheme.foreground);
        let bg_more_h = more(bg_h, 0.25).q();
        let bg_more_2_h = more(bg_more_h, 0.25).q();
        let bg_less = mix(scheme.background, scheme.foreground, 0.04);
        let bg_less_2 = mix(scheme.background, scheme.foreground, 0.08);
        let fg_more_2_h = more(fg_h, 0.5).q();
        let fg_more_h = more(fg_h, 0.25).q();
        let fg_less_h = less(fg_h, 0.25).q();
        let fg_less_2_h = less(fg_h, 0.5).q();
        let mut fg_more_2 = fg_more_2_h.rgb();
        let mut fg_more = fg_more_h.rgb();
        let mut fg_less = fg_less_h.rgb();
        let mut fg_less_2 = fg_less_2_h.rgb();
        let mut body_color = scheme.foreground;

        let accent_h = Hsl::from_rgb(scheme.colors[4]);
        let colors: [(&str, Hsl); 10] = [
            ("primary", accent_h),
            (
                "secondary",
                if is_dark {
                    less(bg_h, 0.5).q()
                } else {
                    less(bg_h, 0.125).q()
                },
            ),
            ("tertiary", more(bg_h, 0.75).q()),
            ("warning", Hsl::from_rgb(scheme.colors[3])),
            ("danger", Hsl::from_rgb(scheme.colors[1])),
            ("success", Hsl::from_rgb(scheme.colors[2])),
            ("info", Hsl::from_rgb(scheme.colors[4])),
            ("dark", more(bg_h, 0.75).q()),
            ("light", more(fg_h, 0.5).q()),
            ("link", Hsl::from_rgb(scheme.colors[8])),
        ];
        // (color, less_25, less_75, fg, active_bg, active_fg)
        let mut computed: HashMap<&str, (Rgb, Rgb, Rgb, Rgb, Rgb, Rgb)> = HashMap::new();
        for (key, c) in colors {
            let base = c.rgb();
            let val_less = less(c, 0.25).q().rgb();
            let val_less_2 = less(c, 0.75).q().rgb();
            let val_fg_h = more(c, 3.0).q();
            let mut val_fg = val_fg_h.rgb();
            let active_bg = less(c, 1.0).q().rgb();
            let active_fg_h = more(c, 1.0).q();
            let mut active_fg = active_fg_h.rgb();
            // contrastPairs: [theme-key, theme-key-fg] and [active-bg, active-fg]
            if contrast(base, val_fg) < target {
                val_fg = ensure_contrast_hsl(val_fg_h, base, target);
            }
            if contrast(active_bg, active_fg) < target {
                active_fg = ensure_contrast_hsl(active_fg_h, active_bg, target);
            }
            computed.insert(
                key,
                (base, val_less, val_less_2, val_fg, active_bg, active_fg),
            );
        }
        let get = |k: &str| computed.get(k).copied().unwrap();
        let (
            primary,
            primary_less,
            primary_less_2,
            primary_fg,
            primary_active_bg,
            primary_active_fg,
        ) = get("primary");
        let (
            secondary,
            secondary_less,
            secondary_less_2,
            secondary_fg,
            secondary_active_bg,
            secondary_active_fg,
        ) = get("secondary");
        let (tertiary, _, _, tertiary_fg, _, _) = get("tertiary");
        let (danger, danger_less, _, danger_fg, _, _) = get("danger");
        let (warning, warning_less, _, warning_fg, _, _) = get("warning");
        let (success, _, _, success_fg, _, _) = get("success");
        let (info, info_less, _, info_fg, info_active_bg, info_active_fg) = get("info");
        let (dark_c, dark_less, _, dark_fg, _, _) = get("dark");
        let (light, light_less, _, light_fg, _, _) = get("light");
        let (link, _, _, link_fg, _, _) = get("link");
        let bg = scheme.background;
        let fg = scheme.foreground;
        let bg_more = bg_more_h.rgb();
        let bg_more_2 = bg_more_2_h.rgb();

        // Contrast corrections for the "surface" pairs.
        if contrast(bg, fg) < target {
            body_color = ensure_contrast(fg, bg, target);
        }
        if contrast(bg_less, fg_less) < target {
            fg_less = ensure_contrast(fg_less, bg_less, target);
        }
        if contrast(bg_less_2, fg_less_2) < target {
            fg_less_2 = ensure_contrast(fg_less_2, bg_less_2, target);
        }
        if contrast(bg_more, fg_more) < target {
            fg_more = ensure_contrast(fg_more, bg_more, target);
        }
        if contrast(bg_more_2, fg_more_2) < target {
            fg_more_2 = ensure_contrast(fg_more_2, bg_more_2, target);
        }

        Theme {
            is_dark,
            bg: c32(bg),
            bg_more: c32(bg_more),
            bg_more_2: c32(bg_more_2),
            bg_less: c32(bg_less),
            bg_less_2: c32(bg_less_2),
            fg: c32(fg),
            fg_more: c32(fg_more),
            fg_more_2: c32(fg_more_2),
            fg_less: c32(fg_less),
            fg_less_2: c32(fg_less_2),
            body_color: c32(body_color),
            body_bg: c32(bg),
            primary: c32(primary),
            primary_less: c32(primary_less),
            primary_less_2: c32(primary_less_2),
            primary_fg: c32(primary_fg),
            primary_more: c32(more(accent_h, 0.5).q().rgb()),
            primary_active_bg: c32(primary_active_bg),
            primary_active_fg: c32(primary_active_fg),
            secondary: c32(secondary),
            secondary_less: c32(secondary_less),
            secondary_less_2: c32(secondary_less_2),
            secondary_fg: c32(secondary_fg),
            secondary_active_bg: c32(secondary_active_bg),
            secondary_active_fg: c32(secondary_active_fg),
            tertiary: c32(tertiary),
            tertiary_fg: c32(tertiary_fg),
            danger: c32(danger),
            danger_less: c32(danger_less),
            danger_fg: c32(danger_fg),
            danger_more: c32(more(Hsl::from_rgb(scheme.colors[1]), 0.5).q().rgb()),
            warning: c32(warning),
            warning_fg: c32(warning_fg),
            warning_less: c32(warning_less),
            warning_more: c32(more(Hsl::from_rgb(scheme.colors[3]), 0.5).q().rgb()),
            success: c32(success),
            success_fg: c32(success_fg),
            info: c32(info),
            info_fg: c32(info_fg),
            info_more: c32(more(accent_h, 0.5).q().rgb()),
            info_less: c32(info_less),
            info_active_bg: c32(info_active_bg),
            info_active_fg: c32(info_active_fg),
            dark: c32(dark_c),
            dark_less: c32(dark_less),
            dark_fg: c32(dark_fg),
            light: c32(light),
            light_less: c32(light_less),
            light_fg: c32(light_fg),
            link: c32(link),
            link_fg: c32(link_fg),
            bs_light: c32(more(fg_h, 0.5).q().rgb()),
            list_active_bg: c32(more(accent_h, 0.5).q().rgb()),
            list_active_fg: c32(less(accent_h, 0.5).q().rgb()),
            switch_knob: c32(less(accent_h, 0.25).q().rgb()),
            link_color: Color32::from_rgb(0xce, 0xd4, 0xda),
        }
    }

    /// Composite `rgba(0, 0, 0, alpha)` over `base`.
    pub fn over(&self, base: Color32, overlay_black_alpha: f32) -> Color32 {
        let f = 1.0 - overlay_black_alpha;
        Color32::from_rgb(
            (base.r() as f32 * f) as u8,
            (base.g() as f32 * f) as u8,
            (base.b() as f32 * f) as u8,
        )
    }

    /// Muted text: `color * alpha` composited over `bg`.
    pub fn with_alpha_on(color: Color32, alpha: f32, bg: Color32) -> Color32 {
        let mixc = |c: u8, b: u8| (b as f32 * (1.0 - alpha) + c as f32 * alpha).round() as u8;
        Color32::from_rgb(
            mixc(color.r(), bg.r()),
            mixc(color.g(), bg.g()),
            mixc(color.b(), bg.b()),
        )
    }
}

// ---------------------------------------------------------------------------
// Fonts helpers
// ---------------------------------------------------------------------------

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn sans_light(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-light".into()))
}
pub fn sans_semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-semi".into()))
}
pub fn sans_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-bold".into()))
}
pub fn sans_italic(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans-italic".into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

// ---------------------------------------------------------------------------
// Embedded icons (rasterized original SVGs, raw RGBA)
// ---------------------------------------------------------------------------

macro_rules! icon_assets {
    ($($name:literal => $size:expr),* $(,)?) => {
        /// Raw RGBA bytes + size for a named icon.
        pub fn raw_icon(name: &str) -> Option<(&'static [u8], u32)> {
            match name {
                $($name => Some((include_bytes!(concat!("../assets/icons/", $name, ".rgba")), $size)),)*
                _ => None,
            }
        }
    };
}

icon_assets! {
    "arrow-down" => 64, "arrow-up" => 64, "arrows-rotate" => 64, "book" => 64, "bug" => 64,
    "case" => 64, "check" => 64, "circle-info" => 64, "close" => 64, "cloud" => 64,
    "code" => 64, "cog" => 64, "copy" => 64, "discord" => 64, "ellipsis-vertical" => 64,
    "eye" => 64, "eye-slash" => 64, "folder" => 64, "folder-open" => 64, "github" => 64,
    "globe" => 64, "key" => 64, "keyboard" => 64, "list-ul" => 64, "magnifying-glass" => 64,
    "palette" => 64, "pen" => 64, "play" => 64, "plus" => 64, "profiles" => 64,
    "puzzle-piece" => 64, "regexp" => 64, "rotate" => 64, "swatchbook" => 64,
    "tab-options" => 64, "tabby-logo" => 128, "terminal" => 64, "trash" => 64,
    "trash-can" => 64, "whole-word" => 64, "window-maximize" => 64, "window-restore" => 64,
    "xmark" => 64,
}

#[derive(Default, Clone)]
struct IconCache {
    textures: HashMap<String, TextureHandle>,
}

fn with_icon_cache<R>(ctx: &egui::Context, f: impl FnOnce(&mut IconCache) -> R) -> R {
    ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<IconCache>(egui::Id::new("tabby-icon-cache"));
        f(cache)
    })
}

/// Get (or lazily upload) the texture for an embedded icon. The texture handle
/// is kept alive in egui's temporary data store.
pub fn icon_texture(ctx: &egui::Context, name: &str) -> Option<egui::TextureId> {
    let existing = with_icon_cache(ctx, |cache| cache.textures.get(name).map(|h| h.id()));
    if let Some(id) = existing {
        return Some(id);
    }
    let (bytes, size) = raw_icon(name)?;
    let n = (size * size) as usize;
    if bytes.len() < n * 4 {
        return None;
    }
    let mut pixels = Vec::with_capacity(n);
    for i in 0..n {
        let r = bytes[i * 4];
        let g = bytes[i * 4 + 1];
        let b = bytes[i * 4 + 2];
        let a = bytes[i * 4 + 3];
        pixels.push(Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    let img = ColorImage {
        size: [size as usize, size as usize],
        pixels,
    };
    let handle = ctx.load_texture(format!("tabby-icon-{name}"), img, TextureOptions::LINEAR);
    let id = handle.id();
    with_icon_cache(ctx, |cache| {
        cache.textures.insert(name.to_string(), handle);
    });
    Some(id)
}

/// Paint an embedded icon scaled into `rect`, tinted with `tint` (the icons are
/// white with alpha, so the tint becomes the ink color).
pub fn paint_icon(
    painter: &egui::Painter,
    ctx: &egui::Context,
    name: &str,
    rect: Rect,
    tint: Color32,
) {
    if let Some(tex) = icon_texture(ctx, name) {
        painter.image(
            tex,
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    }
}

/// Paint an icon at a fixed box size, centered at `center`.
pub fn paint_icon_at(
    painter: &egui::Painter,
    ctx: &egui::Context,
    name: &str,
    center: Pos2,
    size: Vec2,
    tint: Color32,
) {
    let rect = Rect::from_center_size(center, size);
    paint_icon(painter, ctx, name, rect, tint);
}

// ---------------------------------------------------------------------------
// Global egui style
// ---------------------------------------------------------------------------

/// Apply the Tabby theme to egui's visuals so every widget we do not draw by
/// hand (menus, text edits, scrollbars, popups) follows the original palette.
pub fn apply_style(ctx: &egui::Context, theme: &Theme) {
    let mut visuals = if theme.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(theme.fg);
    visuals.panel_fill = theme.bg;
    visuals.window_fill = theme.bg_more;
    visuals.extreme_bg_color = theme.bg_more_2;
    visuals.faint_bg_color = theme.bg_less;
    visuals.code_bg_color = theme.bg_more_2;
    visuals.hyperlink_color = theme.link_color;
    visuals.window_stroke = Stroke::new(1.0_f32, Color32::from_black_alpha(40));
    visuals.window_rounding = Rounding::same(RADIUS);
    visuals.menu_rounding = Rounding::same(RADIUS);
    visuals.selection.bg_fill = theme.list_active_bg;
    visuals.selection.stroke = Stroke::new(1.0_f32, theme.fg);
    visuals.widgets.noninteractive.bg_fill = theme.bg_more;
    visuals.widgets.noninteractive.weak_bg_fill = theme.bg_more;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.bg_more_2);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.fg);
    visuals.widgets.inactive.bg_fill = theme.secondary;
    visuals.widgets.inactive.weak_bg_fill = theme.secondary;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.secondary);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.secondary_fg);
    visuals.widgets.hovered.bg_fill = theme.secondary_less;
    visuals.widgets.hovered.weak_bg_fill = theme.secondary_less;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, theme.secondary_less);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme.secondary_fg);
    visuals.widgets.active.bg_fill = theme.secondary_less_2;
    visuals.widgets.active.weak_bg_fill = theme.secondary_less_2;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, theme.secondary_less_2);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, theme.secondary_fg);
    visuals.button_frame = true;
    for w in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.rounding = Rounding::same(RADIUS);
    }
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.button_padding = Vec2::new(BTN_PAD_X, BTN_PAD_Y);
    style.spacing.window_margin = egui::Margin::same(8.0);
    style.spacing.menu_margin = egui::Margin::same(0.0);
    style.spacing.interact_size.y = 30.0;
    style.interaction.selectable_labels = false;
    style
        .text_styles
        .insert(egui::TextStyle::Body, sans(UI_FONT_SIZE));
    style
        .text_styles
        .insert(egui::TextStyle::Button, sans(UI_FONT_SIZE));
    style.text_styles.insert(egui::TextStyle::Small, sans(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, mono(UI_FONT_SIZE));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, sans_light(24.5));
    style.spacing.scroll.bar_width = 10.0;
    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Shared small drawing helpers
// ---------------------------------------------------------------------------

/// Draw truncated single-line text inside `rect`, vertically centered, with
/// ellipsis when it does not fit. Returns the painted text width.
pub fn paint_text_clipped(
    painter: &egui::Painter,
    text: &str,
    rect: Rect,
    font: FontId,
    color: Color32,
) -> f32 {
    if rect.width() <= 1.0 {
        return 0.0;
    }
    let galley = painter.layout_no_wrap(text.to_string(), font.clone(), color);
    let w = galley.size().x;
    if w <= rect.width() {
        painter.with_clip_rect(rect).galley(
            Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5),
            galley,
            color,
        );
        return w;
    }
    // Ellipsize: binary search the longest prefix that fits with "…".
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut s: String = chars[..mid].iter().collect();
        s.push('…');
        let g = painter.layout_no_wrap(s, font.clone(), color);
        if g.size().x <= rect.width() {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut s: String = chars[..lo].iter().collect();
    s.push('…');
    let g = painter.layout_no_wrap(s, font.clone(), color);
    let gw = g.size();
    painter.with_clip_rect(rect).galley(
        Pos2::new(rect.left(), rect.center().y - gw.y * 0.5),
        g,
        color,
    );
    gw.x
}

/// Measure text width.
pub fn text_width(painter: &egui::Painter, text: &str, font: FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabby_default_theme_matches_original() {
        let scheme = tabby_core::scheme_by_name("Tabby Default");
        let t = Theme::from_scheme(&scheme, 4.0);
        assert_eq!(t.bg, Color32::from_rgb(0x17, 0x17, 0x17));
        assert_eq!(t.bg_more, Color32::from_rgb(0x11, 0x11, 0x11));
        assert_eq!(t.bg_more_2, Color32::from_rgb(0x0d, 0x0d, 0x0d));
        assert_eq!(t.fg, Color32::from_rgb(0xca, 0xca, 0xca));
        assert_eq!(t.fg_more_2, Color32::from_rgb(0x7a, 0x7a, 0x7a));
        assert_eq!(t.bs_light, Color32::from_rgb(0x65, 0x65, 0x65));
        assert_eq!(t.primary, Color32::from_rgb(0x5d, 0xa9, 0xf6));
        assert_eq!(t.primary_less, Color32::from_rgb(0xad, 0xd4, 0xfa));
        assert_eq!(t.secondary, Color32::from_rgb(0x22, 0x22, 0x22));
        assert_eq!(t.secondary_less, Color32::from_rgb(0x2b, 0x2b, 0x2b));
        assert_eq!(t.danger_less, Color32::from_rgb(0xff, 0xb4, 0xb0));
        assert_eq!(t.switch_knob, Color32::from_rgb(0xad, 0xd4, 0xfa));
        assert_eq!(t.fg_more, Color32::from_rgb(0x97, 0x97, 0x97));
        assert_eq!(t.fg_less, Color32::from_rgb(0xfc, 0xfc, 0xfc));
        assert_eq!(t.bg_less, Color32::from_rgb(0x1e, 0x1e, 0x1e));
        assert_eq!(t.bg_less_2, Color32::from_rgb(0x25, 0x25, 0x25));
        assert_eq!(t.secondary_fg, Color32::from_rgb(0x87, 0x87, 0x87));
        assert_eq!(t.secondary_less_2, Color32::from_rgb(0x3c, 0x3c, 0x3c));
        assert_eq!(t.secondary_active_bg, Color32::from_rgb(0x45, 0x45, 0x45));
        assert_eq!(t.secondary_active_fg, Color32::from_rgb(0xb4, 0xb4, 0xb4));
        assert_eq!(t.primary_more, Color32::from_rgb(0x09, 0x54, 0xa0));
        assert_eq!(t.danger, Color32::from_rgb(0xff, 0x61, 0x5a));
        assert_eq!(t.danger_more, Color32::from_rgb(0xac, 0x07, 0x00));
        assert_eq!(t.dark, Color32::from_rgb(0x06, 0x06, 0x06));
        assert_eq!(t.dark_less, Color32::from_rgb(0x07, 0x07, 0x07));
        assert_eq!(t.list_active_bg, Color32::from_rgb(0x09, 0x54, 0xa0));
        assert_eq!(t.list_active_fg, Color32::from_rgb(0xfe, 0xfe, 0xff));
        assert_eq!(t.link_color, Color32::from_rgb(0xce, 0xd4, 0xda));
        assert!(t.is_dark);
    }

    #[test]
    fn tabby_light_theme_matches_original() {
        let scheme = tabby_core::scheme_by_name("Tabby Default Light");
        let t = Theme::from_scheme(&scheme, 4.0);
        assert!(!t.is_dark);
        assert_eq!(t.bg, Color32::from_rgb(0xf8, 0xf9, 0xfa));
        assert_eq!(t.bg_more, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(t.fg, Color32::from_rgb(0x4d, 0x4d, 0x4c));
        assert_eq!(t.fg_more, Color32::from_rgb(0x60, 0x60, 0x5f));
        assert_eq!(t.fg_less, Color32::from_rgb(0x3a, 0x3a, 0x39));
        assert_eq!(t.bg_less, Color32::from_rgb(0xf1, 0xf2, 0xf3));
        assert_eq!(t.bg_less_2, Color32::from_rgb(0xea, 0xeb, 0xec));
        assert_eq!(t.primary, Color32::from_rgb(0x42, 0x71, 0xae));
        assert_eq!(t.primary_less, Color32::from_rgb(0x32, 0x55, 0x83));
        assert_eq!(t.primary_less_2, Color32::from_rgb(0x11, 0x1c, 0x2c));
        assert_eq!(t.primary_fg, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(t.secondary, Color32::from_rgb(0xd4, 0xda, 0xe0));
        assert_eq!(t.secondary_less, Color32::from_rgb(0x94, 0xa3, 0xb3));
        assert_eq!(t.secondary_fg, Color32::from_rgb(0x52, 0x63, 0x73));
        assert_eq!(t.secondary_active_bg, Color32::from_rgb(0x00, 0x00, 0x00));
        assert_eq!(t.secondary_active_fg, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(t.tertiary_fg, Color32::from_rgb(0x66, 0x7a, 0x8e));
        assert_eq!(t.danger_less, Color32::from_rgb(0x96, 0x1e, 0x1f));
        assert_eq!(t.danger_fg, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(t.warning_fg, Color32::from_rgb(0x69, 0x52, 0x00));
        assert_eq!(t.success_fg, Color32::from_rgb(0x1e, 0x25, 0x00));
        assert_eq!(t.info_fg, Color32::from_rgb(0xff, 0xff, 0xff));
        assert_eq!(t.dark_less, Color32::from_rgb(0xb5, 0xbf, 0xca));
        assert_eq!(t.bs_light, Color32::from_rgb(0x74, 0x74, 0x72));
        assert_eq!(t.list_active_bg, Color32::from_rgb(0x92, 0xb0, 0xd6));
        assert_eq!(t.list_active_fg, Color32::from_rgb(0x21, 0x38, 0x57));
        assert_eq!(t.link_color, Color32::from_rgb(0xce, 0xd4, 0xda));
    }
}
