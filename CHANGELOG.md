# Changelog

All notable changes to Tabby RS are documented here.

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
