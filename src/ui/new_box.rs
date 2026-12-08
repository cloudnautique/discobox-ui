//! The New Box sheet: Rust's modal sheet around `psycho/newbox/view.tsx`, with the text fields
//! and the Create button placed in it by name.

use super::psycho::{self, new_box::NewBoxModel};
use super::widgets::{button, field, sheet};
use crate::app::State;
use crate::app::new_box::NewBox;
use crate::theme::{Palette, font};
use rune::{El, Tx, auto_grow, text_input};

fn draft(s: &mut State) -> &mut NewBox {
    s.new_box.as_mut().expect("new box is open")
}

pub(crate) fn initial_field(s: &State) -> &'static str {
    if s.new_box.as_ref().is_some_and(|d| !d.repository.text.is_empty()) {
        "new-box-prompt"
    } else {
        "new-box-repository"
    }
}

pub fn open(s: &mut State, tx: &mut Tx) {
    s.open_new_box();
    tx.focus(initial_field(s), false);
}

fn secret(s: &mut State, id: u64) -> &mut crate::app::new_box::SecretDraft {
    draft(s).secrets.iter_mut().find(|secret| secret.id == id).expect("secret draft is open")
}

/// The text fields and the Create button, which the script places by name (`slot`).
fn slots(model: &NewBoxModel, d: &NewBox, p: &Palette) -> Vec<(String, El)> {
    let repository = field("new-box-repository", &d.repository, "owner/repository or Git URL", false, p)
        .grow(1.0)
        .min_w(0.0)
        .disabled(d.creating)
        .color(p.text)
        .on_edit(|s: &mut State| &mut draft(s).repository);
    let input = text_input(&d.prompt, font::BODY)
        .key("new-box-prompt")
        .w_full()
        .wrap_anywhere()
        .placeholder("What would you like the agent to work on?", p.text_tertiary)
        .label("Starting prompt")
        .color(p.text)
        .disabled(d.creating)
        .reveal_caret_on_focus(true)
        .on_edit(|s: &mut State| &mut draft(s).prompt);
    let prompt = auto_grow(input, 5, 10).key("new-box-prompt-scroll");
    let create = button("new-box-create", &model.create_title, true, p)
        .default_button()
        .disabled(!model.can_create)
        .opacity(if model.can_create { 1.0 } else { 0.5 })
        .on_press(|s: &mut State| s.create_new_box());
    let mut slots =
        vec![("repository".to_owned(), repository), ("prompt".to_owned(), prompt), ("create".to_owned(), create)];
    for item in &d.secrets {
        let id = item.id;
        let name = field(&format!("new-box-environment-{id}"), &item.environment, "OBOT_MCP_TOKEN", true, p)
            .disabled(d.creating)
            .color(p.text)
            .on_edit(move |s: &mut State| &mut secret(s, id).environment);
        let host = field(&format!("new-box-allowed-host-{id}"), &item.host, "mcp.example.com", false, p)
            .disabled(d.creating)
            .color(p.text)
            .on_edit(move |s: &mut State| &mut secret(s, id).host);
        let token = field(&format!("new-box-secret-value-{id}"), &item.token, "Paste token", false, p)
            .secure()
            .disabled(d.creating)
            .color(p.text)
            .on_edit(move |s: &mut State| &mut secret(s, id).token);
        slots.push((format!("environment-{id}"), name));
        slots.push((format!("host-{id}"), host));
        slots.push((format!("token-{id}"), token));
    }
    slots
}

/// The sheet: the script's body in Rust's modal frame.
pub fn view(s: &State, d: &NewBox, height: f32, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return super::new_box_oracle::view(s, d, height, p);
    }
    let model = psycho::new_box::model(s, d, height);
    let body = psycho::with_slots(slots(&model, d, p), || s.psycho.render("newBox", &model, p));
    sheet("new-box", 560.0, body, p, |s: &mut State| s.close_new_box())
}
