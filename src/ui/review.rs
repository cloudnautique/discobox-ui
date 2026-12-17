//! The parts of a review in the pane that stay Rust (Act 6 SPEC §6): its text fields, and the
//! consent text, whose end must scroll into view before approving (*Read to the end to enable
//! approval.*). `psycho/asks/review.tsx` places them by name (`slot`).

use super::widgets;
use crate::app::State;
use crate::features::approvals::{Field, Review, ReviewEdit};
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, col, el, text};

/// The review's slots: `review-consent`, `review-token`, `review-secret-name` and `review-seconds`.
pub fn slots(review: &Review, p: &Palette) -> Vec<(String, El)> {
    let mut slots = vec![("review-token".to_owned(), token(review, p))];
    if review.item().consent() {
        slots.push(("review-consent".to_owned(), consent(review, p)));
    }
    if review.creating() {
        let name = widgets::field("review-secret-name", review.name(), "Credential name", false, p)
            .disabled(review.busy())
            .on_edit(|s: &mut State| s.approvals.field(Field::Name).unwrap());
        slots.push(("review-secret-name".to_owned(), name));
    }
    if review.duration() == "custom" {
        let seconds = widgets::field("review-seconds", review.duration_custom(), "Seconds", true, p)
            .disabled(review.busy())
            .on_edit(|s: &mut State| s.approvals.field(Field::Duration).unwrap());
        slots.push(("review-seconds".to_owned(), seconds));
    }
    slots
}

/// A new or replacement token: a secure field, emptied once it has been sent.
fn token(review: &Review, p: &Palette) -> El {
    widgets::field("review-token", review.token(), "Token", true, p)
        .secure()
        .disabled(review.busy())
        .on_edit(|s: &mut State| s.approvals.field(Field::Token).unwrap())
}

/// What leadership, API access or a refresh means, and the request in full. Approving waits until
/// its end has been in view.
fn consent(review: &Review, p: &Palette) -> El {
    let title = match review.item().kind() {
        "adoption" => "This request lets the requester manage the task named below.",
        "apiAccess" => "The requester will be able to use the Discobox API.",
        _ => "Enter a replacement for the shared credential.",
    };
    let content = col()
        .gap(8.0)
        .w_full()
        .padding(12.0)
        .child(text(title).font(font::CALLOUT_MEDIUM).color(p.text).wrap())
        .child(
            text(crate::ui::psycho::review::pretty(&review.item().data))
                .font(font::MONO_CAPTION)
                .color(p.text_secondary)
                .selectable(true)
                .wrap_anywhere(),
        )
        .child(el().h(1.0).on_layout(|s: &mut State, [_, y, _, _]| {
            s.approvals.edit(ReviewEdit::ConsentPosition { position: y, viewport: false });
        }));
    content
        .max_h(220.0)
        .scroll(ScrollSpec::default())
        .radius(10.0)
        .fill(p.hover)
        .w_full()
        .key("review-consent")
        .on_layout(|s: &mut State, [_, y, _, h]| {
            s.approvals.edit(ReviewEdit::ConsentPosition { position: y + h, viewport: true });
        })
}
