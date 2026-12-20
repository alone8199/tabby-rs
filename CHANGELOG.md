# Changelog

All notable changes to Tabby RS are documented here.

## [0.4.0] - 2026-12-20

Native Tabby look — the interface is rebuilt to match the original Electron app.

### Added
- Original Tabby visual identity: window titled `Tabby`, the original application icon (window icon, Windows `.ico`, macOS `.icns`, PNG/SVG for Linux), and Source Sans Pro / Source Code Pro / Liberation Mono bundled into the binary.
- Custom 38px tab bar: numbered tabs with profile icons, active top accent line, close buttons, `+` and profiles/connections buttons, settings gear, and self-drawn window controls (frameless window with invisible edge resize grips on Linux/Windows, native traffic lights on macOS).
- Tabby-style start page: logo, "Tabby α" title, list group (New tab, New tab with profile → profile dropdown, Open settings, Command palette), footer with GitHub, Report a problem and the version.
- Complete settings window with Tabby's seven pages, layout and colours: Application, Appearance, Terminal, Profiles & connections, Color scheme, Hotkeys and About. Includes link cards, toggles, button groups, selects, number fields, the profile editor modal, the color scheme editor with live preview, and a searchable scheme list.
- Faithful theme engine: every Tabby theme variable (`bg`, `bg_more`, `fg_less`, `primary`, `secondary_active_bg`, contrast-adjusted `*_fg`, …) is derived with the same HSL pipeline as Tabby's `ThemesService`, including the one-decimal HSL round-trip and contrast correction. All 48 colours of both `Tabby Default` and `Tabby Default Light` are verified value-by-value in unit tests.
- Light theme across the whole UI (tabs, terminal, start page, settings, popups).
- Tab context menu (New terminal, New with profile, splits, Rename tab inline editor, Duplicate tab, Close tab / other tabs / tabs to the right), a restyled terminal context menu, search bar, command palette and toasts.
- Documentation screenshots for the start page, every settings page, and light theme.

### Changed
- Settings are persisted to `config.toml` with the expanded schema (new terminal, sound, startup, accessibility and colour-scheme options).
- The in-app name is `Tabby`; binary and package names stay `tabby-rs`.
- Command palette entries reorganised (for example `New Tab: <profile>`).

### Fixed
- Window-edge resize grips on Linux/Windows no longer intercept pointer input on the start page.

## [0.3.0] - 2026-12-19

Documentation & polish release.

### Changed
- `terminal.blink_interval` is stored as a 64-bit float, so `config.toml` now contains a clean `0.55` instead of `0.550000011920929`.
- README includes screenshots, full shortcut reference, configuration example and build instructions for all three platforms.
- Linux release binaries are built on Ubuntu 22.04 so they run on glibc 2.35+ distributions (Ubuntu 22.04, Debian 12, Fedora 36+, ...).
- Release assets ship with `SHA256SUMS.txt`.

## [0.2.0] - 2026-12-19

Link opening release.

### Added
- Ctrl+Click (Cmd+Click on macOS) on a URL opens it in the default browser. Recognises `http://`, `https://`, `ftp://`, `file://` and bare `www.` links, trimming surrounding brackets and trailing punctuation.
- Pointing-hand cursor when hovering a link with the modifier held.
- Unit tests for URL detection under the cursor.

## [0.1.0] - 2026-12-19

Initial release — Tabby rewritten in Rust without Electron.

### Added
- `tabby-core`: custom VT engine (SGR 16/256/truecolor, bold/dim/italic/underline/blink/reverse/hidden/strikethrough, scroll regions, scrollback, alternate screen, DECSC/DECRC, cursor styles, wide characters, DEC line drawing, OSC 0/2/7/10/11/12/52, DSR/DA replies, mouse modes 1000/1002/1003/1006, bracketed paste, focus events, app cursor keys), keyboard/mouse encoder, PTY session management via portable-pty, TOML configuration, 8 built-in color schemes.
- `tabby-gui`: native eframe/egui desktop app `tabby-rs` with Tabby-style dark chrome:
  - tabs (colored icons, active accent bar, close buttons, bell flash, overflow scroll)
  - split panes (horizontal/vertical, draggable dividers, zoom, focus movement with Alt+Arrow)
  - terminal rendering with selection, double/triple-click selection, context menu, mouse reporting, wheel scrollback, Ctrl+wheel zoom, search bar with highlighting
  - command palette with fuzzy filtering
  - settings UI: Appearance, Color Scheme, Terminal, Profiles (local + SSH), Hotkeys, About
  - session restore option, toasts, empty-state page, window title sync
- Default palette identical to Tabby's `Tabby Default` and `Tabby Default Light` schemes.
- CLI: `--profile`, `--config`, `--list-profiles`, `--dump-config`, `--check-config`, `--version`, `--help`.
- Packaging: Windows NSIS installer and portable zip, macOS universal `.app` (`.dmg` + `.zip`), Linux `.deb` and `.tar.gz`, generated on every `v*` tag by GitHub Actions.
- 42 unit tests covering the terminal engine, input encoding, config and PTY sessions.
