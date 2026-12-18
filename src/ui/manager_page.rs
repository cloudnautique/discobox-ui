//! A manager's page (Act 6, §2): its chat or its reports, with the pane beside them. Summary
//! sits at a fixed width; the manager and a task sit behind a divider whose share is remembered
//! per kind. Where there is little room the pane covers the chat instead.

use super::psycho::pane::{self, CHAT_MIN, COVERS, PANE_MIN, SUMMARY, WIDTH};
use super::widgets::hairline_v;
use crate::app::{BoxRef, Host, State};
use crate::features::shell::{ManagerPaneTab, ManagerTab, PaneShows};
use crate::features::task_rail::Pane;
use crate::model::Sandbox;
use crate::theme::{Palette, font};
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

/// The chat: the thread, kept to its newest line, over the message box.
fn chat(s: &State, h: &Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    let target = BoxRef::new(h.id(), &b.id);
    let opened = s.chat_conversation(&target).and_then(|c| c.opened()).map(|k| format!("chat-toggle-{k}"));
    let thread = rune::memo(
        // Its root carries the memo's key, so the memo renames nothing.
        "manager-chat",
        (
            s.inventory_view_revision(),
            &s.selection.selected(),
            animate,
            p.dark,
            s.psycho.version(),
            s.chat_conversation(&target).map(|c| c.revision()),
            s.chat_outbox(&target).map(|o| o.revision),
            s.manager_files(&target).map(|f| f.revision),
            s.pane_shows(),
            // Its times are relative to now: redrawn when a minute passes.
            crate::features::usage::unix_now() / 60,
        ),
        || {
            let model = super::psycho::chat::model(s, h, b, animate);
            let slots = super::psycho::chat::reply_slots(&model, p);
            let thread = super::psycho::with_slots(slots, || s.psycho.render("chat", &model, p));
            col().key("manager-chat").w_full().child(thread)
        },
    );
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
                // Opening a fold or showing more of it grows the thread while it follows its
                // newest line: stop following before the fold's own line goes above.
                .stick_bottom_stop_at(opened.unwrap_or_default(), 0.0)
                .child(thread),
        )
        .child(composer(s, h, b, animate, p))
}

/// The message box: the script's frame (`chatComposer`) around Rust's text field. Enter sends,
/// Shift+Enter adds a line.
fn composer(s: &State, h: &Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    let target = BoxRef::new(h.id(), &b.id);
    let outbox = s.chat_outbox(&target);
    let handling = s.chat_conversation(&target).and_then(|c| crate::features::chat::fold::handling(c.turns()));
    rune::memo(
        "manager-composer",
        (
            s.inventory_view_revision(),
            &s.selection.selected(),
            animate,
            p.dark,
            s.psycho.version(),
            outbox.map(|o| (o.revision, o.draft.text.as_str())),
            s.chat_composer(h, b),
            s.chat_open_task(&target),
            &handling,
        ),
        || {
            let model = super::psycho::composer::model(s, h, b, handling.clone(), animate);
            let sends = s.chat_composer(h, b).sends();
            let empty = rune::TextEdit::default();
            let draft = outbox.map_or(&empty, |o| &o.draft);
            let hint = if matches!(model.state, super::psycho::composer::ComposerState::Stopped {}) {
                "Start it to send a message".to_owned()
            } else {
                format!("Message {}", model.name)
            };
            let (edit, submit) = (target.clone(), target.clone());
            let field = rune::text_input(draft, font::BODY)
                .key("chat-input")
                .w_full()
                .wrap_anywhere()
                .placeholder(&hint, p.text_tertiary)
                .label(format!("Message {}", model.name))
                .color(p.text)
                .disabled(!sends)
                .reveal_caret_on_focus(true)
                .on_edit(move |s: &mut State| s.chat_draft_mut(&edit))
                .on_submit(move |s: &mut State, _| s.send_chat(&submit));
            let field = rune::auto_grow(field, 1, 8).key("chat-input-scroll");
            let frame = super::psycho::with_slots(vec![("chat-input".to_owned(), field)], || {
                s.psycho.render("chatComposer", &model, p)
            });
            // Its root carries the memo's key, so the memo renames nothing.
            col().key("manager-composer").w_full().child(frame)
        },
    )
}

/// Reports: the list and the one open, its Markdown drawn by Rust.
fn reports(s: &State, h: &Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    rune::memo(
        // The view's root key: a memo's key replaces its root's.
        "js:ui:managerPage",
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
