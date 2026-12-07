//! The Commands sheet (UX-SPEC §3.4): every shortcut, and the leader commands, which run when
//! clicked.

use super::widgets::{button, sheet};
use crate::app::State;
use crate::theme::Palette;
use rune::{El, col, el, row};
#[cfg(test)]
use {
    super::icons,
    crate::keys::{AppAction, Command, display},
    crate::theme::font,
    rune::{Cursor, ScrollSpec, Tx, icon, text},
};

pub fn commands(s: &State, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return rust_commands(s, p);
    }
    let footer = row().w_full().px(20.0).py(14.0).child(el().grow(1.0)).child(
        button("commands-done", "Done", true, p).default_button().on_press(|s: &mut State| s.commands_open = false),
    );
    let content =
        col().w_full().child(s.psycho.render("commands", &super::psycho::commands::model(s), p)).child(footer);
    sheet("commands", 560.0, content, p, |s: &mut State| s.commands_open = false)
}

#[cfg(test)]
fn rust_commands(s: &State, p: &Palette) -> El {
    let header = row()
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(10.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::KEYBOARD, 16.0).color(p.accent))
        .child(text("Workspace commands").font(font::HEADLINE).color(p.text));

    let heading = |t: &str| text(t.to_string()).font(font::HEADLINE).color(p.text);
    let caption = |t: String| text(t).font(font::CAPTION).color(p.text_secondary).wrap().w_full();

    let mut list = col().w_full().px(20.0).pb(16.0).gap(10.0);
    list = list
        .child(heading(if cfg!(target_os = "macos") { "macOS shortcuts" } else { "Shortcuts" }))
        .child(caption("Press these shortcuts directly; no leader needed.".into()));
    for a in AppAction::ALL {
        let spec = s.shortcuts.0.get(&a).cloned().unwrap_or_else(|| a.default_chord().to_string());
        let keys = if spec.trim().is_empty() { "—".to_string() } else { display(&spec) };
        list = list.child(
            row()
                .w_full()
                .child(text(a.title()).font(font::BODY).color(p.text).grow(1.0))
                .child(text(keys).font(font::MONO_CAPTION).color(p.text_secondary)),
        );
    }
    list = list.child(el().w_full().h(1.0).fill(p.border)).child(heading("Leader shortcuts")).child(caption(format!(
        "Press {}, release it, then press a key below. Press the leader twice to send it to the terminal.",
        display(&s.bindings.leader_label())
    )));
    for c in Command::ALL {
        let keys = s.bindings.bindings.get(&c).cloned().unwrap_or_else(|| c.default_keys().to_string());
        list = list.child(
            row()
                .key(format!("command-{c:?}"))
                .w_full()
                .py(2.0)
                .radius(4.0)
                .cursor(Cursor::Pointer)
                .hover_fill(p.hover)
                .role("button")
                .label(c.title())
                .on_press_tx(move |s: &mut State, tx: &mut Tx| {
                    s.commands_open = false;
                    crate::run_command(s, c, tx);
                })
                .child(text(c.title()).font(font::BODY).color(p.text).grow(1.0))
                .child(text(keys).font(font::MONO).color(p.text_secondary)),
        );
    }

    let footer = row().w_full().px(20.0).py(14.0).child(el().grow(1.0)).child(
        button("commands-done", "Done", true, p).default_button().on_press(|s: &mut State| s.commands_open = false),
    );

    let content = col()
        .w_full()
        .child(header)
        .child(el().w_full().max_h(560.0).scroll(ScrollSpec::default()).child(list))
        .child(footer);
    sheet("commands", 560.0, content, p, |s: &mut State| s.commands_open = false)
}
