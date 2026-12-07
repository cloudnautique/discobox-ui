//! The Rust Pool resources sheet that `psycho/pool/sheet.tsx` replaced: the parity oracle, built
//! only in tests.

use super::{
    icons,
    widgets::{button, confirmation, sheet, spinner},
};
use crate::app::{
    State,
    pool_resources::{Confirm, Resources},
};
use crate::model::Sandbox;
use crate::resources::{self, Health, Sort};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, text};

pub fn view(s: &State, p: &Palette) -> El {
    let r = s.pool_resources.as_ref().unwrap();
    let pool = r.snapshot.pools.iter().find(|pool| Some(&pool.id) == r.pool.as_ref());
    let current = s.pool_resources_current();
    let mut footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            button("pool-close", if r.confirm.is_some() { "Cancel" } else { "Close" }, false, p)
                .disabled(r.busy)
                .on_press(State::close_pool_resources),
        )
        .child(el().grow(1.0));
    if r.busy {
        footer = footer.child(spinner(14.0, p));
    }
    let (title, mut content) = if let Some(confirm) = &r.confirm {
        let (clear, ids) = match confirm {
            Confirm::Clear(ids) => (true, ids),
            Confirm::Stop(ids) => (false, ids),
        };
        let action = if clear && !ids.is_empty() {
            "Stop Boxes & Clear Caches"
        } else if clear {
            "Clear Caches"
        } else {
            "Stop Boxes"
        };
        footer = footer
            .child(button("pool-confirm", action, true, p).disabled(!current).on_press(State::commit_pool_action));
        let mut body = col().w_full().gap(8.0).child(note(
            if clear {
                "Every running box on this pool will stop, including boxes started by another client while this window is open."
            } else {
                "Stop the selected demo boxes."
            },
            p,
        ));
        for b in s.resource_boxes().into_iter().filter(|b| ids.contains(&b.id)) {
            body = body.child(label(b.title(), p));
        }
        if clear {
            body = body
                .child(note("Removes shared package and tool caches, Docker build caches, proxy downloads, and images pushed to the pool registry. Pushed images must be pushed again.", p))
                .child(label("Workspaces, source files, configuration, and secrets are kept. Boxes are not restarted automatically.", p));
        }
        (if clear { "Clear pool caches?" } else { "Stop selected boxes?" }, body)
    } else {
        footer = footer.child(
            button("pool-reload", "Refresh", false, p)
                .disabled(r.busy || !current)
                .on_press(State::read_pool_resources),
        );
        ("Pool resources", inventory(s, r, p))
    };
    if let Some(message) = &r.notice {
        content = col().w_full().gap(8.0).child(note(message, p)).child(content);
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
    let subtitle = if r.confirm.is_some()
        && let Some(pool) = pool
    {
        format!("{} · {}", r.name, pool.label())
    } else {
        r.name.clone()
    };
    let content = el()
        .w_full()
        .max_h(if r.confirm.is_some() { 260.0 } else { 410.0 })
        .scroll(ScrollSpec::default())
        .child(content);
    sheet(
        "pool-resources",
        760.0,
        confirmation(title, &icons::MONITOR, Some(&subtitle), content, footer, p),
        p,
        State::close_pool_resources,
    )
}

fn inventory(s: &State, r: &Resources, p: &Palette) -> El {
    let mut body = col().w_full().gap(11.0);
    let Some(pool) = r.snapshot.pools.iter().find(|pool| Some(&pool.id) == r.pool.as_ref()) else {
        return body.child(note(if r.busy { "Reading stored pool reports…" } else { "No pools reported." }, p));
    };
    let current = s.pool_resources_current() && !r.busy;
    let mut top = row()
        .gap(8.0)
        .center_y()
        .child(button("select-pool", &format!("Pool · {}…", pool.label()), false, p).disabled(!current).on_press_tx(
            |s: &mut State, tx: &mut Tx| {
                let r = s.pool_resources.as_ref().unwrap();
                let mut menu = PopupMenu::new();
                for pool in &r.snapshot.pools {
                    menu = menu
                        .item(PopupItem::new(pool.id.clone(), pool.label()).checked(r.pool.as_ref() == Some(&pool.id)));
                }
                tx.popup_menu(menu, "select-pool", |s: &mut State, pick, _| {
                    if let Some(id) = pick {
                        s.choose_resource_pool(id.to_string());
                    }
                });
            },
        ))
        .child(
            button("pool-network", "Network & Trust…", false, p).disabled(!current).on_press(State::read_pool_network),
        )
        .child(el().grow(1.0))
        .child(button("pool-sort", &format!("Sort by {}…", r.sort.name()), false, p).on_press_tx(
            |s: &mut State, tx: &mut Tx| {
                let mut menu = PopupMenu::new();
                for sort in Sort::OPTIONS {
                    menu = menu.item(
                        PopupItem::new(sort.name(), sort.name())
                            .checked(s.pool_resources.as_ref().unwrap().sort == sort),
                    );
                }
                tx.popup_menu(menu, "pool-sort", |s: &mut State, pick, _| {
                    if let Some(sort) = Sort::OPTIONS.into_iter().find(|sort| Some(sort.name()) == pick) {
                        s.pool_resources.as_mut().unwrap().sort = sort;
                    }
                });
            },
        ));
    if let Some(platform) = &pool.platform {
        top = top.child(note(platform, p));
    }
    let boxes = s.resource_boxes();
    let (health, messages) = pool.health(resources::epoch(), r.error.is_some(), r.invalidated.get(&pool.id).copied());
    let (health_name, tint) = match health {
        Health::Unknown => ("Unknown", p.text_secondary),
        Health::Healthy => ("Healthy", p.success),
        Health::Stale => ("Stale", p.warning),
        Health::Warning => ("Warning", p.warning),
        Health::Blocked => ("Blocked", p.danger),
    };
    body = body
        .child(top)
        .child(
            col()
                .gap(4.0)
                .child(text(health_name).font(font::CALLOUT_SEMIBOLD).color(tint))
                .child(note(&messages.join(" "), p)),
        )
        .child(
            row()
                .gap(8.0)
                .child(metric(
                    "CPU",
                    resources::cpu(pool.total(Sort::Cpu, &boxes)),
                    resources::cpu(pool.cpu_capacity()),
                    p,
                ))
                .child(metric(
                    "Memory",
                    resources::bytes(pool.total(Sort::Memory, &boxes)),
                    resources::bytes(pool.memory_capacity()),
                    p,
                ))
                .child(metric(
                    "Data disk available",
                    resources::bytes(pool.disk_free()),
                    resources::bytes(pool.disk_capacity()),
                    p,
                )),
        );
    let walk = &pool.resources["storage"]["walk"];
    if !walk.is_null() {
        body = body.child(note(
            &format!(
                "Workspace data {}  ·  Cache {}  ·  Build storage {}",
                resources::bytes(resources::number(&walk["dataBytes"])),
                resources::bytes(resources::number(&walk["cacheBytes"])),
                resources::bytes(resources::number(&walk["buildBytes"]))
            ),
            p,
        ));
        if let Some(age) = walk["observedAt"].as_str().and_then(resources::report_age) {
            body = body.child(note(
                &format!("Storage breakdown measured {age} ago; updates less often than CPU and memory."),
                p,
            ));
        }
    }
    body = body.child(note(resources::CACHE_NOTE, p)).child(label("Boxes in this pool", p));
    if boxes.is_empty() {
        body = body.child(note("No boxes in this pool.", p));
    } else {
        body = body.child(
            row()
                .gap(8.0)
                .px(10.0)
                .child(label("Box", p).grow(1.0))
                .child(note("Lead", p).w(166.0))
                .child(note("CPU", p).w(85.0))
                .child(note("Memory", p).w(85.0))
                .child(note("Disk", p).w(85.0)),
        );
        for b in &boxes {
            body = body.child(box_row(b, r.lead_title(b), r.selected.contains(&b.id), p));
        }
    }
    let unplaced = s.unplaced_resource_boxes();
    if unplaced > 0 {
        body = body.child(note(&format!("{unplaced} boxes have no reported pool."), p));
    }
    if r.demo {
        body = body.child(
            row()
                .gap(8.0)
                .child(
                    button("pool-stop", "Stop Selected…", false, p)
                        .disabled(!current || !boxes.iter().any(|b| b.is_running() && r.selected.contains(&b.id)))
                        .on_press(|s: &mut State| s.review_pool_action(false)),
                )
                .child(
                    button("pool-clear", "Clear Caches…", false, p)
                        .disabled(!current)
                        .on_press(|s: &mut State| s.review_pool_action(true)),
                ),
        );
    }
    body
}

fn box_row(b: &Sandbox, lead: Option<&str>, selected: bool, p: &Palette) -> El {
    let id = b.id.clone();
    let mut body = col()
        .gap(6.0)
        .padding(10.0)
        .fill(if selected { p.selection } else { p.chrome })
        .radius(6.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(label(b.title(), p).truncate().grow(1.0))
                .child(
                    text(lead.unwrap_or("—").to_owned())
                        .font(font::CAPTION)
                        .color(p.text_secondary)
                        .truncate()
                        .w(166.0),
                )
                .child(note(&Sort::Cpu.shown(b), p).w(85.0))
                .child(note(&Sort::Memory.shown(b), p).w(85.0))
                .child(note(&Sort::Disk.shown(b), p).w(85.0)),
        )
        .key(format!("pool-box-{id}"))
        .role("checkbox")
        .checked(selected)
        .label(lead.map_or_else(|| b.title().to_owned(), |lead| format!("{}, lead {}", b.title(), lead)))
        .focusable(b.is_running())
        .disabled(!b.is_running())
        .on_press(move |s: &mut State| s.toggle_resource_box(id.clone()));
    if selected && let Some(report) = &b.runtime.resources {
        if let Some(age) = report["observedAt"].as_str().and_then(resources::report_age) {
            body = body.child(note(&format!("CPU and memory measured {age} ago"), p));
        }
        body = body.child(note(
            &format!(
                "Sources {}  ·  Workspace data {}  ·  Resident memory {}",
                resources::bytes(resources::number(&report["storage"]["sourcesBytes"])),
                resources::bytes(resources::number(&report["storage"]["dataBytes"])),
                resources::bytes(resources::number(&report["memory"]["residentBytes"]))
            ),
            p,
        ));
        if let Some(processes) = report["processes"].as_array() {
            for process in processes {
                if let Some(name) = process["name"].as_str().or(process["command"].as_str()) {
                    body = body.child(status_line(
                        name,
                        &format!(
                            "{}  ·  {}",
                            resources::cpu(resources::number(&process["vcpus"])),
                            resources::bytes(resources::number(&process["residentBytes"]))
                        ),
                        p,
                    ));
                }
            }
        }
    }
    body
}

fn metric(title: &str, value: String, capacity: String, p: &Palette) -> El {
    col()
        .grow(1.0)
        .padding(12.0)
        .gap(3.0)
        .fill(p.chrome)
        .radius(6.0)
        .border(1.0, p.border)
        .child(note(title, p))
        .child(text(value).font(font::TITLE2).color(p.text))
        .child(note(&if capacity == "—" { "Capacity unavailable".into() } else { format!("of {capacity}") }, p))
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
