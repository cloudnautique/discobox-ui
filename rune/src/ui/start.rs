//! "Start this box?" (`BoxStartPrompt`, §2.11): opening a stopped box from the chooser.

use super::icons;
use super::widgets::{button, confirmation, sheet, spinner, subject};
use crate::app::{StartPrompt, State};
use crate::theme::{Palette, font};
use rune::{El, el, icon, row, text};

pub fn start_prompt(s: &State, prompt: &StartPrompt, p: &Palette) -> El {
    let running = s.start_prompt_running();
    let current = s.start_prompt_current();
    let name = s.box_title(&prompt.target);
    let mut content = rune::col().gap(12.0).child(subject(&name, &icons::PACKAGE, p)).child(
        text(if running {
            "The box is already running. Open it to continue working."
        } else {
            "Start the box to continue working, or view its saved terminal without starting it."
        })
        .font(font::CALLOUT)
        .color(p.text_secondary)
        .wrap(),
    );
    if let Some(failure) = &prompt.failure {
        content = content.child(row().gap(6.0).child(icon(&icons::ALERT, 13.0).color(p.warning)).child(
            text(failure.clone()).key("start-failure").font(font::CALLOUT).color(p.warning).wrap().selectable(true),
        ));
    } else if !current {
        content = content.child(
            text("The computer’s connection or the box changed. Cancel and choose the box again.")
                .font(font::CALLOUT)
                .color(p.warning)
                .wrap(),
        );
    }
    if prompt.working {
        content = content.child(
            row()
                .gap(8.0)
                .center_y()
                .child(spinner(14.0, p))
                .child(text("Starting box…").font(font::CALLOUT).color(p.text_secondary)),
        );
    }
    let working = prompt.working;
    let mut footer = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(button("start-cancel", "Cancel", false, p).disabled(working).on_press(move |s: &mut State| {
            if !working {
                s.start_prompt = None
            }
        }))
        .child(el().grow(1.0));
    if !running {
        let enabled = !working && current;
        footer = footer.child(button("start-view-saved", "View Saved", false, p).disabled(!enabled).on_press(
            move |s: &mut State| {
                if enabled {
                    s.start_prompt_view_saved()
                }
            },
        ));
    }
    let can_start =
        running || (!working && current && s.can_box_action(&prompt.target, crate::app::actions::Action::Start));
    footer = footer.child(
        button("start-confirm", if running { "Open Box" } else { "Start & Open" }, true, p)
            .default_button()
            .disabled(!can_start)
            .on_press(|s: &mut State| s.start_prompt_confirm()),
    );
    let title = if running { "Box is running" } else { "Start this box?" };
    sheet(
        "start-prompt",
        560.0,
        confirmation(title, &icons::PLAY, Some(&prompt.computer), content, footer, p),
        p,
        move |s: &mut State| {
            if !working {
                s.start_prompt = None
            }
        },
    )
}
