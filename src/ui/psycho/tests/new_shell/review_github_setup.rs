//! GitHub setup inside the review (Act 6 SPEC §5, boards 29 and 30): the setup takes the review's
//! place under *{name}'s request is waiting*, signs a login in, and offers it to the request. Nothing
//! is ever approved by it.

use super::review::plain;
use super::review_checklist::{act, credentials, review};
use super::review_credentials::choosing;
use super::*;
use crate::features::approvals::{ApprovalsMsg, Item, Update};
use crate::ui::psycho::asks_page::{self, Ask};
use crate::ui::psycho::review_setup::SetupModel;

/// The setup on the right side of the page.
fn setup(s: &State) -> SetupModel {
    match asks_page::model(s).selected {
        Some(Ask::Setup { setup }) => *setup,
        other => panic!("no setup on the page: {other:?}"),
    }
}

fn identity(s: &mut State, action: &str) {
    act(s, &format!(r#"{{"op":"identity","action":{action}}}"#));
    settle(s);
}

fn settle(s: &mut State) {
    for _ in 0..4 {
        s.tick(1.0);
    }
}

/// web-manager's GitHub request with no App that can sign in: the only one was deleted on GitHub.
fn no_app() -> State {
    let mut s = choosing();
    s.prefs.github_apps = vec![crate::prefs::GithubApp {
        client_id: "Iv23old".into(),
        slug: "discobox-old".into(),
        name: "discobox-old".into(),
        stage: "ready".into(),
        missing: true,
        ..Default::default()
    }];
    s
}

/// The computer lists its requests again, each changed by `change`, and without those `keep` drops.
fn listed_again(s: &mut State, mut change: impl FnMut(&mut Item), keep: impl Fn(&Item) -> bool) {
    let mut items: Vec<Item> = s.approvals.host_items("demo").cloned().collect();
    items.retain(|i| keep(i));
    items.iter_mut().for_each(&mut change);
    let generation = s.hosts[0].generation();
    s.apply(ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(items)) }.into(), 1.0);
}

fn still_waiting(s: &State) -> bool {
    s.approvals.rows().any(|r| r.key.id == "demo-ask-github") && s.approvals.last_answer().is_none()
}

/// From no App to a connected login and back: the same request, the new login picked, nothing
/// approved (SPEC §8).
#[test]
fn from_no_app_to_a_picked_login_and_back_approves_nothing() {
    let mut s = no_app();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    settle(&mut s);
    let m = setup(&s);
    assert_eq!(m.waiting, "web-manager’s request is waiting");
    assert_eq!(m.github.app, "start", "the App's setup opens first");
    assert_eq!(s.github_setup.form.app_owner.text, "acme", "the owner the request needs is suggested");
    assert_eq!(m.github.card_install, "Only acme can install it.");
    assert_eq!(m.then, "Then sign in to GitHub, and approve the request.");
    // Create it, turn on Device Flow, install it: then the login is signed in through it.
    for stage in ["device", "install"] {
        identity(&mut s, r#"{"op":"appStep"}"#);
        assert_eq!(setup(&s).github.app, stage, "{:?}", setup(&s).github.error);
    }
    identity(&mut s, r#"{"op":"appStep"}"#);
    let flow = setup(&s).github.flow.expect("signing in");
    assert_eq!((flow.stage.as_str(), flow.app.is_empty()), ("code", false), "through the App just made");
    identity(&mut s, r#"{"op":"approve"}"#);
    let connected = setup(&s).connected.expect("connected");
    assert_eq!(connected.login, "you");
    assert_eq!(connected.text, "Picked for web-manager’s request. Nothing is approved yet.");
    assert!(still_waiting(&s), "nothing was approved");
    // Back to the request: the same one, the new login chosen, its button still the person's.
    act(&mut s, r#"{"op":"leaveSetup","cancel":false}"#);
    let r = review(&s);
    assert_eq!(r.id, "demo-ask-github");
    assert_eq!(credentials(&s).title, "you");
    assert!(!r.approve.disabled && !r.busy);
    assert!(still_waiting(&s));
}

/// With more than one App that can sign in: *Which GitHub app?*.
#[test]
fn more_than_one_app_asks_which() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":true}}"#);
    let flow = setup(&s).github.flow.expect("a question");
    assert_eq!(flow.stage, "choose");
    assert_eq!(flow.apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["discobox-acme", "discobox"]);
    assert!(flow.bot);
    assert_eq!(setup(&s).then, "", "no App to set up first");
}

/// *Add a token* opens its form in the same place, *Where it may be used* filled from the request;
/// the saved token is picked when it reaches everything asked for.
#[test]
fn add_a_token_fills_where_it_may_be_used_from_the_request() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"token"}}"#);
    assert!(setup(&s).github.token_form);
    assert_eq!(s.github_setup.form.scope.text, "acme", "three repositories of acme: the owner");
    let reach = setup(&s).token_reach;
    assert!(reach.starts_with("This reaches all of acme. The request asks for acme/"), "{reach}");
    assert!(reach.contains(", ") && reach.contains(" and "), "{reach}");
    s.github_setup.form.scope = rune::TextEdit::new("acme/web");
    assert_eq!(setup(&s).token_reach, "", "one repository reaches only itself");
    s.github_setup.form.scope = rune::TextEdit::new("acme");
    s.github_setup.form.token = rune::TextEdit::new("ghp_demo");
    identity(&mut s, r#"{"op":"saveToken"}"#);
    let connected = setup(&s).connected.expect("saved");
    assert_eq!(connected.text, "Picked for web-manager’s request. Nothing is approved yet.");
    assert!(s.github_setup.form.token.text.is_empty(), "the pasted token is gone from the field");
    assert!(still_waiting(&s));
}

/// A login that doesn't reach the request isn't picked, and says what it reaches.
#[test]
fn a_login_that_does_not_cover_the_request_is_not_picked() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"token"}}"#);
    s.github_setup.form.token = rune::TextEdit::new("ghp_demo");
    s.github_setup.form.scope = rune::TextEdit::new("acme/web");
    identity(&mut s, r#"{"op":"saveToken"}"#);
    let text = setup(&s).connected.expect("saved").text;
    assert!(
        text.starts_with("Not picked: github-acme-web reaches acme/web. Doesn’t reach acme/ui and 1 more."),
        "{text}"
    );
    assert!(text.contains("The request keeps waiting."), "{text}");
    act(&mut s, r#"{"op":"leaveSetup","cancel":false}"#);
    assert_eq!(credentials(&s).title, "Choose a credential", "the choice is still the person's");
}

/// The request changes during setup: it says so, and approves nothing.
#[test]
fn the_request_changing_during_setup_approves_nothing() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    let flow = setup(&s).github.flow.expect("a question");
    let answer = serde_json::json!({"op":"connectWith","clientId":"Iv23discobox-acme","bot":false,"again":null,
        "scope":flow.scope,"login":"","question":flow.question});
    identity(&mut s, &answer.to_string());
    assert_eq!(setup(&s).github.flow.expect("signing in").stage, "code");
    listed_again(
        &mut s,
        |i| {
            if i.key.id == "demo-ask-github" {
                i.data["justification"] = "Something else entirely.".into();
            }
        },
        |_| true,
    );
    identity(&mut s, r#"{"op":"approve"}"#);
    let text = setup(&s).connected.expect("connected").text;
    assert_eq!(text, "The request changed meanwhile. Nothing is approved: review it again.");
    act(&mut s, r#"{"op":"leaveSetup","cancel":false}"#);
    assert!(review(&s).approve.disabled);
    assert!(still_waiting(&s));
}

/// Answered elsewhere: the banner says so, and setup can still finish.
#[test]
fn answered_elsewhere_the_setup_can_still_finish() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"token"}}"#);
    listed_again(&mut s, |_| {}, |i| i.key.id != "demo-ask-github");
    let m = setup(&s);
    assert_eq!(m.waiting, "This request has already been answered.");
    s.github_setup.form.token = rune::TextEdit::new("ghp_demo");
    identity(&mut s, r#"{"op":"saveToken"}"#);
    let text = setup(&s).connected.expect("saved").text;
    assert!(text.starts_with("This request has already been answered."), "{text}");
}

/// Leaving the request hides the setup, and it comes back at the step it reached; *Cancel* ends
/// what it was doing, and the App keeps its step.
#[test]
fn leaving_keeps_the_step_and_cancel_ends_it() {
    let mut s = no_app();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    identity(&mut s, r#"{"op":"appStep"}"#);
    assert_eq!(setup(&s).github.app, "device");
    s.review_later();
    settle(&mut s);
    assert!(s.github_setup.open().is_none(), "hidden with the review");
    let key = s.approvals.rows().find(|r| r.key.id == "demo-ask-github").map(|r| r.key.clone()).unwrap();
    s.select_need(key);
    settle(&mut s);
    assert!(matches!(asks_page::model(&s).selected, Some(Ask::Review { .. })), "the review, not the setup");
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    assert_eq!(setup(&s).github.app, "device", "back at the step it reached");
    act(&mut s, r#"{"op":"leaveSetup","cancel":true}"#);
    assert!(matches!(asks_page::model(&s).selected, Some(Ask::Review { .. })));
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    assert_eq!(setup(&s).github.app, "device", "the App kept the step it saved");
}

/// Esc goes back to the request and keeps the setup; Enter in its fields answers nothing; a press
/// made for a setup that has gone lands on nothing.
#[test]
fn keys_and_stale_presses_answer_nothing() {
    let mut s = no_app();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    assert!(!asks_page::key(&mut s, &plain(rune::Key::Enter), Some("github-app-name"), true));
    assert!(still_waiting(&s) && !s.approvals.review().as_ref().unwrap().busy());
    assert!(asks_page::key(&mut s, &plain(rune::Key::Escape), Some("github-app-owner"), true));
    assert!(matches!(asks_page::model(&s).selected, Some(Ask::Review { .. })));
    identity(&mut s, r#"{"op":"appStep"}"#);
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    assert_eq!(setup(&s).github.app, "start", "the press behind it did nothing");
}

/// The setup is drawn with its banner, its steps and its footer, and named.
#[test]
fn the_setup_is_drawn_and_named() {
    let mut s = no_app();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    let mut rt = runtime(s);
    for k in ["setup-banner", "setup-back", "setup-cancel", "github-app-name", "github-app-owner"] {
        assert!(rt.find(k).is_some(), "{k} is drawn");
    }
    says(
        &rt.a11y_json(),
        &[
            "web-manager’s request is waiting",
            "Back to it",
            "Set up a GitHub app",
            "Create the app on GitHub",
            "Create on GitHub",
            "Use an existing app",
            "Turn on Device Flow, and expiring tokens",
            "Install it where you work",
            "Cancel",
            "Then sign in to GitHub, and approve the request.",
        ],
    );
    press(&mut rt, "setup-back");
    assert!(matches!(asks_page::model(&rt.state).selected, Some(Ask::Review { .. })));
}

/// Quit after making the App: the next setup returns at Device Flow, from the step preferences kept.
#[test]
fn an_app_made_before_a_restart_returns_at_device_flow() {
    let mut s = no_app();
    s.prefs.github_apps.push(crate::prefs::GithubApp {
        client_id: "Iv23made".into(),
        slug: "discobox-acme".into(),
        name: "discobox-acme".into(),
        owner: "acme".into(),
        stage: "device".into(),
        ..Default::default()
    });
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    let m = setup(&s);
    assert_eq!((m.github.app.as_str(), m.github.card_name.as_str()), ("device", "discobox-acme"));
    assert_eq!(m.then, "Then sign in to GitHub, and approve the request.");
}

/// The demo's own data, from a client that says it is a computer: what the setup saves is written
/// to preferences, as on a real one. Nothing here reaches GitHub or a server.
fn posing(mut s: State) -> State {
    crate::scenes::act6_asks::posing_as_computer(&mut s);
    s
}

/// G1: a sign-in that finishes after *Back to it* still offers its login to the request it began
/// for, which picks it.
#[test]
fn a_sign_in_finishing_after_back_to_it_updates_the_review() {
    let mut s = no_app();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    settle(&mut s);
    for _ in 0..3 {
        identity(&mut s, r#"{"op":"appStep"}"#);
    }
    assert_eq!(setup(&s).github.flow.expect("signing in").stage, "code");
    // Approved on GitHub, and the person goes back before the login is saved.
    act(&mut s, r#"{"op":"identity","action":{"op":"approve"}}"#);
    act(&mut s, r#"{"op":"leaveSetup","cancel":false}"#);
    assert!(s.github_setup.open().is_none());
    settle(&mut s);
    assert_eq!(credentials(&s).title, "you", "the review picked the login it began for");
    assert!(still_waiting(&s), "and approved nothing");
}

/// G2: Settings moved an App on while the review's setup held an older copy; what the review then
/// saves keeps both changes.
#[test]
fn the_review_saving_an_app_keeps_what_settings_changed_meanwhile() {
    let mut s = posing(choosing());
    act(&mut s, r#"{"op":"setup","start":{"op":"token"}}"#);
    settle(&mut s);
    assert!(!s.github_setup_env().demo(), "a computer, so preferences are written");
    let acme = |s: &State| s.prefs.github_apps.iter().find(|a| a.slug == "discobox-acme").cloned().unwrap();
    // Settings, meanwhile: bill-oss now signs in through discobox-acme, which is public.
    let i = s.prefs.github_apps.iter().position(|a| a.slug == "discobox-acme").unwrap();
    s.prefs.github_apps[i].logins.push("github-bill-oss".into());
    s.prefs.github_apps[i].public = true;
    // The review's setup learns GitHub deleted it, and saves.
    s.github_setup.accounts.mark_missing("Iv23discobox-acme");
    act(&mut s, r#"{"op":"identity","action":{"op":"togglePublic"}}"#);
    let after = acme(&s);
    assert!(after.missing, "the review's change");
    assert!(after.public, "Settings' change to another field");
    assert_eq!(after.logins, ["github-bill", "github-bot-acme-bot", "github-bill-oss"], "both windows' logins");
}

/// G3: the first run, with no App saved anywhere: *Connect GitHub* starts one owned by whoever owns
/// what the request asks for, and signs in once it is ready.
#[test]
fn the_first_app_is_started_for_the_request() {
    let mut s = posing(choosing());
    s.prefs.github_apps.clear();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    settle(&mut s);
    let m = setup(&s);
    assert_eq!(m.github.app, "start");
    assert_eq!(s.github_setup.form.app_owner.text, "acme");
    assert_eq!(m.then, "Then sign in to GitHub, and approve the request.");
    assert_eq!(s.github_setup.then, Some(false));
}

/// G4: the login just connected is found by the id it was saved as, never by a name another
/// secret may share.
#[test]
fn the_connected_login_is_found_by_its_id() {
    let mut s = choosing();
    s.approvals.review_context_for_test(|c| {
        let mut twin = c["secrets"][0].clone();
        twin["id"] = "twin".into();
        c["secrets"].as_array_mut().unwrap().push(twin);
    });
    let r = s.approvals.review().as_ref().unwrap();
    let first = r.secrets().next().unwrap()["id"].as_str().unwrap().to_owned();
    assert_eq!(r.preferred_secret(&first).unwrap()["id"], first.as_str());
    assert_eq!(r.preferred_secret("twin").unwrap()["id"], "twin");
    assert!(r.preferred_secret("").is_none() && r.preferred_secret("gone").is_none());
}

/// G6: the context read again for a connected login carries a request that changed: the review
/// says so and picks nothing.
#[test]
fn a_changed_request_in_the_context_picks_nothing() {
    let mut s = choosing();
    crate::scenes::act6_asks::request_moves_when_read_again(&mut s);
    s.reload_approval_preferring(Some("demo-secret-1".into()));
    settle(&mut s);
    let r = s.approvals.review().as_ref().unwrap();
    assert!(r.changed(), "the request read again isn't the one shown");
    assert_eq!(r.secret_id(), "", "nothing was picked for it");
    assert_eq!(review(&s).error.as_deref(), Some("The request changed. Reload to review it again."));
    assert!(review(&s).approve.disabled);
    assert!(still_waiting(&s));
}

/// G7: *Reconnect* carries the computer its row was drawn for, and a setup opened again decides
/// afresh what follows the App.
#[test]
fn reconnect_carries_its_rows_computer_and_then_is_decided_again() {
    let mut s = choosing();
    let scope = credentials(&s).scope;
    assert!(scope.starts_with("demo\u{1}"), "{scope:?}");
    s.github_setup.then = Some(true);
    let ended = credentials(&s).rows.into_iter().find(|r| r.reconnect).expect("an ended sign-in").id;
    let press =
        serde_json::json!({"op":"setup","start":{"op":"reconnect","id":ended,"scope":"demo\u{1}0\u{1}elsewhere"}});
    act(&mut s, &press.to_string());
    settle(&mut s);
    assert_eq!(s.github_setup.then, None, "nothing is chained after an App for a reconnect");
    assert_eq!(
        *s.github_setup.accounts.flow(),
        crate::features::github::accounts::Flow::Idle,
        "a row drawn for another computer reconnects nothing"
    );
    let press = serde_json::json!({"op":"setup","start":{"op":"reconnect","id":ended,"scope":scope}});
    act(&mut s, &press.to_string());
    settle(&mut s);
    assert!(setup(&s).github.flow.is_some(), "its own row does");
}

/// S2: a sign-in waiting on one computer ends when the setup opens for a request on another; the
/// setup says it was stopped, rather than leaving it to seem to go on.
#[test]
fn opening_the_setup_on_another_computer_says_the_sign_in_stopped() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"setup","start":{"op":"connect","bot":false}}"#);
    assert!(setup(&s).github.flow.is_some(), "waiting on the demo computer");
    let lab = crate::features::approvals::Key { host: "lab".into(), kind: "credential".into(), id: "r".into() };
    assert!(s.github_setup.show_for(lab, &[], &[]), "the waiting sign-in is stopped");
    assert_eq!(*s.github_setup.accounts.flow(), crate::features::github::accounts::Flow::Idle);
    let back = crate::features::approvals::Key { host: "demo".into(), kind: "credential".into(), id: "r".into() };
    assert!(!s.github_setup.show_for(back, &[], &[]), "nothing was waiting");
}
