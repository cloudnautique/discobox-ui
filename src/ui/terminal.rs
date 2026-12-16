//! Rune view and input handlers for the VT grid.

use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color as AnsiColor, CursorShape};
use rune::{Color, El, Phase, TextStyle, col, el, icon, row, text};

use crate::app::State;
use crate::features::terminals::Slot;
use crate::terminal::{self, CELL_HEIGHT, CELL_WIDTH, Edit, Size, Terminal};
use crate::theme::{Palette, font};

pub const FOCUS_KEY: &str = "terminal-vt";
const TASK_FOCUS_KEY: &str = "task-terminal-vt";

pub fn focused_slot(key: Option<&str>) -> Option<Slot> {
    match key {
        Some(FOCUS_KEY) => Some(Slot::Workspace),
        Some(TASK_FOCUS_KEY) => Some(Slot::Task),
        _ => None,
    }
}

pub fn saved_strip(p: &Palette) -> El {
    row()
        .key("terminal-saved-status")
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(icon(&super::icons::CLOCK, 12.0).color(p.text_secondary))
        .child(text("Saved terminal state · Read only").font(font::CAPTION).color(p.text_secondary))
}

pub fn view(terminal: &Terminal, slot: Slot, p: &Palette) -> El {
    let focus_key = match slot {
        Slot::Workspace => FOCUS_KEY,
        Slot::Task => TASK_FOCUS_KEY,
    };
    let content = terminal.render();
    let mut pane = col()
        .key(focus_key)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .clip_rounded(0.0)
        .fill(color(content.colors, AnsiColor::Named(alacritty_terminal::vte::ansi::NamedColor::Background)))
        .focusable(true)
        .no_focus_ring()
        .label("Terminal")
        .cursor(rune::Cursor::Text)
        .on_layout(move |s: &mut State, [_, _, width, height]| {
            s.resize_terminal(slot, Size::from_points(width, height));
        })
        .on_drag(move |s: &mut State, drag, tx| {
            if drag.phase == Phase::Up
                && !drag.cancelled()
                && tx.mods().primary()
                && drag.dx.abs().max(drag.dy.abs()) <= 4.0
                && slot == Slot::Workspace
                && let Some(url) = s.terminal_in(slot).and_then(|term| term.link_at(drag.x, drag.y))
            {
                s.open_terminal_url(&url, tx);
                return;
            }
            if let Some(term) = s.terminal_mut_in(slot) {
                if drag.phase == Phase::Down {
                    tx.focus(focus_key, false);
                }
                term.select_at(drag.x, drag.y, drag.phase == Phase::Down, drag.clicks);
            }
        })
        .on_wheel(move |s: &mut State, ev, _| {
            if let Some(term) = s.terminal_mut_in(slot) {
                term.scroll(ev);
            }
            true
        })
        .on_paste(move |s: &mut State, text, _| {
            if let Some(term) = s.terminal_mut_in(slot) {
                term.paste(text);
            }
        })
        .on_key_preview(move |s: &mut State, ev, tx| {
            if s.new_box.is_some() {
                return false;
            }
            // In the task pane, keys the terminal can handle take precedence over app shortcuts.
            if slot == Slot::Workspace && crate::route_app_key(s, ev, tx) {
                return true;
            }
            // Typing to the agent tucks the new shell's floating panel out of the way; the key
            // still reaches the terminal.
            if slot == Slot::Workspace && terminal::edit_key(ev).is_none() {
                s.tuck_panel();
            }
            let Some(term) = s.terminal_mut_in(slot) else { return false };
            match terminal::edit_key(ev) {
                Some(Edit::Copy) => {
                    if let Some(text) = term.selected_text() {
                        tx.copy(text);
                    }
                }
                Some(Edit::SelectAll) => term.select_all(),
                Some(Edit::Paste) => {
                    let identity = s.terminal_scope_in(slot);
                    tx.read_clipboard(move |s: &mut State, clipboard, tx| {
                        if tx.focused() == Some(focus_key)
                            && identity == s.terminal_scope_in(slot)
                            && let Some(term) = s.terminal_mut_in(slot)
                        {
                            term.paste(clipboard.text());
                        }
                    });
                }
                None => return term.key(ev) || slot == Slot::Task && crate::route_app_key(s, ev, tx),
            }
            true
        });

    let mut run = None::<Run>;
    for item in content.display_iter {
        let cell = item.cell;
        let point = item.point;
        let x = point.column.0;
        let y = point.line.0 + content.display_offset as i32;
        let selected =
            content.selection.is_some_and(|s| s.contains_cell(&item, content.cursor.point, content.cursor.shape));
        let cursor = content.cursor.point == point && content.cursor.shape != CursorShape::Hidden;
        let style = Ink::new(cell, selected, cursor && content.cursor.shape == CursorShape::Block, content.colors, p);
        let spacer = cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
        if spacer {
            continue;
        }
        let width = if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
        // Leave fallback glyphs in their own cells. Their font advances can differ from JetBrains Mono.
        let join = width == 1 && cell.c.is_ascii() && cell.zerowidth().is_none();
        if run.as_ref().is_some_and(|r| !join || !r.join || r.y != y || r.x + r.width != x || r.ink != style) {
            pane = run.take().unwrap().draw(pane);
        }
        let r = run.get_or_insert_with(|| Run { x, y, width: 0, ink: style, text: String::new(), join });
        r.width += width;
        if cell.flags.contains(Flags::HIDDEN) || cell.c == '\t' {
            r.text.push(' ');
        } else {
            r.text.push(cell.c);
            if let Some(marks) = cell.zerowidth() {
                r.text.extend(marks);
            }
        }
    }
    if let Some(run) = run {
        pane = run.draw(pane);
    }
    let cursor = content.cursor;
    let y = cursor.point.line.0 + content.display_offset as i32;
    if (0..i32::from(terminal.size().rows)).contains(&y) {
        let x = cursor.point.column.0 as f32 * CELL_WIDTH;
        let y = y as f32 * CELL_HEIGHT;
        let fg = p.terminal_fg;
        pane = match cursor.shape {
            CursorShape::Beam => pane.child(el().absolute(x, y).size(1.5, CELL_HEIGHT).fill(fg)),
            CursorShape::Underline => {
                pane.child(el().absolute(x, y + CELL_HEIGHT - 2.0).size(CELL_WIDTH, 2.0).fill(fg))
            }
            CursorShape::HollowBlock => pane.child(el().absolute(x, y).size(CELL_WIDTH, CELL_HEIGHT).border(1.0, fg)),
            _ => pane,
        };
    }
    pane
}

#[derive(Clone, Copy, PartialEq)]
struct Ink {
    fg: Color,
    bg: Color,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
}

impl Ink {
    fn new(cell: &Cell, selected: bool, cursor: bool, colors: &Colors, p: &Palette) -> Self {
        use alacritty_terminal::vte::ansi::NamedColor;
        let mut fg = color(colors, cell.fg);
        let mut bg = color(colors, cell.bg);
        if cell.flags.contains(Flags::DIM) {
            fg = fg.alpha(0.6);
        }
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if selected {
            bg = p.accent.alpha(0.45);
        }
        if cursor {
            fg = p.terminal_bg;
            bg = color(colors, AnsiColor::Named(NamedColor::Cursor));
        }
        Self {
            fg,
            bg,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline: cell.flags.intersects(Flags::ALL_UNDERLINES) || cell.hyperlink().is_some(),
            strikeout: cell.flags.contains(Flags::STRIKEOUT),
        }
    }
}

struct Run {
    x: usize,
    y: i32,
    width: usize,
    ink: Ink,
    text: String,
    join: bool,
}

impl Run {
    fn draw(self, pane: El) -> El {
        let x = self.x as f32 * CELL_WIDTH;
        let y = self.y as f32 * CELL_HEIGHT;
        let width = self.width as f32 * CELL_WIDTH;
        let Ink { fg, bg, bold, italic, underline, strikeout } = self.ink;
        let font = TextStyle {
            italic,
            ..TextStyle::new(13.0, if bold { 700.0 } else { 400.0 })
                .mono()
                .lh(CELL_HEIGHT)
                .features("'liga' 0, 'calt' 0, 'kern' 0")
        };
        let mut run = el().absolute(x, y).size(width, CELL_HEIGHT).fill(bg);
        let glyphs = self.text.trim_end();
        if !glyphs.is_empty() {
            run = run.child(text(glyphs.to_owned()).font(font).color(fg).max_lines(1));
        }
        if underline {
            run = run.child(el().absolute(0.0, CELL_HEIGHT - 2.0).size(width, 1.0).fill(fg));
        }
        if strikeout {
            run = run.child(el().absolute(0.0, CELL_HEIGHT / 2.0).size(width, 1.0).fill(fg));
        }
        pane.child(run)
    }
}

fn color(colors: &Colors, color: AnsiColor) -> Color {
    let indexed = |index: usize| colors[index].unwrap_or_else(|| terminal::palette_rgb(index));
    let value = match color {
        AnsiColor::Named(name) => indexed(name as usize),
        AnsiColor::Indexed(index) => indexed(usize::from(index)),
        AnsiColor::Spec(rgb) => rgb,
    };
    let linear = |byte| rune::color::srgb_decode(f32::from(byte) / 255.0);
    Color { r: linear(value.r), g: linear(value.g), b: linear(value.b), a: 1.0 }
}
