//! Keyboard / mouse encoding for terminal applications (xterm-compatible).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Mods {
    pub const NONE: Mods = Mods {
        ctrl: false,
        alt: false,
        shift: false,
    };

    /// xterm modifier parameter: 1 + shift(1) + alt(2) + ctrl(4).
    pub fn xterm_param(self) -> u8 {
        1 + (self.shift as u8) + (self.alt as u8) * 2 + (self.ctrl as u8) * 4
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    Tab,
    BackTab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    F(u8),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KeyContext {
    /// DECCKM (application cursor keys).
    pub app_cursor: bool,
    /// LNM (newline mode): Enter sends CR LF.
    pub newline_mode: bool,
}

fn ctrl_byte(c: char) -> Option<u8> {
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        '@' | ' ' | '2' => Some(0),
        '[' | '3' => Some(27),
        '\\' | '4' => Some(28),
        ']' | '5' => Some(29),
        '^' | '6' => Some(30),
        '_' | '7' | '/' => Some(31),
        '?' | '8' => Some(127),
        _ => None,
    }
}

fn cursor_key(final_byte: char, mods: Mods, app_cursor: bool) -> Vec<u8> {
    let m = mods.xterm_param();
    if m > 1 {
        format!("\x1b[1;{m}{final_byte}").into_bytes()
    } else if app_cursor {
        format!("\x1bO{final_byte}").into_bytes()
    } else {
        format!("\x1b[{final_byte}").into_bytes()
    }
}

/// Encode a key press into the bytes a terminal application expects.
/// Returns `None` when the key should not be sent (e.g. bare modifier presses).
pub fn encode_key(key: Key, mods: Mods, ctx: KeyContext) -> Option<Vec<u8>> {
    let m = mods.xterm_param();
    match key {
        Key::Char(c) => {
            if mods.ctrl {
                let mut out = Vec::new();
                if mods.alt {
                    out.push(0x1b);
                }
                match ctrl_byte(c) {
                    Some(b) => out.push(b),
                    None => {
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                    }
                }
                Some(out)
            } else {
                let mut out = Vec::new();
                if mods.alt {
                    out.push(0x1b);
                }
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                Some(out)
            }
        }
        Key::Enter => {
            if ctx.newline_mode {
                Some(b"\r\n".to_vec())
            } else {
                Some(b"\r".to_vec())
            }
        }
        Key::Backspace => {
            let mut out = Vec::new();
            if mods.alt {
                out.push(0x1b);
            }
            out.push(if mods.ctrl { 0x08 } else { 0x7f });
            Some(out)
        }
        Key::Tab => {
            if mods.shift {
                Some(b"\x1b[Z".to_vec())
            } else if mods.alt {
                Some(b"\x1b\t".to_vec())
            } else {
                Some(b"\t".to_vec())
            }
        }
        Key::BackTab => Some(b"\x1b[Z".to_vec()),
        Key::Escape => {
            let mut out = Vec::new();
            if mods.alt {
                out.push(0x1b);
            }
            out.push(0x1b);
            Some(out)
        }
        Key::Up => Some(cursor_key('A', mods, ctx.app_cursor)),
        Key::Down => Some(cursor_key('B', mods, ctx.app_cursor)),
        Key::Right => Some(cursor_key('C', mods, ctx.app_cursor)),
        Key::Left => Some(cursor_key('D', mods, ctx.app_cursor)),
        Key::Home => Some(cursor_key('H', mods, ctx.app_cursor)),
        Key::End => Some(cursor_key('F', mods, ctx.app_cursor)),
        Key::Insert => Some(
            if m > 1 {
                format!("\x1b[2;{m}~")
            } else {
                "\x1b[2~".into()
            }
            .into_bytes(),
        ),
        Key::Delete => Some(
            if m > 1 {
                format!("\x1b[3;{m}~")
            } else {
                "\x1b[3~".into()
            }
            .into_bytes(),
        ),
        Key::PageUp => Some(
            if m > 1 {
                format!("\x1b[5;{m}~")
            } else {
                "\x1b[5~".into()
            }
            .into_bytes(),
        ),
        Key::PageDown => Some(
            if m > 1 {
                format!("\x1b[6;{m}~")
            } else {
                "\x1b[6~".into()
            }
            .into_bytes(),
        ),
        Key::F(n) => {
            let seq: &str = match n {
                1 => "P",
                2 => "Q",
                3 => "R",
                4 => "S",
                5 => "15~",
                6 => "17~",
                7 => "18~",
                8 => "19~",
                9 => "20~",
                10 => "21~",
                11 => "23~",
                12 => "24~",
                _ => return None,
            };
            let bytes = if n <= 4 {
                if m > 1 {
                    format!("\x1b[1;{m}{seq}")
                } else {
                    format!("\x1bO{seq}")
                }
            } else if m > 1 {
                format!("\x1b[{};{m}~", &seq[..seq.len() - 1])
            } else {
                format!("\x1b[{seq}")
            };
            Some(bytes.into_bytes())
        }
    }
}

/// Wrap pasted text in bracketed-paste markers when the app requested it.
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        let mut out = Vec::with_capacity(text.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(text.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        text.as_bytes().to_vec()
    }
}

/// Focus in/out report when DECSET 1004 is enabled.
pub fn encode_focus(focused: bool) -> &'static [u8] {
    if focused {
        b"\x1b[I"
    } else {
        b"\x1b[O"
    }
}

/// Encode an SGR (1006) mouse report. `button` is 0=left, 1=middle, 2=right,
/// 64=wheel up, 65=wheel down; `pressed` selects final `M` vs `m`.
pub fn encode_mouse_sgr(button: u8, col: usize, row: usize, pressed: bool, mods: Mods) -> Vec<u8> {
    let btn = button + ((mods.shift as u8) * 4) + ((mods.alt as u8) * 8) + ((mods.ctrl as u8) * 16);
    let final_byte = if pressed { 'M' } else { 'm' };
    format!("\x1b[<{btn};{};{}{final_byte}", col + 1, row + 1).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> KeyContext {
        KeyContext::default()
    }

    #[test]
    fn plain_and_ctrl_chars() {
        assert_eq!(
            encode_key(Key::Char('a'), Mods::NONE, ctx()),
            Some(b"a".to_vec())
        );
        assert_eq!(
            encode_key(
                Key::Char('c'),
                Mods {
                    ctrl: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_key(
                Key::Char('['),
                Mods {
                    ctrl: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(vec![0x1b])
        );
        assert_eq!(
            encode_key(
                Key::Char('x'),
                Mods {
                    alt: true,
                    ctrl: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(vec![0x1b, 0x18])
        );
        let zh = encode_key(Key::Char('你'), Mods::NONE, ctx()).unwrap();
        assert_eq!(zh, "你".as_bytes());
    }

    #[test]
    fn arrows_normal_and_app_mode() {
        assert_eq!(
            encode_key(Key::Up, Mods::NONE, ctx()),
            Some(b"\x1b[A".to_vec())
        );
        let app = KeyContext {
            app_cursor: true,
            ..Default::default()
        };
        assert_eq!(
            encode_key(Key::Up, Mods::NONE, app),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            encode_key(
                Key::Right,
                Mods {
                    ctrl: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(b"\x1b[1;5C".to_vec())
        );
        assert_eq!(
            encode_key(
                Key::Left,
                Mods {
                    shift: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(b"\x1b[1;2D".to_vec())
        );
    }

    #[test]
    fn navigation_and_function_keys() {
        assert_eq!(
            encode_key(Key::Home, Mods::NONE, ctx()),
            Some(b"\x1b[H".to_vec())
        );
        assert_eq!(
            encode_key(Key::End, Mods::NONE, ctx()),
            Some(b"\x1b[F".to_vec())
        );
        assert_eq!(
            encode_key(Key::Delete, Mods::NONE, ctx()),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            encode_key(Key::PageUp, Mods::NONE, ctx()),
            Some(b"\x1b[5~".to_vec())
        );
        assert_eq!(
            encode_key(Key::F(1), Mods::NONE, ctx()),
            Some(b"\x1bOP".to_vec())
        );
        assert_eq!(
            encode_key(Key::F(5), Mods::NONE, ctx()),
            Some(b"\x1b[15~".to_vec())
        );
        assert_eq!(
            encode_key(Key::F(12), Mods::NONE, ctx()),
            Some(b"\x1b[24~".to_vec())
        );
        assert_eq!(
            encode_key(
                Key::F(5),
                Mods {
                    ctrl: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(b"\x1b[15;5~".to_vec())
        );
    }

    #[test]
    fn enter_backspace_tab_escape() {
        assert_eq!(
            encode_key(Key::Enter, Mods::NONE, ctx()),
            Some(b"\r".to_vec())
        );
        let lnm = KeyContext {
            newline_mode: true,
            ..Default::default()
        };
        assert_eq!(
            encode_key(Key::Enter, Mods::NONE, lnm),
            Some(b"\r\n".to_vec())
        );
        assert_eq!(
            encode_key(Key::Backspace, Mods::NONE, ctx()),
            Some(vec![0x7f])
        );
        assert_eq!(
            encode_key(Key::Tab, Mods::NONE, ctx()),
            Some(b"\t".to_vec())
        );
        assert_eq!(
            encode_key(
                Key::Tab,
                Mods {
                    shift: true,
                    ..Mods::NONE
                },
                ctx()
            ),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(encode_key(Key::Escape, Mods::NONE, ctx()), Some(vec![0x1b]));
    }

    #[test]
    fn paste_bracketed() {
        assert_eq!(encode_paste("hi", false), b"hi".to_vec());
        assert_eq!(encode_paste("hi", true), b"\x1b[200~hi\x1b[201~".to_vec());
    }

    #[test]
    fn mouse_sgr() {
        assert_eq!(
            encode_mouse_sgr(0, 0, 0, true, Mods::NONE),
            b"\x1b[<0;1;1M".to_vec()
        );
        assert_eq!(
            encode_mouse_sgr(
                2,
                4,
                9,
                false,
                Mods {
                    shift: true,
                    ..Mods::NONE
                }
            ),
            b"\x1b[<6;5;10m".to_vec()
        );
        assert_eq!(
            encode_mouse_sgr(64, 1, 2, true, Mods::NONE),
            b"\x1b[<64;2;3M".to_vec()
        );
    }
}
