//! The service rail and the port menu. The inspector beside a box is drawn by
//! `psycho/inspector/` (`ui::psycho::inspector`).

use super::icons;
use super::widgets::{icon_button, spinner};
use crate::app::{Host, State};
use crate::model::Sandbox;
use crate::theme::{Palette, font};
use rune::{El, PopupAnchor, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};

pub fn rail(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    if !s.prefs.inspector_compact_rail || !b.has_running_runtime() || !s.services.workspace().is_for(h.id(), &b.id) {
        return el();
    }
    let mut list = col().w_full().gap(4.0).padding(4.0);
    if s.services.workspace().finding() {
        list = list.child(el().h(36.0).center().label("Finding ports…").child(spinner(14.0, p)));
    }
    if let Some(error) = s.services.workspace().error() {
        list = list.child(icon_button("service-error", &icons::ALERT, error, p).on_press(State::open_services));
    }
    let mut forwards: Vec<_> = s.services.workspace().ports().collect();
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
            .on_press(move |s: &mut State, tx: &mut Tx| {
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
    port_menu_in(s, crate::features::services::Slot::Workspace, key, address, anchor, tx);
}

pub(crate) fn port_menu_in(
    s: &State,
    slot: crate::features::services::Slot,
    key: (u16, bool),
    address: String,
    anchor: impl Into<PopupAnchor>,
    tx: &mut Tx,
) {
    let Some(target) = s.service_target(slot).cloned() else { return };
    let available = !s.is_demo() && s.service_is_current(slot, &target) && s.services_in(slot).is_available();
    let mut menu = PopupMenu::new();
    if !key.1 {
        menu = menu
            .item(PopupItem::new("http", "Open as HTTP").enabled(available))
            .item(PopupItem::new("https", "Open as HTTPS").enabled(available))
            .separator();
    }
    menu = menu.item(PopupItem::new("copy", "Copy Address"));
    tx.popup_menu(menu, anchor, move |s: &mut State, picked, tx| match picked {
        Some(scheme @ ("http" | "https")) => s.open_service_port_in(slot, &target, key, scheme, tx),
        Some("copy") if s.service_is_current(slot, &target) => tx.copy(address.clone()),
        _ => {}
    });
}
