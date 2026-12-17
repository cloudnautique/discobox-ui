//! The Needs you page (Act 6 SPEC §4, board 26; `psycho/asks/page.tsx`): what it lists and in what
//! order, what its buttons do, and that it never moves on by itself.

use super::*;
use crate::features::approvals::{ApprovalsMsg, Item, Key, Update};
use crate::features::shell::Page;
use crate::scenes::act6_asks::{needs_you_demo, needs_you_scene};
use crate::ui::psycho::asks_page::{self, Ask, AsksModel};

fn page() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    needs_you_scene(&mut s, false);
    s
}

fn model(s: &State) -> AsksModel {
    asks_page::model(s)
}

fn key(id: &str) -> Key {
    let kind = if id == "demo-ask-trust" { "trust" } else { "credential" };
    Key { host: "demo".into(), kind: kind.into(), id: id.into() }
}

/// Each group's name and its rows' ids, in the page's order.
fn listed(m: &AsksModel) -> Vec<(String, Vec<String>)> {
    m.groups.iter().map(|g| (g.name.clone(), g.rows.iter().map(|r| r.id.clone()).collect())).collect()
}

/// The computer lists `items` as its requests now.
fn requests_now(s: &mut State, items: Vec<Item>) {
    let generation = s.hosts[0].generation();
    s.apply(ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(items)) }.into(), 1.0);
}

#[test]
fn scene_needs_you_page() {
    let a11y = scene(page());
    says(&a11y, &["Needs you", "things are waiting: 4 requests and 1 task. The longest wait comes first."]);
    says(&a11y, &["terraform-manager", "web-manager", "Tasks without a manager", "Open chat"]);
    says(&a11y, &["Reproduce #409 wants to push a branch", "Framework bump wants to trust registry.acme.dev:443"]);
    says(&a11y, &["Investigate integration tests has a problem"]);
    // The first is selected, and reviewed on the right: two logins fit, so none is chosen.
    says(&a11y, &["Reproduce #409 wants to push a branch", "Choose a credential", "Later", "Deny", "Approve use only"]);
    never_says(&a11y, &["Allow once"]);
    never_says(&a11y, &["Nothing needs you."]);
}

#[test]
fn groups_go_by_their_longest_wait_oldest_first_inside() {
    let m = model(&page());
    let groups = listed(&m);
    assert_eq!(groups[0], ("terraform-manager".into(), vec!["demo-ask-push".into(), "demo-ask-read".into()]));
    assert_eq!(groups[1], ("web-manager".into(), vec!["demo-ask-trust".into()]));
    // Tasks without a manager: the API request, then the task with a problem (no time of its own).
    assert_eq!(groups[2], (String::new(), vec!["demo-ask-api".into(), "demo-tests".into()]));
    assert_eq!(m.groups[0].rows[0].when, "22 min");
    assert!(m.groups.iter().all(|g| g.computer.is_none()), "one computer: no group names it");
    assert!(m.groups[0].rows[0].selected);
}

/// SPEC §8: terraform-manager with 2 and web-manager with 1, and nothing else: the sidebar says 3.
#[test]
fn the_sidebar_counts_what_the_page_lists() {
    let mut s = page();
    assert_eq!(s.needs_you_count(), 5);
    s.approvals.retain_for_test(|i| i.key.id != "demo-ask-api");
    s.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| b.id != "demo-tests");
    assert_eq!(shell::model(&s, false).needs_count, 3);
    assert_eq!(model(&s).total, 3);
    let a11y = scene(s);
    says(&a11y, &["Needs you: 3", "3 things are waiting."]);
}

#[test]
fn a_task_of_a_manager_this_desktop_didnt_make_has_no_manager_here() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    needs_you_demo(&mut s);
    s.ledger = Default::default();
    s.open_needs_you();
    let groups = listed(&model(&s));
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert_eq!(groups[0].0, "");
}

#[test]
fn a_new_ask_joins_at_its_place_without_moving_the_selection() {
    let mut s = page();
    s.select_need(key("demo-ask-trust"));
    let mut items: Vec<Item> = s.approvals.host_items("demo").cloned().collect();
    let mut older = items.iter().find(|i| i.key.id == "demo-ask-read").cloned().unwrap();
    older.key.id = "demo-ask-older".into();
    older.data["id"] = "demo-ask-older".into();
    older.data["createdAt"] = (chrono::Utc::now() - chrono::Duration::hours(2)).to_rfc3339().into();
    items.push(older);
    requests_now(&mut s, items);
    let m = model(&s);
    assert_eq!(listed(&m)[0].1[0], "demo-ask-older", "the oldest leads its group");
    assert_eq!(s.needs_you.selected(), Some(&key("demo-ask-trust")));
    let Some(Ask::Review { review }) = &m.selected else { panic!("the trust request is reviewed") };
    assert_eq!(review.id, "demo-ask-trust");
}

#[test]
fn a_row_shows_its_request_and_only_a_listed_one_can_be_picked() {
    let mut rt = runtime(page());
    press(&mut rt, "needs-row-demo-trust-demo-ask-trust");
    assert_eq!(rt.state.needs_you.selected(), Some(&key("demo-ask-trust")));
    let a11y = rt.a11y_json();
    says(
        &a11y,
        &["Framework bump wants to trust registry.acme.dev:443", "I reviewed the certificate and trust this host."],
    );
    assert_eq!(rt.state.approvals.review().as_ref().map(|r| r.item().key.clone()), Some(key("demo-ask-trust")));
    rt.state.select_need(key("nope"));
    assert_eq!(rt.state.needs_you.selected(), Some(&key("demo-ask-trust")));
    let text = r#"{"type":"asks","action":{"op":"select","host":"demo","kind":"credential","id":"nope"}}"#;
    crate::ui::psycho::apply(&mut rt.state, json_action(text), None);
    assert_eq!(rt.state.needs_you.selected(), Some(&key("demo-ask-trust")));
}

#[test]
fn the_selected_request_is_reviewed_on_the_right() {
    let rt = runtime(page());
    assert!(key_starting(&rt, "home-card-").is_none(), "the review, not Home's card");
    assert!(key_starting(&rt, "review-approve~").is_some());
    assert_eq!(rt.state.approvals.review().as_ref().map(|r| r.item().key.clone()), Some(key("demo-ask-push")));
}

#[test]
fn after_an_answer_it_says_so_and_waits_for_next_request() {
    let mut s = page();
    s.jobs.set_inline(true);
    crate::scenes::act6_asks::approve_in_review(&mut s, key("demo-ask-push"));
    let m = model(&s);
    assert_eq!(m.answered.as_deref(), Some("Request approved"));
    assert!(m.selected.is_none());
    assert_eq!(s.needs_you.selected(), Some(&key("demo-ask-push")), "it doesn't jump by itself");
    assert!(!listed(&m).iter().any(|(_, ids)| ids.contains(&"demo-ask-push".to_owned())));
    let mut rt = runtime(s);
    says(&rt.a11y_json(), &["Request approved", "Next request"]);
    // A second press where the review's buttons were lands on nothing.
    assert!(key_starting(&rt, "review-approve~").is_none() && key_starting(&rt, "home-card-").is_none());
    press(&mut rt, "needs-next");
    let first = model(&rt.state).groups[0].rows[0].id.clone();
    assert_eq!(rt.state.needs_you.selected().map(|k| k.id.clone()), Some(first));
}

/// Deny in the review answers through the review's own path, and says so in its place.
#[test]
fn deny_in_the_review_says_request_denied() {
    let mut s = page();
    s.jobs.set_inline(true);
    let mut rt = runtime(s);
    let deny = key_starting(&rt, "review-deny~").expect("Deny");
    press(&mut rt, &deny);
    for t in 0..4 {
        rt.state.tick(f64::from(t));
    }
    assert_eq!(model(&rt.state).answered.as_deref(), Some("Request denied"));
    rt.invalidate();
    rt.frame(5.0);
    says(&rt.a11y_json(), &["Request denied", "Next request"]);
}

/// SPEC §8: two windows answer one request: the second says it has already been answered.
#[test]
fn a_request_answered_elsewhere_says_so() {
    let mut s = page();
    s.approvals.retain_for_test(|i| i.key.id != "demo-ask-push");
    let m = model(&s);
    assert_eq!(m.answered.as_deref(), Some("This request has already been answered."));
    says(&scene(s), &["This request has already been answered.", "Next request"]);
}

/// SPEC §8: a kind this app doesn't know has no approve button.
#[test]
fn an_unknown_kind_has_no_approve_button() {
    let mut s = page();
    let mut items: Vec<Item> = s.approvals.host_items("demo").cloned().collect();
    for item in items.iter_mut().filter(|i| i.key.id == "demo-ask-push") {
        item.key.kind = "teleport".into();
    }
    requests_now(&mut s, items);
    let key = Key { host: "demo".into(), kind: "teleport".into(), id: "demo-ask-push".into() };
    s.select_need(key);
    let a11y = scene(s);
    says(&a11y, &["Request needs a compatible client", "Later"]);
    never_says(&a11y, &["Allow once", "Deny", "Approve"]);
}

#[test]
fn open_chat_opens_the_manager_and_a_task_with_a_problem_opens() {
    let mut rt = runtime(page());
    press(&mut rt, "needs-open-demo-demo-manager");
    rt.state.tick(1.0);
    assert_eq!(rt.state.selection.selected(), Some(&BoxRef::new("demo", "demo-manager")));
    assert_eq!(rt.state.shell.page(), Page::Box);

    let mut rt = runtime(page());
    press(&mut rt, "needs-row-demo-box-demo-tests");
    let a11y = rt.a11y_json();
    says(&a11y, &["Investigate integration tests has a problem", "Source delivery needs attention."]);
    press(&mut rt, "needs-open-box-demo-demo-tests");
    assert_eq!(rt.state.selection.selected(), Some(&BoxRef::new("demo", "demo-tests")));
}

#[test]
fn empty_says_nothing_needs_you_and_unreadable_says_why() {
    let mut s = page();
    s.approvals.retain_for_test(|_| false);
    s.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| b.id != "demo-tests");
    let a11y = scene(s);
    says(&a11y, &["Nothing needs you."]);
    never_says(&a11y, &["things are waiting", "Open chat"]);
}

#[test]
fn with_two_computers_each_group_says_which() {
    let mut s = page();
    crate::scenes::act6_asks::add_asks_lab(&mut s);
    let m = model(&s);
    assert!(m.groups.iter().all(|g| g.computer.is_some()), "{:?}", listed(&m));
    assert!(m.groups.iter().any(|g| g.computer.as_deref() == Some("Lab") && g.name == "terraform-manager"));
    assert_eq!(s.needs_you_count(), 10);
}

/// A computer that is only reconnecting keeps its requests: the page says it can't reach it, not
/// that the request was answered (review F1).
#[test]
fn a_reconnecting_computer_never_reads_as_answered() {
    let mut s = page();
    s.select_need(key("demo-ask-push"));
    *s.hosts[0].connection_mut() =
        crate::features::hosts::Connection::Recovering { error: "offline".into(), retry_at: 100.0 };
    let m = model(&s);
    assert!(m.answered.is_none(), "{:?}", m.answered);
    let away = m.away.expect("what became of the computer");
    assert!(away.contains("Demo computer") && away.contains("Reconnecting…"), "{away}");
    says(&scene(s), &["Reconnecting…"]);
    never_says(&scene(page_reconnecting()), &["already been answered"]);
}

fn page_reconnecting() -> State {
    let mut s = page();
    *s.hosts[0].connection_mut() =
        crate::features::hosts::Connection::Recovering { error: "offline".into(), retry_at: 100.0 };
    s
}

/// A computer that refused to list its requests doesn't make them answered either.
#[test]
fn an_unreadable_queue_never_reads_as_answered() {
    let mut s = page();
    s.select_need(key("demo-ask-push"));
    let generation = s.hosts[0].generation();
    let update = crate::features::approvals::Approvals::refused_inbox_for_test();
    s.apply(ApprovalsMsg { host: "demo".into(), generation, update }.into(), 1.0);
    let m = model(&s);
    assert!(m.answered.is_none(), "{:?}", m.answered);
    assert!(m.away.is_some_and(|a| a.contains("Couldn’t read")));
}

/// A proposal that was made or dismissed isn't a request: nothing is said about it.
#[test]
fn a_gone_proposal_is_not_an_answered_request() {
    let mut s = page();
    s.needs_you.select(Some(Key { host: "demo".into(), kind: "proposal".into(), id: "demo-ui".into() }));
    let m = model(&s);
    assert!(m.answered.is_none() && m.away.is_none(), "{:?}", m.answered);
}

/// *Request denied* is no green tick.
#[test]
fn a_denial_is_drawn_without_a_tick() {
    let mut s = page();
    s.jobs.set_inline(true);
    let mut rt = runtime(s);
    let deny = key_starting(&rt, "review-deny~").expect("Deny");
    press(&mut rt, &deny);
    for t in 0..4 {
        rt.state.tick(f64::from(t));
    }
    assert!(model(&rt.state).denied);
    rt.invalidate();
    rt.frame(5.0);
    never_says(&rt.a11y_json(), &["✓"]);
}

/// One count of what needs you: the sidebar, Home's briefing and *N more need you*, and the page
/// say the same number. *Approvals (N)* counts requests only, on purpose, and says so when Needs
/// you lists more; the page says how its total splits.
#[test]
fn needs_you_is_one_count_and_the_narrower_one_says_why() {
    let s = page();
    let total = s.needs_you_count();
    let (requests, tasks) = s.needs_you_parts();
    assert!(requests > 0 && tasks > 0, "{requests} requests and {tasks} tasks");
    assert_eq!(shell::model(&s, false).needs_count as usize, total);
    assert_eq!(model(&s).total as usize, total);
    assert_eq!(model(&s).requests as usize, requests);
    let home = crate::ui::psycho::home::model(&s, 1200.0, false);
    let briefing: String = home.briefing.iter().map(|r| r.text.as_str()).collect();
    assert!(briefing.contains(&format!("{total} things are waiting on you.")), "{briefing}");
    assert!(home.card.is_some());
    assert_eq!(home.more, total - 1, "the card and the rest of the page");
    let bar = crate::ui::psycho::statusbar::model(&s).approvals;
    assert_eq!(bar.title, format!("Approvals ({})", s.approvals.count()));
    let help = bar.help.expect("the narrower count says why");
    assert!(help.contains(&format!("Needs you lists {total} things")), "{help}");
    let a11y = scene(s);
    says(&a11y, &[&format!("{total} things are waiting: {requests} requests and {tasks} task")]);
}
