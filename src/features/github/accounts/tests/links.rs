//! Which App a saved login came through, and what a half-failed save leaves.

use super::*;

/// A login is linked to its App only once it has been saved, and only on the computer it was
/// saved on: another computer's `github-you` is not the same login.
#[test]
fn a_login_is_linked_to_its_app_only_after_it_is_saved_and_only_on_that_computer() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env_a = env(project("one", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env_a, &mut jobs, |u| u), &[app("A", "", "ready", false), app("B", "acme", "ready", false)]);
    a.apps_changed = false;
    let link = Some(("A".to_owned(), "github-you".to_owned()));
    let scope = env_a.scope().cloned().unwrap();
    // A save that failed leaves no link.
    let failed = Update::Saved {
        scope: scope.clone(),
        login: "you".into(),
        result: Err("nope".into()),
        after: Aftermath { link: link.clone(), ..Aftermath::default() },
    };
    a.apply(&mut Ax::new(&env_a, &mut jobs, |u| u), failed);
    assert!(a.apps.iter().all(|x| x.logins.is_empty()) && !a.apps_changed, "{:?}", a.apps);
    // One that worked links it, for this computer.
    let saved = Update::Saved {
        scope: scope.clone(),
        login: "you".into(),
        result: Ok(()),
        after: Aftermath { link, secret_id: Some("s1".into()), ..Aftermath::default() },
    };
    a.apply(&mut Ax::new(&env_a, &mut jobs, |u| u), saved);
    assert_eq!(a.app_of(&account("s1", "github-you", Status::Refreshes)).map(|x| x.client_id.as_str()), Some("A"));
    assert!(a.apps_changed);
    // Another computer's secret of the same name is not that login.
    a.scope = Some(Scope { host: "two".into(), generation: 1, project: "p".into() });
    assert!(a.app_of(&account("s1", "github-you", Status::Refreshes)).is_none(), "{:?}", a.apps[0].logins);
}

/// A link is kept by the secret's id, so a different login that reuses the name is not it, and
/// linking one computer's login never drops another computer's older, name-only link.
#[test]
fn a_login_link_is_by_secret_id_and_one_computers_link_never_drops_anothers() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env_a = env(project("one", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env_a, &mut jobs, |u| u), &[app("A", "", "ready", false), app("B", "acme", "ready", false)]);
    // An older version wrote App A's link by name alone: it holds on any computer.
    a.apps[0].logins = vec!["github-you".into()];
    let you = |id: &str| account(id, "github-you", Status::Refreshes);
    a.accounts = vec![you("s1")];
    assert_eq!(a.app_of(&you("s1")).map(|x| x.client_id.as_str()), Some("A"));
    // Computer two links its own `github-you` to App B, by id.
    a.scope = Some(Scope { host: "two".into(), generation: 1, project: "p".into() });
    a.record_login("two", "B", "github-you", Some("s9"));
    assert!(a.apps[0].logins.contains(&"github-you".to_owned()), "the older link is kept: {:?}", a.apps[0].logins);
    assert_eq!(a.app_of(&you("s9")).map(|x| x.client_id.as_str()), Some("B"), "exact beats name-only");
    // Another login that reuses the name on that computer is not the linked one by id, and
    // falls back to the older name-only link rather than to B.
    assert_eq!(a.app_of(&you("s10")).map(|x| x.client_id.as_str()), Some("A"));
    // Computer one, back again, still has its link.
    a.scope = Some(Scope { host: "one".into(), generation: 1, project: "p".into() });
    assert_eq!(a.app_of(&you("s1")).map(|x| x.client_id.as_str()), Some("A"));
}

/// A replace whose new secret was saved but whose old one couldn't be removed is an error to say,
/// and the new login is still linked and listed.
#[test]
fn a_half_failed_replace_still_links_the_new_login() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env_a = env(project("one", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env_a, &mut jobs, |u| u), &[app("A", "", "ready", false)]);
    a.apps_changed = false;
    let scope = env_a.scope().cloned().unwrap();
    let half = Update::Saved {
        scope,
        login: "you".into(),
        result: Err("The new login is saved, but the old one couldn’t be removed: busy".into()),
        after: Aftermath {
            link: Some(("A".to_owned(), "github-you".to_owned())),
            secret_id: Some("s2".into()),
            new_saved: true,
            ..Aftermath::default()
        },
    };
    a.apply(&mut Ax::new(&env_a, &mut jobs, |u| u), half);
    assert!(a.error.as_deref().is_some_and(|e| e.contains("couldn’t be removed")));
    assert_eq!(a.app_of(&account("s2", "github-you", Status::Refreshes)).map(|x| x.client_id.as_str()), Some("A"));
    assert!(a.apps_changed);
}
