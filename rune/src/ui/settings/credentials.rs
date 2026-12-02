use super::{button, field, sheet};
use crate::credentials::{Editor, Mode, display_routes, expiry, limit_field};
use crate::settings::Settings;
use crate::theme::{Palette, font};
use crate::ui::{icons, widgets};
use rune::{El, ScrollSpec, col, el, row, text};

pub(super) fn modal(e: &Editor, p: &Palette) -> El {
    let mut body = col().gap(12.0).child(text(e.name.clone()).font(font::HEADLINE).color(p.text));
    let mut footer = row().gap(8.0).center_y();
    let close = |w: &mut Settings| match w.credentials.editor.as_mut() {
        Some(e) if !e.busy && matches!(e.mode, Mode::EditRoutes | Mode::ReviewLimits) => e.mode = Mode::Details,
        _ => w.close_credential(),
    };
    let title = match e.mode {
        Mode::Details => {
            if !e.original.is_null() {
                let kind = e.original["type"].as_str().unwrap_or("credential");
                body = body.child(note(&format!("Shared project credential · {kind}"), p));
                if e.legacy() {
                    body = body.child(label("Allowed host", p)).child(
                        field("credential-host", &e.host, "Any host", true, p)
                            .color(p.text)
                            .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().host),
                    );
                } else {
                    body = body.child(
                        row().center_y().child(label("Shared credential routes", p)).child(el().grow(1.0)).child(
                            button("credential-edit-routes", "Edit routes…", false, p)
                                .disabled(!e.routes_valid || e.busy)
                                .on_press(Settings::edit_credential_routes),
                        ),
                    );
                    body = body.child(note("These routes limit every box using this credential. Each box’s own grant and any parent restrictions also apply.", p));
                    let routes = if e.routes_valid {
                        if e.routes.text.is_empty() { "No allowed destinations".into() } else { e.routes.text.clone() }
                    } else {
                        "This credential uses route fields this client cannot edit.".into()
                    };
                    body = body.child(
                        text(routes).font(font::MONO_CAPTION).color(p.text_secondary).wrap_anywhere().selectable(true),
                    );
                }
                if limit_field(&e.original).is_some() {
                    body = body.child(label("Maximum grant lifetime", p))
                        .child(field("credential-limit", &e.limit, "Seconds", true, p)
                            .color(p.text).on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().limit))
                        .child(note("This limit applies to new grants. Existing grants keep their expiry. Zero permits a grant without expiry.", p));
                    if let Err(error) = e.changes() {
                        body = body.child(note(&error, p));
                    }
                } else {
                    body = body.child(note("This server does not report editable lifetime limits.", p));
                }
            }
            footer = footer
                .child(button("credential-close", "Close", false, p).disabled(e.busy).on_press(close))
                .child(el().grow(1.0))
                .child(
                    button("credential-save", "Save", true, p)
                        .disabled(e.busy || !matches!(e.changes(), Ok(Some(_))))
                        .on_press(Settings::review_credential_limits),
                );
            "Credential details"
        }
        Mode::EditRoutes => {
            body = body
                .child(note("Enter one Discobox route per line. Each box’s grant can narrow these routes further.", p))
                .child(
                    text("POST api.example.test/projects/demo/issues/*/comments")
                        .font(font::MONO_CAPTION)
                        .color(p.text_secondary),
                )
                .child(
                    rune::text_input(&e.route_draft, font::MONO)
                        .key("credential-route-draft")
                        .label("Credential routes")
                        .w_full()
                        .h(145.0)
                        .padding(8.0)
                        .fill(p.canvas)
                        .border(1.0, p.border)
                        .color(p.text)
                        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().route_draft)
                        .on_submit(|w: &mut Settings, _| {
                            w.credentials.editor.as_mut().unwrap().route_draft.insert("\n")
                        }),
                );
            if e.route_draft.text.trim().is_empty() {
                body = body.child(note("With no routes, this credential cannot be sent to any destination.", p));
            }
            footer = footer
                .child(button("credential-route-cancel", "Cancel", false, p).on_press(close))
                .child(el().grow(1.0))
                .child(
                    button("credential-apply-routes", "Use these routes", true, p)
                        .on_press(Settings::apply_credential_routes),
                );
            "Edit routes"
        }
        Mode::ReviewLimits => {
            if let Some(changes) = &e.review {
                if let Some(field) = limit_field(&e.original)
                    && let Some(next) = changes[field].as_i64()
                {
                    body = body
                        .child(label("Maximum grant lifetime", p))
                        .child(note(
                            &format!(
                                "{} → {}",
                                lifetime(e.original[field].as_u64().unwrap_or_default()),
                                lifetime(next as u64)
                            ),
                            p,
                        ))
                        .child(note("Existing grants keep their expiry.", p));
                }
                if let Some(host) = changes["host"].as_str() {
                    let old = e.original["host"].as_str().filter(|h| !h.is_empty()).unwrap_or("Any host");
                    body = body
                        .child(label("Allowed host", p))
                        .child(note(&format!("{old} → {}", if host.is_empty() { "Any host" } else { host }), p));
                }
                if changes["routes"].is_array() {
                    let next = display_routes(&changes["routes"]).unwrap_or_default();
                    let old = display_routes(&e.original["routes"]).unwrap_or_default();
                    body = body
                        .child(label("Shared routes", p))
                        .child(note(
                            &format!(
                                "Previous\n{}\n\nNew\n{}",
                                if old.is_empty() { "No allowed destinations" } else { &old },
                                if next.is_empty() { "No allowed destinations" } else { &next }
                            ),
                            p,
                        ))
                        .child(note(
                            if next.is_empty() {
                                "This credential will have no allowed destinations."
                            } else {
                                "These routes apply to every box using this credential."
                            },
                            p,
                        ));
                }
            }
            footer = footer
                .child(button("credential-review-cancel", "Cancel", false, p).disabled(e.busy).on_press(close))
                .child(el().grow(1.0))
                .child(
                    button("credential-confirm", "Confirm save", true, p)
                        .disabled(e.busy)
                        .on_press(Settings::save_credential_limits),
                );
            "Save credential changes?"
        }
        Mode::Rotate => {
            body = body.child(note("Paste the new token from your provider. Boxes using this shared credential will use the replacement with their existing grants.", p))
                .child(field("credential-token", &e.token, "New token value", true, p).secure().color(p.text).disabled(e.busy)
                    .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().token))
                .child(row().gap(8.0).center_y().role("checkbox").checked(e.expires).label("Record the new token’s expiry")
                    .focusable(true).on_press(|w: &mut Settings| if let Some(e) = &mut w.credentials.editor { e.expires = !e.expires; })
                    .child(widgets::switch("credential-expiry-toggle", e.expires, !e.busy, p).focusable(false).label("Record token expiry"))
                    .child(text("Record the new token’s expiry").font(font::CALLOUT).color(p.text)));
            if e.expires {
                body = body.child(label("Expires", p)).child(
                    field("credential-expiry", &e.expiry, "YYYY-MM-DDTHH:MM:SSZ", true, p)
                        .color(p.text)
                        .disabled(e.busy)
                        .on_edit(|w: &mut Settings| &mut w.credentials.editor.as_mut().unwrap().expiry),
                );
            }
            footer = footer
                .child(button("credential-rotate-cancel", "Cancel", false, p).disabled(e.busy).on_press(close))
                .child(el().grow(1.0))
                .child(
                    button("credential-rotate", "Rotate token", true, p)
                        .default_button()
                        .disabled(
                            e.busy || e.token.text.trim().is_empty() || e.expires && expiry(&e.expiry.text).is_err(),
                        )
                        .on_press(Settings::rotate_credential),
                );
            "Rotate token"
        }
        Mode::Rotated => {
            body = body.child(note("Discobox saved the replacement token.", p));
            footer = footer
                .child(el().grow(1.0))
                .child(button("credential-rotated-done", "Done", true, p).default_button().on_press(close));
            "Token rotated"
        }
        Mode::Delete => {
            body = body.child(note(
                &format!(
                    "Delete {} from this server? Access depending on it may stop working. This cannot be undone.",
                    e.name
                ),
                p,
            ));
            footer = footer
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
                );
            "Delete credential?"
        }
    };
    if let Some(error) = &e.error {
        body = body.child(text(error.clone()).font(font::CALLOUT).color(p.danger).wrap_anywhere().selectable(true));
    }
    if e.busy {
        body = body.child(widgets::spinner(16.0, p));
    }
    let content =
        widgets::confirmation(title, &icons::KEY, None, body.max_h(360.0).scroll(ScrollSpec::default()), footer, p);
    sheet("credential-editor", 510.0, content, p, close)
}

fn label(text_: &str, p: &Palette) -> El {
    text(text_.to_string()).font(font::CALLOUT_MEDIUM).color(p.text)
}

fn note(text_: &str, p: &Palette) -> El {
    text(text_.to_string()).font(font::CALLOUT).color(p.text_secondary).wrap().w_full()
}

fn lifetime(seconds: u64) -> String {
    if seconds == 0 {
        return "No expiry limit".into();
    }
    let mut remaining = seconds;
    let mut parts = Vec::new();
    for (unit, span) in [("day", 86400), ("hour", 3600), ("minute", 60), ("second", 1)] {
        let count = remaining / span;
        remaining %= span;
        if count > 0 {
            parts.push(format!("{count} {unit}{}", if count == 1 { "" } else { "s" }));
        }
    }
    parts.join(", ")
}
