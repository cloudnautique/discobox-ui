//! Single and bulk lifecycle confirmations, plus the Boxes selection bar.

use super::icons;
use super::widgets::{button, confirmation, field, sheet, spinner, subject};
use crate::app::{ActivityFilter, BoxRef, SidebarMode, State};
use crate::features::boxes::{Action, ActionSheet};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, text};

pub fn bulk_bar(s: &State, p: &Palette) -> El {
    let selected = s.visible_box_selection();
    if selected.len() < 2 && s.sidebar.filter() != ActivityFilter::Archived {
        return el();
    }
    let may_purge = !selected.is_empty() && selected.iter().all(|id| s.can_box_action(id, Action::Purge));
    let ready = if !selected.is_empty() {
        Action::BULK.into_iter().filter(|a| selected.iter().all(|id| s.can_box_action(id, *a))).collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let title = format!("{} selected", selected.len());
    let actions = button("bulk-actions", "Actions…", false, p)
        .disabled(ready.is_empty())
        .opacity(if ready.is_empty() { 0.5 } else { 1.0 })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let targets = s.visible_box_selection();
            let menu = ready.iter().fold(PopupMenu::new(), |m, action| {
                m.item(PopupItem::new(action.id(), format!("{} Selected…", action.title())))
            });
            tx.popup_menu(menu, "bulk-actions", move |s: &mut State, picked, _| {
                if let Some(action) = picked.and_then(Action::parse) {
                    s.open_box_action(action, targets.clone());
                }
            });
        });
    let mut controls = row().w_full().gap(6.0).center_y().child(actions).child(el().grow(1.0));
    if s.sidebar.filter() == ActivityFilter::Archived {
        controls = controls.child(
            button("purge-selected", "Purge Selected…", false, p)
                .disabled(!may_purge)
                .opacity(if may_purge { 1.0 } else { 0.5 })
                .on_press(|s: &mut State| {
                    let selected = s.visible_box_selection();
                    s.open_box_action(Action::Purge, selected);
                }),
        );
    }
    let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    col()
        .key("box-selection-bar")
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(7.0)
        .fill(p.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(title).font(font::CALLOUT).color(p.text))
                .child(el().grow(1.0))
                .child(
                    button("select-all-boxes", "Select All", false, p)
                        .disabled(s.visible_boxes().is_empty())
                        .on_press(|s: &mut State| s.select_all_boxes()),
                ),
        )
        .child(controls)
        .child(
            text(format!("{modifier}-click or ⇧-click to select boxes. Bulk actions apply to one computer at a time."))
                .font(font::CAPTION)
                .color(p.text_secondary)
                .wrap(),
        )
}

pub fn open_purge_for_selection(s: &mut State) -> bool {
    let selected = if s.sidebar.mode() == SidebarMode::Boxes { s.visible_box_selection() } else { Vec::new() };
    let targets = if selected.is_empty() { s.selection.selected().cloned().into_iter().collect() } else { selected };
    s.open_box_action(Action::Purge, targets);
    s.action_sheet().is_some()
}

pub fn menu_targets(s: &State, target: &BoxRef) -> Vec<BoxRef> {
    if s.sidebar.mode() == SidebarMode::Boxes {
        let selected = s.visible_box_selection();
        if selected.len() > 1 && selected.contains(target) {
            return selected;
        }
    }
    vec![target.clone()]
}

pub fn menu(s: &State, target: &BoxRef, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let Some(b) = s.host(&target.host).and_then(|h| h.find(&target.id)) else { return };
    let ids = menu_targets(s, target);
    let mut menu = PopupMenu::new();
    for action in Action::ALL {
        if ids.len() > 1 {
            if (Action::BULK.contains(&action) || action == Action::Purge)
                && ids.iter().all(|id| s.can_box_action(id, action))
            {
                menu =
                    menu.item(PopupItem::new(action.id(), format!("{} {} Selected Boxes…", action.title(), ids.len())));
            }
        } else if action.available(b) {
            menu = menu.item(
                PopupItem::new(action.id(), format!("{}…", action.title())).enabled(s.can_box_action(target, action)),
            );
        }
    }
    let count = s.approvals.count_for_box(&target.host, &target.id);
    if count > 0 {
        menu = menu.separator().item(PopupItem::new("review-approvals", format!("Review approvals ({count})")));
    }
    menu = menu.separator().item(PopupItem::new("copy-id", "Copy Box ID"));
    let target = target.clone();
    tx.popup_menu(menu, at, move |s: &mut State, picked, tx| match picked {
        Some("copy-id") => tx.copy(target.id.clone()),
        Some("review-approvals") => s.open_box_approvals(target.host.clone(), target.id.clone()),
        action => {
            if let Some(action) = action.and_then(Action::parse) {
                s.open_box_action(action, ids.clone());
            }
        }
    });
}

fn copy(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CALLOUT).color(p.text_secondary).wrap()
}

fn error(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CALLOUT).color(p.danger).wrap().selectable(true)
}

fn targets(d: &ActionSheet, p: &Palette) -> El {
    if d.targets().len() == 1 {
        return subject(&d.targets()[0].title, &icons::PACKAGE, p);
    }
    let mut list = col().w_full().padding(10.0).gap(8.0);
    for target in d.targets() {
        let detail = if d.action == Action::Purge {
            target.id.id.clone()
        } else {
            format!("Pool: {}", target.pool.as_deref().unwrap_or("Not reported"))
        };
        list = list.child(
            col()
                .gap(3.0)
                .child(text(target.title.clone()).font(font::CALLOUT_MEDIUM).color(p.text).truncate())
                .child(text(detail).font(font::CAPTION).color(p.text_secondary).truncate()),
        );
    }
    el().w_full()
        .h((d.targets().len() as f32 * 43.0 + 20.0).min(220.0))
        .radius(8.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .scroll(ScrollSpec::default())
        .child(list)
}

pub fn view(s: &State, d: &ActionSheet, p: &Palette) -> El {
    let n = d.targets().len();
    let title = if n == 1 {
        format!("{} box", d.action.title())
    } else if d.action == Action::Purge {
        format!("Purge {n} archived boxes?")
    } else {
        format!("{} {n} boxes?", d.action.title())
    };
    let explanation = if d.action == Action::Purge && n > 1 {
        "Permanently delete these boxes, their workspaces, configuration, and secrets. This cannot be undone."
    } else {
        d.action.explanation()
    };
    let symbol = match d.action {
        Action::Archive | Action::Restore => &icons::ARCHIVE,
        Action::Start => &icons::PLAY,
        Action::Purge => &icons::ALERT,
        _ => &icons::PACKAGE,
    };
    let mut content = col()
        .gap(14.0)
        .child(if n == 1 { targets(d, p) } else { copy(explanation, p) })
        .child(if n == 1 { copy(explanation, p) } else { targets(d, p) });
    if matches!(d.action, Action::Purge | Action::Rename) && d.summary.is_none() {
        let label = match (d.action, n) {
            (Action::Purge, 1) => "Type DELETE to permanently delete this box",
            (Action::Purge, _) => "Type DELETE to confirm permanent deletion",
            _ => "Box name",
        };
        let placeholder = if d.action == Action::Purge { "DELETE" } else { "Box name" };
        content = content.child(
            col().gap(6.0).child(copy(label, p)).child(
                field("box-action-input", &d.input, placeholder, false, p)
                    .color(p.text)
                    .disabled(d.working())
                    .autofocus()
                    .on_edit(|s: &mut State| s.boxes.sheet_input().expect("action sheet open"))
                    .on_submit(|s: &mut State, _| s.submit_action_sheet()),
            ),
        );
    }
    if d.working() {
        let label = if n > 1 && d.action == Action::Purge {
            format!("Purging {} of {n}…", d.progress)
        } else if n > 1 {
            format!("{} of {n} requests completed", d.progress)
        } else {
            match d.action {
                Action::Start => "Starting box…",
                Action::Stop => "Stopping box…",
                Action::Restart => "Restarting box…",
                Action::Archive => "Archiving box…",
                Action::Restore => "Restoring box…",
                Action::Upgrade => "Upgrading box…",
                Action::Repair => "Repairing box…",
                Action::Purge => "Deleting box…",
                Action::Rename => "Renaming box…",
            }
            .into()
        };
        content = content.child(row().center_y().gap(8.0).child(spinner(14.0, p)).child(copy(&label, p)));
        if n > 1 && d.action != Action::Purge {
            content = content.child(copy(
                "You can close this window while requests continue. Check the boxes before submitting another action.",
                p,
            ));
        } else if n == 1 && d.started.is_some_and(|at| s.now - at >= 10.0) {
            content = content.child(copy("Still waiting for Discobox. You can close this window while the request continues. Check the box’s state before submitting it again.", p));
        }
    } else if let Some(summary) = &d.summary {
        let label = if d.action == Action::Purge {
            format!("Purged {} of {n} boxes.", summary.accepted)
        } else {
            format!("{} accepted for {} of {n} boxes.", d.action.title(), summary.accepted)
        };
        content = content.child(text(label).font(font::HEADLINE).color(p.text));
        if !summary.failures.is_empty() {
            let failures =
                summary.failures.iter().map(|(title, msg)| format!("{title}: {msg}")).collect::<Vec<_>>().join("\n");
            content = content.child(el().h(90.0).w_full().scroll(ScrollSpec::default()).child(error(&failures, p)));
            if d.action == Action::Purge {
                content = content
                    .child(copy("No failed request was retried. Refresh Archived to check the remaining boxes.", p));
            }
        }
    } else {
        if let Some(e) = &d.failure {
            content = content.child(error(e, p));
        }
        if let Some(issue) = s.action_sheet_unavailable() {
            content = content.child(copy(issue, p));
        }
    }
    let close = if d.working() {
        "Close"
    } else if d.summary.is_some() {
        "Done"
    } else {
        "Cancel"
    };
    let mut footer = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(button("box-action-cancel", close, false, p).on_press(|s: &mut State| s.boxes.close_sheet()))
        .child(el().grow(1.0));
    if d.summary.is_none() {
        let confirm = if n == 1 { d.action.title().into() } else { format!("{} {n} Boxes", d.action.title()) };
        let enabled = s.action_sheet_can_submit();
        let mut action = button("box-action-confirm", &confirm, true, p)
            .default_button()
            .disabled(!enabled)
            .opacity(if enabled { 1.0 } else { 0.5 })
            .on_press(|s: &mut State| s.submit_action_sheet());
        if d.action == Action::Purge {
            action = action.fill(p.danger).hover_fill(p.danger.alpha(0.85));
        }
        footer = footer.child(action);
    }
    sheet(
        "box-action",
        560.0,
        confirmation(&title, symbol, Some(&d.computer), content, footer, p),
        p,
        |s: &mut State| {
            if s.action_sheet().is_some_and(|d| !d.working()) {
                s.boxes.close_sheet();
            }
        },
    )
}
