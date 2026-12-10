use alacritty_terminal::grid::Scroll;
use alacritty_terminal::term::TermMode;
use rune::{Mods, WheelEvent};

use super::{CELL_HEIGHT, CELL_WIDTH, SCROLLBACK_LINES, Terminal};

#[derive(Default)]
pub(super) struct Wheel {
    x: f32,
    y: f32,
}

impl Terminal {
    pub fn scroll(&mut self, event: WheelEvent) {
        self.revision = self.revision.wrapping_add(1);
        let mode = *self.grid.mode();
        let report_mouse = self.writable && mode.intersects(TermMode::MOUSE_MODE);
        let rows = accumulate(&mut self.wheel.y, wheel_cells(event.dy, CELL_HEIGHT, event.precise, event.notch));
        if report_mouse {
            let columns = accumulate(&mut self.wheel.x, wheel_cells(event.dx, CELL_WIDTH, event.precise, false));
            let mut bytes = Vec::new();
            if rows != 0
                && let Some(report) = mouse_report(mode, if rows > 0 { 64 } else { 65 }, event, self.size)
            {
                bytes.extend(report.repeat(rows.unsigned_abs() as usize));
            }
            if columns != 0
                && let Some(report) = mouse_report(mode, if columns > 0 { 66 } else { 67 }, event, self.size)
            {
                bytes.extend(report.repeat(columns.unsigned_abs() as usize));
            }
            if !bytes.is_empty() {
                self.grid.selection = None;
                self.send(bytes, false);
            }
        } else if rows != 0 {
            if mode.contains(TermMode::ALT_SCREEN) {
                if self.writable && mode.contains(TermMode::ALTERNATE_SCROLL) {
                    let cursor = match (mode.contains(TermMode::APP_CURSOR), rows > 0) {
                        (false, true) => b"\x1b[A",
                        (false, false) => b"\x1b[B",
                        (true, true) => b"\x1bOA",
                        (true, false) => b"\x1bOB",
                    };
                    self.grid.selection = None;
                    self.send(cursor.repeat(rows.unsigned_abs() as usize), false);
                }
            } else {
                self.grid.scroll_display(Scroll::Delta(rows));
            }
        }
    }
}

fn accumulate(remainder: &mut f32, delta: f32) -> i32 {
    let cells = *remainder + delta;
    *remainder = cells.fract();
    // A single synthesized wheel event can be arbitrarily large.
    cells.clamp(-(SCROLLBACK_LINES as f32), SCROLLBACK_LINES as f32) as i32
}

fn wheel_cells(points: f32, cell: f32, precise: bool, notch: bool) -> f32 {
    if !points.is_finite() || points == 0.0 {
        return 0.0;
    }
    // Rune normalizes motion into logical points. Positive moves the content down,
    // revealing older rows. macOS natural scrolling is already applied by the OS.
    if precise {
        points / cell
    } else if cfg!(target_os = "macos") {
        macos_wheel_cells(points, notch)
    } else if cfg!(target_os = "windows") {
        // Windows' Rune backend uses 100 points for the default three lines,
        // scaling it by the user's system wheel setting.
        points * (3.0 / 100.0)
    } else {
        // Rune converts each Linux line delta to 120 logical points.
        points * (3.0 / 120.0)
    }
}

fn macos_wheel_cells(points: f32, notch: bool) -> f32 {
    // Rune uses 40 points per AppKit line. AppKit can report a fractional line
    // even for a physical notch. Count at least one notch, like Ghostty.
    let ticks = points / 40.0;
    if notch { ticks.abs().max(1.0).copysign(ticks) * 3.0 } else { ticks * 3.0 }
}

fn mouse_report(mode: TermMode, button: u8, event: WheelEvent, size: super::Size) -> Option<Vec<u8>> {
    if !event.x.is_finite() || !event.y.is_finite() || event.x < 0.0 || event.y < 0.0 {
        return None;
    }
    let col = (event.x / CELL_WIDTH + 1.0).min(f32::from(size.cols)) as u16;
    let row = (event.y / CELL_HEIGHT + 1.0).min(f32::from(size.rows)) as u16;
    let Mods { shift, alt, ctrl, .. } = event.mods;
    let button = button | (u8::from(shift) << 2) | (u8::from(alt) << 3) | (u8::from(ctrl) << 4);
    if mode.contains(TermMode::SGR_MOUSE) {
        return Some(format!("\x1b[<{button};{col};{row}M").into_bytes());
    }

    // Legacy reports offset each field by 32, using one byte or UTF-8 for the coordinates.
    let mut bytes = b"\x1b[M".to_vec();
    bytes.push(button + 32);
    for coord in [col + 32, row + 32] {
        if mode.contains(TermMode::UTF8_MOUSE) {
            let mut utf8 = [0; 4];
            bytes.extend_from_slice(char::from_u32(u32::from(coord))?.encode_utf8(&mut utf8).as_bytes());
        } else {
            bytes.push(u8::try_from(coord).ok()?);
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::attach::Input;
    use crate::terminal::Size;
    use bytes::Bytes;
    use tokio::sync::mpsc::Receiver;

    fn precise(rows: f32) -> WheelEvent {
        WheelEvent::new(0.0, rows * CELL_HEIGHT).precise(true)
    }

    fn terminal() -> (Terminal, Receiver<Bytes>) {
        let (input, receiver) = Input::channel_for_test();
        let mut term = Terminal::live(Size::DEFAULT, Some(input));
        term.set_writable(true);
        (term, receiver)
    }

    #[test]
    fn alternate_screen_uses_cursor_keys_when_alternate_scroll_is_enabled() {
        let (mut term, mut input) = terminal();
        term.output(b"\x1b[?1049h\x1b[?1007l");
        term.scroll(precise(1.0));
        assert!(input.try_recv().is_err());
        assert_eq!(term.render().display_offset, 0);

        term.output(b"\x1b[?1007h");
        term.scroll(precise(2.0));
        assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[A\x1b[A");

        term.output(b"\x1b[?1h");
        term.scroll(precise(-1.0));
        assert_eq!(&input.try_recv().unwrap()[..], b"\x1bOB");
        assert_eq!(term.render().display_offset, 0);

        term.output(b"\x1b[?1049l");
        term.scroll(precise(1.0));
        assert!(input.try_recv().is_err());
    }

    #[test]
    fn mouse_tracking_reports_wheel_presses_instead_of_alternate_scroll() {
        for tracking in [1000, 1002, 1003] {
            let (mut term, mut input) = terminal();
            term.output(format!("\x1b[?1049h\x1b[?1007h\x1b[?{tracking}h\x1b[?1006h").as_bytes());
            let at = |event: WheelEvent| event.at(CELL_WIDTH * 2.2, CELL_HEIGHT * 3.2);
            term.scroll(at(precise(2.0)));
            assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[<64;3;4M\x1b[<64;3;4M");
            term.scroll(at(precise(-1.0)).mods(Mods { shift: true, alt: true, ctrl: true, ..Mods::default() }));
            assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[<93;3;4M");
            term.scroll(at(WheelEvent::new(CELL_WIDTH, 0.0).precise(true)));
            assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[<66;3;4M");
            assert_eq!(term.render().display_offset, 0);
        }
    }

    #[test]
    fn mouse_tracking_also_honors_the_legacy_coordinate_encodings() {
        let (mut term, mut input) = terminal();
        term.output(b"\x1b[?1000h");
        term.scroll(precise(1.0).at(4.0, CELL_HEIGHT));
        assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[M\x60\x21\x22");

        term.resize(Size { cols: 512, rows: 256 });
        let event = precise(1.0).at(250.5 * CELL_WIDTH, 0.0);
        term.scroll(event);
        assert!(input.try_recv().is_err());
        term.output(b"\x1b[?1005h");
        term.scroll(event);
        assert_eq!(&input.try_recv().unwrap()[..], "\x1b[M\x60\u{11b}!".as_bytes());
    }

    #[test]
    fn fractional_trackpad_motion_accumulates_and_opposite_motion_reverses_it() {
        let mut term = Terminal::new(Size { cols: 10, rows: 2 });
        term.output(b"one\r\ntwo\r\nthree\r\nfour");
        term.scroll(precise(0.75));
        term.scroll(precise(-0.25));
        assert_eq!(term.render().display_offset, 0);
        term.scroll(precise(0.5));
        assert_eq!(term.render().display_offset, 1);
        term.scroll(precise(-1.0));
        assert_eq!(term.render().display_offset, 0);
    }

    #[test]
    fn a_small_macos_notch_moves_three_rows_in_the_reported_direction() {
        assert_eq!(macos_wheel_cells(4.0, true), 3.0);
        assert_eq!(macos_wheel_cells(-4.0, true), -3.0);
        assert_eq!(macos_wheel_cells(80.0, true), 6.0);
    }

    #[test]
    fn primary_screen_uses_retained_replay_and_keeps_the_viewport_while_reading() {
        let (mut term, mut input) = terminal();
        term.resize(Size { cols: 20, rows: 3 });
        // The shim sends history before the screen in the same ANSI stream as live output.
        term.output(b"stale\r\nold\r\nscreen\r\n");
        term.output(b"\x1b[?1049l\x1b[H\x1b[2J\x1b[3Jfirst\r\n");
        term.output(b"second\r\nactive\r\ncurrent\r\nlast\x1b[m\x1b[3;5H");
        assert_eq!(term.render().display_offset, 0);
        let top = |term: &Terminal| term.render().display_iter.next().unwrap().cell.c;
        assert_eq!(top(&term), 'a');

        term.scroll(precise(100.0));
        assert_eq!(term.render().display_offset, 2);
        assert_eq!(top(&term), 'f');
        term.output(b"\r\nnew output");
        assert_eq!(term.render().display_offset, 3);
        assert_eq!(top(&term), 'f');
        assert!(input.try_recv().is_err());

        assert!(term.key(&rune::KeyEvent { key: rune::Key::Up, mods: Mods::default() }));
        assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[A");
        assert_eq!(term.render().display_offset, 0);
        term.output(b"\r\nmore output");
        assert_eq!(term.render().display_offset, 0);
    }

    #[test]
    fn primary_history_is_bounded_and_read_only_mouse_mode_keeps_it_scrollable() {
        let (mut term, mut input) = terminal();
        term.resize(Size { cols: 10, rows: 2 });
        term.output(&b"history\r\n".repeat(SCROLLBACK_LINES + 3));
        term.output(b"\x1b[?1000h\x1b[?1006h");
        term.scroll(precise(1.0));
        assert_eq!(&input.try_recv().unwrap()[..], b"\x1b[<64;1;1M");
        assert_eq!(term.render().display_offset, 0);
        term.set_writable(false);
        term.scroll(precise((SCROLLBACK_LINES + 100) as f32));
        assert_eq!(term.render().display_offset, SCROLLBACK_LINES);
        assert!(input.try_recv().is_err());
    }
}
