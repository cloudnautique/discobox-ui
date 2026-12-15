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
    a.flow =
        Flow::Choose { bot: false, again: Some("s1".into()), scope: "lab\u{1}1\u{1}p".into(), login: login.clone() };
    assert!(a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", &login));
    assert!(!a.choosing(true, Some("s1"), "lab\u{1}1\u{1}p", &login), "another kind of login");
    assert!(!a.choosing(false, Some("s2"), "lab\u{1}1\u{1}p", &login), "another login");
    assert!(!a.choosing(false, Some("s1"), "other\u{1}1\u{1}p", &login), "another computer");
    assert!(!a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", "someone-else"), "another login name");
    a.accounts.clear();
    assert!(!a.choosing(false, Some("s1"), "lab\u{1}1\u{1}p", &login), "the login is gone");
    a.flow = Flow::Idle;
    assert!(!a.choosing(false, None, "lab\u{1}1\u{1}p", ""), "no question is open");
}
