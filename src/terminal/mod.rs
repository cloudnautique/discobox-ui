//! VT state shared by the local demo and the live terminal.

mod demo;
mod input;
mod wheel;
pub use input::{Edit, edit_key};

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config, RenderableContent, Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, Rgb};
use std::cell::RefCell;

pub const CELL_WIDTH: f32 = 7.8;
pub const CELL_HEIGHT: f32 = 18.0;
const SCROLLBACK_LINES: usize = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl Size {
    pub const DEFAULT: Size = Size { cols: 80, rows: 24 };

    pub fn from_points(width: f32, height: f32) -> Self {
        Self { cols: ((width / CELL_WIDTH) as u16).clamp(2, 512), rows: ((height / CELL_HEIGHT) as u16).clamp(1, 256) }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.cols)
    }
}

#[derive(Default)]
struct Replies(std::rc::Rc<RefCell<Vec<Event>>>);

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(_) | Event::TextAreaSizeRequest(_) | Event::ColorRequest(..) => {
                self.0.borrow_mut().push(event);
            }
            _ => {}
        }
    }
}

pub struct Terminal {
    grid: Term<Replies>,
    replies: std::rc::Rc<RefCell<Vec<Event>>>,
    parser: Processor,
    size: Size,
    demo: Option<demo::Prompt>,
    input: Option<crate::client::attach::Input>,
    writable: bool,
    wheel: wheel::Wheel,
    select_title_after_layout: bool,
    revision: u64,
}

impl Terminal {
    fn new(size: Size) -> Self {
        let listener = Replies::default();
        let replies = listener.0.clone();
        Self {
            grid: Term::new(Config { scrolling_history: SCROLLBACK_LINES, ..Config::default() }, &size, listener),
            replies,
            parser: Processor::new(),
            size,
            demo: None,
            input: None,
            writable: false,
            wheel: wheel::Wheel::default(),
            select_title_after_layout: false,
            revision: 0,
        }
    }

    pub fn demo(size: Size, agent: bool) -> Self {
        let mut terminal = Self::new(size);
        terminal.writable = true;
        terminal.demo = Some(demo::Prompt::default());
        terminal.output(if agent { demo::AGENT.as_bytes() } else { demo::SHELL.as_bytes() });
        terminal
    }

    pub fn live(size: Size, input: Option<crate::client::attach::Input>) -> Self {
        let mut terminal = Self::new(size);
        terminal.input = input;
        terminal
    }

    pub fn set_writable(&mut self, writable: bool) {
        if self.writable != writable {
            self.wheel = wheel::Wheel::default();
            self.writable = writable;
        }
    }

    /// Changes whenever what the terminal draws can: output, size, selection, scrolling.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn resize(&mut self, size: Size) {
        self.revision = self.revision.wrapping_add(1);
        if self.size != size {
            self.grid.resize(size);
            self.size = size;
        }
        if std::mem::take(&mut self.select_title_after_layout) {
            self.select_demo_title();
        }
    }

    pub fn select_demo_title_scene(&mut self) {
        // Headless can capture either before its first layout callback or after settling.
        self.select_demo_title();
        self.select_title_after_layout = true;
    }

    fn select_demo_title(&mut self) {
        self.select_at(0.0, 0.0, true, 1);
        self.select_at(11.9 * CELL_WIDTH, 0.0, false, 1);
    }

    pub fn output(&mut self, bytes: &[u8]) {
        self.revision = self.revision.wrapping_add(1);
        let wheel_modes = TermMode::ALT_SCREEN | TermMode::MOUSE_MODE | TermMode::ALTERNATE_SCROLL;
        let old_wheel_modes = *self.grid.mode() & wheel_modes;
        self.parser.advance(&mut self.grid, bytes);
        if *self.grid.mode() & wheel_modes != old_wheel_modes {
            self.wheel = wheel::Wheel::default();
        }
        // Drain parser replies after the escape sequence has changed the terminal's state.
        let replies = self.replies.take();
        for event in replies {
            let reply = match event {
                Event::PtyWrite(text) => text,
                Event::TextAreaSizeRequest(format) => format(WindowSize {
                    num_lines: self.size.rows,
                    num_cols: self.size.cols,
                    cell_width: CELL_WIDTH.round() as u16,
                    cell_height: CELL_HEIGHT as u16,
                }),
                Event::ColorRequest(index, format) => {
                    format(self.render().colors[index].unwrap_or_else(|| palette_rgb(index)))
                }
                _ => continue,
            };
            self.send(reply.into_bytes(), false);
        }
    }

    fn send(&mut self, bytes: Vec<u8>, user_input: bool) {
        if !self.writable || self.input.as_ref().is_some_and(|input| !input.send(&bytes)) {
            return;
        }
        if user_input {
            self.wheel = wheel::Wheel::default();
            self.grid.scroll_display(Scroll::Bottom);
            self.grid.selection = None;
        }
        if let Some(demo) = &mut self.demo
            && user_input
        {
            let echo = demo.input(&bytes);
            self.output(&echo);
        }
    }

    pub fn render(&self) -> RenderableContent<'_> {
        self.grid.renderable_content()
    }

    pub fn send_literal(&mut self, byte: u8) {
        self.send(vec![byte], true);
    }

    pub fn all_text(&self) -> String {
        let start = Point::new(self.grid.topmost_line(), Column(0));
        let end = Point::new(self.grid.bottommost_line(), self.grid.last_column());
        let mut text = self.grid.bounds_to_string(start, end);
        text.truncate(text.trim_end().len());
        const LIMIT: usize = 8 << 20;
        if text.len() > LIMIT {
            let offset = text.ceil_char_boundary(text.len() - LIMIT);
            text.drain(..offset);
        }
        text
    }

    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        use alacritty_terminal::term::cell::Flags;

        if x < 0.0 || y < 0.0 {
            return None;
        }
        let column = (x / CELL_WIDTH) as usize;
        let row = (y / CELL_HEIGHT) as i32;
        if column >= self.grid.columns() || row >= self.grid.screen_lines() as i32 {
            return None;
        }
        let grid = self.grid.grid();
        let target = Line(row - grid.display_offset() as i32);
        let cell = &grid[Point::new(target, Column(column))];
        if let Some(link) = cell.hyperlink() {
            return Some(link.uri().into());
        }

        let mut line = target;
        while line > self.grid.topmost_line()
            && grid[line - 1i32][self.grid.last_column()].flags.contains(Flags::WRAPLINE)
        {
            line -= 1;
        }
        let mut content = String::new();
        let mut byte = None;
        while line <= self.grid.bottommost_line() {
            for col in 0..self.grid.columns() {
                let cell = &grid[line][Column(col)];
                if !cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER | Flags::HIDDEN) {
                    if line == target && col == column {
                        byte = Some(content.len());
                    }
                    content.push(cell.c);
                }
            }
            if !grid[line][self.grid.last_column()].flags.contains(Flags::WRAPLINE) {
                break;
            }
            line += 1;
        }
        let byte = byte?;
        crate::features::services::terminal_links(&content)
            .find_map(|(range, url)| range.contains(&byte).then(|| url.to_string()))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.grid.selection_to_string()
    }

    pub fn select_all(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        let mut selection =
            Selection::new(SelectionType::Simple, Point::new(self.grid.topmost_line(), Column(0)), Side::Left);
        selection.update(Point::new(self.grid.bottommost_line(), self.grid.last_column()), Side::Right);
        self.grid.selection = Some(selection);
    }

    pub fn select_at(&mut self, x: f32, y: f32, start: bool, clicks: u32) {
        self.revision = self.revision.wrapping_add(1);
        let col = ((x / CELL_WIDTH) as usize).min(self.grid.last_column().0);
        let line = ((y / CELL_HEIGHT) as usize).min(self.grid.bottommost_line().0 as usize);
        let point = Point::new(Line(line as i32 - self.grid.grid().display_offset() as i32), Column(col));
        let side = if x / CELL_WIDTH - col as f32 >= 0.5 { Side::Right } else { Side::Left };
        if start {
            let kind = match clicks {
                1 => SelectionType::Simple,
                2 => SelectionType::Semantic,
                _ => SelectionType::Lines,
            };
            self.grid.selection = Some(Selection::new(kind, point, side));
        } else if let Some(selection) = &mut self.grid.selection {
            selection.update(point, side);
        }
    }
}

pub fn palette_rgb(index: usize) -> Rgb {
    const ANSI: [[u8; 3]; 16] = [
        [31, 24, 37],
        [235, 103, 116],
        [131, 208, 145],
        [226, 187, 112],
        [122, 162, 247],
        [194, 143, 226],
        [111, 201, 204],
        [218, 207, 224],
        [112, 97, 122],
        [255, 131, 143],
        [159, 235, 166],
        [250, 215, 144],
        [155, 188, 255],
        [219, 169, 250],
        [144, 226, 228],
        [244, 236, 249],
    ];
    let [r, g, b] = match index {
        0..=15 => ANSI[index],
        16..=231 => {
            let n = index - 16;
            let ramp = [0, 95, 135, 175, 215, 255];
            [ramp[n / 36], ramp[(n / 6) % 6], ramp[n % 6]]
        }
        232..=255 => [8 + (index as u8 - 232) * 10; 3],
        257 | 268 => [10, 4, 16],
        259..=266 => ANSI[index - 259].map(|v| v / 2),
        _ => [244, 236, 249],
    };
    Rgb { r, g, b }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_parser_state_between_chunks_and_restores_the_main_screen() {
        let mut term = Terminal::new(Size { cols: 10, rows: 2 });
        term.output(b"\x1b[31");
        term.output(b"mhello\x1b[m");
        assert_eq!(
            term.grid.grid()[Line(0)][Column(0)].fg,
            alacritty_terminal::vte::ansi::Color::Named(alacritty_terminal::vte::ansi::NamedColor::Red,)
        );
        term.output(b"\x1b[?1049h\x1b[Hother");
        assert_eq!(term.grid.grid()[Line(0)][Column(0)].c, 'o');
        term.output(b"\x1b[?1049l");
        assert_eq!(term.grid.grid()[Line(0)][Column(0)].c, 'h');
    }

    #[test]
    fn the_revision_moves_with_everything_the_terminal_draws() {
        let mut term = Terminal::new(Size { cols: 10, rows: 2 });
        let mut last = term.revision();
        let mut moved = |term: &Terminal| {
            let now = term.revision();
            let did = now != last;
            last = now;
            did
        };
        term.output(b"hi");
        assert!(moved(&term), "output");
        term.resize(Size { cols: 12, rows: 3 });
        assert!(moved(&term), "resize");
        term.select_at(0.0, 0.0, true, 1);
        assert!(moved(&term), "selection");
        term.scroll(rune::WheelEvent::new(0.0, CELL_HEIGHT).precise(true));
        assert!(moved(&term), "scroll");
    }

    #[test]
    fn scrolls_and_copies_across_screen_and_history() {
        let mut term = Terminal::new(Size { cols: 10, rows: 2 });
        term.output("wide 界\r\nsecond\r\nthird".as_bytes());
        term.scroll(rune::WheelEvent::new(0.0, CELL_HEIGHT).precise(true));
        assert_eq!(term.render().display_offset, 1);
        term.select_at(0.0, 0.0, true, 1);
        term.select_at(6.9 * CELL_WIDTH, CELL_HEIGHT, false, 1);
        assert_eq!(term.selected_text().as_deref(), Some("wide 界\nsecond"));
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn links_resolve_from_terminal_cells_and_keep_wrapped_paths() {
        let mut terminal = Terminal::new(Size { cols: 20, rows: 5 });
        terminal.output(b"$ http://localhost:5173/a?b=2\r\n\x1b]8;;https://127.0.0.1:443/\x1b\\Website\x1b]8;;\x1b\\");
        assert_eq!(terminal.link_at(6.0 * CELL_WIDTH, 0.0).as_deref(), Some("http://localhost:5173/a?b=2"));
        assert_eq!(terminal.link_at(1.0 * CELL_WIDTH, CELL_HEIGHT).as_deref(), Some("http://localhost:5173/a?b=2"));
        assert_eq!(terminal.link_at(1.0 * CELL_WIDTH, 2.0 * CELL_HEIGHT).as_deref(), Some("https://127.0.0.1:443/"));
        assert!(terminal.link_at(0.0, 0.0).is_none());
    }
}
