//! The Pool resources sheet's Network & Trust page. It stays in Rust because it edits text (the
//! proxy fields and CA certificates); the resources and confirmation pages are drawn by
//! `psycho/pool/sheet.tsx`.

use super::{
    icons,
    widgets::{button, confirmation, field, sheet, spinner},
};
use crate::app::State;
use crate::features::pool_resources::Resources;
use crate::resources::ProxyDraft;
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, text};
use serde_json::Value;

pub fn view(s: &State, p: &Palette) -> El {
    let r = s.pool_resources.as_ref().unwrap();
    let n = r.network.as_ref().unwrap();
    let pool = r.snapshot.pools.iter().find(|pool| Some(&pool.id) == r.pool.as_ref());
    let current = s.pool_resources_current();
    let mut footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(button("pool-close", "Close", false, p).disabled(r.busy).on_press(State::close_pool_resources))
        .child(el().grow(1.0));
    if r.busy {
        footer = footer.child(spinner(14.0, p));
    }
    footer = footer.child(
        button("pool-network-reload", "Reload", false, p)
            .disabled(r.busy || !current)
            .on_press(State::read_pool_network),
    );
    if r.demo && !n.original["outbound"].is_null() {
        footer = footer.child(
            button("pool-network-save", "Save changes", true, p)
                .disabled(r.busy || !current || !n.reviewed || n.draft.payload().is_err())
                .on_press(State::change_pool_network),
        );
    }
    let mut content = network(r, p);
    if let Some(message) = &r.notice {
        content = content.child(note(message, p));
    }
    if let Some(error) = &r.error {
        content = col()
            .w_full()
            .gap(8.0)
            .child(text(error.clone()).font(font::CALLOUT).color(p.warning).wrap().selectable(true))
            .child(content);
    } else if !current {
        content = content.child(note("The computer reconnected. Reopen this view to continue.", p));
    }
    let subtitle = match pool {
        Some(pool) => format!("{} · {}", r.name, pool.label()),
        None => r.name.clone(),
    };
    let content = el().w_full().max_h(410.0).scroll(ScrollSpec::default()).child(content);
    sheet(
        "pool-resources",
        760.0,
        confirmation("Pool network & trust", &icons::MONITOR, Some(&subtitle), content, footer, p),
        p,
        State::close_pool_resources,
    )
}

fn network(r: &Resources, p: &Palette) -> El {
    let n = r.network.as_ref().unwrap();
    let outbound = &n.original["outbound"];
    if outbound.is_null() {
        return col().child(note("This server does not report pool outbound configuration.", p));
    }
    let mut effective =
        col().gap(5.0).padding(12.0).fill(p.chrome).radius(6.0).child(label("Effective configuration", p));
    for (key, name) in [
        ("source", "Source"),
        ("mode", "Mode"),
        ("http", "HTTP"),
        ("https", "HTTPS"),
        ("desiredRevision", "Desired revision"),
        ("appliedRevision", "Applied revision"),
    ] {
        if let Some(value) = outbound[key].as_str().filter(|v| !v.is_empty()) {
            let public = if matches!(key, "http" | "https") { public_proxy(value) } else { value.to_owned() };
            effective = effective.child(status_line(name, &public, p));
        }
    }
    if outbound["restartRequired"] == true {
        effective = effective.child(note("Pool restart required to apply this revision.", p));
    }
    if outbound["shadowsYaml"] == true {
        effective = effective.child(note("This override takes precedence over server.yaml.", p));
    }
    if let Some(fingerprints) = outbound["caFingerprints"].as_array() {
        for fingerprint in fingerprints.iter().filter_map(Value::as_str) {
            effective = effective.child(status_line("CA fingerprint", fingerprint, p));
        }
    }
    if let Some(probes) = outbound["probes"].as_object() {
        for (hop, observations) in probes {
            for scheme in ["http", "https"] {
                let probe = &observations[scheme];
                if let Some(state) = probe["state"].as_str() {
                    effective = effective.child(status_line(&format!("{hop} · {}", scheme.to_uppercase()), state, p));
                }
            }
        }
    } else {
        effective = effective.child(note("No hop observations reported. Connectivity has not been verified.", p));
    }
    let body = col().w_full().gap(12.0).child(effective);
    if !r.demo {
        return body;
    }
    body.child(proxy_editor(r, p))
}

fn proxy_editor(r: &Resources, p: &Palette) -> El {
    let n = r.network.as_ref().unwrap();
    let modes = [
        ("defaults", "Use server defaults"),
        ("direct", "Direct"),
        ("explicit", "Explicit proxy"),
        ("inherit", "Inherit server proxy environment"),
    ];
    let mode = modes.iter().find(|(v, _)| *v == n.draft.mode).map(|(_, label)| *label).unwrap_or("Choose mode");
    let mut editor =
        col().gap(10.0).padding(12.0).fill(p.chrome).radius(6.0).child(label("Outbound routing", p)).child(
            button("proxy-mode", &format!("{mode}…"), false, p).disabled(r.busy).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    let mut menu = PopupMenu::new();
                    for (key, label) in modes {
                        menu =
                            menu.item(PopupItem::new(key, label).checked(
                                s.pool_resources.as_ref().unwrap().network.as_ref().unwrap().draft.mode == key,
                            ));
                    }
                    tx.popup_menu(menu, "proxy-mode", |s: &mut State, pick, _| {
                        if let Some(mode) = pick {
                            let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
                            n.reviewed = false;
                            n.draft.mode = mode.to_string();
                        }
                    });
                },
            ),
        );
    if n.draft.mode == "explicit" {
        editor = editor
            .child(proxy_field(r, "http", "HTTP proxy URL", false, |d| &mut d.http, p))
            .child(proxy_field(
                r,
                "http-auth",
                "HTTP authentication (username:password)",
                true,
                |d| &mut d.http_auth,
                p,
            ))
            .child(toggle(
                "clear-http",
                "Clear saved HTTP proxy credentials",
                n.draft.clear_http,
                r.busy,
                |s| {
                    let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
                    n.reviewed = false;
                    n.draft.clear_http = !n.draft.clear_http;
                },
                p,
            ))
            .child(proxy_field(r, "https", "HTTPS CONNECT proxy URL", false, |d| &mut d.https, p))
            .child(proxy_field(
                r,
                "https-auth",
                "HTTPS authentication (username:password)",
                true,
                |d| &mut d.https_auth,
                p,
            ))
            .child(toggle(
                "clear-https",
                "Clear saved HTTPS proxy credentials",
                n.draft.clear_https,
                r.busy,
                |s| {
                    let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
                    n.reviewed = false;
                    n.draft.clear_https = !n.draft.clear_https;
                },
                p,
            ))
            .child(proxy_field(r, "bypass", "Bypass list (noProxy)", false, |d| &mut d.bypass, p))
            .child(note("Saved passwords are never returned. Leaving authentication empty preserves them unless you select Clear.", p));
    }
    if n.draft.mode != "defaults" {
        editor = editor.child(label("Additional trusted CA certificates (PEM)", p)).child(
            rune::text_input(&n.draft.ca, font::MONO)
                .key("pool-ca")
                .label("Additional CA certificates")
                .w_full()
                .h(100.0)
                .padding(8.0)
                .fill(p.canvas)
                .border(1.0, p.border)
                .color(p.text)
                .disabled(r.busy)
                .on_edit(|s: &mut State| {
                    let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
                    n.reviewed = false;
                    &mut n.draft.ca
                })
                .on_submit(|s: &mut State, _| {
                    let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
                    n.reviewed = false;
                    n.draft.ca.insert("\n");
                }),
        );
    }
    if let Err(error) = n.draft.payload() {
        editor = editor.child(note(error, p));
    }
    editor.child(note("Saving replaces the entire pool override. Server defaults removes it. Sandbox destination policies remain enforced.", p)).child(toggle(
        "proxy-review",
        "I have reviewed this pool’s routing and trust changes",
        n.reviewed,
        r.busy,
        |s| {
            let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
            n.reviewed = !n.reviewed;
        },
        p,
    ))
}

fn proxy_field(
    r: &Resources,
    key: &str,
    name: &str,
    secure: bool,
    access: fn(&mut ProxyDraft) -> &mut rune::TextEdit,
    p: &Palette,
) -> El {
    let draft = &r.network.as_ref().unwrap().draft;
    let value = match key {
        "http" => &draft.http,
        "http-auth" => &draft.http_auth,
        "https" => &draft.https,
        "https-auth" => &draft.https_auth,
        _ => &draft.bypass,
    };
    let input = field(key, value, name, true, p).disabled(r.busy).on_edit(move |s: &mut State| {
        let n = s.pool_resources.as_mut().unwrap().network.as_mut().unwrap();
        n.reviewed = false;
        access(&mut n.draft)
    });
    if secure { input.secure() } else { input }
}

fn toggle(key: &str, name: &str, checked: bool, busy: bool, action: fn(&mut State), p: &Palette) -> El {
    row()
        .gap(8.0)
        .center_y()
        .key(key)
        .role("checkbox")
        .checked(checked)
        .label(name)
        .focusable(true)
        .disabled(busy)
        .on_press(action)
        .child(super::widgets::switch(&format!("{key}-switch"), checked, !busy, p).focusable(false).label(name))
        .child(note(name, p))
}

fn public_proxy(value: &str) -> String {
    let Ok(mut url) = url::Url::parse(value) else { return "Unavailable".into() };
    let _ = url.set_password(None);
    let _ = url.set_username("");
    url.into()
}

fn status_line(name: &str, value: &str, p: &Palette) -> El {
    row()
        .gap(12.0)
        .child(note(name, p).grow(1.0))
        .child(text(value.to_owned()).font(font::CAPTION).color(p.text).wrap().selectable(true))
}

fn label(s: impl Into<String>, p: &Palette) -> El {
    text(s.into()).font(font::CALLOUT_SEMIBOLD).color(p.text)
}

fn note(s: &str, p: &Palette) -> El {
    text(s.to_owned()).font(font::CAPTION).color(p.text_secondary).wrap()
}
