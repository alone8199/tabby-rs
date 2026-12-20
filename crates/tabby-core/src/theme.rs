//! Terminal color schemes. `Tabby Default` / `Tabby Default Light` use the exact
//! palette shipped by the original Tabby terminal (`tabby-terminal/src/colorSchemes.ts`).

use serde::{Deserialize, Serialize};

use crate::color::Rgb;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorScheme {
    pub name: String,
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    /// ANSI colors 0..16.
    pub colors: [Rgb; 16],
}

impl ColorScheme {
    /// Resolve an xterm 256-color index to RGB. `bold` promotes 0..8 to the bright variant.
    pub fn indexed(&self, idx: u8, bold: bool) -> Rgb {
        match idx {
            0..=15 => {
                let i = if bold && idx < 8 { idx + 8 } else { idx } as usize;
                self.colors[i]
            }
            16..=231 => {
                let i = idx - 16;
                let steps = [0u8, 95, 135, 175, 215, 255];
                let r = steps[(i / 36) as usize];
                let g = steps[((i / 6) % 6) as usize];
                let b = steps[(i % 6) as usize];
                Rgb(r, g, b)
            }
            _ => {
                let v = 8 + (idx - 232) * 10;
                Rgb(v, v, v)
            }
        }
    }

    fn from_parts(name: &str, fg: &str, bg: &str, cursor: &str, colors: [&str; 16]) -> Self {
        let mut out = [Rgb(0, 0, 0); 16];
        for (i, c) in colors.iter().enumerate() {
            out[i] = Rgb::from_hex(c).unwrap_or(Rgb(0, 0, 0));
        }
        ColorScheme {
            name: name.to_string(),
            foreground: Rgb::from_hex(fg).unwrap_or(Rgb(255, 255, 255)),
            background: Rgb::from_hex(bg).unwrap_or(Rgb(0, 0, 0)),
            cursor: Rgb::from_hex(cursor).unwrap_or(Rgb(255, 255, 255)),
            colors: out,
        }
    }
}

/// All built-in color schemes (exactly the two shipped by stock Tabby:
/// `DefaultColorSchemes.defaultColorScheme` and `defaultLightColorScheme`).
pub fn builtin_schemes() -> Vec<ColorScheme> {
    vec![
        ColorScheme::from_parts(
            "Tabby Default",
            "#cacaca",
            "#171717",
            "#bbbbbb",
            [
                "#000000", "#ff615a", "#b1e969", "#ebd99c", "#5da9f6", "#e86aff", "#82fff7",
                "#dedacf", "#313131", "#f58c80", "#ddf88f", "#eee5b2", "#a5c7ff", "#ddaaff",
                "#b7fff9", "#ffffff",
            ],
        ),
        ColorScheme::from_parts(
            "Tabby Default Light",
            "#4d4d4c",
            "#f8f9fa",
            "#4d4d4c",
            [
                "#000000", "#c82829", "#718c00", "#eab700", "#4271ae", "#8959a8", "#3e999f",
                "#ffffff", "#000000", "#c82829", "#718c00", "#eab700", "#4271ae", "#8959a8",
                "#3e999f", "#ffffff",
            ],
        ),
    ]
}

/// Look up a built-in scheme by name (case-insensitive), falling back to `Tabby Default`.
pub fn scheme_by_name(name: &str) -> ColorScheme {
    let schemes = builtin_schemes();
    schemes
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .cloned()
        .unwrap_or_else(|| schemes[0].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabby_default_matches_upstream() {
        let s = scheme_by_name("Tabby Default");
        assert_eq!(s.foreground, Rgb(0xca, 0xca, 0xca));
        assert_eq!(s.background, Rgb(0x17, 0x17, 0x17));
        assert_eq!(s.colors[1], Rgb(0xff, 0x61, 0x5a));
    }

    #[test]
    fn ansi_palette_resolution() {
        let s = scheme_by_name("Tabby Default");
        assert_eq!(s.indexed(1, false), s.colors[1]);
        assert_eq!(s.indexed(1, true), s.colors[9]);
        assert_eq!(s.indexed(16, false), Rgb(0, 0, 0));
        assert_eq!(s.indexed(196, false), Rgb(255, 0, 0));
        assert_eq!(s.indexed(231, false), Rgb(255, 255, 255));
        assert_eq!(s.indexed(232, false), Rgb(8, 8, 8));
        assert_eq!(s.indexed(255, false), Rgb(238, 238, 238));
    }

    #[test]
    fn unknown_scheme_falls_back() {
        assert_eq!(scheme_by_name("does-not-exist").name, "Tabby Default");
        assert_eq!(builtin_schemes().len(), 2);
        assert_eq!(
            scheme_by_name("tabby default light").name,
            "Tabby Default Light"
        );
    }
}
