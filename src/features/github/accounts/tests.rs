use super::secrets::is_github_host;
use super::update::ended_apps_to_probe;
use super::*;
use crate::client::{Operation, Request};
use crate::features::github::app::Endpoints;
use crate::jobs::Jobs;
use crate::settings_catalog::Scope;
use serde_json::{Value, json};
use std::sync::Arc;

fn project(host: &str, generation: u64) -> Project {
    Project {
        scope: Scope { host: host.into(), generation, project: "p".into() },
        client: Arc::new(crate::client::DemoClient::new(false)),
    }
}

fn test_project() -> Project {
    project("demo", 1)
}

fn env(project: Project) -> Env {
    Env {
        project: Some(project),
        demo: true,
        app_name: "my-app".into(),
        app_owner: String::new(),
        app_public: false,
        app_admin: false,
    }
}

fn app(id: &str, owner: &str, stage: &str, missing: bool) -> GithubApp {
    GithubApp {
        client_id: id.into(),
        slug: id.into(),
        name: id.into(),
        stage: stage.into(),
        owner: owner.into(),
        missing,
        public: false,
        logins: Vec::new(),
    }
}

fn account(id: &str, name: &str, status: Status) -> Account {
    let kind = if name.starts_with("github-bot-") { Kind::Bot } else { Kind::User };
    Account { id: id.into(), name: name.into(), login: id.into(), kind, orgs: vec![], status }
}

#[test]
fn the_computers_secrets_become_accounts() {
    let secrets = vec![
        json!({"id":"s1","name":"github-you","type":"oauth",
            "routes":[{"hosts":["github.com"],"paths":["/acme/**"]},{"hosts":["api.github.com"],"paths":["/repos/acme/**","/orgs/acme/**"]},
                      {"hosts":["api.github.com"],"paths":["/graphql"]},{"hosts":["api.github.com"],"paths":["/user"]}],
            "oauth":{"refreshable":true}}),
        json!({"id":"s2","name":"github-bot-acme-bot","type":"oauth","routes":[{"hosts":["github.com"],"paths":["/acme/**"]}]}),
        json!({"id":"s3","name":"web-deploy","type":"token","routes":[{"hosts":["github.com"],"paths":["/acme/web.git/**"]}]}),
        json!({"id":"s4","name":"openai","type":"token","routes":[{"hosts":["api.openai.com"]}]}),
        json!({"id":"s5","name":"github-old","type":"oauth","oauth":{"refreshable":false},"routes":[]}),
    ];
    let accounts = accounts_of(&secrets, &[json!({"secretId":"s2"})]);
    let by = |id: &str| accounts.iter().find(|a| a.id == id).unwrap();
    assert_eq!(accounts.len(), 4, "the OpenAI key is not a GitHub account");
    assert_eq!((by("s1").kind, by("s1").login.as_str(), &by("s1").status), (Kind::User, "you", &Status::Refreshes));
    assert_eq!(by("s1").orgs, vec!["acme"]);
    assert_eq!((by("s2").kind, by("s2").login.as_str()), (Kind::Bot, "acme-bot"));
    assert_eq!(by("s2").status, Status::Ended, "the server recorded a refusal");
    assert_eq!((by("s3").kind, &by("s3").status), (Kind::Token, &Status::Static));
    assert_eq!(by("s5").status, Status::Ended, "the server says it cannot refresh");
}

#[test]
fn a_login_is_saved_as_an_oauth_secret_with_the_apps_public_client_id_only() {
    let tokens = gh::Tokens {
        access: "ghu_a".to_owned().into(),
        refresh: Some("ghr_r".to_owned().into()),
        expires_in: Some(28800),
        refresh_expires_in: Some(15897600),
    };
    let value: Value = serde_json::from_str(&secret_value(&tokens, "Iv23abc", &Endpoints::default())).unwrap();
    assert_eq!(value["token"], "ghu_a");
    assert_eq!(value["refreshToken"], "ghr_r");
    assert_eq!(value["clientId"], "Iv23abc");
    assert_eq!(value["tokenUrl"], "https://github.com/login/oauth/access_token");
    assert_eq!(value["tokenRequestEncoding"], "form");
    assert!(value.get("clientSecret").is_none(), "no client secret is ever sent");
    assert!(
        value["accessTokenExpiresAt"].as_i64().is_some_and(|ms| ms > 1_700_000_000_000),
        "unix milliseconds, as the API says"
    );
    let routes = secret_routes(&["acme".into()]);
    assert!(routes.iter().any(|r| r["hosts"][0] == "github.com" && r["paths"][0] == "/acme/**"));
    assert!(
        routes.iter().all(|r| r["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|h| h.as_str().unwrap().ends_with("github.com")))
    );
}

#[tokio::test]
async fn a_login_signs_in_by_the_device_flow() {
    let fake = crate::features::github::app::tests::fake(vec![
        ("/login/device/code", 200, r#"{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}"#.into()),
        ("/login/oauth/access_token", 200, r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y","refresh_token_expires_in":15897600}"#.into()),
        ("/user/installations", 200, r#"{"installations":[{"account":{"login":"acme"}}]}"#.into()),
        ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
    ])
    .await;
    let shown = std::sync::Mutex::new(Vec::new());
    let signed = sign_in(
        test_project(),
        &fake.endpoints,
        "Iv23abc",
        |c, u| shown.lock().unwrap().push((c, u)),
        false,
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        shown.lock().unwrap().as_slice(),
        [("WDJB-MJHT".to_owned(), "https://github.com/login/device".to_owned())]
    );
    assert_eq!((signed.login.login.as_str(), signed.installs.clone()), ("you", vec!["acme".to_owned()]));

    // An app that doesn't expire its tokens gives nothing the server could refresh.
    let none = crate::features::github::app::tests::fake(vec![
        (
            "/login/device/code",
            200,
            r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
        ),
        ("/login/oauth/access_token", 200, r#"{"access_token":"gho_x"}"#.into()),
    ])
    .await;
    let e = sign_in(test_project(), &none.endpoints, "Iv23abc", |_, _| {}, false, None, None)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("no refresh token"), "{e}");

    let no = crate::features::github::app::tests::fake(vec![
        (
            "/login/device/code",
            200,
            r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
        ),
        ("/login/oauth/access_token", 200, r#"{"error":"access_denied"}"#.into()),
    ])
    .await;
    assert!(
        sign_in(test_project(), &no.endpoints, "Iv23abc", |_, _| {}, false, None, None)
            .await
            .err()
            .unwrap()
            .to_string()
            .contains("said no")
    );
}

/// A reconnect replaces one login, so only the same GitHub account may do it.
#[tokio::test]
async fn a_reconnect_by_a_different_github_account_is_refused() {
    let fake = crate::features::github::app::tests::fake(vec![
        (
            "/login/device/code",
            200,
            r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
        ),
        (
            "/login/oauth/access_token",
            200,
            r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y"}"#.into(),
        ),
        ("/user/installations", 200, r#"{"installations":[]}"#.into()),
        ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
    ])
    .await;
    let wrong =
        sign_in(test_project(), &fake.endpoints, "Iv", |_, _| {}, true, Some("s2".into()), Some("acme-bot")).await;
    let e = wrong.err().expect("refused").to_string();
    assert!(
        e.contains("signed in to GitHub as you") && e.contains("acme-bot") && e.contains("Nothing was changed"),
        "{e}"
    );
    let same = sign_in(test_project(), &fake.endpoints, "Iv", |_, _| {}, false, Some("s1".into()), Some("YOU")).await;
    assert!(same.is_ok(), "the same account, in any case, is accepted");
}

/// Several Apps: each login is traced to its App, a deleted App marks its logins, and
/// Connect asks which App only when there is a choice.
#[test]
fn several_apps_are_listed_chosen_between_and_forgotten_without_touching_github() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env = env(test_project());
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("A", "", "ready", false), app("B", "acme", "ready", false)]);
    assert_eq!(a.apps.len(), 2);
    assert!(!a.card, "the list shows, not the card");
    a.accounts = vec![account("s1", "github-you", Status::Refreshes), account("s2", "github-bot-x", Status::Refreshes)];
    a.apps[1].logins = vec!["github-bot-x".into()];
    assert_eq!(a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).map(|x| x.client_id.as_str()), Some("B"));
    assert!(
        a.app_of(&account("s1", "github-you", Status::Refreshes)).is_none(),
        "with two Apps an unrecorded login isn't guessed"
    );

    a.connect(&mut Ax::new(&env, &mut jobs, |u| u), false, None, None);
    assert!(matches!(a.flow, Flow::Choose { bot: false, again: None }), "{:?}", a.flow);
    a.connect(&mut Ax::new(&env, &mut jobs, |u| u), false, None, Some("B".into()));
    assert!(matches!(&a.flow, Flow::Code { client_id, .. } if client_id == "B"), "{:?}", a.flow);
    // Reconnecting a login uses the App it came through, without asking.
    a.cancel();
    a.connect(&mut Ax::new(&env, &mut jobs, |u| u), false, Some("s2".into()), None);
    assert!(matches!(&a.flow, Flow::Code { client_id, bot: true, .. } if client_id == "B"), "{:?}", a.flow);

    // B is deleted on GitHub: it is marked, its login needs a new App, and only A can sign in.
    a.cancel();
    a.mark_missing("B");
    assert!(a.apps[1].missing && a.apps_changed);
    assert_eq!(a.usable().len(), 1);
    a.connect(&mut Ax::new(&env, &mut jobs, |u| u), false, Some("s2".into()), None);
    assert!(matches!(&a.flow, Flow::Code { client_id, .. } if client_id == "A"), "the only App left signs it in");

    // Remove forgets it here; with none left the card opens at step 1.
    a.cancel();
    a.remove_app("B");
    // The one App left does not inherit B's login: it came through an App that is gone.
    assert!(
        a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).is_none()
            && a.through_removed_app(&account("s2", "github-bot-x", Status::Refreshes))
    );
    // Signing it in again through A is a new fact, and moves it.
    a.record_login(&env.scope().unwrap().host.clone(), "A", "github-bot-x", Some("s2"));
    assert_eq!(a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).map(|x| x.client_id.as_str()), Some("A"));
    a.remove_app("A");
    assert!(a.apps.is_empty() && a.card && a.setup == Setup::Start);
}

/// A login made on the offline demo (even the fallback demo of a launch with no usable
/// computer, when Settings is on a tab that has no computer) is never remembered, and the
/// demo's Apps never reach the preferences the real app reads.
#[test]
fn nothing_done_on_the_demo_is_remembered_whichever_tab_is_showing() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let demo = env(project("demo", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&demo, &mut jobs, |u| u), &[]);
    assert!(a.on_demo, "shown for the demo computer");
    a.apps_changed = false;
    // Settings moves to General: no computer, so the env says nothing is demo.
    let general = Env { project: None, demo: false, ..env(project("demo", 1)) };
    let saved = Update::Saved {
        scope: demo.scope().cloned().unwrap(),
        login: "you".into(),
        result: Ok(()),
        after: Aftermath {
            link: Some(("Iv23demo-you".into(), "github-you".into())),
            demo: true,
            ..Aftermath::default()
        },
    };
    a.apply(&mut Ax::new(&general, &mut jobs, |u| u), saved);
    assert!(!a.apps_changed, "no link, so nothing to write to the preferences");
    assert!(a.on_demo, "and it is still known to be the demo while no computer is showing");
    // A real computer's tab clears it.
    let real = Env { demo: false, ..env(project("real", 1)) };
    a.sync_scope(&real);
    assert!(!a.on_demo);
}

/// A GitHub host is GitHub's own, not one that merely ends in the same letters.
#[test]
fn only_githubs_own_hosts_count_as_github() {
    for yes in ["github.com", "api.github.com", "*.github.com", "GitHub.com", "github.com:443", "uploads.github.com"] {
        assert!(is_github_host(yes), "{yes}");
    }
    for no in ["evilgithub.com", "notgithub.com", "github.com.evil.net", "github.community", "xgithub.com:443", ""] {
        assert!(!is_github_host(no), "{no}");
    }
    let secret = |name: &str, host: &str| json!({"id": "s", "name": name, "type": "token", "routes": [{"hosts": [host], "paths": ["/**"]}]});
    assert!(reaches_github(&secret("t", "api.github.com")));
    assert!(!reaches_github(&secret("t", "evilgithub.com")));
    // A secret that only ends up in the list for sounding like GitHub is not one.
    assert!(accounts_of(&[secret("my-token", "evilgithub.com")], &[]).is_empty());
    assert!(accounts_of(&[secret("github-x", "evil.example")], &[]).is_empty());
    assert_eq!(accounts_of(&[secret("my-token", "api.github.com")], &[]).len(), 1);
    assert!(!is_github_secret("my-token", "evilgithub.com") && is_github_secret("my-token", "github.com"));
    // A name alone claims a secret only while its host is unknown.
    assert!(is_github_secret("github-acme", "") && !is_github_secret("my-token", ""));
    assert!(
        !is_github_secret("github-deploy", "registry.example.com"),
        "a github- name on another host is still a credential of its own"
    );
}

/// A pasted token's scope names an owner or a repository, never a path step.
#[test]
fn a_token_scope_is_never_a_path_step() {
    for no in [".", "..", "acme/.", "acme/..", "../web", "./web", "", "a/b/c", "acme/"] {
        assert!(!valid_scope(no), "{no:?}");
    }
    for yes in ["acme", "acme/web", "a.b/c-d_e", "acme/.github", "acme/web.js"] {
        assert!(valid_scope(yes), "{yes:?}");
    }
}

/// A secret counts as GitHub's only if everything it may be sent to is GitHub's.
#[test]
fn a_secret_that_also_reaches_another_host_is_not_github() {
    let routes = |routes: Value| json!({"id": "s", "name": "github-x", "type": "token", "routes": routes});
    assert!(reaches_github(&routes(
        json!([{"hosts": ["github.com", "api.github.com"]}, {"hosts": ["api.github.com"]}])
    )));
    assert!(!reaches_github(&routes(json!([{"hosts": ["api.github.com", "evil.example"]}]))));
    assert!(!reaches_github(&routes(json!([{"hosts": ["api.github.com"]}, {"hosts": ["evil.example"]}]))));
    assert!(
        !reaches_github(&routes(json!([{"hosts": ["api.github.com"]}, {"paths": ["/**"]}]))),
        "a route for any host"
    );
    assert!(!reaches_github(&routes(json!([]))));
    let mixed = routes(json!([{"hosts": ["api.github.com", "evil.example"]}]));
    assert!(accounts_of(&[mixed], &[]).is_empty(), "it stays in Credentials, not the GitHub list");
}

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

/// *Check again* asks GitHub whether an App still exists: never from the demo, which has no
/// GitHub to ask (the automatic check already skips it).
#[test]
fn check_again_never_reaches_github_from_the_demo() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let demo = Env { demo: true, ..env(project("demo", 1)) };
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&demo, &mut jobs, |u| u), &[app("A", "", "ready", false)]);
    jobs.drain();
    a.sync_scope(&demo);
    assert!(a.on_demo);
    a.check_again(&mut jobs, |u| u, "A");
    assert!(a.checking.is_empty(), "no check was started: {:?}", a.checking);
    assert!(jobs.drain().is_empty(), "and nothing was sent");
    assert!(a.error.as_deref().is_some_and(|e| e.contains("demo")), "{:?}", a.error);
}

/// The visibility chosen on the form is what the App is made with, and is kept on it.
#[test]
fn an_app_is_private_unless_the_form_says_others_may_install_it() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let mut a = Accounts::default();
    let mut e = env(test_project());
    a.show(&mut Ax::new(&e, &mut jobs, |u| u), &[]);
    a.app_step(&mut Ax::new(&e, &mut jobs, |u| u));
    let by = |a: &Accounts, n: &str| a.apps.iter().find(|x| x.name == n).cloned().unwrap();
    assert!(!by(&a, "my-app").public, "private by default");
    e.app_name = "other".into();
    e.app_public = true;
    a.begin_add();
    a.app_step(&mut Ax::new(&e, &mut jobs, |u| u));
    assert!(by(&a, "other").public && !by(&a, "my-app").public);
}

/// "Start over" works at every step, forgets only the one App, and says nothing to GitHub.
#[test]
fn start_over_at_any_step_forgets_only_the_app_in_the_card() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env = env(test_project());
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("keep", "", "ready", false)]);
    for steps in 1..=2 {
        a.begin_add();
        for _ in 0..steps {
            a.app_step(&mut Ax::new(&env, &mut jobs, |u| u));
        }
        assert!(a.apps.len() == 2 && a.app.is_some(), "{steps}");
        a.start_over();
        assert_eq!((a.setup, a.card, a.apps.len(), a.app.is_none()), (Setup::Start, true, 1, true), "step {steps}");
        assert_eq!(a.apps[0].client_id, "keep");
    }
    // An unfinished App can be picked up where it stopped.
    a.begin_add();
    a.app_step(&mut Ax::new(&env, &mut jobs, |u| u));
    a.close_card();
    let id = a.apps[1].client_id.clone();
    a.continue_setup(&id);
    assert_eq!((a.setup, a.card), (Setup::DeviceFlow, true));
    // A duplicate name is refused.
    a.close_card();
    a.begin_add();
    a.app_step(&mut Ax::new(&env, &mut jobs, |u| u));
    assert!(a.error.as_deref().is_some_and(|e| e.contains("already have an app")), "{:?}", a.error);
}

/// A deleted App found while checking Device Flow is marked, not left as "Check it" for good.
#[test]
fn a_deleted_app_found_at_step_two_or_by_a_probe_is_marked_not_found() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env = env(test_project());
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("X", "acme", "device", false)]);
    a.continue_setup("X");
    let attempt = a.attempt;
    a.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::DeviceChecked(attempt, "X".into(), Err(Failure::Gone)));
    assert!(a.apps[0].missing && !a.card, "the row shows Not found on GitHub");
    assert!(a.error.as_deref().is_some_and(|e| e.contains("deleted on GitHub")));
    // A temporary failure is not a deletion.
    let mut b = Accounts::default();
    b.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("Y", "", "ready", false)]);
    b.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::Probed("Y".into(), Err(Failure::Other("offline".into()))));
    assert!(!b.apps[0].missing);
    // One background answer of 404 (a proxy, a portal, an outage) is shown but never saved.
    b.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::Probed("Y".into(), Err(Failure::Gone)));
    assert!(!b.apps[0].missing && !b.apps_changed, "a background 404 is not saved");
    assert_eq!(b.suspected, vec!["Y".to_owned()]);
    // A check the person asked for that fails to reach GitHub changes nothing.
    b.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::Rechecked("Y".into(), Err(Failure::Other("offline".into()))));
    assert!(!b.apps[0].missing);
    // Their own check is believed.
    b.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::Rechecked("Y".into(), Err(Failure::Gone)));
    assert!(b.apps[0].missing && b.suspected.is_empty() && b.apps_changed);
    // And "Check again" clears it when GitHub does know the app.
    b.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::Rechecked("Y".into(), Ok(())));
    assert!(!b.apps[0].missing);
    // Only an App with an ended login that is still believed to exist is asked about, once.
    let mut c = Accounts::default();
    c.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("Z", "", "ready", false)]);
    c.accounts = vec![account("s", "github-you", Status::Ended), account("t", "github-t", Status::Refreshes)];
    assert_eq!(ended_apps_to_probe(&c), vec!["Z".to_owned()]);
    c.probed.push("Z".into());
    assert!(ended_apps_to_probe(&c).is_empty());
}

/// A result from a cancelled or replaced attempt is dropped (review #9), and a sign-in is
/// never kept on a computer other than the one it began on (#2).
#[test]
fn a_stale_attempt_is_dropped_and_a_login_stays_on_its_computer() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let env = env(test_project());
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("X", "", "device", false)]);
    a.continue_setup("X");
    let old = a.attempt;
    a.cancel();
    a.continue_setup("X");
    a.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::DeviceChecked(old, "X".into(), Ok(())));
    assert_eq!(a.setup, Setup::DeviceFlow, "the cancelled check changed nothing");
    // A reset drops a queued "app made" too.
    let queued = a.attempt;
    a.start_over();
    let made = gh::App { client_id: "N".into(), slug: "n".into(), name: "n".into(), html_url: String::new() };
    a.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::AppMade(queued, Ok(made)));
    assert!(a.apps.is_empty() && a.setup == Setup::Start, "no app reappears after Start over");

    // The sign-in began on computer A; the picker is on B when it finishes.
    let mut b = Accounts::default();
    b.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("X", "", "ready", false)]);
    jobs.drain();
    let tokens = gh::Tokens {
        access: "a".to_owned().into(),
        refresh: Some("r".to_owned().into()),
        expires_in: None,
        refresh_expires_in: None,
    };
    let signed = Signed {
        project: project("A", 1),
        client_id: "X".into(),
        tokens,
        login: gh::Login { login: "you".into(), kind: "User".into() },
        installs: vec![],
        bot: false,
        again: Some("old".into()),
    };
    b.save_login(&mut Ax::new(&env, &mut jobs, |u| u), signed);
    assert!(b.error.as_deref().is_some_and(|e| e.contains("switched computers")), "{:?}", b.error);
    assert!(jobs.drain().is_empty(), "nothing was sent to the other computer");
}

/// A client that records what it is asked, and can refuse to renew a login in place.
struct Recording {
    inner: crate::client::DemoClient,
    ops: std::sync::Mutex<Vec<Operation>>,
    rotation_fails: Option<Option<u16>>,
}

impl crate::client::Client for Recording {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        self.ops.lock().unwrap().push(request.operation);
        if let (Some(status), Operation::RotateToken) = (self.rotation_fails, request.operation) {
            return Err(crate::client::ClientError {
                http_status: status,
                ..crate::client::ClientError::new(format!("Token rotation failed ({status:?})."))
            });
        }
        self.inner.perform(request)
    }
}

fn reconnect(rotation_fails: Option<Option<u16>>) -> (Accounts, Vec<Operation>) {
    reconnect_to(rotation_fails, None, vec![])
}

/// A reconnect of the login `old`, which reached `old_orgs` (when known), now reaching `installs`.
fn reconnect_to(
    rotation_fails: Option<Option<u16>>,
    old_orgs: Option<&[&str]>,
    installs: Vec<String>,
) -> (Accounts, Vec<Operation>) {
    let client =
        Arc::new(Recording { inner: crate::client::DemoClient::new(false), ops: Default::default(), rotation_fails });
    let project = Project {
        scope: crate::settings_catalog::Scope { host: "demo".into(), generation: 1, project: "p".into() },
        client: client.clone(),
    };
    let env = env(project.clone());
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&env, &mut jobs, |u| u), &[app("X", "", "ready", false)]);
    jobs.drain();
    if let Some(orgs) = old_orgs {
        let mut old = account("old", "github-you", Status::Refreshes);
        old.orgs = orgs.iter().map(|o| (*o).to_owned()).collect();
        a.accounts = vec![old];
    }
    client.ops.lock().unwrap().clear();
    let signed = Signed {
        project,
        client_id: "X".into(),
        tokens: gh::Tokens {
            access: "a".to_owned().into(),
            refresh: Some("r".to_owned().into()),
            expires_in: None,
            refresh_expires_in: None,
        },
        login: gh::Login { login: "you".into(), kind: "User".into() },
        installs,
        bot: false,
        again: Some("old".into()),
    };
    a.save_login(&mut Ax::new(&env, &mut jobs, |u| u), signed);
    for update in jobs.drain() {
        a.apply(&mut Ax::new(&env, &mut jobs, |u| u), update);
    }
    let ops = client.ops.lock().unwrap().clone();
    (a, ops)
}

/// Reconnecting renews the login's secret where it is: no second secret, no delete, so every
/// box bound to it keeps GitHub. Only a refusal falls back, and then it says to bind again.
#[test]
fn a_reconnect_renews_the_secret_in_place_and_only_a_refusal_replaces_it() {
    let (a, ops) = reconnect(None);
    assert_eq!(ops.first(), Some(&Operation::RotateToken), "{ops:?}");
    assert!(
        !ops.iter().any(|o| matches!(o, Operation::CreateSecret | Operation::DeleteSecret)),
        "the secret is not replaced: {ops:?}"
    );
    assert!(a.error.is_none(), "{:?}", a.error);

    for refused in [400, 404, 405, 409, 422] {
        let (a, ops) = reconnect(Some(Some(refused)));
        assert!(ops.contains(&Operation::CreateSecret) && ops.contains(&Operation::DeleteSecret), "{refused}: {ops:?}");
        assert!(
            a.error.as_deref().is_some_and(|e| e.contains("bound to it again")),
            "it says bound boxes need binding again: {:?}",
            a.error
        );
    }
    // A server error or no answer is not a refusal: nothing is replaced, and it says it
    // couldn't confirm.
    for unconfirmed in [Some(500), Some(502), Some(503), Some(429), None] {
        let (a, ops) = reconnect(Some(unconfirmed));
        assert!(
            !ops.iter().any(|o| matches!(o, Operation::CreateSecret | Operation::DeleteSecret)),
            "{unconfirmed:?}: a second copy was made: {ops:?}"
        );
        assert!(
            a.error.as_deref().is_some_and(|e| e.contains("Couldn’t confirm") && e.contains("Try again")),
            "{unconfirmed:?}: {:?}",
            a.error
        );
    }
}

/// A secret's routes can't change while it is renewed, so a reconnect that reaches other
/// organisations than the old login did is saved as a new secret (and says boxes need binding
/// again), while one that reaches the same organisations is renewed in place.
#[test]
fn a_reconnect_that_reaches_new_organisations_is_saved_as_a_new_secret() {
    let (a, ops) = reconnect_to(None, Some(&["you"]), vec!["you".into(), "acme".into()]);
    assert!(!ops.contains(&Operation::RotateToken), "{ops:?}");
    assert!(ops.contains(&Operation::CreateSecret) && ops.contains(&Operation::DeleteSecret), "{ops:?}");
    assert!(a.error.as_deref().is_some_and(|e| e.contains("other organisations") && e.contains("bound to it again")));
    // The same organisations (in any case or order) renew in place.
    let (a, ops) = reconnect_to(None, Some(&["Acme", "you"]), vec!["you".into(), "acme".into()]);
    assert_eq!(ops.first(), Some(&Operation::RotateToken), "{ops:?}");
    assert!(!ops.contains(&Operation::DeleteSecret) && a.error.is_none(), "{ops:?} {:?}", a.error);
}

/// Changing computers forgets the old rows at once (#16), and a failed read or removal says so
/// instead of passing for an empty or unchanged list (#20).
#[test]
fn rows_of_another_computer_go_and_failed_reads_are_said() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let on_a = env(project("A", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&on_a, &mut jobs, |u| u), &[app("X", "", "ready", false)]);
    a.accounts = vec![account("s1", "github-you", Status::Refreshes)];
    a.flow = Flow::Code {
        bot: false,
        client_id: "X".into(),
        code: "C".into(),
        uri: String::new(),
        opened: false,
        again: None,
    };
    a.token_form = true;
    jobs.drain();
    let on_b = env(project("B", 1));
    assert!(a.sync_scope(&on_b));
    assert!(a.accounts.is_empty() && a.flow == Flow::Idle && !a.token_form);
    assert!(!a.sync_scope(&on_b), "unchanged");
    // Remove for a row that isn't on this computer sends nothing.
    a.accounts = vec![account("s9", "github-x", Status::Refreshes)];
    a.remove(&mut Ax::new(&on_a, &mut jobs, |u| u), "s9");
    assert!(jobs.drain().is_empty());

    // A read that fails keeps the last list and says why; a refused removal is said.
    let scope = on_b.scope().unwrap().clone();
    let read =
        |secrets, rejections, removal_error| Update::Read { scope: scope.clone(), secrets, rejections, removal_error };
    a.apply(
        &mut Ax::new(&on_b, &mut jobs, |u| u),
        read(Ok(vec![json!({"id":"s1","name":"github-you","type":"oauth","routes":[]})]), Ok(vec![]), None),
    );
    assert_eq!(a.accounts.len(), 1);
    a.apply(&mut Ax::new(&on_b, &mut jobs, |u| u), read(Err("HTTP 500".into()), Ok(vec![]), None));
    assert_eq!(a.accounts.len(), 1, "the last good list stays");
    assert!(a.error.as_deref().is_some_and(|e| e.contains("Couldn’t read") && e.contains("HTTP 500")));
    a.apply(&mut Ax::new(&on_b, &mut jobs, |u| u), read(Ok(vec![]), Err("HTTP 403".into()), None));
    assert!(a.error.as_deref().is_some_and(|e| e.contains("which logins have ended") && e.contains("403")));
    a.apply(
        &mut Ax::new(&on_b, &mut jobs, |u| u),
        read(
            Ok(vec![json!({"id":"s1","name":"github-you","type":"oauth","routes":[]})]),
            Ok(vec![]),
            Some("not yours".into()),
        ),
    );
    assert!(a.error.as_deref().is_some_and(|e| e.contains("Couldn’t remove it: not yours")));
}

/// Rule 1: GitHub makes the App whichever computer is showing, so a change of computer (or a
/// reconnect) while the browser is open doesn't cancel the wait: the App it brings back is saved,
/// and a second try isn't met with "that name is taken".
#[test]
fn an_app_made_while_the_computer_changed_is_still_saved() {
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let on_a = env(project("A", 1));
    let mut a = Accounts::default();
    a.show(&mut Ax::new(&on_a, &mut jobs, |u| u), &[]);
    a.begin_add();
    // The manifest wait is under way (the browser is open).
    a.making_app = true;
    a.busy = Some("Waiting for you to finish creating the app in your browser…".into());
    let waiting = a.attempt;
    // A reconnect of the same computer (a new generation) or another computer is picked.
    let on_b = env(project("B", 2));
    assert!(a.sync_scope(&on_b));
    assert_eq!(a.attempt, waiting, "the wait wasn't called off");
    assert!(a.busy.is_some());
    let made = gh::App { client_id: "N".into(), slug: "n".into(), name: "n".into(), html_url: String::new() };
    a.apply(&mut Ax::new(&on_b, &mut jobs, |u| u), Update::AppMade(waiting, Ok(made)));
    assert!(a.apps.iter().any(|x| x.client_id == "N"), "the App GitHub made is recorded");
    assert!(a.take_apps_changed(), "and saved");
    assert!(!a.making_app && a.busy.is_none());
}

/// Two windows on one computer's accounts page cannot both run a sign-in with the same App, and
/// the lease is let go when the flow is cancelled, fails, or its window goes.
#[test]
fn a_second_window_cannot_start_the_sign_in_the_first_is_running() {
    use crate::features::github::flows::{BUSY, FlowLease};
    let mut jobs = Jobs::<Update>::new();
    jobs.set_inline(true);
    let demo = env(project("lease-window", 1));
    let real = Env { demo: false, ..env(project("lease-window", 1)) };
    let window = |jobs: &mut Jobs<Update>| {
        let mut a = Accounts::default();
        a.show(&mut Ax::new(&demo, jobs, |u| u), &[app("A", "", "ready", false)]);
        a
    };
    let mut first = window(&mut jobs);
    let mut second = window(&mut jobs);

    // The first window is mid-flow with App A on this computer.
    first.lease = Some(FlowLease::take("lease-window", "A").unwrap());
    second.connect(&mut Ax::new(&real, &mut jobs, |u| u), false, None, None);
    assert_eq!(second.error.as_deref(), Some(BUSY));
    assert!(second.task.is_none() && second.lease.is_none() && matches!(second.flow, Flow::Idle));

    // Cancelling lets another window start.
    first.cancel();
    assert!(first.lease.is_none());
    assert!(FlowLease::take("lease-window", "A").is_ok());

    // A flow that fails lets go too.
    first.lease = Some(FlowLease::take("lease-window", "A").unwrap());
    let attempt = first.attempt;
    first.apply(
        &mut Ax::new(&real, &mut jobs, |u| u),
        Update::Signed(attempt, "A".into(), Err(String::from("denied").into())),
    );
    assert!(first.lease.is_none());
    assert!(FlowLease::take("lease-window", "A").is_ok());

    // And so does a window that goes away.
    first.lease = Some(FlowLease::take("lease-window", "A").unwrap());
    drop(first);
    assert!(FlowLease::take("lease-window", "A").is_ok());
}

/// cx:t45, cx:t74, sec:t41: a secret is listed by the GitHub section or by the generic list, never
/// by neither, and a name alone never claims one that goes elsewhere.
#[test]
fn every_secret_is_listed_by_the_github_section_or_the_generic_list() {
    use super::{accounts_of, is_github_account};
    use serde_json::json;
    let both = json!({"id":"a","name":"mixed","routes":[{"hosts":["api.github.com"]},{"hosts":["evil.example"]}]});
    let named_elsewhere = json!({"id":"b","name":"github-x","routes":[{"hosts":["registry.example"]}]});
    let named_bare = json!({"id":"c","name":"github-y","type":"oauth"});
    let github = json!({"id":"d","name":"gh","routes":[{"hosts":["api.github.com"]}]});
    for secret in [&both, &named_elsewhere] {
        assert!(!is_github_account(secret), "{secret}: goes elsewhere, so the generic list has it");
    }
    assert!(is_github_account(&named_bare) && is_github_account(&github));
    let listed = accounts_of(&[both, named_elsewhere, named_bare, github], &[]);
    assert_eq!(listed.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["c", "d"]);
}
