//! What the sidebar's brand row opens and the boxes' menus share: the computer switcher, the
//! pool-resources entries and a box's context menu. The sidebar itself is `shell_sidebar.rs`.

use crate::app::{BoxRef, Connection, State};
use crate::theme::Palette;
use rune::{Color, PopupItem, PopupMenu, Tx};

pub fn connection_color(c: &Connection, p: &Palette) -> Color {
    match c {
        Connection::Connected => p.success,
        Connection::Connecting | Connection::Recovering { .. } => p.warning,
        Connection::NeedsAction(_) | Connection::Disconnected => p.text_secondary.alpha(0.55),
    }
}

/// The *Pool resources* entries of the computer menu: one for a single connected computer, one per
/// connected computer otherwise. Ids are `pool:<computer>`.
pub fn pool_entries(s: &State) -> Vec<(String, String)> {
    let connected: Vec<&crate::app::Host> = s.hosts.iter().filter(|h| h.connection().is_connected()).collect();
    match connected.as_slice() {
        [] => Vec::new(),
        [h] => vec![(format!("pool:{}", h.id()), "Pool resources\u{2026}".to_owned())],
        many => many
            .iter()
            .map(|h| (format!("pool:{}", h.id()), format!("Pool resources \u{2014} {}\u{2026}", h.name())))
            .collect(),
    }
}

/// The computer View › Pool resources opens: the one in scope, else the first connected.
pub fn pool_target(s: &State) -> Option<String> {
    s.prefs
        .scope
        .as_deref()
        .and_then(|id| s.host(id))
        .filter(|h| h.connection().is_connected())
        .or_else(|| s.hosts.iter().find(|h| h.connection().is_connected()))
        .map(|h| h.id().to_owned())
}

/// The new shell's computer switcher (the brand row): All computers, each computer with where its
/// connection stands, and what can be done about one that isn't connected.
pub fn computers_menu(s: &State, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    if s.hosts.len() > 1 {
        menu = menu.item(PopupItem::new("all", "All computers").checked(s.prefs.scope.is_none()));
    }
    for h in &s.hosts {
        let on = s.prefs.scope.as_deref() == Some(h.id()) || s.hosts.len() == 1;
        let badge = h.connection().badge(h.is_demo());
        menu =
            menu.item(PopupItem::new(format!("show:{}", h.id()), format!("{} \u{2014} {badge}", h.name())).checked(on));
    }
    let fixes: Vec<PopupItem> = s
        .hosts
        .iter()
        .filter(|h| !h.connection().is_connected())
        .map(|h| {
            if matches!(h.connection(), Connection::Disconnected) {
                PopupItem::new(format!("connect:{}", h.id()), format!("Connect {}", h.name()))
            } else {
                PopupItem::new(format!("retry:{}", h.id()), format!("Retry {} now", h.name()))
            }
        })
        .collect();
    if !fixes.is_empty() {
        menu = menu.separator().items(fixes);
    }
    let pools = pool_entries(s);
    if !pools.is_empty() {
        menu = menu.separator();
        for (id, title) in pools {
            menu = menu.item(PopupItem::new(id, title));
        }
    }
    menu = menu.separator().item(PopupItem::new("manage", "Manage Computers\u{2026}"));
    tx.popup_menu(menu, at, move |s: &mut State, picked, _tx| match picked {
        Some("all") => s.set_scope(None),
        Some("manage") => crate::settings::open(s, Some(crate::settings::Tab::Connections)),
        Some(other) => match other.split_once(':') {
            Some(("show", id)) => s.set_scope(Some(id.to_owned())),
            Some(("retry", id)) => s.retry(id),
            Some(("connect", id)) => s.connect(id),
            Some(("pool", id)) => s.open_pool_resources(id),
            _ => {}
        },
        None => {}
    });
}

/// The box's context menu, native on every platform.
pub fn box_menu(s: &State, target: &BoxRef, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    super::actions::menu(s, target, at, tx);
}
