//! The work inbox (`D/OrchestratorInboxView.swift`): leads grouped into state sections, each
//! row carrying the detail the Boxes view has — status light, status, computer, repository,
//! branch, task count — and the same context menu.

use super::icons;
use super::sidebar::{box_menu, empty_state};
use super::widgets::status_light;
use crate::app::{BoxRef, InboxFilter, State};
use crate::theme::{Palette, font};
use crate::work::{self, Family, WorkState};
use rune::{Color, Cursor, El, ScrollSpec, Tx, col, el, icon, row, text};

pub fn list(s: &State, animate_lights: bool, p: &Palette) -> El {
    rune::memo(
        "inbox-rows",
        (
            s.inventory_view_revision(),
            &s.prefs.scope,
            &s.search.text,
            s.inbox_filter,
            &s.inbox_collapsed,
            &s.selected,
            animate_lights,
            p.dark,
            // A hot-reloaded script shows without anything else changing.
            s.psycho.version(),
        ),
        || scripted(s, animate_lights, p),
    )
}

/// The inbox rows, drawn by `psycho/boxes/inbox.tsx`. In parity tests the Rust view it replaces
/// draws instead.
fn scripted(s: &State, animate_lights: bool, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return rows(s, animate_lights, p);
    }
    s.psycho.render("inbox", &super::psycho::work::model(s, animate_lights), p)
}

fn rows(s: &State, animate_lights: bool, p: &Palette) -> El {
    let families = s.inbox_families();
    let selected = s.selected.as_ref();
    let mut list = col().key("work-list").w_full().px(7.0).pb(8.0).gap(1.0).role("list").label("Work inbox");
    if !s.loaded() {
        list = list.child(empty_state("Loading work…", p));
    } else if families.is_empty() {
        let mut empty = empty_state(
            if s.inbox_filter == InboxFilter::All && s.search.text.is_empty() {
                "No work yet"
            } else {
                "No matching work"
            },
            p,
        );
        if s.inbox_filter != InboxFilter::All {
            empty = empty.child(
                super::widgets::button("clear-inbox-filter", "Show all work", false, p)
                    .on_press(|s: &mut State| s.inbox_filter = InboxFilter::All),
            );
        }
        list = list.child(empty);
    }
    let show_computer = s.prefs.scope.is_none() && s.hosts.len() > 1;
    for state in WorkState::ALL {
        let leads: Vec<_> = families.iter().filter(|f| f.state() == state).collect();
        if leads.is_empty() {
            continue;
        }
        let collapsed = s.inbox_collapsed.contains(&state);
        list = list.child(section_header(state, leads.len(), collapsed, p));
        if collapsed {
            continue;
        }
        for f in leads {
            let on = selected.is_some_and(|r| f.contains(&r.host, &r.id));
            list = list.child(lead_row(s, f, on, show_computer, animate_lights, p));
        }
    }
    col().w_full().grow(1.0).min_h(0.0).child(list.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}

fn section_header(state: WorkState, count: usize, collapsed: bool, p: &Palette) -> El {
    let tint = if state == WorkState::NeedsYou { p.warning } else { p.text_secondary };
    row()
        .key(format!("work-section-{state:?}"))
        .w_full()
        .pt(10.0)
        .pb(5.0)
        .px(4.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {count}", state.title()))
        .expanded(!collapsed)
        .on_press(move |s: &mut State| s.toggle_inbox_section(state))
        .child(icon(if collapsed { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN }, 10.0).color(p.text_tertiary))
        .child(text(state.title()).font(font::CAPTION_SEMIBOLD).color(tint))
        .child(text(count.to_string()).font(font::CAPTION2).color(p.text_tertiary))
}

fn lead_row(s: &State, f: &Family, selected: bool, show_computer: bool, animate_lights: bool, p: &Palette) -> El {
    let lead = &f.lead;
    let source = f.status_source();
    let target = BoxRef::new(&lead.host, &lead.b.id);
    let mut status = vec![work::status_label(source)];
    if source.key() != lead.key() {
        status.push(source.title().to_string());
    } else if show_computer {
        status.push(lead.computer.to_string());
    }
    let place: Vec<String> = [lead.b.repository().or_else(|| lead.b.tag("repo").map(str::to_string)), lead.b.branch()]
        .into_iter()
        .flatten()
        .collect();
    let status_color = if f.state() == WorkState::NeedsYou { p.warning } else { p.text_secondary };
    let dim = !s.host(&lead.host).is_some_and(|h| h.connection.is_connected());
    let tasks = f.task_count();
    let (pick, menu_target) = (target.clone(), target.clone());
    let mut detail = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(lead.title().to_string()).font(font::CALLOUT_MEDIUM).color(p.text).max_lines(2))
        .child(text(status.join(" · ")).font(font::CAPTION).color(status_color).truncate());
    if !place.is_empty() {
        detail = detail.child(text(place.join(" · ")).font(font::CAPTION2).color(p.text_tertiary).truncate());
    }
    if let Some(m) = source.activity.as_ref().map(|a| a.message.clone()).filter(|m| !m.is_empty()) {
        detail = detail.child(text(m).font(font::CAPTION2).color(p.text_tertiary).max_lines(2));
    }
    row()
        .key(format!("lead-{}-{}", lead.host, lead.b.id))
        .w_full()
        .pl(4.0)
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
        .label(format!("{}, {}", lead.title(), work::status_label(source)))
        .on_press(move |s: &mut State| s.open_lead(pick.clone()))
        .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
            if s.selected.as_ref() != Some(&menu_target) {
                s.select_preview(menu_target.clone());
            }
            box_menu(s, &menu_target, press, tx);
        })
        .child(status_light(source.indicator(), animate_lights, p))
        .child(detail)
        .child(if tasks > 0 {
            row()
                .gap(3.0)
                .center_y()
                .label(format!("{tasks} tasks"))
                .child(icon(&icons::BRANCH, 11.0).color(p.text_tertiary))
                .child(text(tasks.to_string()).font(font::CAPTION).color(p.text_tertiary))
        } else {
            el()
        })
}
