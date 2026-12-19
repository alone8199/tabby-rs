//! Core of **Tabby RS** — a lightweight, native Rust rewrite of the Tabby terminal.
//!
//! The crate is UI-agnostic: it provides the VT emulation engine, PTY session
//! management, keyboard/mouse encoding, themes and configuration.

pub mod color;
pub mod config;
pub mod input;
pub mod session;
pub mod term;
pub mod theme;

pub use color::Rgb;
pub use config::{Appearance, Config, Profile, ProfileKind, TerminalSettings};
pub use session::PtySession;
pub use term::{Attrs, Cell, CursorShape, MatchRange, Pos, Selection, TermColor, Terminal};
pub use theme::{builtin_schemes, scheme_by_name, ColorScheme};

/// Application version (from Cargo.toml).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
