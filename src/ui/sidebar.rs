//! The sidebar: computers, then the boxes on them, grouped, filtered and searchable.

use super::icons;
use super::widgets::{segmented, status_light};
use crate::app::{ActivityFilter, Connection, SidebarRow, State};
use crate::model::{Indicator, Sandbox};
use crate::theme::{Palette, font};
use rune::{Cursor, El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text, text_input};

pub fn sidebar(s: &State, p: &Palette) -> El {
    col().key("sidebar")
        .w(s.sidebar_width)
        .h_full()
        .min_h(0.0)
        .fill(p.sidebar)
        .child(computers(s, p))
        .child(search(s, p))
        .child(filters(s, p))
        .child(list(s, p))
        .child(footer(s, p))
}

fn computers(s: &State, p: &Palette) -> El {
    let header = row().key("computers-header")
        .px(8.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label("Computers")
        .on_press(|s: &mut State| s.computers_expanded = !s.computers_expanded)
        .child(icon(if s.computers_expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 10.0).color(p.text_secondary))
        .child(text("Computers").font(font::CAPTION_SEMIBOLD).color(p.text_secondary))
        .child(el().grow(1.0))
        .child(if s.computers_expanded { el() } else { text(s.computer.name.clone()).font(font::CAPTION2).color(p.text_secondary).truncate() });
    let mut section = col().key("computers").px(10.0).pt(5.0).pb(7.0).gap(3.0).child(header);
    if s.computers_expanded {
        let (status, status_color) = match &s.connection {
            Connection::Connected => ("Connected", p.success),
            Connection::Connecting => ("Connecting…", p.text_secondary),
            Connection::Recovering { .. } => ("Reconnecting…", p.warning),
            Connection::Failed(_) => ("Disconnected", p.danger),
        };
        let computer = row().key("computer-local")
            .px(8.0)
            .py(7.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .fill(p.selection)
            .role("button")
            .label(s.computer.name.clone())
            .help(format!("Filter boxes on {}", s.computer.name))
            .child(icon(if s.computer.local { &icons::MONITOR } else { &icons::LAPTOP }, 15.0).color(p.text_secondary))
            .child(text(s.computer.name.clone()).font(font::CALLOUT).color(p.text).truncate().grow(1.0))
            .child(el().size(6.0, 6.0).radius(3.0).fill(status_color).label(status).help(status))
            .child(super::widgets::icon_button("computer-resources", &icons::GAUGE, "Manage pool resources and caches", p));
        section = section.child(computer);
    }
    section
}

fn search(s: &State, p: &Palette) -> El {
    let field = text_input(&s.search, font::CALLOUT)
        .single_line()
        .key("search")
        .placeholder("Search boxes", p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .grow(1.0)
        .label("Search boxes")
        .on_edit(|s: &mut State| &mut s.search);
    row().key("search-row")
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
    row().px(10.0).pb(8.0).child(
        segmented("activity-filter", &options, s.filter, p, |s: &mut State, f| s.filter = f).w_full(),
    )
}

fn list(s: &State, p: &Palette) -> El {
    let rows = s.sidebar_rows();
    let mut list = col().key("box-list").w_full().px(7.0).pb(8.0).gap(1.0).role("list").label("Boxes");
    if !s.loaded {
        let message = match &s.connection {
            Connection::Failed(e) | Connection::Recovering { error: e, .. } => e.clone(),
            _ => "Loading boxes…".into(),
        };
        list = list.child(empty_state(&message, p));
    } else if rows.is_empty() {
        list = list.child(empty_state("No matching boxes", p));
    }
    for r in rows {
        list = list.child(match r {
            SidebarRow::Group { name, count, collapsed } => group_header(name, count, collapsed, p),
            SidebarRow::Box { b, depth, .. } => box_row(s, b, depth, p),
        });
    }
    col().w_full().grow(1.0).min_h(0.0).child(list.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}

fn empty_state(message: &str, p: &Palette) -> El {
    col().w_full().padding(16.0).center().child(text(message.to_string()).font(font::CALLOUT).color(p.text_secondary).max_lines(3))
}

fn group_header(name: String, count: usize, collapsed: bool, p: &Palette) -> El {
    let toggle = name.clone();
    row().key(format!("group-{name}"))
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
        .child(icon(&icons::FOLDER, 12.0).color(p.text_secondary))
        .child(text(name).font(font::CAPTION_SEMIBOLD).color(p.text_secondary).truncate().grow(1.0))
        .child(text(count.to_string()).font(font::CAPTION2).color(p.text_tertiary))
}

fn box_row(s: &State, b: &Sandbox, depth: usize, p: &Palette) -> El {
    let selected = s.selected.as_deref() == Some(b.id.as_str());
    let reachable = s.connection.is_connected() || s.loaded;
    let indicator = Indicator::of(b, reachable);
    let id = b.id.clone();
    let mut detail = Vec::new();
    if s.is_pending(&b.id) {
        detail.push("Working…".to_string());
    } else if let Some(err) = b.runtime.error_message.as_deref() {
        detail.push(err.to_string());
    } else {
        detail.push(b.lifecycle().title().to_string());
        if let Some(branch) = b.tag("branch") {
            detail.push(branch.to_string());
        }
    }
    let detail_color = if indicator == Indicator::Error { p.activity_failure } else { p.text_secondary };
    let menu_id = b.id.clone();
    row().key(format!("box-{}", b.id))
        .w_full()
        .pl(4.0 + depth.min(5) as f32 * 12.0)
        .pr(6.0)
        .py(5.0)
        .gap(3.0)
        .radius(6.0)
        .fill(if selected { p.selection } else { rune::Color::TRANSPARENT })
        .hover_fill(if selected { p.selection } else { p.hover })
        .cursor(Cursor::Pointer)
        .role("option")
        .checked(selected)
        .label(format!("{}, {}", b.title(), b.lifecycle().title()))
        .on_press(move |s: &mut State| s.select(&id))
        .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
            s.select(&menu_id);
            box_menu(s, &menu_id, press, tx);
        })
        .child(status_light(indicator, p))
        .child(
            col().grow(1.0).min_w(0.0).gap(2.0)
                .child(text(b.title().to_string()).font(font::CALLOUT_MEDIUM).color(p.text).truncate())
                .child(text(detail.join(" · ")).font(font::CAPTION).color(detail_color).truncate()),
        )
}

/// The box's context menu, native on every platform.
pub fn box_menu(s: &State, id: &str, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let Some(b) = s.boxes.iter().find(|b| b.id == id) else { return };
    let running = b.is_running();
    let archived = b.is_archived();
    let mut menu = PopupMenu::new();
    if archived {
        menu = menu.item(PopupItem::new("unarchive", "Restore"));
    } else {
        menu = menu
            .item(PopupItem::new("start", "Start").enabled(!running))
            .item(PopupItem::new("stop", "Stop").enabled(running))
            .item(PopupItem::new("restart", "Restart").enabled(running))
            .separator()
            .item(PopupItem::new("archive", "Archive…"));
    }
    let id = id.to_string();
    tx.popup_menu(menu, at, move |s: &mut State, picked, _| {
        if let Some(action) = picked {
            s.box_action(&id, &action, None);
        }
    });
}

fn footer(s: &State, p: &Palette) -> El {
    let (total, running, attention) = s.counts();
    let mut summary = format!("{total} boxes · {running} running");
    if attention > 0 {
        summary.push_str(&format!(" · {attention} need attention"));
    }
    row().key("sidebar-footer")
        .w_full()
        .px(12.0)
        .py(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(text(summary).font(font::CAPTION).color(p.text_tertiary).truncate())
}
