//! The Commands sheet (UX-SPEC §3.4). Its header and lists are drawn by
//! `psycho/commands/sheet.tsx`; the sheet and its Done button, the default button, stay here.

use super::widgets::{button, sheet};
use crate::app::State;
use crate::theme::Palette;
use rune::{El, col, el, row};

pub fn commands(s: &State, p: &Palette) -> El {
    let footer = row().w_full().px(20.0).py(14.0).child(el().grow(1.0)).child(
        button("commands-done", "Done", true, p).default_button().on_press(|s: &mut State| s.commands_open = false),
    );
    let content =
        col().w_full().child(s.psycho.render("commands", &super::psycho::commands::model(s), p)).child(footer);
    sheet("commands", 560.0, content, p, |s: &mut State| s.commands_open = false)
}
