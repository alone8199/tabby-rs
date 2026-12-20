# Tabby RS

**A lightweight native terminal emulator written in Rust — a Tabby rewrite without Electron.**

Tabby RS keeps the Tabby look and feel — the same chrome, tabs, start page, settings pages, fonts, icon, dark and light palettes — while replacing the Electron + Angular runtime with a single native binary built on [`egui`/`eframe`](https://github.com/emilk/egui) and a custom VT engine.

![Tabby RS terminal](docs/screenshots/terminal.png)

## Interface

The UI is a native re-creation of the original Tabby interface rather than an approximation:

- **Start page** — logo, `Tabby α` title, the four-item list group (New tab, New tab with profile with its profile dropdown, Open settings, Command palette) and the footer with GitHub, Report a problem and the version.
- **Tab bar** — 38px custom title bar with numbered tabs, active accent line, `+` and profiles buttons, settings gear and self-drawn window controls (frameless window with edge resize on Linux/Windows; native traffic lights on macOS).
- **Settings** — seven pages (Application, Appearance, Terminal, Profiles & connections, Color scheme, Hotkeys, About) using Tabby's own form-line layout, link cards, toggles, button groups and colour scheme preview.
- **Theme engine** — Tabby's `ThemesService` variable pipeline ported to Rust (HSL multiply darken/lighten, one-decimal HSL round-trip, WCAG contrast correction). `Tabby Default` and `Tabby Default Light` match the original colour for colour, and switching between dark and light restyles the whole UI.
- **Fonts and icons** — Source Sans Pro, Source Code Pro and the original Tabby icon set are embedded in the binary.

| Start page | Appearance | Terminal settings |
|---|---|---|
| ![Start page](docs/screenshots/start-page.png) | ![Appearance](docs/screenshots/settings-appearance.png) | ![Terminal settings](docs/screenshots/settings-terminal.png) |

| Application | Profiles & connections | Hotkeys |
|---|---|---|
| ![Application](docs/screenshots/settings-application.png) | ![Profiles](docs/screenshots/settings-profiles.png) | ![Hotkeys](docs/screenshots/settings-hotkeys.png) |

| Color schemes (dark) | Color schemes (light) | Light theme |
|---|---|---|
| ![Color schemes](docs/screenshots/settings-color-schemes.png) | ![Color schemes light](docs/screenshots/settings-color-schemes-light.png) | ![Light theme](docs/screenshots/light-theme.png) |

## Downloads

Every tagged version is built by GitHub Actions and attached to [Releases](../../releases):

| Platform | Artifact | Notes |
|---|---|---|
| Windows x64 | `tabby-rs-<ver>-windows-x86_64-setup.exe` | NSIS installer, per-user install (no admin required), Start Menu shortcut + uninstaller |
| Windows x64 | `tabby-rs-<ver>-windows-x86_64.zip` | Portable `tabby-rs.exe` |
| macOS (Intel + Apple Silicon) | `tabby-rs-<ver>-macos-universal.dmg` | Universal `Tabby RS.app`, drag into Applications |
| macOS (Intel + Apple Silicon) | `tabby-rs-<ver>-macos-universal.zip` | Zipped `Tabby RS.app` |
| Linux x86_64 | `tabby-rs_<ver>_amd64.deb` | Debian/Ubuntu package with desktop entry and icon |
| Linux x86_64 | `tabby-rs-<ver>-linux-x86_64.tar.gz` | Portable binary, desktop file and icon |

`SHA256SUMS.txt` is published with every release.

Linux binaries are built on Ubuntu 22.04 and require glibc 2.35 or newer (Ubuntu 22.04+, Debian 12+, Fedora 36+).

> The macOS builds are ad-hoc signed (not notarized). On first launch, right-click the app → **Open** if Gatekeeper warns.

## Features

- **Tabs** with Tabby-style colored icons, active accent bar, close buttons, overflow scrolling and bell flash.
- **Split panes** horizontally or vertically, nested arbitrarily, with draggable dividers, focus ring and `Alt+Arrow` focus movement.
- **Command palette** (`Ctrl+Shift+P`) with fuzzy filtering for every action.
- **Full VT engine** implemented from scratch in `tabby-core`:
  - SGR 16 / 256 / 24-bit colors, bold, dim, italic, underline, blink, reverse, hidden, strikethrough
  - scroll regions, scrollback buffer (configurable, default 10 000 lines), alternate screen (47/1047/1049)
  - DECSC/DECRC, cursor shapes (DECSCUSR), wide (CJK) characters, DEC line-drawing charset
  - OSC 0/2 window title, OSC 7 working directory, OSC 10/11/12 color queries, OSC 52 clipboard
  - DSR/DA/terminal size replies, DECSET cursor/application-keypad/mouse/paste/focus modes
  - SGR + legacy mouse reporting (1000/1002/1003/1006)
- **Scrollback search** (`Ctrl+Shift+F`) with match highlighting, count, Enter / Shift+Enter navigation.
- **Ctrl+Click URLs** to open them with the system browser.
- **Selection & clipboard**: drag select, double-click word, triple-click line, copy-on-select option, right-click menu (copy / paste / select all / clear scrollback / reset / split / close), bracketed paste.
- **Profiles**:
  - Local: custom shell, arguments, working directory, environment variables
  - SSH: runs the system OpenSSH client (`ssh -tt [-p port] [-i key] [extra args] [user@]host`), so `~/.ssh/config`, agents and interactive authentication work out of the box
  - per-profile color scheme and font-size overrides
- **8 built-in color schemes**: `Tabby Default`, `Tabby Default Light`, `Dracula`, `Solarized Dark`, `Tokyo Night`, `One Dark`, `Nord`, `Gruvbox Dark`. The first two use the exact colors from Tabby's `tabby-terminal/src/colorSchemes.ts`.
- **Settings UI** matching Tabby's layout with live preview: Application (language, analytics, updates, accessibility), Appearance (font, ligatures, weights, cursor shape, contrast, fallback font, line padding, custom CSS), Terminal (frontend, scrollback, keyboard, mouse, clipboard, sound, startup), Profiles & connections (default profile, filter, profile editor, advanced options), Color scheme (dark/light selection, palette generation, editor, searchable list), Hotkeys and About.
- **Session restore** (optional): reopen the tabs that were open at last exit.
- **Config file** in TOML, saved automatically when settings change.
- **Single native binary** per platform. No Electron, no Chromium, no Node runtime.

| Split panes | Color schemes | Profiles |
|---|---|---|
| ![Split panes](docs/screenshots/split-panes.png) | ![Color schemes](docs/screenshots/settings-color-schemes.png) | ![Profiles](docs/screenshots/settings-profiles.png) |

## Keyboard shortcuts

`Ctrl` means `Cmd` on macOS.

| Action | Shortcut |
|---|---|
| New tab | `Ctrl+Shift+T` |
| Close tab | `Ctrl+Shift+W` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Select tab 1–9 | `Alt+1 … Alt+9` |
| Split pane right / down | `Ctrl+Shift+D` / `Ctrl+Shift+E` |
| Close pane | `Ctrl+Shift+Q` |
| Move focus between panes | `Alt+Arrow` |
| Command palette | `Ctrl+Shift+P` |
| Find in terminal | `Ctrl+Shift+F` |
| Settings | `Ctrl+,` |
| Zoom in / out / reset | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Zoom with mouse | `Ctrl+Mouse wheel` |
| Copy selection | `Ctrl+Shift+C` |
| Paste | `Ctrl+Shift+V` |
| Interrupt (SIGINT) | `Ctrl+C` |
| Scroll viewport | `Shift+PageUp` / `Shift+PageDown`, mouse wheel |
| Select word / line | double-click / triple-click |
| Open URL | `Ctrl+Click` |
| Context menu | right click |

## Command line

```
tabby-rs [OPTIONS]

  -p, --profile <NAME>    Open a tab with the given profile on startup
      --config <PATH>     Use a specific config file
      --list-profiles     Print configured profiles and exit
      --dump-config       Print the effective configuration (TOML) and exit
      --check-config      Validate the configuration file and exit
  -V, --version           Print version and exit
  -h, --help              Print help
```

## Configuration

The config file is created on first change and saved automatically:

- Linux: `~/.config/tabby-rs/config.toml` (`$XDG_CONFIG_HOME/tabby-rs/config.toml`)
- macOS: `~/Library/Application Support/tabby-rs/config.toml`
- Windows: `%APPDATA%\tabby-rs\config.toml`

Example:

```toml
version = 1
default_profile = "Local"
restore_tabs = false
last_profiles = ["Local"]
enable_analytics = true
enable_automatic_updates = true
animations = true
custom_color_schemes = []

[appearance]
color_scheme = "Tabby Default"
light_color_scheme = "Tabby Default Light"
color_scheme_mode = "dark"       # "dark", "light" or "system"
font_family = ""                 # empty = bundled Liberation Mono
font_size = 14.0
line_height = 1.25
padding = 6.0
css = ""

[terminal]
scrollback = 10000
copy_on_select = false
right_click = "menu"
cursor_blink = true
bell_mode = "off"
frontend = "xterm-webgl"
font_weight = 400
font_weight_bold = 700
ligatures = false
line_padding = 0.0
cursor = "block"
minimum_contrast_ratio = 4.0
draw_bold_text_in_bright_colors = true
bracketed_paste = true
warn_on_multiline_paste = true
trim_whitespace_on_paste = true
auto_open = true

[[profiles]]
name = "Local"
type = "local"
args = []
extra_args = []

[[profiles]]
name = "Prod SSH"
type = "ssh"
host = "example.com"
user = "deploy"
port = 22
identity_file = "~/.ssh/id_ed25519"
extra_args = ["-o", "ServerAliveInterval=30"]
```

Run `tabby-rs --dump-config` to print the full default configuration.

## Build from source

Requirements: Rust stable (1.80+; developed and tested with 1.100) and the usual Linux desktop development headers.

```bash
# Linux (Debian/Ubuntu)
sudo apt-get install -y libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev \
  libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev libegl1-mesa-dev

cargo build --release
./target/release/tabby-rs

cargo test --workspace
```

On Windows and macOS no extra system packages are needed:

```powershell
# Windows
cargo build --release
.\target\release\tabby-rs.exe
```

```bash
# macOS
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
lipo -create target/x86_64-apple-darwin/release/tabby-rs target/aarch64-apple-darwin/release/tabby-rs -output tabby-rs
```

## Repository layout

```
crates/
  tabby-core/           UI-independent terminal core
    src/term.rs         VT parser + screen/grid model (scrollback, alt screen, SGR, OSC, mouse...)
    src/input.rs        keyboard/mouse encoding (cursor keys, function keys, SGR mouse, paste)
    src/session.rs      PTY session management on top of portable-pty
    src/config.rs       config schema, load/save, profile resolution
    src/theme.rs        color schemes (Tabby Default exact palette + 7 more)
    src/color.rs        RGB color type
  tabby-gui/            native desktop front-end (eframe/egui, binary `tabby-rs`)
    src/main.rs         CLI + eframe bootstrap + window icon
    src/app.rs          tabs, panes, shortcuts, command palette, polling, persistence
    src/terminal_view.rs  terminal grid painting, selection, mouse, search bar, context menu
    src/settings.rs     settings UI (application, appearance, terminal, profiles, color schemes, hotkeys, about)
    src/chrome.rs       Tabby theme engine (ThemesService port), icons, style
    src/fonts.rs        embedded Source Sans Pro / Source Code Pro / Liberation Mono + system fallback
    assets/fonts/       bundled fonts (SIL OFL)
    assets/icons/       original Tabby icon set rasterised to 64px alpha masks + app icon
    src/model.rs        pane/tab/layout model
packaging/              desktop file, icons, Windows NSIS script, macOS Info.plist
.github/workflows/      ci.yml (tests on 3 OS) and release.yml (builds packages on v* tags)
```

## Architecture decisions

- **Rust + egui instead of Electron**: the whole UI is immediate-mode rendered with `glow` (OpenGL); startup is fast and the release binary is a few megabytes instead of a Chromium bundle.
- **Custom VT engine** rather than wrapping an external terminal widget: all escape-sequence handling lives in `tabby-core` with unit tests, independent of the GUI.
- **SSH via system OpenSSH inside a PTY** rather than a Rust SSH library: full config/agent/key support and correct interactive prompts; the profile just builds the `ssh` argv.
- **One binary per platform**: Windows `.exe` (plus installer), Linux binary `.deb`/tarball and a universal macOS `.app` inside a `.dmg`.

## Status & roadmap

Tabby RS focuses on the core terminal experience of Tabby. Implemented: the native Tabby interface (start page, tab bar, seven-page settings, context menus, command palette), tabs, splits, search, themes with light/dark colour scheme switching, profiles (local + SSH), profile and colour-scheme editors, session restore, mouse support, URL opening. Not yet implemented: Tabby plugins, serial/telnet profiles, SFTP/zmodem, tabby-web, editable hotkeys, global hotkey.

See [CHANGELOG.md](CHANGELOG.md) for release history.

## License

MIT © alone8199. Tabby is a separate project by Eugeny and contributors; Tabby RS is an independent re-implementation and is not affiliated with the Tabby project.