//! The service rail and the port menu. The inspector beside a box is drawn by
//! `psycho/inspector/` (`ui::psycho::inspector`); the Rust inspector below is compiled only in
//! tests, as the parity oracle for that script, until its port is confirmed and it is removed.

use super::icons;
use super::widgets::{icon_button, spinner};
use crate::app::{Host, State};
use crate::model::Sandbox;
use crate::theme::{Palette, font};
use rune::{El, PopupAnchor, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};
#[cfg(test)]
use {
    super::widgets::{button, hairline_h, segmented},
    crate::services::{Forward, Service},
    rune::Icon,
};

#[cfg(test)]
pub fn inspector(s: &State, h: &Host, b: &Sandbox, box_facts: El, p: &Palette) -> El {
    let section = match s.prefs.inspector_section.as_str() {
        "box" => "box",
        "tags" => "tags",
        _ => "services",
    };
    let tabs = segmented(
        "inspector-section",
        &[("services", "Services"), ("box", "Box"), ("tags", "Tags")],
        section,
        p,
        State::set_inspector_section,
    )
    .grow(1.0);
    let body = match section {
        "box" => box_facts,
        "tags" => tags(b, p),
        _ => services(s, h, b, p),
    };
    col()
        .key("inspector")
        .w(300.0)
        .h_full()
        .min_h(0.0)
        .fill(p.surface)
        .child(
            row().gap(6.0).padding(8.0).center_y().child(tabs).child(
                icon_button("close-inspector", &icons::X, "Close inspector", p).on_press(State::toggle_inspector),
            ),
        )
        .child(hairline_h(p))
        .child(body.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}

#[cfg(test)]
fn tags(b: &Sandbox, p: &Palette) -> El {
    let mut list = col().w_full().padding(14.0).gap(10.0);
    if let Some(tags) = b.meta.as_ref().and_then(|m| m.tags.as_ref()).filter(|t| !t.is_empty()) {
        for (key, value) in tags {
            list = list.child(
                row()
                    .gap(8.0)
                    .child(text(key.clone()).font(font::CALLOUT_MEDIUM).color(p.text))
                    .child(el().grow(1.0))
                    .child(text(value.clone()).font(font::CALLOUT).color(p.text_secondary).selectable(true)),
            );
        }
    } else {
        list = list.child(text("No tags").font(font::CALLOUT).color(p.text_secondary));
    }
    list
}

#[cfg(test)]
fn services(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    let session = &s.services;
    let current = session.is_for(&h.id, &b.id);
    let live = b.has_running_runtime() && h.connection.is_connected();
    let mut body = col().w_full().gap(14.0).padding(14.0).child(
        row().center_y().child(text("Services and ports").font(font::HEADLINE).color(p.text).grow(1.0)).child(
            icon_button("refresh-services", &icons::REFRESH, "Refresh services", p)
                .disabled(!live || (current && session.reading))
                .on_press(State::refresh_services),
        ),
    );
    if !b.has_running_runtime() {
        return body.child(
            text("Start this box to open its services and ports.").wrap().font(font::CALLOUT).color(p.text_secondary),
        );
    }
    if !current {
        return body;
    }
    for message in [session.read_error.as_deref(), session.error()].into_iter().flatten() {
        body = body.child(
            text(message.to_string()).wrap_anywhere().font(font::CALLOUT).color(p.text_secondary).selectable(true),
        );
    }
    if session.finding {
        body = body.child(
            row()
                .gap(8.0)
                .center_y()
                .child(spinner(14.0, p))
                .child(text("Finding ports…").font(font::CALLOUT).color(p.text_secondary)),
        );
    }

    let desktop: Vec<_> = session.ports().filter(|f| f.report.is_desktop()).collect();
    if !desktop.is_empty() {
        body = body.child(heading("Desktop", &icons::MONITOR, p));
        for forward in desktop {
            body = body.child(port_row(s, forward, false, p));
        }
        body = body.child(hairline_h(p));
    }
    for service in &session.rows {
        if service.is_desktop() && session.ports().any(|f| f.report.is_desktop()) {
            continue;
        }
        body = body.child(service_view(s, service, p)).child(hairline_h(p));
    }
    let mut other = session
        .ports()
        .filter(|f| {
            !f.report.is_desktop()
                && !session.rows.iter().any(|r| Some(r.id.as_str()) == f.report.service_id.as_deref())
        })
        .peekable();
    if other.peek().is_some() {
        body = body.child(heading("Other ports", &icons::NETWORK, p));
        for forward in other {
            body = body.child(port_row(s, forward, true, p));
        }
    }
    if session.rows.is_empty() && session.ports().next().is_none() && !session.finding && !session.reading {
        body = body.child(text("No services or ports reported.").font(font::CALLOUT).color(p.text_secondary));
    }
    body.child(
        button("reconnect-ports", "Reconnect ports", false, p)
            .disabled(!live || session.finding)
            .on_press(|s: &mut State| {
                if let Some(target) = &s.selected {
                    s.desktops.close(target);
                }
                s.reconnect_ports();
            }),
    ).child(text("Desktop opens in the app. Other web ports open in your browser. Other ports provide a local address to copy. Forwards stay available while this app is connected.")
        .wrap().font(font::CAPTION).color(p.text_secondary))
}

#[cfg(test)]
fn heading(title: &str, glyph: &'static Icon, p: &Palette) -> El {
    row()
        .gap(7.0)
        .center_y()
        .child(icon(glyph, 14.0).color(p.text_secondary))
        .child(text(title.to_string()).font(font::CALLOUT_MEDIUM).color(p.text))
}

#[cfg(test)]
fn service_view(s: &State, service: &Service, p: &Palette) -> El {
    let mut chars = service.status.chars();
    let status = chars.next().map(|c| c.to_uppercase().to_string() + chars.as_str()).unwrap_or_default();
    let mut card = col().gap(7.0).w_full().child(
        row()
            .gap(8.0)
            .center_y()
            .child(text(service.name.clone()).font(font::CALLOUT_MEDIUM).color(p.text).grow(1.0))
            .child(text(status).font(font::CAPTION).color(p.text_secondary)),
    );
    if let Some(description) = &service.description {
        card = card.child(text(description.clone()).wrap().font(font::CALLOUT).color(p.text_secondary));
    }
    for forward in s.services.ports().filter(|f| Some(service.id.as_str()) == f.report.service_id.as_deref()) {
        card = card.child(port_row(s, forward, false, p));
    }
    let missing = service.missing_ports(&s.services);
    if !missing.is_empty() {
        let ports = missing.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
        card = card.child(
            text(format!("Declared ports: {ports} · not forwarded")).font(font::CAPTION).color(p.text_secondary),
        );
    }
    if let Some(problem) = service.problem.as_ref().or(service.error.as_ref()) {
        card = card.child(text(problem.clone()).wrap_anywhere().font(font::CAPTION).color(p.text_secondary));
    }
    card
}

#[cfg(test)]
fn port_row(s: &State, forward: &Forward, show_name: bool, p: &Palette) -> El {
    let report = &forward.report;
    let key = report.key();
    let address = forward.address();
    let copy = address.clone();
    let proto = report.protocol();
    let mut info = row().gap(6.0).center_y().child(
        text(format!("Box {} · {}", report.port, proto.to_uppercase())).font(font::CALLOUT).color(p.text).grow(1.0),
    );
    match proto {
        "http" if report.is_desktop() => {
            info = info.child(
                button("open", "Open Desktop", false, p)
                    .disabled(s.desktops.is_opening())
                    .on_press(State::open_desktop),
            );
        }
        "http" | "https" => {
            info = info.child(
                button("open", "Open", false, p)
                    .disabled(s.is_demo() || !s.services.is_available())
                    .on_press_tx(move |s: &mut State, tx| s.open_service_port(key, proto, tx)),
            );
        }
        "tcp" => {
            let copy = address.clone();
            info = info.child(
                super::widgets::menu_button("open", "Open", p)
                    .disabled(s.is_demo() || !s.services.is_available())
                    .on_press_tx(move |s: &mut State, tx| {
                        port_menu(
                            s,
                            key,
                            copy.clone(),
                            tx.press_point().map_or((0.0, 0.0), |point| (point.x, point.y)),
                            tx,
                        )
                    }),
            );
        }
        _ => {}
    }
    info = info.child(
        icon_button("copy", &icons::COPY, "Copy local address", p)
            .on_press_tx(move |_: &mut State, tx| tx.copy(copy.clone())),
    );
    let mut card = col()
        .key(format!("port-{}-{}", key.0, key.1))
        .w_full()
        .gap(5.0)
        .padding(10.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .radius(7.0);
    if show_name && let Some(name) = &report.service_name {
        card = card.child(text(name.clone()).font(font::CALLOUT_MEDIUM).color(p.text));
    }
    card.child(info).child(
        text(format!("On this computer: {address}"))
            .wrap_anywhere()
            .font(font::CAPTION)
            .color(p.text_secondary)
            .selectable(true),
    )
}

pub fn rail(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    if !s.prefs.inspector_compact_rail || !b.has_running_runtime() || !s.services.is_for(&h.id, &b.id) {
        return el();
    }
    let mut list = col().w_full().gap(4.0).padding(4.0);
    if s.services.finding {
        list = list.child(el().h(36.0).center().label("Finding ports…").child(spinner(14.0, p)));
    }
    if let Some(error) = s.services.error() {
        list = list.child(icon_button("service-error", &icons::ALERT, error, p).on_press(State::open_services));
    }
    let mut forwards: Vec<_> = s.services.ports().collect();
    forwards.sort_by_key(|f| !f.report.is_desktop());
    for forward in forwards {
        let report = &forward.report;
        let key = report.key();
        let address = forward.address();
        let glyph = if report.is_desktop() {
            &icons::MONITOR
        } else if report.is_udp() {
            &icons::NETWORK
        } else {
            &icons::GLOBE
        };
        let name =
            report.service_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Port {}", report.port));
        let tooltip = format!(
            "{name}\nBox port: {} ({})\nOn this computer: {address}",
            report.port,
            report.protocol().to_uppercase()
        );
        let scheme = if report.protocol() == "https" { "https" } else { "http" };
        let is_desktop = report.is_desktop() && report.protocol() == "http";
        let copy = address.clone();
        let mut item = col()
            .key(format!("rail-{}-{}", key.0, key.1))
            .w_full()
            .h(40.0)
            .gap(3.0)
            .center()
            .radius(6.0)
            .hover_fill(p.hover)
            .cursor(rune::Cursor::Pointer)
            .role("button")
            .focusable(true)
            .label(if report.is_desktop() {
                "Open Desktop".into()
            } else {
                format!("Open {name}, local port {}, box port {}", forward.local, report.port)
            })
            .help(tooltip)
            .on_press_tx(move |s: &mut State, tx| {
                if is_desktop {
                    s.open_desktop();
                } else if key.1 {
                    tx.copy(copy.clone());
                } else {
                    s.open_service_port(key, scheme, tx);
                }
            })
            .on_secondary_press(move |s: &mut State, press, tx| port_menu(s, key, address.clone(), press, tx))
            .child(icon(glyph, 15.0).color(p.text_secondary));
        if !report.is_desktop() {
            item = item.child(text(forward.local.to_string()).font(font::CAPTION).color(p.text_secondary));
        }
        list = list.child(item);
    }
    row().h_full().child(super::widgets::hairline_v(p)).child(
        col()
            .key("service-rail")
            .w(52.0)
            .h_full()
            .min_h(0.0)
            .fill(p.surface)
            .child(list.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0)),
    )
}

pub(crate) fn port_menu(s: &State, key: (u16, bool), address: String, anchor: impl Into<PopupAnchor>, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    if !key.1 {
        menu = menu
            .item(PopupItem::new("http", "Open as HTTP").enabled(!s.is_demo() && s.services.is_available()))
            .item(PopupItem::new("https", "Open as HTTPS").enabled(!s.is_demo() && s.services.is_available()))
            .separator();
    }
    menu = menu.item(PopupItem::new("copy", "Copy Address"));
    tx.popup_menu(menu, anchor, move |s: &mut State, picked, tx| match picked {
        Some(scheme @ ("http" | "https")) => s.open_service_port(key, scheme, tx),
        Some("copy") => tx.copy(address.clone()),
        _ => {}
    });
}
