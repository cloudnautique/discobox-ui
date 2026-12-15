use alacritty_terminal::term::TermMode;
use rune::{Key, KeyEvent};

use super::Terminal;

#[derive(PartialEq, Eq)]
pub enum Edit {
    Copy,
    Paste,
    SelectAll,
}

pub fn edit_key(event: &KeyEvent) -> Option<Edit> {
    let m = event.mods;
    if !cfg!(target_os = "macos") && event.edit_command() == Some('v') && event.key == Key::Insert {
        return Some(Edit::Paste);
    }
    let edit_chord =
        if cfg!(target_os = "macos") { m.cmd && !m.shift && !m.ctrl } else { m.ctrl && m.shift && !m.logo };
    if !edit_chord || m.alt {
        return None;
    }
    [('c', Edit::Copy), ('v', Edit::Paste), ('a', Edit::SelectAll)]
        .into_iter()
        .find_map(|(key, edit)| event.is_command(key).then_some(edit))
}

impl Terminal {
    pub fn key(&mut self, event: &KeyEvent) -> bool {
        if self.scroll_key(event) {
            return true;
        }
        let Some(bytes) = encode_key(event, *self.grid.mode()) else { return false };
        self.send(bytes, true);
        true
    }

    /// Shift+PageUp, Shift+PageDown, Shift+Home and Shift+End move through the scrollback, as in
    /// Alacritty and xterm. On the alternate screen the program owns them, so they pass through.
    fn scroll_key(&mut self, event: &KeyEvent) -> bool {
        use alacritty_terminal::grid::Scroll;
        let m = event.mods;
        if !m.shift || m.ctrl || m.alt || m.logo || m.cmd || self.grid.mode().contains(TermMode::ALT_SCREEN) {
            return false;
        }
        let scroll = match event.key {
            Key::PageUp => Scroll::PageUp,
            Key::PageDown => Scroll::PageDown,
            Key::Home => Scroll::Top,
            Key::End => Scroll::Bottom,
            _ => return false,
        };
        self.grid.scroll_display(scroll);
        // What is drawn changed, so a memoized view of it must too (cx:t39, sec:t10).
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn paste(&mut self, text: &str) {
        if !text.is_empty() {
            self.send(paste_bytes(text, self.grid.mode().contains(TermMode::BRACKETED_PASTE)), true);
        }
    }
}

fn encode_key(event: &KeyEvent, mode: TermMode) -> Option<Vec<u8>> {
    let m = event.mods;
    if m.logo || (cfg!(target_os = "macos") && m.cmd) {
        return None;
    }
    let modifier = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl);
    let csi = |key| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{key}")
        } else if mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{key}")
        } else {
            format!("\x1b[{key}")
        }
    };
    let tilde = |n| {
        if modifier == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{modifier}~") }
    };
    let mut meta = m.alt;
    let text = match &event.key {
        Key::Up => csi('A'),
        Key::Down => csi('B'),
        Key::Right => csi('C'),
        Key::Left => csi('D'),
        Key::Home => csi('H'),
        Key::End => csi('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Function(n @ 1..=4) => {
            let key = char::from(b'P' + *n - 1);
            if modifier == 1 { format!("\x1bO{key}") } else { format!("\x1b[1;{modifier}{key}") }
        }
        Key::Function(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][usize::from(*n - 5)]),
        Key::Tab if m.shift => {
            if modifier == 2 {
                "\x1b[Z".into()
            } else {
                format!("\x1b[1;{modifier}Z")
            }
        }
        _ => {
            let bytes = match &event.key {
                Key::Enter if modifier == 2 => return Some(b"\x1b\r".to_vec()),
                Key::Enter if modifier == 5 => b"\n".to_vec(),
                Key::Enter => b"\r".to_vec(),
                Key::Tab => b"\t".to_vec(),
                Key::Escape => b"\x1b".to_vec(),
                Key::Backspace if m.ctrl => b"\x08".to_vec(),
                Key::Backspace => b"\x7f".to_vec(),
                Key::Command(c) if m.ctrl => vec![control(*c)?],
                Key::Text(s) if !cfg!(target_os = "macos") && m.ctrl && m.alt && !event.is_command_chord() => {
                    meta = false;
                    s.as_bytes().to_vec()
                }
                Key::Text(s) if m.ctrl => {
                    let mut chars = s.chars();
                    let c = chars.next().filter(|_| chars.next().is_none())?;
                    vec![control(c)?]
                }
                Key::Text(s) => {
                    // Option on macOS may already have produced a composed character.
                    meta &= !cfg!(target_os = "macos");
                    s.as_bytes().to_vec()
                }
                _ => return None,
            };
            return Some(if meta {
                let mut prefixed = vec![0x1b];
                prefixed.extend(bytes);
                prefixed
            } else {
                bytes
            });
        }
    };
    Some(text.into_bytes())
}

fn control(c: char) -> Option<u8> {
    Some(match c {
        'a'..='z' | 'A'..='Z' => c as u8 & 0x1f,
        '@' | ' ' | '2' => 0,
        '[' | '3' => 27,
        '\\' | '4' => 28,
        ']' | '5' => 29,
        '^' | '6' => 30,
        '_' | '/' | '7' => 31,
        '?' | '8' => 127,
        c if c.is_ascii_control() => c as u8,
        _ => return None,
    })
}

fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if !bracketed {
        return text.replace("\r\n", "\r").replace('\n', "\r").into_bytes();
    }

    // Alacritty strips ESC and the C1 CSI introducer while pasting in bracketed mode.
    // Protect the wrapper from an embedded terminator, including one encoded as C1 CSI.
    let mut bytes = b"\x1b[200~".to_vec();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) =
            ["\x1b[200~", "\x1b[201~", "\u{9b}200~", "\u{9b}201~"].iter().find_map(|marker| rest.strip_prefix(marker))
        {
            rest = after;
        } else {
            let ch = rest.chars().next().unwrap();
            let width = ch.len_utf8();
            if !matches!(ch, '\x1b' | '\u{9b}') {
                bytes.extend_from_slice(&rest.as_bytes()[..width]);
            }
            rest = &rest[width..];
        }
    }
    bytes.extend_from_slice(b"\x1b[201~");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn encodes_modified_enter_and_cursor_keys() {
        let key = |key, mods| encode_key(&KeyEvent { key, mods }, TermMode::APP_CURSOR).unwrap();
        assert_eq!(key(Key::Enter, Mods { shift: true, ..Mods::default() }), b"\x1b\r");
        assert_eq!(key(Key::Enter, Mods { ctrl: true, ..Mods::default() }), b"\n");
        assert_eq!(key(Key::Up, Mods::default()), b"\x1bOA");
        assert_eq!(key(Key::Up, Mods { alt: true, ..Mods::default() }), b"\x1b[1;3A");
        assert_eq!(key(Key::Command('c'), Mods { ctrl: true, ..Mods::default() }), b"\x03");
    }

    #[test]
    fn clipboard_paste_cannot_end_the_bracketed_paste_early() {
        assert_eq!(paste_bytes("x\x1b[201~\u{9b}200~界\n", true), "\x1b[200~x界\n\x1b[201~".as_bytes());
        assert_eq!(paste_bytes("x\r\ny\nz", false), b"x\ry\rz");
    }

    #[test]
    fn shift_page_keys_scroll_the_history_and_never_reach_the_shell() {
        use crate::terminal::Size;
        let shift = Mods { shift: true, ..Mods::default() };
        let press = |term: &mut Terminal, key, mods| term.key(&KeyEvent { key, mods });
        let mut term = Terminal::new(Size { cols: 10, rows: 4 });
        term.output("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n11\r\n12".as_bytes());
        assert_eq!(term.render().display_offset, 0);
        let before = term.revision();
        assert!(press(&mut term, Key::PageUp, shift), "handled by the terminal itself");
        assert_ne!(term.revision(), before, "the keyboard scroll moves the revision a memoized view keys on");
        assert!(term.render().display_offset > 0);
        assert!(press(&mut term, Key::Home, shift));
        let top = term.render().display_offset;
        assert!(press(&mut term, Key::PageDown, shift));
        assert!(term.render().display_offset < top);
        assert!(press(&mut term, Key::End, shift));
        assert_eq!(term.render().display_offset, 0);
        // Unmodified, they are the shell's.
        assert!(encode_key(&KeyEvent { key: Key::PageUp, mods: Mods::default() }, TermMode::empty()).is_some());
        // On the alternate screen (vim, less) the program gets them.
        term.output(b"\x1b[?1049h");
        assert!(!term.scroll_key(&KeyEvent { key: Key::PageUp, mods: shift }));
    }
}
