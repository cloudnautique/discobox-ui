//! Which read, and which question, an answer belongs to.

use super::*;

/// cc2:M5, cx2:t34/t103. A read begun before a removal, landing after the read that follows it,
/// can't bring the removed login back: every read is numbered and an older one is dropped.
#[test]
fn an_older_read_cannot_restore_a_removed_login() {
    let mut jobs = Jobs::<Update>::new();
    let on = env(project("A", 1));
    let mut a = Accounts::default();
    let scope = on.scope().unwrap().clone();
    let one = json!({"id":"s1","name":"github-you","type":"oauth","routes":[]});
    let older = a.next_read();
    let newer = a.next_read();
    let read = |seq, secrets| Update::Read {
        scope: scope.clone(),
        seq,
        removed: None,
        secrets: Ok(secrets),
        rejections: Ok(vec![]),
        removal_error: None,
    };
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(newer, vec![]));
    assert!(a.accounts.is_empty(), "the read after the removal");
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(older, vec![one.clone()]));
    assert!(a.accounts.is_empty(), "the older read doesn't restore it");
    let latest = a.next_read();
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(latest, vec![one]));
    assert_eq!(a.accounts.len(), 1, "a later read lands");
}

/// cx3:t11, t12 / sec3:t12. The answer to *Which GitHub app?* applies only to the question that was
/// asked: the computer, the kind of login and the login being reconnected.
#[test]
fn the_app_chooser_is_answered_only_for_the_question_it_asked() {
    let mut a = Accounts { accounts: vec![account("s1", "github-you", Status::Refreshes)], ..Default::default() };
    let login = a.accounts[0].login.clone();
    a.flow = Flow::Choose {
        bot: false,
        again: Some("s1".into()),
        scope: "lab\u{1}1\u{1}p".into(),
        login: login.clone(),
        question: 7,
    };
    assert!(a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", &login, 7));
    assert!(!a.choosing(true, Some("s1"), "lab\u{1}1\u{1}p", &login, 7), "another kind of login");
    assert!(!a.choosing(false, Some("s2"), "lab\u{1}1\u{1}p", &login, 7), "another login");
    assert!(!a.choosing(false, Some("s1"), "other\u{1}1\u{1}p", &login, 7), "another computer");
    assert!(!a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", "someone-else", 7), "another login name");
    assert!(!a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", &login, 8), "a replacement question for the same app");
    a.accounts.clear();
    assert!(!a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", &login, 7), "the login is gone");
    a.flow = Flow::Idle;
    assert!(!a.choosing(false, None, "lab\u{1}1\u{1}p", "", 7), "no question is open");
}

/// cx3:t13, t14 / sec3:t4. Remove A, then remove B, and B's answer lands first: A's own result
/// (the row going, or a refusal) still counts, though its read is older than B's.
#[test]
fn a_removal_is_applied_whatever_order_the_reads_land_in() {
    let mut jobs = Jobs::<Update>::new();
    let on = env(project("A", 1));
    let scope = on.scope().unwrap().clone();
    let (a_row, b_row) = (
        json!({"id":"sa","name":"github-a","type":"oauth","routes":[]}),
        json!({"id":"sb","name":"github-b","type":"oauth","routes":[]}),
    );
    let mut a = Accounts::default();
    let first = a.next_read();
    let second = a.next_read();
    let read = |seq, removed: Option<&str>, secrets, removal_error: Option<&str>| Update::Read {
        scope: scope.clone(),
        seq,
        removed: removed.map(str::to_owned),
        secrets: Ok(secrets),
        rejections: Ok(vec![]),
        removal_error: removal_error.map(str::to_owned),
    };
    // B's removal read (it saw A still there) lands first.
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(second, Some("sb"), vec![a_row.clone()], None));
    assert_eq!(a.accounts.len(), 1);
    // Then A's: older, but the server accepted the delete, so the row goes.
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(first, Some("sa"), vec![b_row.clone()], None));
    assert!(a.accounts.is_empty(), "A is gone though its read was older");
    // And a refusal is said even when its read is dropped as older.
    a.accounts = vec![account("sa", "github-a", Status::Refreshes)];
    let third = a.next_read();
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(third, None, vec![a_row.clone()], None));
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(first, None, vec![a_row], Some("not yours")));
    assert!(a.error.as_deref().is_some_and(|e| e.contains("not yours")), "{:?}", a.error);
}

/// cx4:t10. Two refusals before one frame are both said, each with its login, and a read that
/// fails after them doesn't replace them.
#[test]
fn two_refused_removals_and_a_failed_read_are_all_said() {
    let mut jobs = Jobs::<Update>::new();
    let on = env(project("A", 1));
    let scope = on.scope().unwrap().clone();
    let mut a = Accounts::default();
    let (one, two, three) = (a.next_read(), a.next_read(), a.next_read());
    let read = |seq, secrets: Result<Vec<serde_json::Value>, String>, removal_error: Option<&str>| Update::Read {
        scope: scope.clone(),
        seq,
        removed: None,
        secrets,
        rejections: Ok(vec![]),
        removal_error: removal_error.map(str::to_owned),
    };
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(one, Ok(vec![]), Some("github-b: refused B")));
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(two, Ok(vec![]), Some("github-a: refused A")));
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(three, Err("offline".to_owned()), None));
    let said = a.error.clone().unwrap_or_default();
    for part in ["github-b: refused B", "github-a: refused A", "offline"] {
        assert!(said.contains(part), "{part} missing from {said:?}");
    }
}

/// cx5:t9. A failed read of which logins ended, beside refused removals, doesn't erase them.
#[test]
fn a_failed_rejections_read_keeps_the_refused_removals() {
    let mut jobs = Jobs::<Update>::new();
    let on = env(project("A", 1));
    let scope = on.scope().unwrap().clone();
    let mut a = Accounts::default();
    let (one, two) = (a.next_read(), a.next_read());
    let read = |seq, rejections: Result<Vec<serde_json::Value>, String>, removal_error: Option<&str>| Update::Read {
        scope: scope.clone(),
        seq,
        removed: None,
        secrets: Ok(vec![]),
        rejections,
        removal_error: removal_error.map(str::to_owned),
    };
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(one, Ok(vec![]), Some("github-a: refused A")));
    a.apply(&mut Ax::new(&on, &mut jobs, |u| u), read(two, Err("no rejections".into()), Some("github-b: refused B")));
    let said = a.error.clone().unwrap_or_default();
    for part in ["github-a: refused A", "github-b: refused B", "no rejections"] {
        assert!(said.contains(part), "{part} missing from {said:?}");
    }
}
