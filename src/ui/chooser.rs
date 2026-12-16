//! The box chooser (UX-SPEC §2.4): ⌘K or the leader's `d`.

use super::icons;
use super::widgets::{keycap, menu_button, sheet, status_light};
use crate::app::{BoxRef, State};
use crate::theme::{Palette, font};
use rune::{Cursor, El, Key, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text, text_input};

pub fn chooser(s: &State, animate_lights: bool, p: &Palette) -> El {
    if !s.chooser.is_open() {
        return el();
    }
    let rows = s.chooser_rows();

    let shortcut = s.shortcuts.chord(crate::keys::AppAction::SwitchBox).map(|_| {
        crate::keys::display(
            s.shortcuts.0.get(&crate::keys::AppAction::SwitchBox).map(String::as_str).unwrap_or_default(),
        )
    });
    let mut header = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(icon(&icons::LAYERS, 16.0).color(p.accent))
        .child(text("Switch task").font(font::HEADLINE).color(p.text))
        .child(el().grow(1.0));
    if let Some(k) = shortcut.filter(|k| !k.is_empty()) {
        header = header.child(keycap(&k, p));
    }

    let search = row()
        .w_full()
        .padding(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .fill(p.canvas)
        .border(1.0, p.accent.alpha(0.7))
        .child(icon(&icons::SEARCH, 14.0).color(p.text_secondary))
        .child(
            text_input(s.chooser.query().expect("chooser open"), font::BODY)
                .single_line()
                .key("chooser-search")
                .color(p.text)
                .placeholder("Find a task, harness, or repository", p.text_tertiary)
                .caret(p.accent, p.accent.alpha(0.3))
                .grow(1.0)
                .autofocus()
                .label("Find a task, harness, or repository")
                .on_edit(|s: &mut State| s.chooser.query_mut())
                .on_submit(|s: &mut State, _| s.chooser_choose())
                .on_input_key(|s: &mut State, ev: &rune::KeyEvent, _: &mut Tx| match ev.key {
                    Key::Up => {
                        s.chooser_move(-1);
                        true
                    }
                    Key::Down => {
                        s.chooser_move(1);
                        true
                    }
                    _ => false,
                }),
        );

    let scope_title =
        s.chooser.scope().and_then(|id| s.host(id)).map(|h| h.name().to_owned()).unwrap_or("All computers".into());
    let scope = s.chooser.scope().map(str::to_owned);
    let connected: Vec<(String, String)> = s
        .hosts
        .iter()
        .filter(|h| h.connection().is_connected())
        .map(|h| (h.id().to_owned(), h.name().to_owned()))
        .collect();
    let scope_menu =
        menu_button("chooser-scope", &scope_title, p).w(200.0).on_press(move |_: &mut State, tx: &mut Tx| {
            let mut menu = PopupMenu::new().item(PopupItem::new("", "All computers").checked(scope.is_none()));
            for (id, name) in &connected {
                menu = menu.item(PopupItem::new(id.clone(), name.clone()).checked(scope.as_deref() == Some(id)));
            }
            tx.popup_menu(menu, "chooser-scope", |s: &mut State, picked, _| {
                if let Some(id) = picked {
                    s.chooser.set_scope(if id.is_empty() { None } else { Some(id.to_string()) });
                }
                s.sync_chooser_selection();
            });
        });
    let n = rows.len();
    let meta = row().w_full().center_y().child(scope_menu).child(el().grow(1.0)).child(
        text(format!("{n} {}", if n == 1 { "task" } else { "tasks" })).font(font::CAPTION).color(p.text_secondary),
    );

    let top = col().w_full().padding(20.0).gap(16.0).child(header).child(search).child(meta);

    let selected = s
        .chooser
        .highlight()
        .cloned()
        .or_else(|| rows.first().map(|r| BoxRef { host: r.host.id().to_owned(), id: r.b.id.clone() }));
    let mut list = col().w_full().px(10.0).pb(12.0).gap(4.0);
    let mut i = 0;
    while i < rows.len() {
        let (group, rank) = (rows[i].group.clone(), rows[i].rank);
        let count = rows[i..].iter().take_while(|r| r.group == group && r.rank == rank).count();
        list = list.child(
            row()
                .px(10.0)
                .pt(14.0)
                .pb(4.0)
                .gap(6.0)
                .child(text(group.to_uppercase()).font(font::CAPTION_SEMIBOLD).color(if rank == 0 {
                    p.warning
                } else {
                    p.text_secondary
                }))
                .child(text(count.to_string()).font(font::CAPTION).color(if rank == 0 {
                    p.warning
                } else {
                    p.text_secondary
                })),
        );
        for r in &rows[i..i + count] {
            let target = BoxRef { host: r.host.id().to_owned(), id: r.b.id.clone() };
            let on = selected.as_ref() == Some(&target);
            let harness = r.b.harness_name().filter(|h| h != &r.b.display_name);
            let metadata: Vec<String> =
                [harness, r.b.repository(), r.b.branch()].into_iter().flatten().filter(|v| !v.is_empty()).collect();
            let mut details = col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(text(r.b.title().to_string()).font(font::CALLOUT_SEMIBOLD).color(p.text).truncate());
            if !metadata.is_empty() {
                details =
                    details.child(text(metadata.join(" · ")).font(font::CAPTION2).color(p.text_secondary).truncate());
            }
            let pick = target.clone();
            let mut item =
                row()
                    .key(format!("chooser-{}-{}", r.host.id(), r.b.id))
                    .w_full()
                    .min_h(56.0)
                    .px(12.0)
                    .gap(10.0)
                    .center_y()
                    .radius(7.0)
                    .cursor(Cursor::Pointer)
                    .role("option")
                    .checked(on)
                    .label(r.b.title().to_string())
                    .on_press(move |s: &mut State| s.chooser_pick(pick.clone()))
                    .child(status_light(s.box_indicator(r.host, r.b), animate_lights, p))
                    .child(details)
                    .children(super::maintenance::indicators(r.b, p))
                    .child(
                        el().max_w(125.0).px(6.0).py(4.0).radius(4.0).fill(p.chrome).child(
                            text(r.host.name().to_owned()).font(font::CAPTION2).color(p.text_secondary).truncate(),
                        ),
                    )
                    .child(el().w(14.0).child(text("↵").font(font::CAPTION).color(p.accent).opacity(if on {
                        1.0
                    } else {
                        0.0
                    })));
            item = if on { item.fill(p.selection).border(0.5, p.accent.alpha(0.45)) } else { item.hover_fill(p.hover) };
            list = list.child(item);
        }
        i += count;
    }
    let body = if rows.is_empty() {
        col()
            .w_full()
            .grow(1.0)
            .center()
            .gap(6.0)
            .child(icon(&icons::SEARCH, 22.0).color(p.text_tertiary))
            .child(text("No matching tasks").font(font::HEADLINE).color(p.text))
            .child(
                text("Try another name, harness, repository, or computer.").font(font::CAPTION).color(p.text_secondary),
            )
    } else {
        el().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list)
    };

    let stopped = rows
        .iter()
        .find(|r| selected.as_ref().is_some_and(|t| t.host == r.host.id() && t.id == r.b.id))
        .is_some_and(|r| r.b.lifecycle() == crate::model::Lifecycle::Stopped);
    let footer = row()
        .w_full()
        .px(20.0)
        .py(10.0)
        .gap(6.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(keycap("↑", p))
        .child(keycap("↓", p))
        .child(text("Navigate").font(font::CAPTION2).color(p.text_secondary).pr(12.0))
        .child(keycap("↵", p))
        .child(text(if stopped { "Open…" } else { "Open" }).font(font::CAPTION2).color(p.text_secondary).pr(12.0))
        .child(keycap("esc", p))
        .child(text("Close").font(font::CAPTION2).color(p.text_secondary));

    let content =
        col().w_full().h(580.0).child(top).child(el().w_full().h(1.0).fill(p.border)).child(body).child(footer);
    sheet("chooser", 560.0, content, p, |s: &mut State| s.close_chooser())
}
