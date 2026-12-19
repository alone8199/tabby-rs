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

/// All built-in color schemes.
pub fn builtin_schemes() -> Vec<ColorScheme> {
    vec![
        // Exact palette from Tabby's `DefaultColorSchemes.defaultColorScheme`.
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
        ColorScheme::from_parts(
            "Dracula",
            "#f8f8f2",
            "#282a36",
            "#f8f8f2",
            [
                "#21222c", "#ff5555", "#50fa7b", "#f1fa8c", "#bd93f9", "#ff79c6", "#8be9fd",
                "#f8f8f2", "#6272a4", "#ff6e6e", "#69ff94", "#ffffa5", "#d6acff", "#ff92df",
                "#a4ffff", "#ffffff",
            ],
        ),
        ColorScheme::from_parts(
            "Solarized Dark",
            "#839496",
            "#002b36",
            "#93a1a1",
            [
                "#073642", "#dc322f", "#859900", "#b58900", "#268bd2", "#d33682", "#2aa198",
                "#eee8d5", "#002b36", "#cb4b16", "#586e75", "#657b83", "#839496", "#6c71c4",
                "#93a1a1", "#fdf6e3",
            ],
        ),
        ColorScheme::from_parts(
            "Tokyo Night",
            "#c0caf5",
            "#1a1b26",
            "#c0caf5",
            [
                "#15161e", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff",
                "#a9b1d6", "#414868", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7",
                "#7dcfff", "#c0caf5",
            ],
        ),
        ColorScheme::from_parts(
            "One Dark",
            "#abb2bf",
            "#282c34",
            "#528bff",
            [
                "#282c34", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2",
                "#abb2bf", "#5c6370", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd",
                "#56b6c2", "#ffffff",
            ],
        ),
        ColorScheme::from_parts(
            "Nord",
            "#d8dee9",
            "#2e3440",
            "#d8dee9",
            [
                "#3b4252", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#88c0d0",
                "#e5e9f0", "#4c566a", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead",
                "#8fbcbb", "#eceff4",
            ],
        ),
        ColorScheme::from_parts(
            "Gruvbox Dark",
            "#ebdbb2",
            "#282828",
            "#ebdbb2",
            [
                "#282828", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a",
                "#a89984", "#928374", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b",
                "#8ec07c", "#ebdbb2",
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
        assert_eq!(scheme_by_name("dracula").name, "Dracula");
    }
}
