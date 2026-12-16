//! The new shell's sidebar (nav B): Rust's frame around `psycho/shell/sidebar.tsx`, and the handle
//! on its right edge that resizes it.

use super::icons;
use super::psycho::usage::Number;
use super::psycho::{shell, with_slots};
use crate::app::State;
use crate::theme::{Palette, font};
use rune::{Cursor, El, Key, Phase, Tx, el, icon, row, text_input};

pub use crate::features::sidebar::resize::{HANDLE, WIDTH, width};
/// An arrow key moves the edge this far.
const STEP: f32 = 8.0;

/// What the sidebar shows is its whole model, so the model is the memo's key: a collapsed section,
/// the archived disclosure, usage, a filter or any other input that changes a row changes the key
/// (cx:t38, cc:t56). A key of chosen parts missed some of them and left a warm sidebar stale. The
/// live width is part of the model.
pub fn sidebar(s: &State, animate_lights: bool, window: f32, p: &Palette) -> El {
    let mut model = shell::model(s, animate_lights);
    model.width = Number(f64::from(width(s.prefs.shell_sidebar_width, window)));
    rune::memo(
        "js:ui:shellSidebar",
        (
            &model,
            animate_lights,
            p.dark,
            // A hot-reloaded script shows without anything else changing.
            s.psycho.version(),
        ),
        || with_slots(vec![("side-search".to_owned(), search(s, p))], || s.psycho.render("shellSidebar", &model, p)),
    )
}

/// *Find a box*: narrows the list as you type. Esc, or ×, empties it.
fn search(s: &State, p: &Palette) -> El {
    let edit = s.sidebar.search();
    let field = text_input(edit, font::CALLOUT)
        .single_line()
        .key("side-search")
        .color(p.text)
        .placeholder("Find a task", p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .grow(1.0)
        .min_w(0.0)
        .label("Find a task")
        .on_edit(|s: &mut State| s.sidebar.search_mut())
        .on_input_key(|s: &mut State, ev: &rune::KeyEvent, _: &mut Tx| {
            let clear = ev.key == Key::Escape && !s.sidebar.search().text.is_empty();
            if clear {
                s.sidebar.search_mut().replace_text("");
            }
            clear
        });
    let mut bar = row()
        .key("side-search-bar")
        .w_full()
        .h(28.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .fill(p.selection)
        .child(icon(&icons::line::SEARCH, 13.0).color(p.text_tertiary))
        .child(field);
    if !edit.text.is_empty() {
        bar = bar.child(
            el().key("side-search-clear")
                .size(16.0, 16.0)
                .center()
                .radius(8.0)
                .hover_fill(p.hover)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Clear the search")
                .on_press(|s: &mut State| s.sidebar.search_mut().replace_text(""))
                .child(icon(&icons::X, 9.0).color(p.text_secondary)),
        );
    }
    bar
}

/// The drag handle on the sidebar's right edge, a child of the edge's line. Dragging sets the width, an arrow key moves it by
/// eight, a double press brings back the default. The drag is cumulative from the press, so the
/// width follows the pointer; each result is kept within this window's bounds.
pub fn handle(s: &State, window: f32) -> El {
    let now = width(s.prefs.shell_sidebar_width, window);
    el().key("sidebar-resize")
        .w(HANDLE)
        .h_full()
        .cursor(Cursor::ResizeEw)
        .role("separator")
        .label("Resize the sidebar")
        .help("Drag to resize the sidebar. Arrow keys nudge it, double-click resets it.")
        .focusable(true)
        .absolute(-(HANDLE - 1.0) / 2.0, 0.0)
        .on_drag(move |s: &mut State, drag, _| match drag.phase {
            Phase::Down => s.sidebar.set_resize_origin(Some(now)),
            Phase::Move => {
                if let Some(origin) = s.sidebar.resize_origin() {
                    s.set_shell_sidebar_width(Some(origin + drag.dx), window, false);
                }
            }
            Phase::Up => {
                s.sidebar.set_resize_origin(None);
                s.prefs_changed();
            }
        })
        .on_key(move |s: &mut State, ev, _| {
            let to = match ev.key {
                Key::Left => now - STEP,
                Key::Right => now + STEP,
                _ => return false,
            };
            s.set_shell_sidebar_width(Some(to), window, true);
            true
        })
        .on_double_press(|s: &mut State| s.set_shell_sidebar_width(None, 0.0, true))
}
