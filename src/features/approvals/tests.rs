use super::*;
use crate::app::State;
use crate::scenes::fixtures::connect_demo;

#[test]
fn requests_are_unread_until_the_computer_answers_either_way() {
    use crate::app::Host;
    use crate::client::DemoClient;
    use std::sync::Arc;

    let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
    let mut state = State::new(vec![host], Default::default());
    connect_demo(&mut state, 5);
    state.approvals.queues.clear();
    state.tick_approvals(0.0);
    assert!(state.approvals.unread(), "asked, not answered: Nothing needs you would be a guess");
    let generation = state.host("demo").unwrap().generation();
    state.apply(ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(vec![])) }.into(), 1.0);
    assert!(!state.approvals.unread());
    state.apply(
        ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Err(ClientError::new("nope"))) }.into(),
        2.0,
    );
    assert!(!state.approvals.unread(), "a refusal is an answer: it says it couldn't read");
}

#[test]
fn inbox_poll_debounces_events_backs_off_and_reports_only_changes() {
    use crate::app::Host;
    use crate::client::DemoClient;
    use std::sync::Arc;

    let host = Host::new("demo", "Demo", "demo://", true, Arc::new(DemoClient::new(false)));
    let mut state = State::new(vec![host], Default::default());
    connect_demo(&mut state, 5);
    let generation = state.host("demo").unwrap().generation();
    let inbox = |state: &mut State, now, result| {
        state.apply(ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(result) }.into(), now)
    };
    state.set_window_visible(false);
    assert_eq!(state.approvals_wake(), Some(30.0));
    state.approval_inventory_changed("demo", 0.25);
    state.approval_inventory_changed("demo", 0.5);
    assert_eq!(state.approvals_wake(), Some(1.0));
    state.tick_approvals(0.75);
    assert!(state.jobs.drain().is_empty());
    state.tick_approvals(1.0);
    assert_eq!(state.jobs.drain().len(), 1);
    state.approval_inventory_changed("demo", 1.125);
    assert_eq!(state.approvals_wake(), None);
    assert!(!inbox(&mut state, 1.25, Ok(vec![])));
    assert_eq!(state.approvals_wake(), Some(1.625));
    state.tick_approvals(1.625);
    assert_eq!(state.jobs.drain().len(), 1);
    let error = || Err(ClientError::new("temporary failure"));
    assert!(inbox(&mut state, 2.0, error()));
    assert_eq!(state.approvals_wake(), Some(22.0));
    state.tick_approvals(22.0);
    assert_eq!(state.jobs.drain().len(), 1);
    assert!(!inbox(&mut state, 22.0, error()));
    assert_eq!(state.approvals_wake(), Some(62.0));
    state.set_window_visible(true);
    assert_eq!(state.approvals_wake(), Some(52.0));
    state.set_window_visible(false);

    state.approval_inventory_changed("demo", 23.0);
    assert_eq!(state.approvals.queues["demo"].poll.failures(), 0);
    assert_eq!(state.approvals_wake(), Some(23.5));
    state.tick_approvals(23.5);
    assert_eq!(state.jobs.drain().len(), 1);
    state.approval_inventory_changed("demo", 24.0);
    assert!(!inbox(&mut state, 24.25, error()));
    assert_eq!(state.approvals_wake(), Some(24.5));

    let pending = Item {
        key: Key { host: "demo".into(), kind: "apiAccess".into(), id: "pending".into() },
        data: json!({"id":"pending","sandboxId":"demo-ui"}),
    };
    state.tick_approvals(24.5);
    assert_eq!(state.jobs.drain().len(), 1);
    assert!(inbox(&mut state, 25.0, Ok(vec![pending.clone()])));
    assert_eq!(state.approvals.count_for_box("demo", "demo-ui"), 1);
    assert_eq!(state.approvals_wake(), Some(35.0));
    let revision = state.approvals.revision;
    state.tick_approvals(35.0);
    assert_eq!(state.jobs.drain().len(), 1);
    assert!(!inbox(&mut state, 35.0, Ok(vec![pending])));
    assert_eq!(state.approvals.revision, revision);
}

#[test]
fn long_backoff_is_capped_only_for_the_focused_host() {
    let mut q = Queue::default();
    for _ in 0..5 {
        q.poll.finish(10.0, &Err::<(), _>(ClientError::new("temporary failure")));
    }
    assert_eq!(q.wake(20.0, false, Presence::Focused, true), Some(40.0));
    assert_eq!(q.wake(20.0, false, Presence::Focused, false), Some(330.0));
    assert_eq!(q.wake(20.0, false, Presence::Hidden, true), Some(330.0));
}

#[test]
fn durations_distinguish_automatic_zero_and_the_grant_limit() {
    assert_eq!(seconds("automatic", false, Some(3600)).unwrap(), None);
    assert_eq!(seconds("0", false, None).unwrap(), Some(0));
    assert!(seconds("0", false, Some(3600)).is_err());
    assert!(seconds("3601", false, Some(3600)).is_err());
    assert!(seconds("0", true, None).is_err());
    assert!(seconds("2592001", true, None).is_err());
}

#[test]
fn reconnect_closes_an_approval_with_an_answer_in_flight() {
    let mut state = State::new(vec![crate::hosts::demo()], Default::default());
    connect_demo(&mut state, 5);
    state.open_approvals();
    let key = state.approvals.rows().find(|item| item.key.id == "demo-request").unwrap().key.clone();
    state.review_approval(key.clone());
    state.tick(0.0);
    state.answer_approval(false);
    assert!(state.approvals.review.as_ref().unwrap().busy);
    state.connect(&key.host);
    for _ in 0..5 {
        state.tick(1.0);
    }
    assert!(state.approvals.review.is_none());
    assert!(state.approvals.interruption.unwrap().contains("could be confirmed"));
    assert!(state.approvals.count() > 0);
    assert!(!state.approvals.rows().any(|item| item.key == key));
}

#[test]
fn demo_approval_records_a_receipt_and_keeps_other_requests() {
    let mut state = State::new(vec![crate::hosts::demo()], Default::default());
    connect_demo(&mut state, 5);
    assert_eq!(state.approvals.count(), 4);
    state.open_approvals();
    let key = state.approvals.rows().find(|item| item.key.id == "demo-request").unwrap().key.clone();
    state.review_approval(key);
    state.tick(0.0);
    let review = state.approvals.review.as_mut().unwrap();
    // The one GitHub credential, sent only to GitHub, is chosen for the person.
    assert_eq!(review.secret_id, "demo-token");
    assert_eq!(review.payload().unwrap().1["secretId"], "demo-token");
    review.secret_id = "already-deleted".into();
    assert!(review.payload().is_err());
    review.secret_id.clear();
    assert!(review.selected_secret().is_none());
    assert!(review.payload().unwrap().1.get("secretId").is_none());
    review.secret_id = "demo-token".into();
    let trust = state.approvals.rows().find(|item| item.kind() == "trust").unwrap().clone();
    assert_eq!(Review::new(1, 0, trust).duration, "7200");
    assert_eq!(duration_label(90061), "1 day, 1 hour, 1 minute, 1 second");
    state.answer_approval(false);
    state.tick(0.0);
    assert_eq!(state.approvals.count(), 3);
    assert_eq!(state.approvals.review.as_ref().unwrap().receipt.as_deref(), Some("Request approved"));
}

#[test]
fn the_sheet_is_changed_only_by_named_edits_and_none_apply_without_one() {
    let mut state = State::new(vec![crate::hosts::demo()], Default::default());
    connect_demo(&mut state, 5);
    // Nothing is open: an edit has nothing to change, and there's no text box to hand out.
    state.approvals.edit(ReviewEdit::ToggleFull);
    assert!(state.approvals.field(Field::Name).is_none());

    state.open_approvals();
    let key = state.approvals.rows().find(|item| item.key.id == "demo-request").unwrap().key.clone();
    state.review_approval(key);
    state.tick(0.0);
    assert!(!state.approvals.review().as_ref().unwrap().full());
    state.approvals.edit(ReviewEdit::ToggleFull);
    assert!(state.approvals.review().as_ref().unwrap().full());
    state.approvals.edit(ReviewEdit::KeepExisting);
    let review = state.approvals.review().as_ref().unwrap();
    assert_eq!((review.mode().as_str(), review.delivery().as_str()), ("add", "sentinel"));
    // `+` picks a new credential and leaves the chosen id alone; anything else picks that one.
    state.approvals.edit(ReviewEdit::PickSecret("+".into()));
    assert!(state.approvals.review().as_ref().unwrap().creating());
    state.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    let review = state.approvals.review().as_ref().unwrap();
    assert!(!review.creating());
    assert_eq!(review.selected_secret().map(|s| s["id"].clone()), Some(serde_json::json!("demo-token")));
    // A certificate index that isn't one changes nothing; a real one clears the "I reviewed" box.
    state.approvals.edit(ReviewEdit::ToggleChecked);
    state.approvals.edit(ReviewEdit::PickCertificate("x".into()));
    assert!(state.approvals.review().as_ref().unwrap().checked());
    state.approvals.edit(ReviewEdit::PickCertificate("0".into()));
    assert!(!state.approvals.review().as_ref().unwrap().checked());
    assert!(state.approvals.field(Field::Token).is_some());
}

/// cx5:t6. A refresh review's key follows the replacement token without being a plain hash of it.
#[test]
fn a_refresh_review_key_follows_the_token_without_hashing_it() {
    use super::item::{Item, Key};
    let key = Key { host: "demo".into(), kind: "refresh".into(), id: "r1".into() };
    let mut review = Review::new(1, 0, Item { key, data: serde_json::json!({}) });
    review.consent_read = true;
    review.token.replace_text("ghp_first_value");
    let first = review.bound();
    let (action, body) = review.payload().unwrap();
    let plain = crate::ui::bound::suffix(&["demo", "refresh", "r1", "", &format!("{action}:{body}")]);
    assert_ne!(first, plain, "the unkeyed hash of the payload would let a guess be tested");
    review.token.replace_text("ghp_other_value");
    assert_ne!(first, review.bound(), "another token is another key");
    review.token.replace_text("ghp_first_value");
    assert_eq!(first, review.bound(), "the same token, the same key");
}

mod preselect {
    use super::super::item::{Item, Key};
    use super::super::review::Review;
    use serde_json::{Value, json};

    fn review(routes: &[&str], secrets: Vec<Value>) -> Review {
        let key = Key { host: "demo".into(), kind: "credential".into(), id: "r1".into() };
        let data = json!({"id": "r1", "use": {"routes": routes}, "wellKnownId": "github"});
        let mut review = Review::new(1, 1, Item { key, data });
        review.context = json!({"secrets": secrets});
        review
    }

    fn secret(id: &str, repos: &[&str]) -> Value {
        let routes: Vec<Value> = repos
            .iter()
            .flat_map(|r| {
                [
                    json!({"hosts": ["github.com"], "paths": [format!("/{r}.git/**"), format!("/{r}/**")]}),
                    json!({"hosts": ["api.github.com"], "paths": [format!("/repos/{r}/**")]}),
                ]
            })
            .collect();
        json!({"id": id, "wellKnownId": "github", "routes": routes})
    }

    const ROUTES: [&str; 2] = ["github.com/acme/web.git/**,/acme/web/**", "GET api.github.com/repos/acme/web/**"];

    fn picked(review: &Review) -> Option<&str> {
        review.matching_secret(&crate::prefs::Prefs::default()).and_then(|s| s["id"].as_str())
    }

    #[test]
    fn no_credential_covering_the_request_preselects_nothing() {
        assert_eq!(picked(&review(&ROUTES, vec![])), None);
    }

    #[test]
    fn exactly_one_covering_credential_is_preselected() {
        let r = review(&ROUTES, vec![secret("other", &["acme/docs"]), secret("mine", &["acme/web", "acme/docs"])]);
        assert_eq!(picked(&r), Some("mine"));
    }

    #[test]
    fn two_covering_credentials_preselect_nothing() {
        assert_eq!(picked(&review(&ROUTES, vec![secret("a", &["acme/web"]), secret("b", &["acme/web"])])), None);
    }

    #[test]
    fn the_same_owner_but_another_repository_is_not_covered() {
        assert_eq!(picked(&review(&ROUTES, vec![secret("a", &["acme/docs"])])), None);
    }

    #[test]
    fn a_credential_covering_only_some_of_the_routes_is_not_preselected() {
        let only_api = json!({"id": "a", "wellKnownId": "github",
            "routes": [{"hosts": ["api.github.com"], "paths": ["/repos/acme/web/**"]}]});
        assert_eq!(picked(&review(&ROUTES, vec![only_api])), None);
        let read_only = json!({"id": "b", "wellKnownId": "github", "routes": [
            {"hosts": ["github.com"], "paths": ["/acme/web.git/**", "/acme/web/**"]},
            {"hosts": ["api.github.com"], "methods": ["POST"], "paths": ["/repos/acme/web/**"]}]});
        assert_eq!(picked(&review(&ROUTES, vec![read_only])), None, "wrong method");
    }

    #[test]
    fn a_different_kind_of_credential_covering_the_routes_is_not_preselected() {
        // One alone, so nothing else keeps it from being the only match.
        let mut other = secret("a", &["acme/web"]);
        other["wellKnownId"] = json!("stripe");
        assert_eq!(picked(&review(&ROUTES, vec![other])), None, "another kind");
        let mut unnamed = secret("b", &["acme/web"]);
        unnamed["wellKnownId"] = Value::Null;
        assert_eq!(picked(&review(&ROUTES, vec![unnamed])), None, "no kind");
        // A request of no kind preselects nothing: the server-configured credential stays.
        let mut plain = review(&ROUTES, vec![secret("c", &["acme/web"])]);
        plain.item.data["wellKnownId"] = Value::Null;
        assert_eq!(picked(&plain), None);
    }

    /// sec:t57, L6: a GitHub credential that also goes elsewhere is listed, never chosen for the
    /// person.
    #[test]
    fn a_github_credential_also_sent_elsewhere_is_not_preselected() {
        let mut wide = secret("a", &["acme/web"]);
        wide["routes"].as_array_mut().unwrap().push(json!({"hosts": ["evil.example.com"], "paths": ["/**"]}));
        let r = review(&ROUTES, vec![wide]);
        assert!(r.item.secret_covers(&r.context["secrets"][0]), "it is listed as reaching the request");
        assert_eq!(picked(&r), None);
    }

    /// A login whose App is gone from GitHub can't refresh: never chosen for the person.
    #[test]
    fn a_login_whose_app_is_gone_is_not_preselected() {
        let mut login = secret("bill", &["acme/web"]);
        login["name"] = json!("github-bill");
        login["type"] = json!("oauth");
        login["oauth"] = json!({"refreshable": true, "clientId": "Iv23old"});
        let r = review(&ROUTES, vec![login]);
        assert_eq!(picked(&r), Some("bill"));
        let mut prefs = crate::prefs::Prefs::default();
        prefs.github_apps = vec![crate::prefs::GithubApp {
            client_id: "Iv23old".into(),
            stage: "ready".into(),
            missing: true,
            logins: vec!["github-bill".into()],
            ..Default::default()
        }];
        assert_eq!(r.matching_secret(&prefs).and_then(|s| s["id"].as_str()), None);
    }

    #[test]
    fn a_login_the_server_refused_is_not_preselected() {
        let mut login = secret("bill", &["acme/web"]);
        login["type"] = json!("oauth");
        login["oauth"] = json!({"refreshable": true});
        let mut r = review(&ROUTES, vec![login.clone()]);
        assert_eq!(picked(&r), Some("bill"));
        assert!(!r.refused(&login));
        // Still `refreshable`, but the server has refused it since (S1).
        r.context["rejections"] = json!([{"secretId": "bill", "host": "api.github.com"}]);
        assert!(r.refused(&login));
        assert_eq!(picked(&r), None);
    }

    #[test]
    fn graphql_operations_and_fields_are_compared() {
        let held = |graphql: Value| {
            json!({"id": "g", "wellKnownId": "github",
                "routes": [{"hosts": ["api.github.com"], "paths": ["/graphql"], "graphql": graphql}]})
        };
        let ask = |route: &str, graphql: Value| picked(&review(&[route], vec![held(graphql)])).is_some();
        let query = json!({"operations": ["query"]});
        assert!(ask("api.github.com/graphql graphql=query", query.clone()));
        assert!(!ask("api.github.com/graphql graphql=mutation:markPullRequestReadyForReview", query.clone()));
        assert!(!ask("api.github.com/graphql graphql=*", query));
        let field = json!({"operations": ["mutation"], "fields": ["markPullRequestReadyForReview"]});
        assert!(ask("api.github.com/graphql graphql=mutation:markPullRequestReadyForReview", field.clone()));
        assert!(!ask("api.github.com/graphql graphql=mutation:mergePullRequest", field.clone()));
        assert!(!ask("api.github.com/graphql graphql=mutation", field), "any field is wider than one");
        assert!(ask(
            "api.github.com/graphql graphql=mutation:merge",
            json!({"operations": ["mutation"], "fields": ["merge*"]})
        ));
        assert!(!ask("api.github.com/graphql", json!({"operations": ["query"]})), "a plain route is wider");
        assert!(!ask("api.github.com/graphql mcp=x", json!({})), "what cannot be compared is not covered");
    }

    #[test]
    fn a_carve_out_that_matches_a_wanted_route_means_it_is_not_covered() {
        let with = |blocked: Value| {
            let mut s = secret("a", &["acme/web"]);
            s["routes"].as_array_mut().unwrap().push(blocked);
            s
        };
        let blocked = |methods: Value, path: &str| json!({"hosts": ["api.github.com"], "methods": methods, "paths": [path], "blocked": true});
        let covered = |s: Value| picked(&review(&ROUTES, vec![s])).is_some();
        assert!(covered(secret("a", &["acme/web"])));
        assert!(!covered(with(blocked(json!(["GET"]), "/repos/acme/web/**"))));
        assert!(!covered(with(blocked(json!([]), "/repos/acme/web/pulls/*/merge"))), "inside the wanted path");
        assert!(!covered(with(blocked(json!([]), "/**"))));
        assert!(covered(with(blocked(json!(["POST"]), "/repos/acme/web/**"))), "another method");
        assert!(covered(with(blocked(json!(["GET"]), "/repos/acme/docs/**"))), "another repository");
        assert!(covered(with(json!({"hosts": ["api.github.com"], "paths": ["/repos/acme/web/**"], "blocked": false}))));
        // A route that is only blocked is no coverage.
        let only_blocked = json!({"id": "a", "wellKnownId": "github", "routes": [
            {"hosts": ["github.com"], "paths": ["/acme/web.git/**", "/acme/web/**"]},
            {"hosts": ["api.github.com"], "paths": ["/repos/acme/web/**"], "blocked": true}]});
        assert!(!covered(only_blocked));
    }

    #[test]
    fn paths_compare_ignoring_case() {
        let r = review(&ROUTES, vec![secret("a", &["Acme/Web"])]);
        assert_eq!(picked(&r), Some("a"));
        let r = review(&["GET api.github.com/repos/Acme/WEB/**"], vec![secret("a", &["acme/web"])]);
        assert_eq!(picked(&r), Some("a"));
        assert_eq!(picked(&review(&ROUTES, vec![secret("a", &["acme/webs"])])), None);
    }
}
