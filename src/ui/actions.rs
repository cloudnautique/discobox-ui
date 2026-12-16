//! Lifecycle confirmations for one box or several, and a box's context menu.

use super::icons;
use super::widgets::{button, confirmation, field, sheet, spinner, subject};
use crate::app::{BoxRef, State};
use crate::features::boxes::{Action, ActionSheet};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row, text};

pub fn open_purge_for_selection(s: &mut State) -> bool {
    // The picks when every one can be purged. Sidebar rows are never archived boxes, so today that
    // doesn't happen, and Delete asks about the open box, as it did before the picks (t3).
    let picked = s.visible_box_selection();
    let purgeable = !picked.is_empty() && picked.iter().all(|t| s.can_box_action(t, Action::Purge));
    let targets = if purgeable { picked } else { s.selection.selected().cloned().into_iter().collect() };
    s.open_box_action(Action::Purge, targets);
    s.action_sheet().is_some()
}

/// What a sidebar row's menu acts on: the picked boxes when its row is one of two or more, else
/// its box. Only a row's menu passes the picks; every other box menu acts on its own box (t2).
pub fn menu_targets(s: &State, target: &BoxRef) -> Vec<BoxRef> {
    let selected = s.visible_box_selection();
    if selected.len() > 1 && selected.contains(target) {
        return selected;
    }
    vec![target.clone()]
}

/// A box's menu over `ids`: the box alone, or the picks it is one of (`menu_targets`).
pub fn menu(s: &State, target: &BoxRef, ids: Vec<BoxRef>, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let Some(b) = s.host(&target.host).and_then(|h| h.find(&target.id)) else { return };
    let mut menu = PopupMenu::new();
    for action in Action::ALL {
        if ids.len() > 1 {
            if (Action::BULK.contains(&action) || action == Action::Purge)
                && ids.iter().all(|id| s.can_box_action(id, action))
            {
                menu =
                    menu.item(PopupItem::new(action.id(), format!("{} {} Selected Tasks…", action.title(), ids.len())));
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
    menu =
        menu.separator().submenu_enabled("Open in Editor", super::editor::items(s, target), s.can_open_editor(target));
    // Audit and Tools act on the open box, so only its menu has them.
    if s.selection.selected() == Some(target) {
        menu = super::audit_tools::items(menu);
    }
    menu = menu.separator().item(PopupItem::new("copy-id", "Copy Box ID"));
    let target = target.clone();
    tx.popup_menu(menu, at, move |s: &mut State, picked, tx| match picked {
        Some("copy-id") => tx.copy(target.id.clone()),
        Some("review-approvals") => s.open_box_approvals(target.host.clone(), target.id.clone()),
        Some(id @ ("audit" | "tools")) => super::audit_tools::pick(s, &target, id, tx),
        Some(id) if super::editor::pick(s, &target, id, tx) => {}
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
        format!("{} task", d.action.title())
    } else if d.action == Action::Purge {
        format!("Purge {n} archived tasks?")
    } else {
        format!("{} {n} tasks?", d.action.title())
    };
    let explanation = if d.action == Action::Purge && n > 1 {
        "Permanently delete these tasks, their workspaces, configuration, and secrets. This cannot be undone."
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
            (Action::Purge, 1) => "Type DELETE to permanently delete this task",
            (Action::Purge, _) => "Type DELETE to confirm permanent deletion",
            _ => "Task name",
        };
        let placeholder = if d.action == Action::Purge { "DELETE" } else { "Task name" };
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
                Action::Start => "Starting task…",
                Action::Stop => "Stopping task…",
                Action::Restart => "Restarting task…",
                Action::Archive => "Archiving task…",
                Action::Restore => "Restoring task…",
                Action::Upgrade => "Upgrading task…",
                Action::Repair => "Repairing task…",
                Action::Purge => "Deleting task…",
                Action::Rename => "Renaming task…",
            }
            .into()
        };
        content = content.child(row().center_y().gap(8.0).child(spinner(14.0, p)).child(copy(&label, p)));
        if n > 1 && d.action != Action::Purge {
            content = content.child(copy(
                "You can close this window while requests continue. Check the tasks before submitting another action.",
                p,
            ));
        } else if n == 1 && d.started.is_some_and(|at| s.now - at >= 10.0) {
            content = content.child(copy("Still waiting for Discobox. You can close this window while the request continues. Check the task’s state before submitting it again.", p));
        }
    } else if let Some(summary) = &d.summary {
        let label = if d.action == Action::Purge {
            format!("Purged {} of {n} tasks.", summary.accepted)
        } else {
            format!("{} accepted for {} of {n} tasks.", d.action.title(), summary.accepted)
        };
        content = content.child(text(label).font(font::HEADLINE).color(p.text));
        if !summary.failures.is_empty() {
            let failures =
                summary.failures.iter().map(|(title, msg)| format!("{title}: {msg}")).collect::<Vec<_>>().join("\n");
            content = content.child(el().h(90.0).w_full().scroll(ScrollSpec::default()).child(error(&failures, p)));
            if d.action == Action::Purge {
                content = content
                    .child(copy("No failed request was retried. Refresh Archived to check the remaining tasks.", p));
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
        let confirm = if n == 1 { d.action.title().into() } else { format!("{} {n} Tasks", d.action.title()) };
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
