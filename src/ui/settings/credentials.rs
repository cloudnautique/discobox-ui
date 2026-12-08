use super::{button, field, sheet};
use crate::credentials::{Editor, Mode, expiry};
use crate::settings::Settings;
use crate::theme::{Palette, font};
use crate::ui::{icons, widgets};
use rune::{El, ScrollSpec, el, row};

/// The credential sheet: its body drawn by `psycho/settings/sheets.tsx`, with the title and the
/// footer's buttons in Rust.
pub(super) fn modal(w: &Settings, e: &Editor, p: &Palette) -> El {
    let model = crate::ui::psycho::settings::credential_sheet(e);
    let body =
        crate::ui::psycho::with_slots(fields(e, p), || w.psycho.render_in::<Settings, _>("settingsSheet", &model, p));
    let content = widgets::confirmation(
        title(e.mode),
        &icons::KEY,
        None,
        body.max_h(360.0).scroll(ScrollSpec::default()),
        footer(e, p),
        p,
    );
    sheet("credential-editor", 510.0, content, p, close)
}

/// Back to the details from editing routes or reviewing a save; otherwise closed.
fn close(w: &mut Settings) {
    match w.credentials.editor.as_mut() {
        Some(e) if !e.busy && matches!(e.mode, Mode::EditRoutes | Mode::ReviewLimits) => e.mode = Mode::Details,
        _ => w.close_credential(),
    }
}

fn title(mode: Mode) -> &'static str {
    match mode {
        Mode::Details => "Credential details",
        Mode::EditRoutes => "Edit routes",
        Mode::ReviewLimits => "Save credential changes?",
        Mode::Rotate => "Rotate token",
        Mode::Rotated => "Token rotated",
        Mode::Delete => "Delete credential?",
    }
}

/// The text fields the script places by name (`slot`). The token stays a secure Rust field.
fn fields(e: &Editor, p: &Palette) -> Vec<(String, El)> {
    let host = field("credential-host", &e.host, "Any host", true, p)
        .color(p.text)
        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().host);
    let limit = field("credential-limit", &e.limit, "Seconds", true, p)
        .color(p.text)
        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().limit);
    let draft = rune::text_input(&e.route_draft, font::MONO)
        .key("credential-route-draft")
        .label("Credential routes")
        .w_full()
        .h(145.0)
        .padding(8.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .color(p.text)
        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().route_draft)
        .on_submit(|w: &mut Settings, _| w.credentials.editor.as_mut().unwrap().route_draft.insert("\n"));
    let token = field("credential-token", &e.token, "New token value", true, p)
        .secure()
        .color(p.text)
        .disabled(e.busy)
        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().token);
    let expiry = field("credential-expiry", &e.expiry, "YYYY-MM-DDTHH:MM:SSZ", true, p)
        .color(p.text)
        .disabled(e.busy)
        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().expiry);
    vec![
        ("credential-host".into(), host),
        ("credential-limit".into(), limit),
        ("credential-route-draft".into(), draft),
        ("credential-token".into(), token),
        ("credential-expiry".into(), expiry),
    ]
}

/// Each step's buttons: Close and Save, Cancel and Use these routes, Cancel and Confirm save,
/// Cancel and Rotate token (the default button), Done, or Cancel and Delete.
fn footer(e: &Editor, p: &Palette) -> El {
    let footer = row().gap(8.0).center_y();
    match e.mode {
        Mode::Details => footer
            .child(button("credential-close", "Close", false, p).disabled(e.busy).on_press(close))
            .child(el().grow(1.0))
            .child(
                button("credential-save", "Save", true, p)
                    .disabled(e.busy || !matches!(e.changes(), Ok(Some(_))))
                    .on_press(Settings::review_credential_limits),
            ),
        Mode::EditRoutes => footer
            .child(button("credential-route-cancel", "Cancel", false, p).on_press(close))
            .child(el().grow(1.0))
            .child(
                button("credential-apply-routes", "Use these routes", true, p)
                    .on_press(Settings::apply_credential_routes),
            ),
        Mode::ReviewLimits => footer
            .child(button("credential-review-cancel", "Cancel", false, p).disabled(e.busy).on_press(close))
            .child(el().grow(1.0))
            .child(
                button("credential-confirm", "Confirm save", true, p)
                    .disabled(e.busy)
                    .on_press(Settings::save_credential_limits),
            ),
        Mode::Rotate => footer
            .child(button("credential-rotate-cancel", "Cancel", false, p).disabled(e.busy).on_press(close))
            .child(el().grow(1.0))
            .child(
                button("credential-rotate", "Rotate token", true, p)
                    .default_button()
                    .disabled(e.busy || e.token.text.trim().is_empty() || e.expires && expiry(&e.expiry.text).is_err())
                    .on_press(Settings::rotate_credential),
            ),
        Mode::Rotated => footer
            .child(el().grow(1.0))
            .child(button("credential-rotated-done", "Done", true, p).default_button().on_press(close)),
        Mode::Delete => footer
            .child(button("credential-delete-cancel", "Cancel", false, p).disabled(e.busy).on_press(close))
            .child(el().grow(1.0))
            .child(
                button(
                    "credential-delete",
                    "Delete",
                    false,
                    &Palette { text: p.danger, border: p.danger.alpha(0.6), ..*p },
                )
                .disabled(e.busy)
                .on_press(Settings::delete_credential),
            ),
    }
}
