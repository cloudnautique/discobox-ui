//! The sidebar: the box list's header and filters, the computers, then the boxes on them,
//! grouped, filtered and searchable (UX-SPEC §2.1–2.2).

use super::icons;
use super::widgets::{icon_button, segmented, status_light};
use crate::app::{ActivityFilter, BoxRef, Connection, Host, InboxFilter, SidebarMode, SidebarRow, State};
use crate::model::{IndicatorState, Sandbox};
use crate::prefs::Grouping;
use crate::theme::{Palette, font};
use rune::{Color, Cursor, El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text, text_input};

pub fn sidebar(s: &State, animate_lights: bool, p: &Palette) -> El {
    let modes = [(SidebarMode::Inbox, "Work inbox"), (SidebarMode::Boxes, "Boxes")];
    let bar = col().key("sidebar").w(s.sidebar_width).h_full().min_h(0.0).fill(p.sidebar).child(
        row().px(10.0).pt(8.0).child(
            segmented("sidebar-mode", &modes, s.sidebar_mode, p, |s: &mut State, m| s.sidebar_mode = m).w_full(),
        ),
    );
    let revision = s.inventory_view_revision();
    let scope = &s.prefs.scope;
    let heading = rune::memo("sidebar-heading", (revision, scope, s.sidebar_mode, p.dark), || match s.sidebar_mode {
        SidebarMode::Inbox => inbox_header(s, p),
        SidebarMode::Boxes => header(s, p),
    });
    let computers =
        rune::memo("computers", (revision, scope, s.prefs.sidebar_computers_expanded, p.dark), || computers(s, p));
    let footer = rune::memo("sidebar-footer", (revision, scope, p.dark), || footer(s, p));
    let bar = bar.child(heading).child(search(s, p));
    match s.sidebar_mode {
        SidebarMode::Inbox => {
            bar.child(inbox_filters(s, p)).child(computers).child(super::inbox::list(s, animate_lights, p))
        }
        SidebarMode::Boxes => bar
            .child(filters(s, p))
            .child(tag_capsules(s, p))
            .child(computers)
            .child(rune::memo(
                "sidebar-box-rows",
                (
                    (revision, scope, &s.search.text, s.filter, &s.tag_filters, s.tag_match_all),
                    (
                        s.prefs.box_grouping.key(),
                        &s.prefs.box_grouping_tag_key,
                        &s.prefs.collapsed_computer_repository_groups,
                    ),
                    (&s.selected, &s.box_selection, &s.pending_actions, animate_lights, p.dark),
                    // A hot-reloaded script shows without anything else changing.
                    s.psycho.version(),
                ),
                || box_list(s, animate_lights, p),
            ))
            .child(super::actions::bulk_bar(s, p)),
    }
    .child(usage_shelf(s, p))
    .child(footer)
}

/// The harness usage shelf, drawn by `psycho/usage/shelf.tsx`.
fn usage_shelf(s: &State, p: &Palette) -> El {
    s.psycho.render("usageShelf", &super::psycho::usage::model(s), p)
}

fn inbox_header(s: &State, p: &Palette) -> El {
    let leads = s.work_families().len();
    row()
        .px(10.0)
        .pt(8.0)
        .pb(6.0)
        .gap(2.0)
        .center_y()
        .child(text("Work").font(font::HEADLINE).color(p.text))
        .child(text(leads.to_string()).font(font::CAPTION).color(p.text_tertiary).pl(6.0))
        .child(el().grow(1.0))
        .child(
            icon_button("inbox-refresh", &icons::REFRESH, "Refresh all computers", p)
                .on_press(|s: &mut State| s.refresh()),
        )
}

fn inbox_filters(s: &State, p: &Palette) -> El {
    let options: Vec<(InboxFilter, &str)> = InboxFilter::ALL.iter().map(|f| (*f, f.title())).collect();
    row()
        .px(10.0)
        .pb(6.0)
        .child(segmented("inbox-filter", &options, s.inbox_filter, p, |s: &mut State, f| s.inbox_filter = f).w_full())
}

fn header(s: &State, p: &Palette) -> El {
    let (total, _, _) = s.counts();
    row()
        .px(10.0)
        .pt(8.0)
        .pb(6.0)
        .gap(2.0)
        .center_y()
        .child(text("Boxes").font(font::HEADLINE).color(p.text))
        .child(text(total.to_string()).font(font::CAPTION).color(p.text_tertiary).pl(6.0))
        .child(el().grow(1.0))
        .child(
            icon_button("filter-menu", &icons::FILTER, "Filter and group boxes", p)
                .on_press_tx(|s: &mut State, tx| filter_menu(s, tx)),
        )
        .child(icon_button("sidebar-refresh", &icons::REFRESH, "Refresh", p).on_press(|s: &mut State| s.refresh()))
}

/// The filter menu: activity filters, grouping, and tag filters.
fn filter_menu(s: &State, tx: &mut Tx) {
    let mut menu = PopupMenu::new();
    for (f, title) in [
        (ActivityFilter::All, "All boxes"),
        (ActivityFilter::Running, "Running"),
        (ActivityFilter::NeedsAttention, "Needs attention"),
        (ActivityFilter::Archived, "Archived"),
    ] {
        menu = menu.item(PopupItem::new(format!("filter:{}", f.title()), title).checked(s.filter == f));
    }
    let mut group = PopupMenu::new();
    for g in Grouping::ALL {
        if g == Grouping::Tag {
            continue;
        }
        group = group.item(PopupItem::new(format!("group:{}", g.key()), g.title()).checked(s.prefs.box_grouping == g));
    }
    let keys = s.tag_keys();
    let mut by_tag = PopupMenu::new();
    for k in &keys {
        let on = s.prefs.box_grouping == Grouping::Tag && s.prefs.box_grouping_tag_key.as_deref() == Some(k.as_str());
        by_tag = by_tag.item(PopupItem::new(format!("grouptag:{k}"), k.clone()).checked(on));
    }
    group = group.separator().submenu_enabled("Tag…", by_tag, !keys.is_empty());
    menu = menu.separator().submenu("Group by", group);
    let selectors = s.tag_selectors();
    let mut tags = PopupMenu::new()
        .item(PopupItem::new("tagmode:all", "Match all").checked(s.tag_match_all))
        .item(PopupItem::new("tagmode:any", "Match any").checked(!s.tag_match_all))
        .separator();
    for sel in &selectors {
        tags = tags.item(PopupItem::new(format!("tag:{sel}"), sel.clone()).checked(s.tag_filters.contains(sel)));
    }
    menu = menu
        .separator()
        .submenu_enabled("Filter by tag…", tags, !selectors.is_empty())
        .item(PopupItem::new("tags:clear", "Clear tag filters").enabled(!s.tag_filters.is_empty()));
    tx.popup_menu(menu, "filter-menu", |s: &mut State, picked, _| {
        let Some(id) = picked else { return };
        if let Some(f) = id.strip_prefix("filter:") {
            s.filter = ActivityFilter::ALL.into_iter().find(|a| a.title() == f).unwrap_or_default();
        } else if let Some(g) = id.strip_prefix("group:") {
            if let Some(g) = Grouping::ALL.into_iter().find(|x| x.key() == g) {
                s.set_grouping(g);
            }
        } else if let Some(k) = id.strip_prefix("grouptag:") {
            s.prefs.box_grouping_tag_key = Some(k.to_string());
            s.set_grouping(Grouping::Tag);
        } else if let Some(t) = id.strip_prefix("tag:") {
            s.toggle_tag_filter(t);
        } else if id == "tagmode:all" {
            s.tag_match_all = true;
        } else if id == "tagmode:any" {
            s.tag_match_all = false;
        } else if id == "tags:clear" {
            s.tag_filters.clear();
        }
    });
}

fn search(s: &State, p: &Palette) -> El {
    let field = text_input(&s.search, font::CALLOUT)
        .single_line()
        .key("search")
        .placeholder("Find a box", p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .grow(1.0)
        .label("Find a box")
        .on_edit(|s: &mut State| &mut s.search);
    row()
        .key("search-row")
        .mx(10.0)
        .mb(6.0)
        .h(26.0)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .fill(p.hover)
        .child(icon(&icons::SEARCH, 12.0).color(p.text_tertiary))
        .child(field)
}

fn filters(s: &State, p: &Palette) -> El {
    let options: Vec<(ActivityFilter, &str)> = ActivityFilter::ALL.iter().map(|f| (*f, f.title())).collect();
    row()
        .px(10.0)
        .pb(6.0)
        .child(segmented("activity-filter", &options, s.filter, p, |s: &mut State, f| s.filter = f).w_full())
}

/// "All:" or "Any:" and a capsule per tag selector, each with ×.
fn tag_capsules(s: &State, p: &Palette) -> El {
    if s.tag_filters.is_empty() {
        return el();
    }
    let mut capsules = row().key("tag-filters").px(10.0).pb(6.0).gap(4.0).flex_wrap().center_y().child(
        text(if s.tag_match_all { "All:" } else { "Any:" }).font(font::CAPTION_SEMIBOLD).color(p.text_secondary),
    );
    for sel in &s.tag_filters {
        let remove = sel.clone();
        capsules = capsules.child(
            row()
                .key(format!("tag-filter-{sel}"))
                .h(18.0)
                .pl(6.0)
                .pr(2.0)
                .gap(2.0)
                .center_y()
                .radius(9.0)
                .fill(p.accent.alpha(0.14))
                .child(icon(&icons::TAG, 9.0).color(p.accent))
                .child(text(sel.clone()).font(font::CAPTION).color(p.text))
                .child(
                    el().size(14.0, 14.0)
                        .center()
                        .radius(7.0)
                        .hover_fill(p.hover)
                        .cursor(Cursor::Pointer)
                        .role("button")
                        .label(format!("Remove {sel}"))
                        .on_press(move |s: &mut State| s.toggle_tag_filter(&remove))
                        .child(icon(&icons::X, 8.0).color(p.text_secondary)),
                ),
        );
    }
    capsules
}

pub fn connection_color(c: &Connection, p: &Palette) -> Color {
    match c {
        Connection::Connected => p.success,
        Connection::Connecting | Connection::Recovering { .. } => p.warning,
        Connection::NeedsAction(_) | Connection::Disconnected => p.text_secondary.alpha(0.55),
    }
}

fn computers(s: &State, p: &Palette) -> El {
    let expanded = s.prefs.sidebar_computers_expanded;
    let scope_name = s
        .prefs
        .scope
        .as_ref()
        .and_then(|id| s.host(id))
        .map(|h| h.name.clone())
        .unwrap_or_else(|| "All computers".into());
    let header = row()
        .key("computers-header")
        .px(8.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label("Computers")
        .expanded(expanded)
        .on_press(|s: &mut State| s.toggle_computers())
        .child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 10.0).color(p.text_secondary))
        .child(text("Computers").font(font::CAPTION_SEMIBOLD).color(p.text_secondary))
        .child(el().grow(1.0))
        .child(if expanded { el() } else { text(scope_name).font(font::CAPTION2).color(p.text_secondary).truncate() });
    let mut section = col().px(10.0).pb(6.0).gap(1.0).child(header);
    if !expanded {
        return section;
    }
    if s.hosts.len() > 1 {
        let on = s.prefs.scope.is_none();
        section = section.child(
            row()
                .key("computer-all")
                .px(8.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(6.0)
                .fill(if on { p.selection } else { Color::TRANSPARENT })
                .hover_fill(if on { p.selection } else { p.hover })
                .cursor(Cursor::Pointer)
                .role("option")
                .checked(on)
                .label("All computers")
                .on_press(|s: &mut State| s.set_scope(None))
                .child(icon(&icons::GLOBE, 14.0).color(p.text_secondary))
                .child(text("All computers").font(font::CALLOUT).color(p.text).truncate().grow(1.0)),
        );
    }
    for h in &s.hosts {
        section = section.child(computer_row(s, h, p));
    }
    section
}

fn computer_row(s: &State, h: &Host, p: &Palette) -> El {
    let on = s.prefs.scope.as_deref() == Some(h.id.as_str()) || (s.hosts.len() == 1);
    let badge = h.connection.badge(h.is_demo());
    let (id, menu_id) = (h.id.clone(), h.id.clone());
    let mut help = format!("{} — {badge}", h.address);
    if let Some(e) = h.connection.error() {
        help.push_str(&format!("\n{e}"));
    }
    let name = if h.local && !h.is_demo() { format!("{} (This computer)", h.name) } else { h.name.clone() };
    row()
        .key(format!("computer-{}", h.id))
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .fill(if on { p.selection } else { Color::TRANSPARENT })
        .hover_fill(if on { p.selection } else { p.hover })
        .cursor(Cursor::Pointer)
        .role("option")
        .checked(on)
        .label(format!("{name}, {badge}"))
        .help(help)
        .on_press(move |s: &mut State| s.set_scope(Some(id.clone())))
        .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| computer_menu(s, &menu_id, press, tx))
        .child(icon(if h.local { &icons::MONITOR } else { &icons::LAPTOP }, 14.0).color(p.text_secondary))
        .child(text(name).font(font::CALLOUT).color(p.text).truncate().grow(1.0))
        .child(el().size(6.0, 6.0).radius(3.0).fill(connection_color(&h.connection, p)).label(badge))
}

/// A computer's context menu (§2.2).
fn computer_menu(s: &State, id: &str, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let Some(h) = s.host(id) else { return };
    let connected = !matches!(h.connection, Connection::Disconnected);
    let menu = PopupMenu::new()
        .item(PopupItem::new("all", "Show All Computers").enabled(s.prefs.scope.is_some()))
        .item(PopupItem::new("show", "Show Workspace"))
        .separator()
        .item(PopupItem::new("resources", "Pool Resources…").enabled(h.connection.is_connected()))
        .item(PopupItem::new("retry", "Retry now").enabled(connected && !h.connection.is_connected()))
        .item(if connected { PopupItem::new("disconnect", "Disconnect") } else { PopupItem::new("connect", "Connect") })
        .separator()
        .item(PopupItem::new("copy", "Copy Address"));
    let id = id.to_string();
    tx.popup_menu(menu, at, move |s: &mut State, picked, tx| match picked {
        Some("all") => s.set_scope(None),
        Some("show") => s.set_scope(Some(id.clone())),
        Some("resources") => s.open_pool_resources(&id),
        Some("retry") => s.retry(&id),
        Some("disconnect") => s.disconnect(&id),
        Some("connect") => s.connect(&id),
        Some("copy") => {
            if let Some(h) = s.host(&id) {
                tx.copy(h.address.clone());
            }
        }
        _ => {}
    });
}

/// The box list, drawn by `psycho/boxes/list.tsx`. In parity tests the Rust view it replaces
/// draws instead.
fn box_list(s: &State, animate_lights: bool, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return list(s, animate_lights, p);
    }
    let model = super::psycho::boxes::BoxListModel {
        boxes: super::psycho::boxes::model(s),
        connections: super::psycho::connections::model(s),
        animate_lights,
    };
    s.psycho.render("boxList", &model, p)
}

fn list(s: &State, animate_lights: bool, p: &Palette) -> El {
    let rows = s.sidebar_rows();
    let mut list = col().key("box-list").w_full().px(7.0).pb(8.0).gap(1.0).role("list").label("Boxes");
    if !s.loaded() {
        let message = s
            .scoped_hosts()
            .find_map(|h| h.connection.error().map(str::to_string))
            .unwrap_or_else(|| "Loading boxes…".into());
        list = list.child(empty_state(&message, p));
    } else if rows.is_empty() {
        let mut empty = empty_state("No matching boxes", p);
        if s.filter != ActivityFilter::All || !s.tag_filters.is_empty() {
            empty = empty.child(super::widgets::button("clear-filters", "Clear filters", false, p).on_press(
                |s: &mut State| {
                    s.filter = ActivityFilter::All;
                    s.tag_filters.clear();
                },
            ));
        }
        if s.prefs.scope.is_some() && s.hosts.len() > 1 {
            empty = empty.child(
                super::widgets::button("show-all", "Show all computers", false, p)
                    .on_press(|s: &mut State| s.set_scope(None)),
            );
        }
        list = list.child(empty);
    }
    let show_computer = s.prefs.scope.is_none() && s.hosts.len() > 1;
    for r in rows {
        list = list.child(match r {
            SidebarRow::Section(title) => {
                text(title).font(font::CAPTION_SEMIBOLD).color(p.text_tertiary).px(4.0).pt(8.0).pb(3.0)
            }
            SidebarRow::Group { name, kind, count, collapsed } => group_header(name, kind, count, collapsed, p),
            SidebarRow::Box { host, b, depth, .. } => box_row(s, host, b, depth, show_computer, animate_lights, p),
        });
    }
    col().w_full().grow(1.0).min_h(0.0).child(list.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}

pub(super) fn empty_state(message: &str, p: &Palette) -> El {
    col()
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .center()
        .child(text(message.to_string()).font(font::CALLOUT).color(p.text_secondary).max_lines(4))
}

fn group_header(name: String, kind: Grouping, count: usize, collapsed: bool, p: &Palette) -> El {
    let toggle = name.clone();
    let glyph = match kind {
        Grouping::Harness => &icons::TERMINAL,
        Grouping::Tag => &icons::TAG,
        Grouping::State => &icons::CIRCLE,
        _ => &icons::FOLDER,
    };
    // "owner / repo", the repository in bold.
    let label = match (kind, name.rsplit_once('/')) {
        (Grouping::Repository, Some((owner, repo))) => row()
            .gap(0.0)
            .grow(1.0)
            .min_w(0.0)
            .child(text(format!("{owner} / ")).font(font::CAPTION).color(p.text_secondary).truncate())
            .child(text(repo.to_string()).font(font::CAPTION_SEMIBOLD).color(p.text_secondary).truncate()),
        _ => row()
            .grow(1.0)
            .min_w(0.0)
            .child(text(name.clone()).font(font::CAPTION_SEMIBOLD).color(p.text_secondary).truncate()),
    };
    row()
        .key(format!("group-{name}"))
        .w_full()
        .pt(10.0)
        .pb(5.0)
        .px(4.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name}, {count} boxes"))
        .expanded(!collapsed)
        .on_press(move |s: &mut State| s.toggle_group(&toggle))
        .child(icon(if collapsed { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN }, 10.0).color(p.text_tertiary))
        .child(icon(glyph, 12.0).color(p.text_secondary))
        .child(label)
        .child(text(count.to_string()).font(font::CAPTION2).color(p.text_tertiary))
}

fn box_row(
    s: &State,
    h: &Host,
    b: &Sandbox,
    depth: usize,
    show_computer: bool,
    animate_lights: bool,
    p: &Palette,
) -> El {
    let target = BoxRef::new(&h.id, &b.id);
    let selected = s.selected.as_ref() == Some(&target) || s.box_selection.contains(&target);
    let indicator = s.box_indicator(h, b);
    let mut detail = Vec::new();
    if s.is_pending(&target) {
        detail.push("Working…".to_string());
    } else if let Some(err) = b.runtime.error_message.as_deref().filter(|e| !e.is_empty()) {
        detail.push(err.to_string());
    } else {
        detail.push(b.lifecycle().title().to_string());
        if let Some(branch) = b.branch() {
            detail.push(branch);
        }
    }
    if show_computer {
        detail.push(h.name.clone());
    }
    let detail_color = if indicator.state == IndicatorState::Error { p.activity_failure } else { p.text_secondary };
    let (pick, menu_target) = (target.clone(), target.clone());
    // Last-known boxes of a computer that can't be reached are dimmed.
    let dim = !h.connection.is_connected();
    row()
        .key(format!("box-{}-{}", h.id, b.id))
        .w_full()
        .pl(4.0 + depth.min(5) as f32 * 12.0)
        .pr(6.0)
        .py(5.0)
        .gap(3.0)
        .radius(6.0)
        .opacity(if dim { 0.6 } else { 1.0 })
        .fill(if selected { p.selection } else { Color::TRANSPARENT })
        .hover_fill(if selected { p.selection } else { p.hover })
        .cursor(Cursor::Pointer)
        .role("option")
        .checked(selected)
        .label(format!("{}, {}", b.title(), b.lifecycle().title()))
        .on_press_tx(move |s: &mut State, tx: &mut Tx| s.click_box_row(pick.clone(), tx.mods()))
        .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
            s.context_click_box_row(menu_target.clone());
            box_menu(s, &menu_target, press, tx);
        })
        .child(status_light(indicator, animate_lights, p))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(
                            text(b.title().to_string())
                                .font(font::CALLOUT_MEDIUM)
                                .color(p.text)
                                .max_lines(2)
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .children(super::maintenance::indicators(b, p)),
                )
                .child(text(detail.join(" · ")).font(font::CAPTION).color(detail_color).truncate()),
        )
}

/// The box's context menu, native on every platform.
pub fn box_menu(s: &State, target: &BoxRef, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    super::actions::menu(s, target, at, tx);
}

fn footer(s: &State, p: &Palette) -> El {
    let (total, running, attention) = s.counts();
    let mut summary = format!("{total} boxes · {running} running");
    if attention > 0 {
        summary.push_str(&format!(" · {attention} need attention"));
    }
    row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(text(summary).font(font::CAPTION).color(p.text_tertiary).truncate())
}
