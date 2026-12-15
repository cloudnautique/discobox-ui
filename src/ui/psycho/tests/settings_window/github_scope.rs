//! cx2:t57, t112, t114, cc2:M7: Remove and Reconnect on a login carry the computer the row was
//! drawn for, and are not applied to another one that has a login with the same id.

use super::*;

fn accounts(w: &Settings) -> Vec<super::super::super::github::AccountRow> {
    area::model(w).and_then(|m| m.catalog).and_then(|c| c.github).map(|g| g.accounts).unwrap_or_default()
}

#[test]
fn a_row_carries_the_computer_it_was_read_from() {
    let w = catalog_window(Tab::Credentials);
    let rows = accounts(&w);
    assert!(!rows.is_empty());
    let scope = w.catalog_project().map(|p| p.scope.key()).unwrap();
    assert!(rows.iter().all(|a| a.scope == scope), "{rows:?}");
}

#[test]
fn a_remove_or_reconnect_for_another_computer_changes_nothing() {
    let mut w = catalog_window(Tab::Credentials);
    let row = accounts(&w).into_iter().find(|a| a.kind == "user login").unwrap();
    for (action, what) in [
        (Action::IdentityRemove { id: row.id.clone(), scope: "lab\u{1}7\u{1}project".into() }, "remove"),
        (Action::IdentityReconnect { id: row.id.clone(), scope: "lab\u{1}7\u{1}project".into() }, "reconnect"),
    ] {
        area::apply(&mut w, action, None);
        w.tick();
        w.tick();
        assert!(accounts(&w).iter().any(|a| a.id == row.id), "{what}: the login is still there");
        let flow = area::model(&w).and_then(|m| m.catalog).and_then(|c| c.github).unwrap().flow;
        assert!(flow.is_none(), "{what}: no sign-in began");
        assert!(
            w.github.error().is_some_and(|e| e.contains("That computer changed")),
            "{what}: {:?}",
            w.github.error()
        );
    }
    // The row's own scope is applied, as before.
    area::apply(&mut w, Action::IdentityRemove { id: row.id.clone(), scope: row.scope.clone() }, None);
    w.tick();
    w.tick();
    assert!(!accounts(&w).iter().any(|a| a.id == row.id), "its own computer's row is removed");
}

/// P3 (cx3:t1, t10): Reconnect, the ended banner's Reconnect and Remove have keys bound to the
/// computer and login they were drawn for, and to what the row said.
#[test]
fn reconnect_and_remove_keys_follow_the_scope_and_the_row() {
    let mut w = catalog_window(Tab::Credentials);
    let row = accounts(&w).into_iter().find(|a| a.kind == "user login").unwrap();
    let again = accounts(&w).into_iter().find(|a| a.id == row.id).unwrap();
    assert_eq!(row.bind, again.bind, "the same row, the same key");
    let other_scope = crate::ui::bound::suffix(&["lab\u{1}7\u{1}project", &row.id, &row.login, &row.status, "User"]);
    assert_ne!(row.bind, other_scope, "another computer's row gets another key");
    // What the row says is part of it: the login ending changes the key.
    w.github.break_one();
    w.tick();
    w.tick();
    let ended = accounts(&w).into_iter().find(|a| a.id == row.id);
    if let Some(ended) = ended.filter(|a| a.status != row.status) {
        assert_ne!(row.bind, ended.bind);
    }
    let github = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/psycho/settings/github.tsx")).unwrap();
    for needle in ["`reconnect-${a.scope}-${a.id}${a.bind}`", "`remove-${a.scope}-${a.id}${a.bind}`", "${e.bind}"] {
        assert!(github.contains(needle), "{needle}");
    }
}
