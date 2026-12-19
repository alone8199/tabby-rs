# Tabby RS

**A lightweight native terminal emulator written in Rust — a Tabby rewrite without Electron.**

Tabby RS keeps the Tabby look and feel (dark chrome, colored tabs, the original `Tabby Default` palette) while replacing the Electron + Angular runtime with a single native binary built on [`egui`/`eframe`](https://github.com/emilk/egui) and a custom VT engine.

![Tabby RS terminal](docs/screenshots/terminal.png)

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
- **Settings UI** with live preview: appearance (font family, size, line height, padding, cursor blink, copy-on-select, right-click paste, bell), color schemes, terminal defaults, profiles editor, hotkey reference, about page.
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
last_profiles = []

[appearance]
color_scheme = "Tabby Default"
font_family = ""          # empty = automatic platform monospace (e.g. "JetBrains Mono")
font_size = 14.0
line_height = 1.25
padding = 6.0

[terminal]
scrollback = 10000
copy_on_select = false
right_click_paste = false
cursor_blink = true
bell = true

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
    src/settings.rs     settings UI (appearance, schemes, terminal, profiles, hotkeys, about)
    src/chrome.rs       Tabby-style chrome colors, icons, style
    src/fonts.rs        system font discovery (monospace + CJK fallback)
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

Tabby RS focuses on the core terminal experience of Tabby. Implemented: tabs, splits, search, palette, themes, profiles (local + SSH), settings, session restore, mouse support, URL opening. Not yet implemented: Tabby plugins, serial/ telnet profiles, SFTP/zmodem, tabby-web, custom CSS themes, global hotkey.

See [CHANGELOG.md](CHANGELOG.md) for release history.

## License

MIT © alone8199. Tabby is a separate project by Eugeny and contributors; Tabby RS is an independent re-implementation and is not affiliated with the Tabby project.