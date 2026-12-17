//! The review's credential list (Act 6 SPEC §5, *Choosing a credential*, board 28).

use super::review_checklist::{act, credentials, names, review};
use super::*;

/// web-manager's GitHub request reviewed on the Needs you page, as the `review-credential` scene
/// has it: `bill` and `acme-bot` reach acme, `bill-oss`'s sign-in ended, and a token reaches
/// acme/web only.
pub(super) fn choosing() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::review_credential(&mut s);
    s.jobs.set_inline(true);
    s
}

/// A row's press, as drawn now: the row's own bind, or the review's for `""` and `+`.
fn choose(s: &mut State, id: &str) {
    let bound = credentials(s).rows.into_iter().find(|r| r.id == id).map_or_else(|| review(s).bound, |r| r.bind);
    act(s, &format!(r#"{{"op":"choose","id":"{id}","bound":"{bound}"}}"#));
}

/// Those that reach it all first, then the ended sign-in, then the rest, dimmed with what they miss.
#[test]
fn covering_first_then_ended_then_the_rest_dimmed() {
    let s = choosing();
    assert_eq!(names(&s), ["bill", "acme-bot", "bill-oss", "github-acme-web"]);
    let rows = credentials(&s).rows;
    assert!(rows[0].fits && rows[1].fits && !rows[0].reconnect);
    assert!(rows[2].reconnect && rows[2].status == "Sign-in ended" && rows[2].tone == "warn");
    assert!(!rows[3].fits && rows[3].misses == "Doesn’t reach acme/ui and 1 more", "{}", rows[3].misses);
    assert!(rows.iter().all(|r| !r.chosen));
}

/// What each is, the App it came through, what it reaches and whether it still signs in.
#[test]
fn each_says_what_it_is_and_what_it_reaches() {
    let s = choosing();
    let rows = credentials(&s).rows;
    assert_eq!(rows[0].detail, "Your login · through discobox-acme · reaches acme");
    assert_eq!(rows[0].status, "Refreshes itself");
    assert_eq!(rows[1].detail, "Bot login · through discobox-acme · reaches acme");
    assert!(rows[2].detail.starts_with("Your login · through discobox"));
    assert_eq!(rows[3].detail, "Pasted token · acme/web only");
    assert_eq!((rows[0].initials.as_str(), rows[3].initials.as_str()), ("bi", ""));
    // Never *can open*: GitHub may still limit the App.
    assert!(rows.iter().all(|r| !r.detail.contains("can open")));
}

/// An App GitHub no longer knows: *Needs a new app*.
#[test]
fn a_deleted_app_needs_a_new_one() {
    let mut s = choosing();
    s.prefs.github_apps[0].missing = true;
    let rows = credentials(&s).rows;
    assert_eq!((rows[0].status.as_str(), rows[0].tone.as_str()), ("Needs a new app", "warn"));
}

/// A row chooses its credential and closes the list; a dimmed one can still be chosen; *Change*
/// opens it again.
#[test]
fn a_row_chooses_and_closes_the_list() {
    let mut s = choosing();
    assert!(credentials(&s).open, "nothing is chosen: the list is open");
    choose(&mut s, "demo-choice-web");
    let list = credentials(&s);
    assert_eq!(list.title, "github-acme-web");
    assert!(!list.open);
    act(&mut s, r#"{"op":"toggle","toggle":"credentials"}"#);
    assert!(credentials(&s).open);
    choose(&mut s, "demo-choice-bill");
    assert_eq!(credentials(&s).title, "bill");
    assert!(!review(&s).approve.disabled);
}

/// A press drawn for another answer, a credential not listed, and the server's or a new one on a
/// scoped request, choose nothing.
#[test]
fn a_stale_or_unlisted_choice_lands_on_nothing() {
    let mut s = choosing();
    act(&mut s, r#"{"op":"choose","id":"demo-choice-bill","bound":"stale"}"#);
    choose(&mut s, "not-listed");
    choose(&mut s, "");
    choose(&mut s, "+");
    assert_eq!(credentials(&s).title, "Choose a credential");
    assert!(!s.approvals.review().as_ref().unwrap().creating());
}

/// Exactly one reaches it all: chosen, the list closed.
#[test]
fn only_one_covering_is_chosen_for_the_person() {
    let s = reviewing_github();
    let list = credentials(&s);
    assert_eq!(list.title, "GitHub token");
    assert!(!list.open && list.rows.iter().any(|r| r.chosen));
}

fn reviewing_github() -> State {
    super::review_checklist::reviewing("demo-request")
}

/// A GitHub request offers *Connect GitHub*, *Connect a bot login* and *Add a token*; the list,
/// its rows and *Reconnect* are drawn and named.
#[test]
fn the_list_is_drawn_with_its_buttons() {
    let s = choosing();
    let list = credentials(&s);
    assert!(list.github && !list.new && list.server.is_none());
    let mut rt = runtime(s);
    for k in [
        "review-credentials",
        "review-reconnect-demo-choice-oss",
        "review-connect-github",
        "review-connect-bot",
        "review-add-token",
    ] {
        assert!(rt.find(k).is_some(), "{k} is drawn");
    }
    says(
        &rt.a11y_json(),
        &[
            "Choose a credential",
            "bill",
            "Refreshes itself",
            "Sign-in ended",
            "Reconnect",
            "Connect GitHub",
            "Connect a bot login",
            "Add a token",
        ],
    );
    assert!(key_starting(&rt, "review-credential-demo-choice-bill").is_some());
    let bot = key_starting(&rt, "review-credential-demo-choice-bot").unwrap();
    press(&mut rt, &bot);
    assert_eq!(credentials(&rt.state).title, "acme-bot");
}

/// A press begun on a row lands on nothing once what the row says changed (REVIEW.md P3): its key
/// and its bind cover its fit and what it misses.
#[test]
fn a_row_press_lands_only_on_the_row_as_it_was_drawn() {
    let mut rt = runtime(choosing());
    let drawn = credentials(&rt.state).rows.into_iter().find(|r| r.id == "demo-choice-web").unwrap();
    let key = key_starting(&rt, "review-credential-demo-choice-web").unwrap();
    // The token now reaches all of acme: the row fits, and says so.
    rt.state.approvals.review_context_for_test(|c| {
        for s in c["secrets"].as_array_mut().unwrap() {
            if s["id"] == "demo-choice-web" {
                s["routes"] = serde_json::json!([{"hosts":["github.com"],"paths":["/acme/**"]},
                    {"hosts":["api.github.com"],"paths":["/repos/acme/**"]}]);
            }
        }
    });
    rt.invalidate();
    rt.frame(rt.state.now + 0.02);
    assert!(rt.find(&key).is_none(), "the row is keyed afresh");
    act(&mut rt.state, &format!(r#"{{"op":"choose","id":"demo-choice-web","bound":"{}"}}"#, drawn.bind));
    assert_eq!(credentials(&rt.state).title, "Choose a credential", "the press drawn before lands on nothing");
    choose(&mut rt.state, "demo-choice-web");
    assert_eq!(credentials(&rt.state).title, "github-acme-web");
}

/// A GitHub credential that also goes elsewhere is listed with what else it reaches; a login whose
/// App is gone sorts with the ended sign-ins.
#[test]
fn also_sent_elsewhere_and_needs_a_new_app_are_said() {
    let mut s = choosing();
    let mut other = choosing();
    s.approvals.review_context_for_test(|c| {
        let bill = &mut c["secrets"][0];
        bill["routes"].as_array_mut().unwrap().push(serde_json::json!({"hosts":["evil.example.com"],"paths":["/**"]}));
    });
    let rows = credentials(&s).rows;
    assert_eq!(rows[0].also, "Also sent to evil.example.com");
    assert!(rows.iter().skip(1).all(|r| r.also.is_empty()));
    let s = &mut other;
    // bill's App is gone; acme-bot came through another that still works.
    s.prefs.github_apps[0].logins = vec!["github-bill".into()];
    s.prefs.github_apps[0].missing = true;
    s.prefs.github_apps.push(crate::prefs::GithubApp {
        client_id: "Iv23bots".into(),
        name: "discobox-bots".into(),
        stage: "ready".into(),
        logins: vec!["github-bot-acme-bot".into()],
        ..Default::default()
    });
    assert_eq!(names(s), ["acme-bot", "bill", "bill-oss", "github-acme-web"]);
    let rows = credentials(s).rows;
    assert!(rows[1].needs_app && rows[1].status == "Needs a new app");
}

/// A login the server refused is said to have ended, though it still says it refreshes (S1).
#[test]
fn a_login_the_server_refused_has_ended() {
    let mut s = choosing();
    let bill =
        credentials(&s).rows.iter().find(|r| r.name == "bill").map(|r| (r.id.clone(), r.status.clone())).unwrap();
    assert_eq!(bill.1, "Refreshes itself");
    s.approvals.review_context_for_test(|c| c["rejections"] = serde_json::json!([{"secretId": bill.0}]));
    let row = credentials(&s).rows.into_iter().find(|r| r.name == "bill").unwrap();
    assert_eq!(row.status, "Sign-in ended");
}
