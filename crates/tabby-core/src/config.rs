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
    /// Name of a built-in color scheme (see `tabby_core::theme::builtin_schemes`).
    pub color_scheme: String,
    /// Monospace font family. Empty string = automatic system default.
    pub font_family: String,
    pub font_size: f32,
    /// Row height multiplier relative to the font size.
    pub line_height: f32,
    /// Inner padding of the terminal viewport, in logical pixels.
    pub padding: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            color_scheme: "Tabby Default".into(),
            font_family: String::new(),
            font_size: 14.0,
            line_height: 1.25,
            padding: 6.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSettings {
    /// Shell used for local profiles that do not specify one. None = detect.
    pub shell: Option<String>,
    pub working_directory: Option<String>,
    pub scrollback: usize,
    pub copy_on_select: bool,
    pub right_click_paste: bool,
    pub cursor_blink: bool,
    /// Terminal bell: visual flash of the tab.
    pub bell: bool,
    /// Seconds between cursor blink phases.
    pub blink_interval: f32,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        TerminalSettings {
            shell: None,
            working_directory: None,
            scrollback: 10_000,
            copy_on_select: false,
            right_click_paste: false,
            cursor_blink: true,
            bell: true,
            blink_interval: 0.55,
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
        self.terminal.scrollback = self.terminal.scrollback.min(1_000_000);
        self.terminal.blink_interval = self.terminal.blink_interval.clamp(0.1, 2.0);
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
        assert_eq!(cfg.terminal.scrollback, 10_000);
        assert_eq!(cfg.profiles.len(), 1);
        assert_eq!(cfg.default_profile, "Local");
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
