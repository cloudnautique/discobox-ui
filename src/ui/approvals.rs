use super::{icons, widgets};
use crate::app::BoxRef;
use crate::app::State;
use crate::features::approvals::{Item, Review, string};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};
use serde_json::Value;

pub fn sheet(s: &State, p: &Palette) -> El {
    let content = if let Some(review) = &s.approvals.review() { review_view(s, review, p) } else { inbox(s, p) };
    widgets::sheet("approvals", 720.0, content, p, State::close_approvals)
}

fn inbox(s: &State, p: &Palette) -> El {
    let items: Vec<_> = s.approvals.rows().collect();
    let first = items.first().map(|item| item.key.clone());
    let selected =
        s.approvals.selected().as_ref().filter(|key| items.iter().any(|row| &row.key == *key)).cloned().or(first);
    let mut list = col().gap(8.0).w_full();
    if let Some(message) = s.approvals.interruption() {
        list = list.child(text(message).wrap().font(font::CALLOUT).color(p.warning));
    }
    if let Some(error) = s.approvals.error() {
        list = list.child(text(error.to_string()).wrap().font(font::CALLOUT).color(p.warning));
    }
    if items.is_empty() {
        list = list.child(text("No pending approvals").font(font::CALLOUT).color(p.text_secondary));
    }
    for item in &items {
        let key = item.key.clone();
        let select = key.clone();
        let h = s.host(&key.host);
        let subject = h
            .and_then(|h| h.find(item.sandbox()))
            .map_or_else(|| item.sandbox().to_string(), |b| b.title().to_string());
        let computer = h.map_or("", |h| h.name.as_str());
        let info = format!("{computer} · {subject}");
        let card = col()
            .grow(1.0)
            .gap(3.0)
            .child(text(item.title()).font(font::CALLOUT_MEDIUM).color(p.text))
            .child(text(info).font(font::CAPTION).color(p.text_secondary))
            .child(text(justification(item)).font(font::CALLOUT).color(p.text_secondary).wrap());
        list = list.child(
            row()
                .key(format!("approval-{}-{}", key.host, key.id))
                .gap(10.0)
                .center_y()
                .padding(8.0)
                .radius(6.0)
                .fill(if selected.as_ref() == Some(&key) { p.selection } else { p.canvas })
                .hover_fill(p.hover)
                .on_press(move |s: &mut State| s.approvals.select(select.clone()))
                .child(icon(&icons::ALERT, 16.0).color(p.warning))
                .child(card)
                .child(
                    widgets::button("approval-review", "Review", false, p)
                        .on_press(move |s: &mut State| s.review_approval(key.clone())),
                ),
        );
    }
    let footer = row()
        .gap(8.0)
        .center_y()
        .child(widgets::button("approvals-close", "Close", false, p).on_press(State::close_approvals))
        .child(
            widgets::icon_button("approvals-refresh", &icons::REFRESH, "Refresh", p).on_press(State::refresh_approvals),
        )
        .child(text(format!("{} pending", items.len())).font(font::CAPTION).color(p.text_secondary))
        .child(el().grow(1.0))
        .child(
            widgets::button("review-selected", "Review selected", true, p)
                .default_button()
                .disabled(selected.is_none())
                .on_press(move |s: &mut State| {
                    if let Some(key) = &selected {
                        s.review_approval(key.clone());
                    }
                }),
        );
    widgets::confirmation("Approvals", &icons::ALERT, None, list.max_h(340.0).scroll(ScrollSpec::default()), footer, p)
}

fn review_view(s: &State, review: &Review, p: &Palette) -> El {
    let item = &review.item();
    let mut body = col().gap(10.0).w_full();
    let mut footer = row()
        .gap(8.0)
        .center_y()
        .child(
            widgets::button("back-to-requests", "Back to requests", false, p)
                .disabled(review.busy())
                .on_press(|s: &mut State| s.approvals.leave_review()),
        )
        .child(el().grow(1.0));
    if review.resolved() {
        body = body.child(
            text(review.receipt().clone().unwrap_or_else(|| "This request has already been answered.".into()))
                .font(font::HEADLINE)
                .color(p.text),
        );
        footer = footer
            .child(widgets::button("approval-done", "Done", true, p).default_button().on_press(State::close_approvals));
        return widgets::confirmation(&item.title(), &icons::CHECK, None, body, footer, p);
    }
    if !item.supported() {
        body = body.child(text("Request needs a compatible client").font(font::CALLOUT).color(p.text_secondary));
        return widgets::confirmation(&item.title(), &icons::ALERT, None, body, footer, p);
    }
    if review.loading() {
        body = body.child(widgets::spinner(18.0, p));
    }
    if let Some(error) = &review.error() {
        body = body.child(text(error.clone()).wrap().font(font::CALLOUT).color(p.danger));
    }
    body = body.child(text(justification(item)).wrap().font(font::CALLOUT).color(p.text));
    let data = &item.data;
    for (field, label) in
        [("sandboxId", "Box"), ("envName", "Environment variable"), ("host", "Destination"), ("reason", "Reason")]
    {
        if let Some(value) = data[field].as_str().filter(|value| !value.is_empty()) {
            // A box is named the way the sidebar names it; its id is only the fallback.
            let shown =
                if field == "sandboxId" { s.box_title(&BoxRef::new(&item.key.host, value)) } else { value.to_owned() };
            body = body.child(fact(label, &shown, p));
        }
    }
    if item.consent() {
        body = body.child(consent(review, p));
    } else if item.kind() == "trust" {
        body = body.child(trust(review, p));
    } else {
        body = body.child(credential(review, p));
    }
    if !item.consent() {
        body = body.child(duration(review, p));
        body = body.child(widgets::button("full-approval", "Full request", false, p).on_press(|s: &mut State| {
            if let Some(r) = s.approvals.review_mut() {
                r.set_full(!r.full());
            }
        }));
        if review.full() {
            body = body.child(
                text(pretty(data)).font(font::MONO_CAPTION).color(p.text_secondary).wrap_anywhere().selectable(true),
            );
        }
    }
    if item.scoped() {
        footer = footer.child(
            widgets::button("approval-reload", "Reload", false, p)
                .disabled(review.loading() || review.busy())
                .on_press(State::reload_approval),
        );
    }
    let payload_error = review.payload().err();
    if review.error().is_none()
        && !review.loading()
        && let Some(error) = &payload_error
    {
        body = body.child(text(error.message.clone()).font(font::CAPTION).color(p.text_secondary).wrap());
    }
    footer = footer
        .child(
            widgets::button("approval-later", "Later", false, p)
                .disabled(review.busy())
                .on_press(State::close_approvals),
        )
        .child(
            widgets::button("approval-deny", if item.refresh() { "Dismiss request" } else { "Deny" }, false, p)
                .disabled(review.busy() || review.loading())
                .on_press(|s: &mut State| s.answer_approval(true)),
        )
        .child(
            widgets::button("approval-apply", review.approve_label(), true, p)
                .default_button()
                .disabled(review.busy() || review.loading() || review.creating() || payload_error.is_some())
                .opacity(if review.busy() || review.loading() || review.creating() || payload_error.is_some() {
                    0.48
                } else {
                    1.0
                })
                .on_press(|s: &mut State| s.answer_approval(false)),
        );
    widgets::confirmation(
        &item.title(),
        &icons::ALERT,
        None,
        body.max_h(370.0).scroll(ScrollSpec::default()),
        footer,
        p,
    )
}

fn consent(review: &Review, p: &Palette) -> El {
    let title = match review.item().kind() {
        "adoption" => "This request lets the requester manage the box named below.",
        "apiAccess" => "The requester will be able to use the Discobox API.",
        _ => "Enter a replacement for the shared credential.",
    };
    let mut content = col().gap(8.0).child(text(title).font(font::CALLOUT_MEDIUM).color(p.text).wrap()).child(
        text(pretty(&review.item().data))
            .font(font::MONO_CAPTION)
            .color(p.text_secondary)
            .selectable(true)
            .wrap_anywhere(),
    );
    content = content.child(el().h(1.0).on_layout(|s: &mut State, [_, y, _, _]| {
        if let Some(review) = s.approvals.review_mut() {
            review.consent_position(y, false);
        }
    }));
    let mut out = col().gap(8.0).child(content.max_h(170.0).scroll(ScrollSpec::default()).on_layout(
        |s: &mut State, [_, y, _, h]| {
            if let Some(review) = s.approvals.review_mut() {
                review.consent_position(y + h, true);
            }
        },
    ));
    if review.item().refresh() {
        out = out.child(token(review, p));
    }
    out
}

fn credential(review: &Review, p: &Palette) -> El {
    let mut secrets: Vec<(String, String)> = review
        .secrets()
        .filter_map(|secret| {
            Some((secret["id"].as_str()?.to_string(), string(secret, "name", "Credential").to_string()))
        })
        .collect();
    if !review.item().scoped() {
        secrets.insert(0, (String::new(), "Use the server-configured credential".into()));
    }
    if !review.item().scoped() {
        secrets.push(("+".into(), "+ New credential…".into()));
    }
    let selected = if review.creating() {
        "+ New credential…"
    } else {
        review.selected_secret().map(|s| string(s, "name", "Credential")).unwrap_or(if !review.secret_id().is_empty() {
            "Selected credential unavailable"
        } else if review.item().scoped() {
            "Choose a credential"
        } else {
            "Use the server-configured credential"
        })
    };
    let mut box_ = col()
        .gap(8.0)
        .child(
            text(if review.item().scoped() { "Requested access" } else { "Requested permissions" })
                .font(font::HEADLINE)
                .color(p.text),
        )
        .child(
            text(requested_access(review.item()))
                .font(font::MONO_CAPTION)
                .color(p.text_secondary)
                .wrap_anywhere()
                .selectable(true),
        )
        .child(picker("approval-secret", selected, secrets, review.busy() || review.loading(), p, |r, value| {
            r.set_creating(value == "+");
            if !r.creating() {
                r.set_secret_id(value.into());
            }
        }));
    // GitHub logins and tokens are kept in Settings ▸ Credentials; a request for GitHub links there.
    let github = review.item().data["wellKnownId"] == "github"
        || review.item().data["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().contains("github"));
    if github {
        box_ = box_.child(
            widgets::button("approval-github-accounts", "GitHub accounts…", false, p)
                .on_press(|s: &mut State| crate::settings::open(s, Some(crate::settings::Tab::Credentials))),
        );
    }
    if !review.item().scoped() && !review.item().data["policy"].is_null() {
        box_ = box_.child(text("Only the requested policy is sent. This answer creates no future auto-approval rule and changes no stored credential limits.")
            .font(font::CAPTION).color(p.text_secondary).wrap());
    }
    if review.creating() {
        box_ = box_
            .child(
                widgets::field("approval-secret-name", review.name(), "Credential name", false, p)
                    .on_edit(|s: &mut State| s.approvals.review_mut().as_mut().unwrap().name_edit()),
            )
            .child(token(review, p))
            .child(
                widgets::button("approval-create-secret", "Create credential", false, p)
                    .disabled(review.busy())
                    .on_press(State::create_approval_secret),
            );
    }
    if review.item().scoped() {
        box_ = box_.child(widgets::button("approval-options", "More options", false, p).on_press(|s: &mut State| {
            if let Some(r) = s.approvals.review_mut() {
                r.set_advanced(!r.advanced());
            }
        }));
        if review.advanced() {
            if !review.item().data["use"].is_null() {
                box_ = box_.child(check("approval-use", "Allow use", review.use_approved(), p, |r| {
                    r.set_use_approved(!r.use_approved())
                }));
            }
            if !review.item().data["delegate"].is_null() {
                box_ = box_.child(check("approval-share", "Allow sharing", review.share_approved(), p, |r| {
                    r.set_share_approved(!r.share_approved())
                }));
            }
            let allow_raw = review.selected_secret().is_some_and(|secret| secret["allowRaw"] == true);
            let modes = if allow_raw {
                vec![("sentinel", "Protected placeholder"), ("env", "Raw env"), ("file", "Raw file")]
            } else {
                vec![("sentinel", "Protected placeholder")]
            };
            box_ = box_
                .child(simple_picker("approval-delivery", "Delivery", review.delivery(), &modes, p, |r, v| {
                    r.set_delivery(v.into())
                }))
                .child(simple_picker(
                    "approval-existing",
                    "Existing access",
                    review.mode(),
                    &[("replace", "Replace"), ("add", "Add beside")],
                    p,
                    |r, v| r.set_mode(v.into()),
                ))
                .child(simple_picker(
                    "approval-scope",
                    "Scope",
                    review.scope(),
                    &[("routes", "Requested routes"), ("hosts", "Requested hosts"), ("anywhere", "Anywhere")],
                    p,
                    |r, v| r.set_scope(v.into()),
                ));
        }
        let effect = if review.mode() == "add" {
            "This grant is added beside the existing grant."
        } else {
            "This grant replaces existing access for the same credential and variable."
        };
        box_ = box_.child(fact("Effect on existing access", effect, p));
        if review.mode() == "replace" && review.payload().err().is_some_and(|e| e.message.contains("delegated")) {
            box_ = box_.child(
                widgets::button("keep-existing", "Keep existing access and add requested use", false, p).on_press(
                    |s: &mut State| {
                        if let Some(r) = s.approvals.review_mut() {
                            r.set_mode("add".into());
                            r.set_delivery("sentinel".into());
                        }
                    },
                ),
            );
        }
    }
    box_
}

fn trust(review: &Review, p: &Palette) -> El {
    let names: Vec<_> = review
        .certificates()
        .iter()
        .enumerate()
        .map(|(i, cert)| (i.to_string(), string(cert, "subject", "Certificate").to_string()))
        .collect();
    let selected = names
        .get(review.certificate())
        .map_or_else(|| "Choose a certificate".to_string(), |(_, subject)| subject.clone());
    let mut body = col().gap(8.0).child(picker("approval-cert", &selected, names, review.busy(), p, |r, value| {
        if let Ok(index) = value.parse() {
            r.set_certificate(index);
            r.set_checked(false);
        }
    }));
    if let Some(cert) = review.certificates().get(review.certificate()) {
        let fingerprint = string(cert, if cert["isCA"] == true { "sha256" } else { "spkiSha256" }, "");
        body = body.child(fact("Fingerprint", fingerprint, p));
    }
    body.child(check(
        "approval-reviewed",
        "I reviewed the certificate and trust this host.",
        review.checked(),
        p,
        |r| r.set_checked(!r.checked()),
    ))
}

fn duration(review: &Review, p: &Palette) -> El {
    let mut options = vec![
        ("900", "15 min"),
        ("1800", "30 min"),
        ("3600", "1 h"),
        ("28800", "8 h"),
        ("86400", "24 h"),
        ("custom", "Custom…"),
    ];
    if review.item().kind() != "trust" {
        options.insert(0, ("automatic", "Automatic"));
        options.push(("0", "No expiry"));
    }
    let requested_label;
    if review.item().kind() == "trust"
        && !options.iter().any(|(value, _)| *value == review.duration())
        && let Ok(seconds) = review.duration().parse()
    {
        requested_label = crate::features::approvals::duration_label(seconds);
        options.insert(0, (review.duration(), &requested_label));
    }
    let mut body =
        col().gap(4.0).child(simple_picker("approval-duration", "Duration", review.duration(), &options, p, |r, v| {
            r.set_duration(v.into())
        }));
    if review.duration() == "custom" {
        body = body.child(
            widgets::field("approval-custom-duration", review.duration_custom(), "Seconds", true, p)
                .on_edit(|s: &mut State| s.approvals.review_mut().as_mut().unwrap().duration_edit()),
        );
    }
    body
}

fn token(review: &Review, p: &Palette) -> El {
    widgets::field("approval-token", review.token(), "Token", true, p)
        .secure()
        .on_edit(|s: &mut State| s.approvals.review_mut().as_mut().unwrap().token_edit())
}

fn check(key: &str, label: &str, checked: bool, p: &Palette, action: fn(&mut Review)) -> El {
    row()
        .gap(8.0)
        .center_y()
        .key(key)
        .focusable(true)
        .role("checkbox")
        .checked(checked)
        .label(label)
        .on_press(move |s: &mut State| {
            if let Some(r) = s.approvals.review_mut() {
                action(r);
            }
        })
        .child(widgets::switch("check", checked, true, p).focusable(false).label(label))
        .child(text(label.to_string()).font(font::CALLOUT).color(p.text))
}

fn simple_picker(
    key: &str,
    label: &str,
    selection: &str,
    options: &[(&str, &str)],
    p: &Palette,
    pick: fn(&mut Review, &str),
) -> El {
    let entries = options.iter().map(|(key, label)| ((*key).into(), (*label).into())).collect();
    let value = options.iter().find(|(value, _)| *value == selection).map_or(selection, |(_, label)| *label);
    row()
        .gap(8.0)
        .center_y()
        .child(text(label.to_string()).font(font::CAPTION).color(p.text_secondary))
        .child(picker(key, value, entries, false, p, pick))
}

fn picker(
    key: &str,
    label: &str,
    options: Vec<(String, String)>,
    disabled: bool,
    p: &Palette,
    pick: fn(&mut Review, &str),
) -> El {
    let anchor = key.to_string();
    widgets::menu_button(key, label, p).disabled(disabled).on_press(move |_: &mut State, tx: &mut Tx| {
        let menu = options.iter().fold(PopupMenu::new(), |m, (id, title)| m.item(PopupItem::new(id, title)));
        tx.popup_menu(menu, &anchor, move |s: &mut State, id, _| {
            if let (Some(r), Some(id)) = (s.approvals.review_mut(), id) {
                pick(r, id);
            }
        });
    })
}

fn fact(label: &str, value: &str, p: &Palette) -> El {
    col()
        .gap(3.0)
        .child(text(label.to_string()).font(font::CAPTION_SEMIBOLD).color(p.text_secondary))
        .child(text(value.to_string()).font(font::CALLOUT).color(p.text).selectable(true).wrap_anywhere())
}

fn justification(item: &Item) -> String {
    string(&item.data, "justification", string(&item.data, "message", "Review the requested access.")).into()
}

fn requested_access(item: &Item) -> String {
    let mut lines = Vec::new();
    for name in ["use", "delegate", "hosts", "policy"] {
        if !item.data[name].is_null() {
            let data = &item.data[name];
            lines.push(format!("{name}: {}", serde_json::to_string(data).unwrap_or_default()));
        }
    }
    lines.join("\n")
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}
