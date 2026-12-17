//! Review in the pane (Act 6 SPEC §5) as the Needs you page holds it: *Later*, Enter and Esc, a
//! press drawn for another answer, a reconnect mid-answer, and the ways in.

use super::review_checklist::{act, review, reviewing};
use super::*;
use crate::features::approvals::ReviewEdit;
use crate::features::shell::Page;

/// A key with nothing held.
pub(super) fn plain(key: rune::Key) -> rune::KeyEvent {
    rune::KeyEvent { key, mods: rune::Mods::default() }
}

fn selected(s: &State) -> Option<String> {
    s.needs_you.selected().map(|k| k.id.clone())
}

fn listed(s: &State) -> Vec<String> {
    s.needs_you_groups().into_iter().flat_map(|g| g.entries).map(|e| e.key.id).collect()
}

/// *Later* leaves the request waiting and goes on to the item after it; Esc does the same.
#[test]
fn later_goes_on_to_the_next_and_leaves_the_request_waiting() {
    let mut s = reviewing("demo-scoped");
    let order = listed(&s);
    let at = order.iter().position(|id| id == "demo-scoped").unwrap();
    act(&mut s, r#"{"op":"later"}"#);
    assert!(s.approvals.rows().any(|r| r.key.id == "demo-scoped"), "still waiting");
    assert_eq!(selected(&s).as_ref(), Some(&order[(at + 1) % order.len()]));
    // Esc, with nothing typed elsewhere, is Later too.
    let before = selected(&s);
    assert!(crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Escape), None, false));
    assert_ne!(selected(&s), before);
    // With nothing else waiting, nothing is selected.
    let mut s = reviewing("demo-scoped");
    s.approvals.retain_for_test(|i| i.key.id == "demo-scoped");
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .retain(|b| !["demo-tests", "demo-worker-triage"].contains(&b.id.as_str()));
    assert_eq!(listed(&s), ["demo-scoped"]);
    act(&mut s, r#"{"op":"later"}"#);
    assert_eq!(selected(&s), None);
    assert!(s.approvals.review().is_none());
}

/// Enter approves only from the review's own fields; Enter anywhere else (a message box beside
/// it) approves nothing. Esc in another text field isn't Later.
#[test]
fn enter_approves_only_from_inside_the_review() {
    let mut s = reviewing("demo-trust");
    s.approvals.edit(ReviewEdit::ToggleChecked);
    let key = s.approvals.review().as_ref().unwrap().item().key.clone();
    // A text field outside the review has the keyboard.
    assert!(!crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("side-search"), true));
    assert!(!crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Escape), Some("side-search"), true));
    assert!(s.approvals.rows().any(|r| r.key == key) && s.approvals.review().is_some(), "nothing answered");
    // A button of the review keeps Enter for itself.
    assert!(!crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("review-later"), false));
    assert!(s.approvals.rows().any(|r| r.key == key));
    // The review's own field: Enter approves.
    s.approvals.edit(ReviewEdit::Duration("custom".into()));
    s.approvals.field(crate::features::approvals::Field::Duration).unwrap().replace_text("600");
    assert!(crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("review-seconds"), true));
    for t in 4..8 {
        s.tick(f64::from(t));
    }
    assert!(!s.approvals.rows().any(|r| r.key == key), "approved");
    assert_eq!(crate::ui::psycho::asks_page::model(&s).answered.as_deref(), Some("Request approved"));
}

/// Enter in a field of an incomplete review approves nothing.
#[test]
fn enter_in_an_incomplete_review_approves_nothing() {
    let mut s = reviewing("demo-trust");
    s.approvals.edit(ReviewEdit::Duration("custom".into()));
    let key = s.approvals.review().as_ref().unwrap().item().key.clone();
    assert!(crate::ui::psycho::asks_page::key(&mut s, &plain(rune::Key::Enter), Some("review-seconds"), true));
    assert!(s.approvals.review().as_ref().is_some_and(|r| !r.busy()), "unchecked: nothing sent");
    assert!(s.approvals.rows().any(|r| r.key == key));
}

/// P1: an answer drawn for other choices, or for another request, is refused.
#[test]
fn an_answer_drawn_with_other_choices_answers_nothing() {
    let mut s = reviewing("demo-scoped");
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    let stale = review(&s).bound;
    s.approvals.edit(ReviewEdit::Duration("3600".into()));
    assert_ne!(review(&s).bound, stale);
    act(&mut s, &format!(r#"{{"op":"answer","deny":false,"bound":"{stale}"}}"#));
    act(&mut s, &format!(r#"{{"op":"answer","deny":true,"bound":"{stale}"}}"#));
    assert!(!review(&s).busy && s.approvals.rows().any(|r| r.key.id == "demo-scoped"), "nothing sent");
    let fresh = review(&s).bound;
    act(&mut s, &format!(r#"{{"op":"answer","deny":false,"bound":"{fresh}"}}"#));
    for t in 4..8 {
        s.tick(f64::from(t));
    }
    assert!(!s.approvals.rows().any(|r| r.key.id == "demo-scoped"), "the answer as drawn goes");
}

/// P2: a reconnect while an answer is out retires the review, and the page says why instead of
/// claiming the request was answered.
#[test]
fn a_reconnect_mid_answer_says_so_on_the_page() {
    let mut s = reviewing("demo-trust");
    s.approvals.edit(ReviewEdit::ToggleChecked);
    s.jobs.set_inline(false);
    s.answer_approval(false);
    assert!(review(&s).busy);
    s.connect("demo");
    let m = crate::ui::psycho::asks_page::model(&s);
    assert!(m.interruption.as_deref().is_some_and(|w| w.contains("could be confirmed")), "{:?}", m.interruption);
    assert!(m.answered.is_none(), "not claimed answered");
}

/// ⌘! and *Allow once* from Home: the page, and a review only looked at set aside for the card.
#[test]
fn the_ways_in_and_allow_once_from_home() {
    let mut s = shell();
    s.jobs.set_inline(true);
    s.open_approvals();
    assert_eq!(s.shell.page(), Page::NeedsYou);
    assert!(s.approvals.review().is_some(), "the first request is reviewed");
    s.open_home();
    let key = s.approvals.rows().find(|r| r.answerable_inline()).map(|r| r.key.clone());
    if let Some(key) = key {
        s.answer_inline(key.clone(), true);
        for t in 0..4 {
            s.tick(f64::from(t));
        }
        assert!(!s.approvals.rows().any(|r| r.key == key), "the card's answer went");
    }
}

#[test]
fn scene_review_options() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::review_options(&mut s);
    let a11y = scene(s);
    says(
        &a11y,
        &["More options", "Allow use", "Allow sharing", "Protected placeholder", "Replace", "Requested routes"],
    );
    says(&a11y, &["Effect on existing access", "Approve use & sharing", "Later", "Reload"]);
}

#[test]
fn scene_review_narrow() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::review_options(&mut s);
    let mut rt = Runtime::new(s, crate::ui::view, (900.0, 700.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let a11y = rt.a11y_json();
    says(&a11y, &["Approve use & sharing", "Deny", "Later"]);
    // Nothing of the review is cut off at the window's edge.
    let nodes: serde_json::Value = serde_json::from_str(&a11y).unwrap();
    for n in nodes.as_array().unwrap().iter().filter(|n| n["p"].as_str().is_some_and(|p| p.contains("needs-review"))) {
        let r = n["r"].as_array().unwrap();
        let right = r[0].as_f64().unwrap() + r[2].as_f64().unwrap();
        assert!(right <= 900.5, "{} ends at {right}", n["t"]);
    }
}
