use crate::harness_diff::{self, Change};
use crate::harness_management::Manager;
use crate::settings::Settings;
use crate::theme::{Palette, font};
use crate::ui::{
    icons,
    widgets::{button, confirmation, spinner},
};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, text};
use serde_json::Value;

pub fn window(w: &Settings, cx: &mut rune::Cx<Settings>) -> El {
    let p = Palette::new(w.prefs.app_appearance.is_dark(cx.system_dark()));
    let mut root = col().key("harness-window").w_full().h_full().fill(p.surface);
    if w.harness_manager.current.is_some() {
        root = root.child(content(w, &p, (cx.window_size().1 - 165.0).max(220.0)));
    }
    crate::ui::widgets::with_popup(root, &w.popup, p.dark, |w: &mut Settings| &mut w.popup)
}

fn content(w: &Settings, p: &Palette, height: f32) -> El {
    let m = w.harness_manager.current.as_ref().unwrap();
    let blocked = m.busy || !w.harness_current();
    let mut footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            button(
                "harness-close",
                if m.confirm_discard {
                    "Cancel"
                } else if m.preview.is_some() {
                    "Back"
                } else {
                    "Done"
                },
                false,
                p,
            )
            .disabled(m.busy)
            .on_press(Settings::close_harness),
        )
        .child(el().grow(1.0));
    if m.busy {
        footer = footer.child(spinner(14.0, p));
    }
    let (title, mut body) = if m.confirm_discard {
        footer = footer.child(
            button(
                "confirm-harness-discard",
                "Discard changes",
                false,
                &Palette { text: p.danger, border: p.danger.alpha(0.6), ..*p },
            )
            .disabled(blocked)
            .on_press(|w: &mut Settings| w.commit_harness(true)),
        );
        (
            "Discard unsaved changes?",
            col().child(note(&format!("Discard the reviewed changes from “{}”? This does not change the shared harness configuration or the box’s local files.", source_name(m)), p)),
        )
    } else if m.preview.is_some() {
        if m.can_discard() {
            footer = footer.child(
                button("harness-discard", "Discard unsaved changes…", false, p)
                    .disabled(blocked)
                    .on_press(|w: &mut Settings| w.harness_manager.current.as_mut().unwrap().confirm_discard = true),
            );
        }
        footer = footer.child(
            button("harness-check", "Check again", false, p).disabled(blocked).on_press(Settings::review_harness),
        );
        if m.can_save() {
            footer = footer.child(
                button(
                    "harness-save",
                    if m.changes()["state"] == "saved-handoff-pending" { "Retry box update" } else { "Save changes" },
                    true,
                    p,
                )
                .disabled(blocked || !m.reviewed)
                .on_press(|w: &mut Settings| w.commit_harness(false)),
            );
        }
        ("Review changes", review(m, blocked, p))
    } else {
        footer = footer.child(
            button("reload-harness", "Refresh saved state", false, p)
                .disabled(blocked)
                .on_press(Settings::load_harness),
        );
        (m.name.as_str(), overview(w, m, blocked, p))
    };
    if let Some(error) = &m.error {
        body = body.child(text(error.clone()).font(font::CALLOUT).color(p.warning).wrap().selectable(true));
    } else if !w.harness_current() {
        body = body.child(note("This computer disconnected or reconnected. Reopen harness management to continue.", p));
    }
    let body = if rust_oracle() { body } else { scripted(w, p) };
    let subtitle = if m.preview.is_some() {
        format!("Save changes from “{}”", source_name(m))
    } else {
        "Login and configuration".into()
    };
    confirmation(
        title,
        &icons::TERMINAL,
        Some(&subtitle),
        el().w_full().max_h(height).scroll(ScrollSpec::default()).child(body),
        footer,
        p,
    )
}

#[cfg(test)]
fn rust_oracle() -> bool {
    crate::ui::parity::rust_oracle()
}

#[cfg(not(test))]
fn rust_oracle() -> bool {
    false
}

/// The body, drawn by `psycho/settings/harness.tsx`.
fn scripted(w: &Settings, p: &Palette) -> El {
    let Some(model) = crate::ui::psycho::harness::model(w) else { return el() };
    w.psycho.render_in::<Settings, _>("harnessBody", &model, p)
}

fn source_name(m: &Manager) -> &str {
    m.sources.iter().find(|b| Some(&b.0) == m.source.as_ref()).map_or("Selected box", |b| b.1.as_str())
}

fn credentials_key(binding: &Value) -> &str {
    string(binding, "bindingId").or_else(|| string(binding, "envVar")).unwrap_or_default()
}

fn overview(w: &Settings, m: &Manager, blocked: bool, p: &Palette) -> El {
    let mut body = col().w_full().gap(12.0);
    if let Some(receipt) = &m.receipt {
        let (title, message) = match receipt["state"].as_str() {
            Some("saved") => ("Login and configuration saved", format!("These changes are saved on {} for boxes using this harness.", m.computer)),
            Some("discarded") => ("Unsaved changes discarded", "The shared harness configuration and the box’s local files were left unchanged.".into()),
            Some("saved-handoff-pending") => ("Saved · finishing the box update", "The shared settings and login are saved. The source box is still being updated; you do not need to sign in again for this save.".into()),
            Some("saved-handoff-superseded") => ("Saved · newer changes are in use", "The changes were saved, but a newer change now takes precedence for the source box. Refresh saved state to see what applies.".into()),
            _ => ("Check the save result", "The server returned a result this app does not recognize. Refresh saved state and review again before retrying.".into()),
        };
        let mut result = card(title, p).child(note(&message, p));
        if receipt["state"] == "saved-handoff-pending" {
            result = result.child(
                button("harness-check-update", "Check box update", false, p)
                    .disabled(blocked)
                    .on_press(Settings::review_harness),
            );
        }
        body = body.child(result);
    }
    if !m.details.is_null() {
        let config = &m.details["harness"];
        let mut credentials = card("Saved login", p);
        let bindings = entries(&m.details, "bindings");
        if bindings.is_empty() {
            credentials = credentials
                .child(label("No shared login saved", p))
                .child(note("Sign in inside a box, then save its login here for other boxes using this harness.", p));
        }
        for binding in bindings {
            let name =
                string(binding, "secretName").or_else(|| string(binding, "secretId")).unwrap_or("Saved credential");
            let secret = entries(&m.details, "secrets").iter().find(|candidate| candidate["id"] == binding["secretId"]);
            let oauth = secret.is_some_and(|secret| secret["type"] == "oauth");
            let refreshable = oauth && secret.is_some_and(|secret| secret["oauth"]["refreshable"] == true);
            let (status, description) = if refreshable {
                (
                    "Login saved · Refreshable OAuth",
                    "Refresh credentials are stored on the server. The provider may still require you to sign in again.",
                )
            } else if oauth {
                (
                    "Login saved · Renewal not confirmed",
                    "The server does not report a refreshable login. Sign in inside a box, then review and save the login to share it with new boxes.",
                )
            } else {
                ("Credential saved", "This credential follows its issuer’s expiry policy.")
            };
            let access =
                string(binding, "expiresAt").map_or_else(|| "No binding expiry".into(), |at| format!("Expires {at}"));
            let detail = col()
                .gap(5.0)
                .child(note(status, p))
                .child(note(&format!("Environment variable · {}", string(binding, "envVar").unwrap_or_default()), p))
                .child(note(&format!("Shared access · {access}"), p))
                .child(note(description, p));
            let key = format!("binding-{}", credentials_key(binding));
            credentials = credentials.child(disclose(m, &key, name, detail, p));
        }
        if let Some(notice) = string(&m.details, "notice") {
            credentials = credentials.child(note(notice, p));
        }
        body = body.child(credentials);
        let mut files = card("Configuration", p);
        for (key, title) in
            [("configuredFiles", "Saved files"), ("fileOverrides", "Personal overrides"), ("files", "Bundle defaults")]
        {
            let entries = entries(config, key);
            let count = if entries.is_empty() { "None".into() } else { entries.len().to_string() };
            files = files.child(note(&format!("{title} · {count}"), p));
            for (i, file) in entries.iter().enumerate() {
                let path = string(file, "path").unwrap_or("File");
                let key = format!("{key}-{i}");
                files = files.child(disclose(m, &key, path, code(string(file, "content").unwrap_or(""), p), p));
            }
        }
        for (key, label) in [("bundle", "Software bundle"), ("extends", "Based on"), ("image", "Image")] {
            if let Some(value) = string(config, key) {
                files = files.child(note(&format!("{label} · {value}"), p));
            }
        }
        body = body.child(files);
        let launch = card("New box defaults", p)
            .child(toggle(
                "manager-default",
                "Enable Discobox API access",
                w.harness_default_enabled(),
                blocked || m.legacy(),
                Settings::toggle_harness_manager_default,
                p,
            ))
            .child(note(
                if m.legacy() {
                    "Update this host’s Discobox server to enable manager access at launch."
                } else {
                    "New boxes can act as managers: discover boxes, create children and manage boxes they lead, within Discobox’s permissions. This grants no credential access."
                },
                p,
            ));
        body = body.child(launch.child(note("Default in this app for this computer, project and harness. You can override it in New Box. Changing it does not change existing boxes or another account variant.", p)));
        if !w.harness_is_default() {
            let id = m.id.clone();
            body = body.child(
                button("harness-make-default", "Make Default", false, p)
                    .disabled(blocked || w.catalog.busy || config["configured"] == false)
                    .on_press(move |w: &mut Settings| w.make_default_harness(id.clone())),
            );
        }
    }
    let source = m.source.as_ref().and_then(|id| m.sources.iter().find(|b| &b.0 == id)).map(|b| b.1.as_str());
    let ready = !blocked && source.is_some();
    let mut chooser = card("Save changes from a box", p);
    if m.sources.is_empty() {
        chooser = chooser.child(note(
            if m.busy {
                "Loading running boxes…"
            } else {
                "Start a box with this harness to sign in or change its settings."
            },
            p,
        ));
    } else {
        chooser = chooser.child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    button("harness-source", source.unwrap_or("Choose a running box…"), false, p)
                        .disabled(blocked)
                        .on_press_tx(|w: &mut Settings, tx: &mut Tx| {
                            let m = w.harness_manager.current.as_ref().unwrap();
                            let mut menu = PopupMenu::new();
                            for (id, name) in &m.sources {
                                menu = menu.item(
                                    PopupItem::new(id.clone(), name.clone()).checked(m.source.as_ref() == Some(id)),
                                );
                            }
                            tx.popup_menu(menu, "harness-source", |w: &mut Settings, pick, _| {
                                if let Some(id) = pick {
                                    w.choose_harness_source(id.to_owned());
                                }
                            });
                        }),
                )
                .child(
                    button("harness-open-box", "Open box", false, p)
                        .disabled(!ready)
                        .on_press(Settings::open_harness_source),
                )
                .child(el().grow(1.0))
                .child(
                    button("harness-review", "Review changes", true, p)
                        .disabled(!ready || m.legacy())
                        .on_press(Settings::review_harness),
                ),
        );
    }
    if w.catalog_project().is_some_and(|project| project.client.is_demo()) {
        chooser = chooser.child(
            button("harness-new-box", "New box to sign in…", false, p)
                .disabled(blocked || m.legacy())
                .on_press(|w: &mut Settings| w.new_box_for_managed_harness()),
        );
    }
    body.child(chooser)
}

fn review(m: &Manager, blocked: bool, p: &Palette) -> El {
    let changes = m.changes();
    let mut parts = Vec::new();
    for (key, title) in [("credentials", "credential update"), ("files", "file change")] {
        let count = entries(changes, key).len();
        if count > 0 {
            parts.push(format!("{count} {title}{}", if count == 1 { "" } else { "s" }));
        }
    }
    let heading = if changes["state"] == "saved-handoff-pending" {
        "Saved · source box update pending".into()
    } else if parts.is_empty() {
        "Review changes".into()
    } else {
        parts.join(" · ")
    };
    let mut body = col().w_full().gap(12.0).child(label(&heading, p))
        .child(note(&format!("Save for {} · {} · project {}.", m.name, m.computer, m.project()), p))
        .child(note("This updates the shared login and settings for this harness on this server. Other computers and account variants are separate. New boxes receive the saved settings; existing boxes keep their local settings. Replacing a shared login affects boxes already using that credential. Settings may include hooks and commands.", p));
    body = body.child(
        button("harness-open-source", "Open source box", false, p)
            .disabled(blocked)
            .on_press(Settings::open_harness_source),
    );
    let explanation = match changes["state"].as_str() {
        Some("saved-handoff-pending") => Some(
            "The shared login and settings are saved. The source box still needs its update; you do not need to sign in again.",
        ),
        Some("initializing") => Some("The harness is preparing its saved-settings baseline. Check again shortly."),
        Some("unavailable") => {
            Some("The box cannot report its harness changes right now. Local changes have not been saved or discarded.")
        }
        Some("unsupported") => Some(
            "This harness does not support saving login or settings from a box. Its local changes remain in the box.",
        ),
        Some("pending") if !m.can_save() => {
            Some("These changes already match the shared harness settings. There is nothing new to save.")
        }
        Some("clean" | "none" | "saved" | "discarded" | "idle") => {
            Some("There are no changes to share. Sign in or edit settings inside this box, then check again.")
        }
        _ => None,
    };
    if let Some(message) = explanation {
        body = body.child(note(message, p));
        if changes["state"] == "saved-handoff-pending" {
            body = body.child(note(
                "Your changes are saved. You can retry updating the source box without signing in again.",
                p,
            ));
        }
    } else if !m.can_save() && !m.can_discard() {
        body = body
            .child(label("No changes to save", p))
            .child(note("After signing in or changing settings, wait briefly and check again.", p));
    }
    let creds = entries(changes, "credentials");
    if !creds.is_empty() {
        let mut card = card("Login and credentials", p);
        for credential in creds {
            let account =
                string(credential, "account").or_else(|| string(credential, "envName")).unwrap_or("Shared login");
            card = card.child(label(account, p));
            let summary = [
                string(credential, "provider"),
                if credential["type"] == "oauth" { Some("Refreshable OAuth") } else { string(credential, "type") },
                string(credential, "envName"),
                string(credential, "expiresAt"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            if !summary.is_empty() {
                card = card.child(note(&summary, p));
            }
            let existing = entries(&m.details, "bindings")
                .iter()
                .filter(|b| b["envVar"] == credential["envName"])
                .filter_map(|b| string(b, "secretName"))
                .collect::<Vec<_>>();
            let replacement = if existing.is_empty() {
                "No existing shared login reported for this variable.".into()
            } else {
                format!("Replaces shared login: {}", existing.join(", "))
            };
            card = card.child(note(&replacement, p));
        }
        body = body.child(card);
    }
    let files = entries(changes, "files");
    if !files.is_empty() {
        let mut card = card("Configuration changes", p);
        for (i, file) in files.iter().enumerate() {
            let path = string(file, "path").unwrap_or("File");
            let flag = match (file["remove"] == true, file["previous"].is_null(), file["file"].is_null()) {
                (true, _, true) => "Removed",
                (true, _, false) => "Restores baseline",
                (false, true, _) => "Added",
                _ => "Modified",
            };
            let mut versions = col().gap(6.0);
            if file["shadowed"] == true {
                versions = versions.child(note("A personal override stays active above this saved file.", p));
            }
            if file["previous"]["createOnly"] != file["file"]["createOnly"] || file["previous"].is_null() {
                let delivery = if file["file"]["createOnly"] == true {
                    "Create only when missing"
                } else {
                    "May replace an existing file"
                };
                versions = versions.child(note(&format!("File delivery · {delivery}"), p));
                if !file["previous"].is_null() {
                    let previous = if file["previous"]["createOnly"] == true {
                        "create only when missing"
                    } else {
                        "may replace an existing file"
                    };
                    versions = versions.child(note(&format!("Previously: {previous}"), p));
                }
            }
            let key = format!("change-{i}");
            if m.expanded.as_deref() == Some(&key) {
                let before = file["previous"]["content"].as_str().unwrap_or_default();
                let after = file["file"]["content"].as_str().unwrap_or_default();
                versions = versions.child(file_comparison(before, after, p));
            }
            card = card.child(disclose(m, &key, &format!("{path} · {flag}"), versions, p));
        }
        body = body.child(card);
    }
    for detail in entries(changes, "diagnostics") {
        if let Some(message) = string(detail, "message") {
            body = body.child(text(message.to_owned()).font(font::CALLOUT).color(p.warning).wrap().selectable(true));
        }
    }
    if m.can_save() {
        body = body.child(toggle(
            "reviewed-harness",
            if changes["state"] == "saved-handoff-pending" {
                "Retry updating the source box with the saved changes"
            } else {
                "Share these login and configuration changes"
            },
            m.reviewed,
            blocked,
            |w| {
                let m = w.harness_manager.current.as_mut().unwrap();
                m.reviewed = !m.reviewed;
            },
            p,
        ));
    }
    body
}

fn disclose(m: &Manager, key: &str, title: &str, child: El, p: &Palette) -> El {
    let expanded = m.expanded.as_deref() == Some(key);
    let selected = key.to_owned();
    let header = button(key, title, false, p).on_press(move |w: &mut Settings| {
        let m = w.harness_manager.current.as_mut().unwrap();
        m.expanded = (!expanded).then(|| selected.clone());
    });
    let body = col().gap(6.0).child(header);
    if expanded { body.child(child) } else { body }
}

fn toggle(key: &str, title: &str, checked: bool, disabled: bool, on_press: fn(&mut Settings), p: &Palette) -> El {
    row()
        .gap(8.0)
        .center_y()
        .role("checkbox")
        .label(title)
        .checked(checked)
        .focusable(true)
        .disabled(disabled)
        .on_press(on_press)
        .child(crate::ui::widgets::switch(key, checked, !disabled, p).focusable(false).label(title))
        .child(label(title, p))
}

fn file_comparison(before: &str, after: &str, p: &Palette) -> El {
    let Some(changes) = harness_diff::compare(before, after) else {
        return col()
            .gap(6.0)
            .child(note("Large file · full versions shown to keep review responsive.", p))
            .child(note("Current", p))
            .child(code(before, p))
            .child(note("Proposed", p))
            .child(code(after, p));
    };
    let mut body = col().w_full().gap(3.0).child(
        row()
            .gap(12.0)
            .child(text("− Removed").font(font::CAPTION).color(p.danger))
            .child(text("+ Added").font(font::CAPTION).color(p.success)),
    );
    for (change, line) in changes {
        let (prefix, ink) = match change {
            Change::Same => ("  ", p.text_secondary),
            Change::Removed => ("− ", p.danger),
            Change::Added => ("+ ", p.success),
        };
        body = body.child(text(format!("{prefix}{line}")).font(font::MONO_CAPTION).color(ink).wrap().selectable(true));
    }
    el().w_full().max_h(180.0).scroll(ScrollSpec::default()).padding(8.0).radius(5.0).fill(p.canvas).child(body)
}

fn code(value: &str, p: &Palette) -> El {
    el().w_full()
        .max_h(150.0)
        .scroll(ScrollSpec::default())
        .fill(p.canvas)
        .radius(5.0)
        .padding(8.0)
        .child(text(value.to_owned()).font(font::MONO_CAPTION).color(p.text).wrap().selectable(true))
}

fn card(title: &str, p: &Palette) -> El {
    col().w_full().gap(8.0).padding(12.0).radius(6.0).fill(p.chrome).border(1.0, p.border).child(label(title, p))
}

fn entries<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str().filter(|s| !s.is_empty())
}

fn label(value: &str, p: &Palette) -> El {
    text(value.to_owned()).font(font::CALLOUT_SEMIBOLD).color(p.text).wrap()
}

fn note(value: &str, p: &Palette) -> El {
    text(value.to_owned()).font(font::CALLOUT).color(p.text_secondary).wrap()
}
