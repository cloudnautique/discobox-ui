//! The Tasks page (`psycho/taskboard/view.tsx`): Rust's search field, which the script places as
//! the `taskboard-search` slot. Text input stays in Rust.

use super::icons;
use crate::app::State;
use crate::theme::{Palette, font};
use rune::{Cursor, El, Key, Tx, el, icon, row, text_input};

/// The page, with its search field in its slot.
pub fn page(s: &State, animate_lights: bool, p: &Palette) -> El {
    let model = super::psycho::taskboard::model(s, animate_lights);
    super::psycho::with_slots(vec![("taskboard-search".to_owned(), search(s, p))], || {
        s.psycho.render("taskboard", &model, p)
    })
}

/// *Search tasks*: narrows the page to the names that match as you type. Esc, or ×, empties it.
fn search(s: &State, p: &Palette) -> El {
    let edit = s.taskboard.search();
    let field = text_input(edit, font::CALLOUT)
        .single_line()
        .key("taskboard-search")
        .color(p.text)
        .placeholder("Search tasks", p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .grow(1.0)
        .min_w(0.0)
        .label("Search tasks")
        .on_edit(|s: &mut State| s.taskboard.search_mut())
        .on_input_key(|s: &mut State, ev: &rune::KeyEvent, _: &mut Tx| {
            let clear = ev.key == Key::Escape && !s.taskboard.search().text.is_empty();
            if clear {
                s.taskboard.clear();
            }
            clear
        });
    let mut bar = row()
        .key("taskboard-search-bar")
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .fill(p.selection)
        .child(icon(&icons::line::SEARCH, 14.0).color(p.text_tertiary))
        .child(field);
    if !edit.text.is_empty() {
        bar = bar.child(
            el().key("taskboard-search-clear")
                .size(16.0, 16.0)
                .center()
                .radius(8.0)
                .hover_fill(p.hover)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Clear the search")
                .on_press(|s: &mut State| s.taskboard.clear())
                .child(icon(&icons::X, 9.0).color(p.text_secondary)),
        );
    }
    bar
}
