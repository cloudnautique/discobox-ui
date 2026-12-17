//! The Tasks page (Act 6, board 32; SPEC §2 and §8): what it lists and in what order, what its
//! rows and links open, its archived section, and what it says.

use super::*;
use crate::features::shell::Page;
use crate::ui::psycho::boxes::BoxKey;
use crate::ui::psycho::taskboard::{self, TaskboardAction, TaskboardModel};
use serde_json::{Value, json};

/// The demo, with its inventory replaced by `boxes` (never read again: no ticks after).
fn with(boxes: Vec<Value>) -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    connect_demo(&mut s, 4);
    s.jobs.set_inline(false);
    *s.edit_host_inventory("demo").expect("the demo").boxes_mut() =
        boxes.into_iter().map(|b| serde_json::from_value(b).expect("a box")).collect();
    s
}

/// A box: `parent` started it; `state` is `running`, `stopped` or `archived`.
fn b(id: &str, parent: Option<&str>, state: &str) -> Value {
    let runtime = match state {
        "running" => json!({"state":"ready","runtimeState":"running"}),
        "archived" => json!({"state":"archived","displayState":"archived"}),
        _ => json!({"state":"ready","runtimeState":"stopped"}),
    };
    let mut v = json!({"id":id,"projectId":"demo","displayName":id,"runtime":runtime,"meta":{"tags":{}}});
    if let Some(p) = parent {
        v["parentSandboxId"] = json!(p);
    }
    v
}

fn manager(id: &str, state: &str) -> Value {
    let mut v = b(id, None, state);
    v["meta"]["tags"] = json!({"manager":""});
    v
}

/// Each group's manager (`-` without one) and its tasks, with their depth.
fn groups(m: &TaskboardModel) -> Vec<(String, Vec<(String, u32)>)> {
    m.groups
        .iter()
        .map(|g| {
            let name = g.manager.as_ref().map_or_else(|| "-".to_owned(), |m| m.item.name.clone());
            (name, g.tasks.iter().map(|t| (t.item.name.clone(), t.depth)).collect())
        })
        .collect()
}

fn names(list: &[(&str, u32)]) -> Vec<(String, u32)> {
    list.iter().map(|(n, d)| ((*n).to_owned(), *d)).collect()
}

fn key(id: &str) -> BoxKey {
    BoxKey { host: "demo".into(), id: id.into() }
}

fn act(s: &mut State, action: TaskboardAction) {
    crate::ui::psycho::apply(s, Action::Taskboard { action }, None);
}

/// SPEC §8: two managers with 3 tasks each and 3 tasks without one is 9, in three groups; a
/// manager is never one of them, even an archived one.
#[test]
fn two_managers_and_three_of_your_own_are_nine_tasks_in_three_groups() {
    let s = with(vec![
        manager("tf", "running"),
        manager("web", "running"),
        manager("old", "archived"),
        b("tf-1", Some("tf"), "running"),
        b("tf-2", Some("tf"), "stopped"),
        b("tf-3", Some("tf"), "running"),
        b("web-1", Some("web"), "stopped"),
        b("web-2", Some("web"), "stopped"),
        b("web-3", Some("web"), "stopped"),
        b("own-1", None, "running"),
        b("own-2", None, "stopped"),
        b("own-3", None, "stopped"),
        b("gone", None, "archived"),
    ]);
    let m = taskboard::model(&s, false);
    assert_eq!((m.total, m.running, m.waiting), (9, 3, 0));
    assert_eq!(m.sentence, "9 tasks. 3 are running.");
    let got = groups(&m);
    assert_eq!(got.len(), 3);
    // Groups: running before the rest, by name; *Tasks without a manager* last.
    assert_eq!(got.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["tf", "web", "-"]);
    assert_eq!(got[0].1, names(&[("tf-1", 0), ("tf-3", 0), ("tf-2", 0)]), "running first, then by name");
    assert!(got.iter().flat_map(|(_, t)| t).all(|(n, _)| !["tf", "web", "old"].contains(&n.as_str())));
    let archived: Vec<&str> = m.archived.rows.iter().map(|r| r.item.name.as_str()).collect();
    assert_eq!(archived.len(), 2, "the archived manager can still be restored or purged here: {archived:?}");
}

/// A task another task started sits under the same manager, below its parent; one whose manager
/// is gone (archived) is among *Tasks without a manager*.
#[test]
fn a_task_sits_below_the_task_that_started_it_and_an_orphan_has_no_manager() {
    let s = with(vec![
        manager("tf", "running"),
        manager("gone", "archived"),
        b("bisect", Some("tf"), "running"),
        b("rerun", Some("bisect"), "stopped"),
        b("again", Some("rerun"), "running"),
        b("alpha", Some("tf"), "stopped"),
        b("orphan", Some("gone"), "running"),
    ]);
    let m = taskboard::model(&s, false);
    assert_eq!(
        groups(&m),
        vec![
            ("tf".to_owned(), names(&[("bisect", 0), ("rerun", 1), ("again", 2), ("alpha", 0)])),
            ("-".to_owned(), names(&[("orphan", 0)])),
        ]
    );
}

/// Search matches names; a match under a task that doesn't match moves up to the nearest one that
/// does. Nothing matching says so, and *Clear filters* brings every task back.
#[test]
fn search_matches_names_and_clears() {
    let mut s = with(vec![
        manager("tf", "running"),
        b("bisect", Some("tf"), "running"),
        b("rerun ci", Some("bisect"), "stopped"),
        b("docs", None, "stopped"),
    ]);
    s.taskboard.search_mut().replace_text("RERUN");
    let m = taskboard::model(&s, false);
    assert_eq!(groups(&m), vec![("tf".to_owned(), names(&[("rerun ci", 0)]))]);
    assert_eq!(m.total, 3, "the sentence counts every task, whatever the search");
    s.taskboard.search_mut().replace_text("tf");
    assert!(taskboard::model(&s, false).groups.is_empty(), "a manager's name doesn't match its tasks");
    act(&mut s, TaskboardAction::ClearFilters {});
    assert!(!s.taskboard.narrowed());
    assert_eq!(taskboard::model(&s, false).groups.len(), 2);
}

/// The demo with its Tasks page boxes, with the page open.
fn page() -> State {
    let mut s = State::new(vec![crate::hosts::demo_with_tasks()], Prefs::default());
    connect_demo(&mut s, 4);
    s.refresh_approvals();
    s.open_taskboard();
    for _ in 0..6 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
    s
}

/// A waiting task says what it wants and comes first; the counts leave the managers out.
#[test]
fn a_waiting_task_says_what_it_wants_first() {
    let s = page();
    let m = taskboard::model(&s, false);
    assert_eq!(m.sentence, "13 tasks. 5 are running and 2 are waiting on you.");
    let web = m.groups.iter().find(|g| g.manager.as_ref().is_some_and(|m| m.item.name == "web-manager")).unwrap();
    let first = &web.tasks[0];
    assert_eq!(
        (first.item.name.as_str(), first.doing.as_str(), first.waiting),
        ("Framework bump", "Trust registry.acme.dev", true)
    );
    assert_eq!(m.groups[0].manager.as_ref().map(|m| m.item.name.as_str()), Some("web-manager"), "waiting groups lead");
    assert_eq!(m.groups.last().unwrap().manager.as_ref().map(|m| m.item.name.as_str()), None);
    let tf = m.groups.iter().find_map(|g| g.manager.as_ref().filter(|m| m.item.name == "terraform-manager")).unwrap();
    assert!(tf.next.as_deref().is_some_and(|n| n.starts_with("Next: Triage new issues, ")), "{:?}", tf.next);
}

/// SPEC §8: a manager's task opens (for now: selects) the task; a task without a manager opens
/// its page; *Open chat* opens the manager. Each checks again what its key names.
#[test]
fn rows_open_their_task_and_open_chat_its_manager() {
    let mut s = page();
    act(&mut s, TaskboardAction::Open { key: key("demo-tf-409") });
    assert_eq!(s.selection.selected(), Some(&BoxRef::new("demo", "demo-tf-409")));
    let mut s = page();
    act(&mut s, TaskboardAction::Open { key: key("demo-getting-started") });
    assert_eq!(s.selection.selected(), Some(&BoxRef::new("demo", "demo-getting-started")));
    let mut s = page();
    act(&mut s, TaskboardAction::OpenChat { key: key("demo-web-manager") });
    assert_eq!(s.selection.selected(), Some(&BoxRef::new("demo", "demo-web-manager")));
    // A manager isn't a task's row, a task isn't a chat, and a key that doesn't resolve is ignored.
    for action in [
        TaskboardAction::Open { key: key("demo-web-manager") },
        TaskboardAction::OpenChat { key: key("demo-tf-409") },
        TaskboardAction::Open { key: key("no-such-box") },
        TaskboardAction::OpenChat { key: BoxKey { host: "lab".into(), id: "demo-manager".into() } },
    ] {
        let mut s = page();
        act(&mut s, action.clone());
        assert_eq!(s.selection.selected(), None, "{action:?}");
        assert_eq!(s.shell.page(), Page::Taskboard);
    }
}

#[test]
fn new_task_opens_the_new_box_sheet() {
    let mut s = page();
    act(&mut s, TaskboardAction::NewTask {});
    assert!(s.new_box.is_some());
}

/// *Select all* and *Purge* act on the archived boxes the page shows, never one a search hides.
#[test]
fn select_all_and_purge_reach_only_what_the_page_shows() {
    let mut s = page();
    s.taskboard.search_mut().replace_text("spike");
    let boxes = |s: &mut State, action| crate::ui::psycho::apply(s, Action::Boxes { action }, None);
    boxes(&mut s, crate::ui::psycho::boxes::BoxesAction::PickAllArchived {});
    assert_eq!(s.boxes.picks(), [BoxRef::new("demo", "demo-spike")]);
    s.pick_archived(BoxRef::new("demo", "demo-docs-site"));
    boxes(&mut s, crate::ui::psycho::boxes::BoxesAction::PurgePicked {});
    let sheet = s.action_sheet().expect("the purge confirmation");
    let ids: Vec<&str> = sheet.targets().iter().map(|t| t.id.id.as_str()).collect();
    assert_eq!(ids, ["demo-spike"], "the hidden tick isn't purged");
}

/// What the page says and offers (board 32), and the sidebar's *Tasks*, which opens it.
#[test]
fn scene_tasks_page() {
    let a11y = scene(page());
    says(
        &a11y,
        &[
            "\"Tasks\"",
            "13 tasks. 5 are running and 2 are waiting on you.",
            "web-manager",
            "Open chat",
            "Next: Triage new issues",
            "Tasks without a manager",
            "Framework bump, Trust registry.acme.dev",
            "Search tasks",
            "New task",
            "Archived, 2",
            "Tasks: 13",
        ],
    );
    // Drawn words only: keys and box ids may still say worker.
    never_says(&a11y, &[" worker", "Worker", "No matching tasks"]);
    let mut s = page();
    s.taskboard.search_mut().replace_text("nothing like it");
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["No matching tasks", "Clear filters"]);
    press(&mut rt, "taskboard-clear");
    assert!(!rt.state.taskboard.narrowed());
}

#[test]
fn the_sidebars_tasks_opens_the_page_and_a_row_opens_its_task() {
    let mut s = page();
    s.open_home();
    let mut rt = runtime(s);
    press(&mut rt, "nav-tasks");
    assert_eq!(rt.state.shell.page(), Page::Taskboard);
    press(&mut rt, "taskboard-task-demo-demo-tf-409");
    assert_eq!(rt.state.selection.selected(), Some(&BoxRef::new("demo", "demo-tf-409")));
}

/// With no tasks the page says where they come from.
#[test]
fn an_empty_page_says_where_tasks_come_from() {
    let mut s = with(vec![manager("tf", "running")]);
    s.open_taskboard();
    let a11y = scene(s);
    says(&a11y, &["Tasks you start yourself show up here.", "Tasks: 0"]);
    never_says(&a11y, &["0 tasks.", "Open chat"]);
}

/// Typing in *Search tasks* narrows the page as it goes: the memoised page takes each key, and Esc
/// empties it.
#[test]
fn typing_in_the_search_narrows_the_page_and_escape_clears_it() {
    use rune::{Ime, Key, KeyEvent, Mods};
    let mut rt = runtime(page());
    press(&mut rt, "taskboard-search");
    for c in "bisect".chars() {
        rt.ime(Ime::Commit(c.to_string()));
        rt.frame(0.5);
    }
    rt.frame(1.0);
    assert_eq!(rt.state.taskboard.search().text, "bisect");
    assert!(rt.find("taskboard-task-demo-demo-tf-bisect").is_some());
    assert!(rt.find("taskboard-task-demo-demo-web-shell").is_none());
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.1);
    assert!(!rt.state.taskboard.narrowed());
    assert!(rt.find("taskboard-task-demo-demo-web-shell").is_some());
}
