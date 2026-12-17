//! The review's approval safety and where it leaves the person (review of #124: R1, R3 to R7).

use super::review_checklist::{act, review, reviewing};
use super::*;
use crate::features::approvals::{ApprovalsMsg, Item, Update};

/// The computer lists its requests again, each changed by `change`.
fn listed_again(s: &mut State, mut change: impl FnMut(&mut Item)) {
    let mut items: Vec<Item> = s.approvals.host_items("demo").cloned().collect();
    items.iter_mut().for_each(&mut change);
    let generation = s.hosts[0].generation();
    s.apply(ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(items)) }.into(), 1.0);
}

/// R1: a request listed again under its id with another requester and reason. The review keeps
/// drawing the request it was opened on, says it changed, and won't approve until *Reload* opens
/// it again; a press drawn before lands on nothing.
#[test]
fn a_request_reshaped_under_its_id_is_reviewed_again_before_approving() {
    let mut rt = runtime(reviewing("demo-consent"));
    rt.frame(1.0);
    rt.frame(2.0);
    let before = review(&rt.state);
    assert!(!before.approve.disabled, "read to the end");
    listed_again(&mut rt.state, |i| {
        if i.key.id == "demo-consent" {
            i.data["sandboxId"] = "demo-manager".into();
            i.data["justification"] = "Something else entirely.".into();
        }
    });
    let after = review(&rt.state);
    assert_eq!(after.title, before.title, "the header is the request under review, not the queue's");
    assert!(after.error.as_deref().is_some_and(|e| e.contains("The request changed")), "{:?}", after.error);
    assert!(after.approve.disabled);
    assert_eq!(after.reload, Some(false), "*Reload* is offered");
    // The press drawn before the change is refused, by Rust as well as by its key.
    act(&mut rt.state, &format!(r#"{{"op":"answer","deny":false,"bound":"{}"}}"#, before.bound));
    act(&mut rt.state, &format!(r#"{{"op":"answer","deny":false,"bound":"{}"}}"#, after.bound));
    assert!(rt.state.approvals.rows().any(|r| r.key.id == "demo-consent"), "nothing was approved");
    assert!(rt.state.approvals.last_answer().is_none());
    // *Reload* reviews it as it is now: another header, another key.
    act(&mut rt.state, r#"{"op":"reload"}"#);
    let reopened = review(&rt.state);
    assert_ne!(reopened.title, before.title);
    assert!(reopened.title.starts_with("terraform-manager"), "{}", reopened.title);
    assert!(reopened.error.is_none());
    assert_ne!(reopened.bound, before.bound);
}

/// R1: the key of the review's buttons covers the request's shape, not only its id.
#[test]
fn the_bound_covers_the_request_shape() {
    let s = reviewing("demo-consent");
    let mut item = s.approvals.review().as_ref().unwrap().item().clone();
    let shape = item.review_shape();
    item.data["justification"] = "Another reason.".into();
    assert_ne!(item.review_shape(), shape);
}

/// R3: *Review approvals* on a task reviews only that task's request. With none listed, nothing
/// is selected and nothing is read: the page says so, and never shows another task's request.
#[test]
fn review_approvals_never_lands_on_another_tasks_request() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::needs_you_scene(&mut s, false);
    s.jobs.set_inline(true);
    s.open_home();
    s.open_box_approvals("demo".into(), "demo-task-repro".into());
    assert_eq!(s.needs_you.selected().map(|k| k.id.as_str()), Some("demo-ask-push"));
    // Answered elsewhere, and the read *Review approvals* asks for hasn't landed yet.
    s.jobs.set_inline(false);
    s.approvals.retain_for_test(|i| i.key.id != "demo-ask-push");
    s.open_home();
    s.open_box_approvals("demo".into(), "demo-task-repro".into());
    assert!(s.needs_you.selected().is_none(), "{:?}", s.needs_you.selected());
    assert!(s.approvals.review().is_none(), "no other request is read");
    let m = crate::ui::psycho::asks_page::model(&s);
    assert_eq!(m.nothing.as_deref(), Some("Nothing from Reproduce #409 is waiting."));
    says(&scene(s), &["Nothing from Reproduce #409 is waiting."]);
}

/// R5: a token typed into a review is gone once the page or the selection leaves it.
#[test]
fn a_typed_token_does_not_outlive_the_page() {
    let mut s = reviewing("demo-request");
    s.approvals.edit(crate::features::approvals::ReviewEdit::PickSecret("+".into()));
    *s.approvals.field(crate::features::approvals::Field::Token).unwrap() = rune::TextEdit::new("ghp_secretvalue");
    assert!(s.approvals.review().as_ref().unwrap().token().text.contains("ghp_"));
    s.open_home();
    s.tick(1.0);
    assert!(s.approvals.review().is_none(), "left behind, the review is set aside");
    // Another item selected on the page does the same.
    let mut s = reviewing("demo-request");
    s.approvals.edit(crate::features::approvals::ReviewEdit::PickSecret("+".into()));
    *s.approvals.field(crate::features::approvals::Field::Token).unwrap() = rune::TextEdit::new("ghp_secretvalue");
    let other = s.approvals.rows().find(|r| r.key.id == "demo-trust").unwrap().key.clone();
    s.select_need(other);
    s.tick(1.0);
    assert!(s.approvals.review().as_ref().is_none_or(|r| r.token().text.is_empty()));
}

/// R6: a late reply saying the server took the answer outranks *couldn't be confirmed*, and the
/// words point at the page, not an inbox that is gone.
#[test]
fn a_late_success_outranks_the_interruption() {
    let mut s = reviewing("demo-trust");
    s.approvals.edit(crate::features::approvals::ReviewEdit::ToggleChecked);
    s.jobs.set_inline(false);
    s.answer_approval(false);
    s.connect("demo");
    let m = crate::ui::psycho::asks_page::model(&s);
    let said = m.interruption.expect("the interruption");
    assert!(said.contains("Needs you") && !said.contains("inbox"), "{said}");
    // The reply comes back on its own thread: wait for it, up to a few seconds.
    for t in 0..300 {
        s.tick(10.0 + f64::from(t) * 0.01);
        if s.approvals.last_answer().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let m = crate::ui::psycho::asks_page::model(&s);
    assert_eq!(m.answered.as_deref(), Some("Request approved"));
    assert!(m.interruption.is_none(), "{:?}", m.interruption);
}

/// R7: one computer refusing to list requests is said, with *Refresh*, even while others list some.
#[test]
fn a_read_error_shows_beside_listed_requests() {
    let mut s = reviewing("demo-trust");
    let generation = s.hosts[0].generation();
    let update = crate::features::approvals::Approvals::refused_inbox_for_test();
    s.apply(ApprovalsMsg { host: "demo".into(), generation, update }.into(), 1.0);
    let mut lab = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::needs_you_scene(&mut lab, false);
    crate::scenes::act6_asks::add_asks_lab(&mut lab);
    let generation = lab.hosts[0].generation();
    let update = crate::features::approvals::Approvals::refused_inbox_for_test();
    lab.apply(ApprovalsMsg { host: "demo".into(), generation, update }.into(), 1.0);
    let m = crate::ui::psycho::asks_page::model(&lab);
    assert!(m.total > 0 && m.unreadable);
    let mut rt = runtime(lab);
    says(&rt.a11y_json(), &["Some requests couldn’t be read.", "Refresh"]);
    press(&mut rt, "needs-refresh");
}

/// Enter never answers with a key held, and a held Enter doesn't send a refused answer again.
#[test]
fn enter_is_plain_and_sends_an_answer_once() {
    use super::review::plain;
    let mut s = reviewing("demo-trust");
    s.approvals.edit(crate::features::approvals::ReviewEdit::ToggleChecked);
    s.jobs.set_inline(false);
    let shift = rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods { shift: true, ..Default::default() } };
    assert!(!crate::ui::psycho::asks_page::key(&mut s, &shift, Some("review-seconds"), true));
    assert!(!review(&s).busy, "⇧↩ answers nothing");
    assert!(crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("review-seconds"), true));
    assert!(review(&s).busy);
    // The server refuses it; the review is no longer busy, and the key is still held.
    s.approvals.refuse_answer_for_test("Refused.");
    assert!(!review(&s).busy);
    for _ in 0..3 {
        crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("review-seconds"), true);
        assert!(!review(&s).busy, "nothing sent again");
    }
    // The button still tries it again.
    let bound = review(&s).bound;
    act(&mut s, &format!(r#"{{"op":"answer","deny":false,"bound":"{bound}"}}"#));
    assert!(review(&s).busy);
}

/// A picker's choice lands only on the review its menu was opened for.
#[test]
fn a_picks_lands_only_on_the_review_it_was_opened_for() {
    let mut rt = runtime(reviewing("demo-trust"));
    press(&mut rt, "review-duration");
    let menu = rt.popup_menu().expect("the durations");
    assert!(menu.find("900").is_some());
    // The page moves to another request before the pick.
    let other = rt.state.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().key.clone();
    rt.state.select_need(other.clone());
    let duration = rt.state.approvals.review().as_ref().unwrap().duration().clone();
    rt.resolve_popup(Some("900")).unwrap();
    let r = rt.state.approvals.review().as_ref().unwrap();
    assert_eq!(r.item().key, other);
    assert_eq!(*r.duration(), duration, "the other review is untouched");
    // On the review it was opened for, the pick lands.
    let mut rt = runtime(reviewing("demo-trust"));
    press(&mut rt, "review-duration");
    rt.resolve_popup(Some("900")).unwrap();
    assert_eq!(rt.state.approvals.review().as_ref().unwrap().duration(), "900");
}
