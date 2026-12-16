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
        (
            SettingsAction::Identity {
                action: IdentityAction::Remove { id: row.id.clone(), scope: "lab\u{1}7\u{1}project".into() },
            },
            "remove",
        ),
        (
            SettingsAction::Identity {
                action: IdentityAction::Reconnect { id: row.id.clone(), scope: "lab\u{1}7\u{1}project".into() },
            },
            "reconnect",
        ),
    ] {
        apply_settings(&mut w, action, None);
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
    w.act_identity(IdentityAction::Remove { id: row.id.clone(), scope: row.scope.clone() });
    w.tick();
    w.tick();
    assert!(!accounts(&w).iter().any(|a| a.id == row.id), "its own computer's row is removed");
}

/// P3 (cx3:t1, t10), drawn: Reconnect and Remove carry the row's own bind in the key the window
/// really has, and the ended banner's Reconnect does too once a login has ended.
#[test]
fn reconnect_and_remove_keys_follow_the_scope_and_the_row() {
    let w = catalog_window(Tab::Credentials);
    let row = accounts(&w).into_iter().find(|a| a.kind == "user login").unwrap();
    let mut rt = runtime(w, true);
    let drawn = |rt: &Runtime<Settings>, prefix: &str| -> Vec<String> {
        rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with(prefix)).collect()
    };
    for button in ["reconnect", "remove"] {
        let key = format!("{button}-{}-{}{}", row.scope, row.id, row.bind);
        assert!(drawn(&rt, &format!("{button}-{}-{}", row.scope, row.id)).contains(&key), "{key}");
    }
    // The login ends: the banner appears with the same discipline, and the row's key moved.
    rt.state.github.break_one();
    rt.state.tick();
    rt.state.tick();
    rt.invalidate();
    rt.frame(1.0);
    rt.frame(1.25);
    let banner = github_model(&rt.state).ended.expect("a login ended");
    let key = format!("banner-reconnect-{}-{}{}", banner.scope, banner.id, banner.bind);
    assert!(drawn(&rt, "banner-reconnect-").contains(&key), "{key} in {:?}", drawn(&rt, "banner-reconnect-"));
    let ended = accounts(&rt.state).into_iter().find(|a| a.id == row.id).expect("the row");
    assert_ne!(row.bind, ended.bind, "the row said another thing once its login ended");
    assert!(
        drawn(&rt, &format!("remove-{}-{}", ended.scope, ended.id))
            .contains(&format!("remove-{}-{}{}", ended.scope, ended.id, ended.bind))
    );
    // cx5:t10: the ended row's own Reconnect, not only the banner's, carries the changed bind.
    let row_key = format!("reconnect-{}-{}{}", ended.scope, ended.id, ended.bind);
    assert!(drawn(&rt, &format!("reconnect-{}-{}", ended.scope, ended.id)).contains(&row_key), "{row_key}");
}

fn github_model(w: &Settings) -> crate::ui::psycho::github::GithubModel {
    area::model(w).and_then(|m| m.catalog).and_then(|c| c.github).unwrap()
}
