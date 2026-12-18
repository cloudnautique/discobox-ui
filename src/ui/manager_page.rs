//! A manager's page (Act 6, §2): its chat or its reports, with the pane beside them. Summary
//! sits at a fixed width; the manager and a task sit behind a divider whose share is remembered
//! per kind. Where there is little room the pane covers the chat instead.

use super::psycho::pane::{self, CHAT_MIN, COVERS, PANE_MIN, SUMMARY, WIDTH};
use super::widgets::hairline_v;
use crate::app::{BoxRef, Host, State};
use crate::features::shell::{ManagerPaneTab, ManagerTab, PaneShows};
use crate::features::task_rail::Pane;
use crate::model::Sandbox;
use crate::theme::Palette;
use rune::{El, col, row};

/// What a selected manager shows under its header. `width` is the room beside the sidebar.
pub(super) fn body(s: &State, h: &Host, b: &Sandbox, width: f32, animate: bool, p: &Palette) -> El {
    let main = match s.manager_tab() {
        ManagerTab::Chat => chat(s, h, b, animate, p),
        ManagerTab::Reports => reports(s, h, b, animate, p),
    };
    let Some(shows) = s.pane_shows() else { return main };
    let covers = width < COVERS;
    let pane = pane_view(s, h, b, shows, covers, animate, p);
    if covers {
        return pane;
    }
    match shows {
        PaneShows::Summary => row()
            .key("manager-body")
            .grow(1.0)
            .w_full()
            .min_h(0.0)
            .child(col().key("manager-main").grow(1.0).min_w(0.0).h_full().child(main))
            .child(hairline_v(p).key("manager-pane-line"))
            .child(col().key("manager-pane").w(SUMMARY).h_full().child(pane)),
        PaneShows::Manager(_) | PaneShows::Task => {
            let key = if shows == PaneShows::Task { "manager-pane.task" } else { "manager-pane.manager" };
            let preferred = (1.0 - WIDTH / width.max(1.0)).clamp(0.05, 0.95);
            super::shells::split_at(
                s,
                key.to_owned(),
                rune_kit::SplitAxis::Horizontal,
                [CHAT_MIN, PANE_MIN],
                preferred,
                main,
                pane,
                p,
            )
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
        }
    }
}

/// The pane: the script's frame around what Rust draws (a terminal, files, a task's tab).
fn pane_view(s: &State, h: &Host, b: &Sandbox, shows: PaneShows, covers: bool, animate: bool, p: &Palette) -> El {
    let model = pane::model(s, h, b, shows, covers, animate);
    let slot = match shows {
        PaneShows::Summary | PaneShows::Manager(ManagerPaneTab::Services | ManagerPaneTab::Details) => None,
        PaneShows::Manager(ManagerPaneTab::Terminal) => {
            Some(super::audit_tools::companion(s, super::shells::panes(s, b, p), p))
        }
        PaneShows::Manager(ManagerPaneTab::Files) => Some(super::files::pane(s, p)),
        PaneShows::Task => s.active_task().map(|task| super::task_rail::content(s, task, animate, p)),
    };
    let view = match slot {
        Some(body) => {
            let body = col().key("pane-body").w_full().grow(1.0).min_h(0.0).child(body);
            super::psycho::with_slots(vec![("pane-body".to_owned(), body)], || {
                s.psycho.render("managerPane", &model, p)
            })
        }
        None => s.psycho.render("managerPane", &model, p),
    };
    col().key("pane").w_full().h_full().min_w(0.0).min_h(0.0).fill(p.surface).child(view)
}

/// A task's Activity in the pane: what it did, in one column.
pub(super) fn task_activity(s: &State, task: &Pane, animate: bool, p: &Palette) -> El {
    let target = task.target();
    let (Some(h), Some(t)) = (s.host(&target.host), s.find_box(target)) else { return rune::el() };
    let model = super::psycho::activity::model(s, h, t, animate);
    s.psycho.render("paneActivity", &model, p)
}

/// The chat: the thread, kept to its newest line, over where the message box will go.
fn chat(s: &State, h: &Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    let target = BoxRef::new(h.id(), &b.id);
    rune::memo(
        // The root's own key: a memo's key replaces its root's.
        "chat-page",
        (
            s.inventory_view_revision(),
            &s.selection.selected(),
            animate,
            p.dark,
            s.psycho.version(),
            s.chat_conversation(&target).map(|c| c.revision()),
            s.manager_files(&target).map(|f| f.revision),
            s.pane_shows(),
            // Its times are relative to now: redrawn when a minute passes.
            crate::features::usage::unix_now() / 60,
        ),
        || {
            let model = super::psycho::chat::model(s, h, b, animate);
            let opened = s.chat_conversation(&target).and_then(|c| c.opened());
            let slots = super::psycho::chat::reply_slots(&model, p);
            let thread = super::psycho::with_slots(slots, || s.psycho.render("chat", &model, p));
            col()
                .key("chat-page")
                .grow(1.0)
                .w_full()
                .h_full()
                .min_h(0.0)
                .child(
                    col()
                        .key("chat-scroll")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(rune::ScrollSpec::stick_bottom())
                        // Opening a fold or showing more of it grows the thread while it follows
                        // its newest line: stop following before the fold's own line goes above.
                        .stick_bottom_stop_at(opened.map(|k| format!("chat-toggle-{k}")).unwrap_or_default(), 0.0)
                        .child(thread),
                )
                .child(s.psycho.render("chatFooter", &model, p))
        },
    )
}

/// Reports: the list and the one open, its Markdown drawn by Rust.
fn reports(s: &State, h: &Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    rune::memo(
        "manager-page",
        (
            s.inventory_view_revision(),
            &s.selection.selected(),
            animate,
            p.dark,
            s.psycho.version(),
            s.manager_files(&BoxRef::new(h.id(), &b.id)).map(|f| f.revision),
            // Its times are relative to now: redrawn when a minute passes.
            crate::features::usage::unix_now() / 60,
        ),
        || {
            let model = super::psycho::managers::page(s, h, b, animate);
            let slots = model
                .report
                .iter()
                .filter(|r| r.error.is_none())
                .map(|r| ("manager-report".to_owned(), super::file_preview::markdown_body(&r.text, p)))
                .collect();
            super::psycho::with_slots(slots, || s.psycho.render("managerPage", &model, p))
        },
    )
}
