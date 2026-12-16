//! What the sidebar's brand row opens and the boxes' menus share: the computer switcher, the
//! pool-resources entries, the filter and grouping menu and a box's context menu. The sidebar itself is `shell_sidebar.rs`.

use crate::app::{BoxRef, Connection, State};
use crate::features::sidebar::ActivityFilter;
use crate::prefs::Grouping;
use rune::{PopupItem, PopupMenu, Tx};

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

/// The filter menu beside the search field: a state, grouping, and tags.
pub fn filter_menu(s: &State, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let v = s.view();
    let mut menu = PopupMenu::new();
    for f in ActivityFilter::ALL {
        menu = menu.item(PopupItem::new(format!("filter:{}", f.title()), f.title()).checked(s.sidebar.filter() == f));
    }
    // The grouping the list has: a saved *tag* with no tag is the managers' tree.
    let now = crate::features::sidebar::grouping(&v);
    let mut group = PopupMenu::new();
    for g in Grouping::ALL {
        if g == Grouping::Tag {
            continue;
        }
        group = group.item(PopupItem::new(format!("group:{}", g.key()), g.title()).checked(now == g));
    }
    let keys = s.sidebar.tag_keys(&v);
    let mut by_tag = PopupMenu::new();
    for k in &keys {
        let on = now == Grouping::Tag && s.prefs.box_grouping_tag_key.as_deref() == Some(k.as_str());
        by_tag = by_tag.item(PopupItem::new(format!("grouptag:{k}"), k.clone()).checked(on));
    }
    group = group.separator().submenu_enabled("Tag…", by_tag, !keys.is_empty());
    menu = menu.separator().submenu("Group by", group);
    let selectors = s.sidebar.tag_selectors(&v);
    let mut tags = PopupMenu::new()
        .item(PopupItem::new("tagmode:all", "Match all").checked(s.sidebar.tag_match_all()))
        .item(PopupItem::new("tagmode:any", "Match any").checked(!s.sidebar.tag_match_all()))
        .separator();
    for sel in &selectors {
        tags =
            tags.item(PopupItem::new(format!("tag:{sel}"), sel.clone()).checked(s.sidebar.tag_filters().contains(sel)));
    }
    menu = menu
        .separator()
        .submenu_enabled("Filter by tag…", tags, !selectors.is_empty())
        .item(PopupItem::new("tags:clear", "Clear tag filters").enabled(!s.sidebar.tag_filters().is_empty()));
    tx.popup_menu(menu, at, |s: &mut State, picked, _| {
        let Some(id) = picked else { return };
        if let Some(f) = id.strip_prefix("filter:") {
            s.sidebar.set_filter(ActivityFilter::ALL.into_iter().find(|a| a.title() == f).unwrap_or_default());
        } else if let Some(g) = id.strip_prefix("group:") {
            if let Some(g) = Grouping::ALL.into_iter().find(|x| x.key() == g) {
                s.set_grouping(g, None);
            }
        } else if let Some(k) = id.strip_prefix("grouptag:") {
            s.set_grouping(Grouping::Tag, Some(k.to_owned()));
        } else if let Some(t) = id.strip_prefix("tag:") {
            s.sidebar.toggle_tag_filter(t);
        } else if id == "tagmode:all" {
            s.sidebar.set_tag_match_all(true);
        } else if id == "tagmode:any" {
            s.sidebar.set_tag_match_all(false);
        } else if id == "tags:clear" {
            s.sidebar.clear_tag_filters();
        }
    });
}

/// The box's own menu (the header's ⋯), native on every platform: it acts on this box alone,
/// whatever the sidebar has picked.
pub fn box_menu(s: &State, target: &BoxRef, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    super::actions::menu(s, target, vec![target.clone()], at, tx);
}
