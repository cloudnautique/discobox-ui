//! Offline terminal byte stream. The demo echoes input locally and never launches a process.

pub const AGENT: &str = concat!(
    "\x1b[?2004h\x1b[38;5;183mClaude Code\x1b[m\r\n",
    "\x1b[2m~/workspace/discobox\x1b[m\r\n\r\n",
    "  \x1b[32m●\x1b[m Review the work inbox layout\r\n",
    "    \x1b[36m✓\x1b[m Loaded workspace\r\n",
    "    \x1b[36m✓\x1b[m Checked sidebar states\r\n\r\n",
    "  The preview is ready for review.\r\n",
    "  Local: \x1b]8;;http://localhost:5173\x1b\\http://localhost:5173\x1b]8;;\x1b\\\r\n\r\n",
    "\x1b[38;5;183m❯\x1b[m ",
);

/// The agent's prompt, after a scripted intro.
pub const PROMPT: &str = "\x1b[?2004h\r\n\r\n\x1b[38;5;183m❯\x1b[m ";

pub const SHELL: &str = "\x1b[?2004h\x1b[32m/workspace/discobox\x1b[m\r\n\x1b[38;5;183m❯\x1b[m ";

#[derive(Default)]
pub struct Prompt {
    line: String,
}

impl Prompt {
    pub fn input(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut echo = String::new();
        let text = String::from_utf8_lossy(bytes);
        let text = text.strip_prefix("\x1b[200~").and_then(|s| s.strip_suffix("\x1b[201~")).unwrap_or(&text);
        if text.starts_with('\x1b') {
            return Vec::new();
        }
        for c in text.chars() {
            match c {
                '\r' | '\n' | '\x03' => {
                    if c == '\x03' {
                        echo.push_str("^C");
                    }
                    echo.push_str("\r\n\x1b[38;5;183m❯\x1b[m ");
                    self.line.clear();
                }
                '\x7f' => {
                    if self.line.pop().is_some() {
                        echo.push_str("\x08 \x08");
                    }
                }
                '\x01'..='\x1a' => {
                    echo.push('^');
                    echo.push(char::from(b'@' + c as u8));
                }
                c if !c.is_control() => {
                    self.line.push(c);
                    echo.push(c);
                }
                _ => {}
            }
        }
        echo.into_bytes()
    }
}
