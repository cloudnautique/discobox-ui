use super::icons;
use super::widgets::{button, confirmation, sheet, spinner};
use crate::app::State;
use crate::client::attach::Status;
use crate::features::terminals::Slot;
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

pub fn strip(s: &State, slot: Slot, p: &Palette) -> El {
    let Some(status) = s.terminal_status(slot) else { return el() };
    let (title, message, glyph, reconnect, copy) = match status {
        Status::Connecting => ("Connecting terminal…", "", None, false, false),
        Status::Reconnecting(message) => ("Reconnecting terminal…", message.as_str(), None, true, false),
        Status::Disconnected(message) | Status::Ended(message) => {
            ("Terminal disconnected · output is read-only", message.as_str(), Some(&icons::ALERT), true, true)
        }
        Status::Stalled => {
            ("Terminal output stalled · output is read-only", "", Some(&icons::PAUSE_CIRCLE), true, true)
        }
        Status::Connected if s.previous_terminal(slot).is_some() => {
            return row().w_full().pt(6.0).child(el().grow(1.0)).child(previous_button(slot, p));
        }
        Status::Connected => return el(),
    };
    let mut description = col().grow(1.0).gap(3.0).min_w(0.0).child(
        row()
            .gap(6.0)
            .center_y()
            .child(match glyph {
                Some(glyph) => icon(glyph, 12.0).color(p.warning),
                None => spinner(12.0, p),
            })
            .child(text(title).font(font::CAPTION).color(p.text)),
    );
    if !message.is_empty() {
        description = description
            .child(text(message.to_owned()).font(font::CAPTION).color(p.text_secondary).max_lines(2).selectable(true));
    }
    let mut bar = row()
        .key(if slot == Slot::Task { "task-terminal-attach-status" } else { "terminal-attach-status" })
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(description);
    if copy {
        bar = bar.child(
            button(if slot == Slot::Task { "task-terminal-copy" } else { "terminal-copy" }, "Copy Text", false, p)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Some(terminal) = s.terminal_in(slot) {
                        tx.copy(terminal.all_text());
                    }
                }),
        );
        if s.previous_terminal(slot).is_some() {
            bar = bar.child(previous_button(slot, p));
        }
    }
    if reconnect {
        bar = bar.child(
            button(
                if slot == Slot::Task { "task-terminal-reconnect" } else { "terminal-reconnect" },
                "Reconnect now",
                false,
                p,
            )
            .on_press(move |s: &mut State| s.reconnect_terminal(slot)),
        );
    }
    bar
}

fn previous_button(slot: Slot, p: &Palette) -> El {
    button(
        if slot == Slot::Task { "task-terminal-previous" } else { "terminal-previous" },
        "Previous Output…",
        false,
        p,
    )
    .on_press(move |s: &mut State| s.terminals.set_previous_open(Some(slot)))
}

pub fn previous_output(s: &State, p: &Palette) -> El {
    let Some(slot) = s.terminals.previous_open() else { return el() };
    let Some(output) = s.previous_terminal(slot) else { return el() };
    let content = col().h(440.0).w_full().radius(6.0).fill(p.terminal_bg).child(
        col()
            .w_full()
            .padding(12.0)
            .child(text(output.to_owned()).font(font::MONO).color(p.terminal_fg).wrap().selectable(true))
            .scroll(ScrollSpec::default())
            .grow(1.0)
            .min_h(0.0),
    );
    let footer = row()
        .w_full()
        .gap(8.0)
        .child(el().grow(1.0))
        .child(button("terminal-previous-copy", "Copy", false, p).on_press(move |s: &mut State, tx: &mut Tx| {
            if let Some(output) = s.previous_terminal(slot) {
                tx.copy(output);
            }
        }))
        .child(
            button("terminal-previous-done", "Done", true, p)
                .on_press(|s: &mut State| s.terminals.set_previous_open(None)),
        );
    sheet(
        "terminal-previous-output",
        760.0,
        confirmation(
            "Previous terminal output",
            &icons::TERMINAL,
            Some("Saved locally before reconnecting"),
            content,
            footer,
            p,
        ),
        p,
        |s: &mut State| s.terminals.set_previous_open(None),
    )
}
