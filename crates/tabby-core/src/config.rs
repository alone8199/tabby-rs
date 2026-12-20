//! User configuration: TOML file under the platform config directory
//! (`~/.config/tabby-rs/config.toml` on Linux, `%APPDATA%\tabby-rs\config.toml`
//! on Windows, `~/Library/Application Support/tabby-rs/config.toml` on macOS).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProfileKind {
    #[default]
    Local,
    Ssh,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ProfileKind,

    // --- local profile ---
    pub shell: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,

    // --- ssh profile ---
    pub host: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub identity_file: Option<String>,
    pub extra_args: Vec<String>,

    // --- per-profile overrides ---
    pub color_scheme: Option<String>,
    pub font_size: Option<f32>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: "Local".into(),
            kind: ProfileKind::Local,
            shell: None,
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
            host: None,
            port: None,
            user: None,
            identity_file: None,
            extra_args: Vec::new(),
            color_scheme: None,
            font_size: None,
        }
    }
}

impl Profile {
    pub fn local(name: impl Into<String>) -> Self {
        Profile {
            name: name.into(),
            ..Profile::default()
        }
    }

    pub fn ssh(name: impl Into<String>, user: &str, host: &str, port: u16) -> Self {
        Profile {
            name: name.into(),
            kind: ProfileKind::Ssh,
            user: Some(user.into()),
            host: Some(host.into()),
            port: Some(port),
            ..Profile::default()
        }
    }

    /// Human-readable destination used in tab titles and menus.
    pub fn summary(&self) -> String {
        match self.kind {
            ProfileKind::Local => {
                let shell = self.shell.clone().unwrap_or_else(|| "default shell".into());
                format!("Local · {shell}")
            }
            ProfileKind::Ssh => {
                let user = self.user.clone().unwrap_or_else(|| "root".into());
                let host = self.host.clone().unwrap_or_else(|| "?".into());
                let port = self.port.unwrap_or(22);
                if port == 22 {
                    format!("SSH · {user}@{host}")
                } else {
                    format!("SSH · {user}@{host}:{port}")
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// Name of a built-in dark color scheme (`Tabby Default` by default).
    pub color_scheme: String,
    /// `Tabby Default Light` by default.
    pub light_color_scheme: String,
    /// "dark" | "light" | "auto" — always dark, always light or follow the OS.
    pub color_scheme_mode: String,
    /// Monospace font family. Empty string = Tabby's platform default
    /// (Liberation Mono on Linux, Consolas on Windows, Menlo on macOS).
    pub font_family: String,
    pub font_size: f32,
    /// Row height multiplier relative to the font size.
    pub line_height: f32,
    /// Inner padding of the terminal viewport, in logical pixels (15px, the
    /// `.content` margin of Tabby's base terminal tab).
    pub padding: f32,
    /// Custom CSS (kept for config compatibility with Tabby).
    pub css: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            color_scheme: "Tabby Default".into(),
            light_color_scheme: "Tabby Default Light".into(),
            color_scheme_mode: "dark".into(),
            font_family: String::new(),
            font_size: 14.0,
            line_height: 1.15,
            padding: 15.0,
            css: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    /// Shell used for local profiles that do not specify one. None = detect.
    pub shell: Option<String>,
    pub working_directory: Option<String>,
    /// `terminal.scrollbackLines` — default 25000 like Tabby.
    pub scrollback: usize,
    pub copy_on_select: bool,
    /// "off" | "menu" | "paste" | "clipboard"
    pub right_click: String,
    pub cursor_blink: bool,
    /// "off" | "visual" | "audible"
    pub bell_mode: String,
    /// Seconds between cursor blink phases.
    pub blink_interval: f64,
    // --- Appearance page fields (mirroring Tabby's terminal config) ---
    pub frontend: String,
    pub font_weight: u16,
    pub font_weight_bold: u16,
    pub ligatures: bool,
    pub fallback_font: Option<String>,
    pub line_padding: f32,
    /// "block" | "beam" | "underline"
    pub cursor: String,
    pub minimum_contrast_ratio: f32,
    pub palette_generate: bool,
    pub palette_harmonious: bool,
    // --- Terminal page fields ---
    pub draw_bold_text_in_bright_colors: bool,
    pub sixel: bool,
    pub alt_is_meta: bool,
    pub scroll_on_input: bool,
    pub paste_on_middle_click: bool,
    pub word_separator: String,
    pub copy_as_html: bool,
    pub bracketed_paste: bool,
    pub warn_on_multiline_paste: bool,
    pub replace_newlines_with_spaces_on_paste: bool,
    pub trim_whitespace_on_paste: bool,
    pub bell_flash_frame: bool,
    pub desktop_notifications: bool,
    pub auto_open: bool,
    pub show_recent_profiles: u32,
    pub show_builtin_profiles: bool,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings {
            shell: None,
            working_directory: None,
            scrollback: 25_000,
            copy_on_select: false,
            right_click: if cfg!(target_os = "windows") {
                "clipboard".into()
            } else {
                "menu".into()
            },
            cursor_blink: true,
            bell_mode: "off".into(),
            blink_interval: 0.55,
            frontend: "xterm-webgl".into(),
            font_weight: 400,
            font_weight_bold: 700,
            ligatures: false,
            fallback_font: None,
            line_padding: 0.0,
            cursor: "block".into(),
            minimum_contrast_ratio: 4.0,
            palette_generate: false,
            palette_harmonious: false,
            draw_bold_text_in_bright_colors: true,
            sixel: true,
            alt_is_meta: false,
            scroll_on_input: true,
            paste_on_middle_click: !cfg!(any(target_os = "windows", target_os = "linux")),
            word_separator: " ()[]{}\'\"".into(),
            copy_as_html: true,
            bracketed_paste: true,
            warn_on_multiline_paste: true,
            replace_newlines_with_spaces_on_paste: false,
            trim_whitespace_on_paste: true,
            bell_flash_frame: false,
            desktop_notifications: true,
            auto_open: true,
            show_recent_profiles: 5,
            show_builtin_profiles: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SshSettings {
    /// Automatically accept unknown host keys (trust-on-first-use, like a fresh
    /// OpenSSH client without a known_hosts entry).
    pub auto_accept_host_keys: bool,
    pub keepalive_interval: u64,
}

impl Default for SshSettings {
    fn default() -> Self {
        SshSettings {
            auto_accept_host_keys: true,
            keepalive_interval: 30,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub appearance: Appearance,
    pub terminal: TerminalSettings,
    pub profiles: Vec<Profile>,
    pub default_profile: String,
    /// Reopen the tabs that were open when the app last exited.
    pub restore_tabs: bool,
    /// Last session's open profiles (used when `restore_tabs` is true).
    pub last_profiles: Vec<String>,
    /// Language code; `None` = Automatic.
    pub language: Option<String>,
    pub enable_analytics: bool,
    pub enable_automatic_updates: bool,
    pub animations: bool,
    /// User-defined color schemes (created via Settings → Color scheme → Edit).
    #[serde(default)]
    pub custom_color_schemes: Vec<crate::theme::ColorScheme>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: 1,
            appearance: Appearance::default(),
            terminal: TerminalSettings::default(),
            profiles: vec![Profile::local("Local")],
            default_profile: "Local".into(),
            restore_tabs: false,
            last_profiles: Vec::new(),
            language: None,
            enable_analytics: true,
            enable_automatic_updates: true,
            animations: true,
            custom_color_schemes: Vec::new(),
        }
    }
}

impl Config {
    /// Resolve the config file path using the platform config directory.
    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("tabby-rs")
            .join("config.toml")
    }

    /// Load a config file. A missing file yields the default config.
    pub fn load(path: &Path) -> Result<Config, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut cfg: Config = toml::from_str(&text).map_err(|e| format!("{e}"))?;
                cfg.normalize();
                Ok(cfg)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("{e}")),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
        }
        let text = self.to_toml()?;
        std::fs::write(path, text).map_err(|e| format!("{e}"))
    }

    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| format!("{e}"))
    }

    /// Clamp values into sane ranges and repair references.
    pub fn normalize(&mut self) {
        self.appearance.font_size = self.appearance.font_size.clamp(6.0, 72.0);
        self.appearance.line_height = self.appearance.line_height.clamp(0.8, 3.0);
        self.appearance.padding = self.appearance.padding.clamp(0.0, 64.0);
        if self.appearance.color_scheme.trim().is_empty() {
            self.appearance.color_scheme = "Tabby Default".into();
        }
        if self.appearance.light_color_scheme.trim().is_empty() {
            self.appearance.light_color_scheme = "Tabby Default Light".into();
        }
        if !matches!(
            self.appearance.color_scheme_mode.as_str(),
            "dark" | "light" | "auto"
        ) {
            self.appearance.color_scheme_mode = "dark".into();
        }
        self.terminal.scrollback = self.terminal.scrollback.min(1_000_000);
        self.terminal.blink_interval = self.terminal.blink_interval.clamp(0.1, 2.0);
        self.terminal.minimum_contrast_ratio =
            self.terminal.minimum_contrast_ratio.clamp(1.0, 21.0);
        if !matches!(
            self.terminal.right_click.as_str(),
            "off" | "menu" | "paste" | "clipboard"
        ) {
            self.terminal.right_click = "menu".into();
        }
        if !matches!(
            self.terminal.bell_mode.as_str(),
            "off" | "visual" | "audible"
        ) {
            self.terminal.bell_mode = "off".into();
        }
        if !matches!(
            self.terminal.cursor.as_str(),
            "block" | "beam" | "underline"
        ) {
            self.terminal.cursor = "block".into();
        }
        self.terminal.line_padding = self.terminal.line_padding.clamp(0.0, 40.0);
        self.terminal.font_weight = self.terminal.font_weight.clamp(100, 900);
        self.terminal.font_weight_bold = self.terminal.font_weight_bold.clamp(100, 900);
        if self.profiles.is_empty() {
            self.profiles.push(Profile::local("Local"));
        }
        for p in &mut self.profiles {
            if p.name.trim().is_empty() {
                p.name = "Unnamed".into();
            }
            if let Some(size) = p.font_size {
                p.font_size = Some(size.clamp(6.0, 72.0));
            }
        }
        if !self.profiles.iter().any(|p| p.name == self.default_profile) {
            self.default_profile = self.profiles[0].name.clone();
        }
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name == name)
    }

    pub fn default_profile(&self) -> &Profile {
        self.profile(&self.default_profile)
            .unwrap_or(&self.profiles[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = Config::default();
        let text = cfg.to_toml().unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(cfg, back);
        assert!(text.contains("Tabby Default"));
        assert!(text.contains("[[profiles]]"));
    }

    #[test]
    fn partial_toml_uses_defaults() {
        let text = r#"
            [appearance]
            font_size = 18.0
            color_scheme = "Dracula"
        "#;
        let cfg: Config = toml::from_str(text).unwrap();
        assert_eq!(cfg.appearance.font_size, 18.0);
        assert_eq!(cfg.appearance.color_scheme, "Dracula");
        assert_eq!(cfg.terminal.scrollback, 25_000);
        assert_eq!(cfg.profiles.len(), 1);
        assert_eq!(cfg.default_profile, "Local");
    }

    #[test]
    fn old_config_keys_are_ignored() {
        // v0.3 configs had `right_click_paste` / `bell` booleans; they must not
        // break loading after the upgrade to Tabby-style option fields.
        let text = r#"
            [terminal]
            right_click_paste = true
            bell = true
            scrollback = 5000
        "#;
        let cfg: Config = toml::from_str(text).unwrap();
        // Tabby's default right-click action is "clipboard" on Windows and
        // "menu" elsewhere.
        let expected_right_click = if cfg!(target_os = "windows") {
            "clipboard"
        } else {
            "menu"
        };
        assert_eq!(cfg.terminal.right_click, expected_right_click);
        assert_eq!(cfg.terminal.bell_mode, "off");
        assert_eq!(cfg.terminal.scrollback, 5000);
    }

    #[test]
    fn ssh_profile_roundtrip() {
        let mut cfg = Config::default();
        cfg.profiles
            .push(Profile::ssh("prod", "root", "example.com", 2222));
        cfg.default_profile = "prod".into();
        let text = cfg.to_toml().unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        let p = back.profile("prod").unwrap();
        assert_eq!(p.kind, ProfileKind::Ssh);
        assert_eq!(p.port, Some(2222));
        assert_eq!(p.summary(), "SSH · root@example.com:2222");
    }

    #[test]
    fn normalize_repairs_values() {
        let mut cfg = Config::default();
        cfg.appearance.font_size = 2.0;
        cfg.profiles.clear();
        cfg.default_profile = "missing".into();
        cfg.normalize();
        assert_eq!(cfg.appearance.font_size, 6.0);
        assert_eq!(cfg.profiles.len(), 1);
        assert_eq!(cfg.default_profile, "Local");
    }

    #[test]
    fn save_and_load_missing_file() {
        let dir = std::env::temp_dir().join(format!("tabby-rs-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = std::fs::remove_file(&path);
        let cfg = Config::load(&path).unwrap();
        assert_eq!(cfg, Config::default());
        let mut cfg = cfg;
        cfg.appearance.font_size = 16.0;
        cfg.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(back.appearance.font_size, 16.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
