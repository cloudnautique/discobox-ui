//! Review in the pane (Act 6 SPEC §5): one test for each line of *Everything it must keep*, against
//! the review as the Needs you page draws it (`psycho/asks/review.tsx`).

use super::*;
use crate::features::approvals::{Key, ReviewEdit};
use crate::ui::psycho::asks_page::{self, Ask};
use crate::ui::psycho::review::{ReviewBody, ReviewModel, ReviewPicker, choices};

fn key_of(s: &State, id: &str) -> Key {
    s.approvals.rows().find(|r| r.key.id == id).unwrap_or_else(|| panic!("{id} is asked")).key.clone()
}

/// The demo on the Needs you page, reviewing `id`, its context read.
pub(super) fn reviewing(id: &str) -> State {
    let mut s = shell();
    s.jobs.set_inline(true);
    s.open_approvals();
    let key = key_of(&s, id);
    s.select_need(key);
    for t in 0..4 {
        s.tick(f64::from(t));
    }
    s
}

/// [`reviewing`] a demo request rewritten by `change` first.
fn reviewing_changed(id: &str, change: impl FnMut(&mut crate::features::approvals::Item)) -> State {
    let mut s = shell();
    s.jobs.set_inline(true);
    s.approvals.items_mut_for_test(change);
    s.open_approvals();
    let key = s.approvals.rows().find(|r| r.key.id == id).unwrap().key.clone();
    s.select_need(key);
    s
}

pub(super) fn review(s: &State) -> ReviewModel {
    match asks_page::model(s).selected {
        Some(Ask::Review { review }) => *review,
        other => panic!("no review on the page: {other:?}"),
    }
}

pub(super) fn act(s: &mut State, action: &str) {
    crate::ui::psycho::apply(s, json_action(&format!(r#"{{"type":"asks","action":{action}}}"#)), None);
}

fn titles(s: &State, picker: ReviewPicker) -> Vec<String> {
    choices(s.approvals.review().as_ref().unwrap(), picker).into_iter().map(|(_, t)| t).collect()
}

/// Who asks, its manager, when, its reason.
#[test]
fn who_asks_its_manager_when_and_its_reason() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    crate::scenes::act6_asks::needs_you_scene(&mut s, false);
    let r = review(&s);
    assert_eq!(r.title, "Reproduce #409 wants to push a branch");
    assert!(r.detail.contains("asked 22 min ago") && r.detail.contains("terraform-manager"), "{}", r.detail);
    assert_eq!(r.reason, "The fix for #409 is ready. I want to push it so a pull request can be opened.");
    assert!(r.avatar.is_some());
}

/// Task or manager, environment variable, destination, requested access.
#[test]
fn task_variable_destination_and_requested_access() {
    let s = reviewing("demo-scoped");
    let r = review(&s);
    let facts: Vec<_> = r.facts.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect();
    assert_eq!(facts, [("Task", "Native macOS workspace"), ("Environment variable", "GH_TOKEN")]);
    let ReviewBody::Credential { heading, access, .. } = &r.body else { panic!("a credential") };
    assert_eq!(heading, "Requested access");
    assert!(access.starts_with("use: {\"routes\":[\"GET api.github.com/repos/example/project/**\"]}"), "{access}");
    assert!(access.contains("delegate: "));
    let s = reviewing("demo-trust");
    let facts = review(&s).facts;
    assert!(facts.iter().any(|f| f.label == "Destination" && f.value == "preview.example.test:443"), "{facts:?}");
    let ReviewBody::Credential { heading, .. } = review(&reviewing("demo-request")).body else { panic!() };
    assert_eq!(heading, "Requested permissions");
}

/// Credential picker, *Choose a credential*, *Selected credential unavailable*.
#[test]
fn the_credential_picker() {
    let mut s = reviewing("demo-scoped");
    let secret = |s: &State| match review(s).body {
        ReviewBody::Credential { secret, .. } => secret.title,
        _ => panic!("a credential"),
    };
    // Two GitHub logins and the token reach it: none is chosen, and the button says why it's off.
    assert_eq!(secret(&s), "Choose a credential");
    assert!(review(&s).approve.disabled);
    assert_eq!(review(&s).note.as_deref(), Some("Choose a credential explicitly."));
    assert!(titles(&s, ReviewPicker::Secret).contains(&"GitHub token".to_owned()));
    s.approvals.edit(ReviewEdit::PickSecret("gone".into()));
    assert_eq!(secret(&s), "Selected credential unavailable");
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    assert_eq!(secret(&s), "GitHub token");
    assert!(!review(&s).approve.disabled);
    let a11y = scene(s);
    says(&a11y, &["GitHub token", "Approve use & sharing"]);
}

/// *Use the server-configured credential* and *New credential…*, with *Create credential*, on a
/// plain request.
#[test]
fn server_configured_and_new_credential_on_a_plain_request() {
    let mut s = reviewing("demo-request");
    let offered = titles(&s, ReviewPicker::Secret);
    assert_eq!(offered.first().map(String::as_str), Some("Use the server-configured credential"));
    assert_eq!(offered.last().map(String::as_str), Some("+ New credential…"));
    assert!(!titles(&reviewing("demo-scoped"), ReviewPicker::Secret).iter().any(|t| t.contains("New credential")));
    s.approvals.edit(ReviewEdit::PickSecret("+".into()));
    let ReviewBody::Credential { secret, creating, .. } = review(&s).body else { panic!() };
    assert_eq!(secret.title, "+ New credential…");
    let bound = creating.expect("its form");
    assert!(review(&s).approve.disabled, "approving waits for the credential");
    let mut rt = runtime(s);
    for k in ["review-secret-name", "review-token"] {
        assert!(rt.find(k).is_some(), "{k} is drawn");
    }
    says(&rt.a11y_json(), &["Create credential", "Credential name"]);
    // An empty draft creates nothing and says what it needs.
    press(&mut rt, &format!("review-create-secret{bound}"));
    assert!(review(&rt.state).error.is_some_and(|e| e.contains("credential name")));
}

/// *GitHub accounts…*.
#[test]
fn github_accounts_on_a_github_request_only() {
    let github = |id: &str| match review(&reviewing(id)).body {
        ReviewBody::Credential { github, .. } => github,
        _ => false,
    };
    assert!(github("demo-scoped") && github("demo-request"));
    assert!(!github("demo-trust"));
    let mut rt = runtime(reviewing("demo-scoped"));
    says(&rt.a11y_json(), &["GitHub accounts…"]);
    press(&mut rt, "review-github-accounts"); // opens the Settings window, which a test has none of
}

/// Duration: *Automatic* (the default) to *No expiry*; the credential's own limit. Trust has no
/// *Automatic* or *No expiry*, and ends within 30 days.
#[test]
fn durations_and_their_limits() {
    let mut s = reviewing("demo-request");
    let all = ["Automatic", "15 min", "30 min", "1 h", "8 h", "24 h", "Custom…", "No expiry"];
    assert_eq!(titles(&s, ReviewPicker::Duration), all);
    assert_eq!(review(&s).duration.unwrap().title, "Automatic");
    // The token allows 8 hours at most.
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    s.approvals.edit(ReviewEdit::Duration("0".into()));
    assert!(review(&s).note.unwrap().starts_with("This credential allows grants of at most 8 hours."));
    s.approvals.edit(ReviewEdit::Duration("custom".into()));
    assert!(review(&s).custom);
    assert!(runtime(s).find("review-seconds").is_some());
    let mut s = reviewing("demo-trust");
    assert_eq!(titles(&s, ReviewPicker::Duration), ["2 hours", "15 min", "30 min", "1 h", "8 h", "24 h", "Custom…"]);
    assert_eq!(review(&s).duration.unwrap().title, "2 hours", "its own duration leads");
    s.approvals.edit(ReviewEdit::ToggleChecked);
    s.approvals.edit(ReviewEdit::Duration("custom".into()));
    s.approvals.field(crate::features::approvals::Field::Duration).unwrap().replace_text("2592001");
    assert_eq!(review(&s).note.as_deref(), Some("Trust must expire within 30 days."));
}

/// *More options*: *Allow use*, *Allow sharing*; *Delivery*; *Existing access*; *Scope*.
#[test]
fn more_options() {
    let mut s = reviewing("demo-scoped");
    let options = |s: &State| match review(s).body {
        ReviewBody::Credential { options, .. } => options.expect("a scoped request has them"),
        _ => panic!(),
    };
    assert!(!options(&s).open);
    act(&mut s, r#"{"op":"toggle","toggle":"options"}"#);
    let o = options(&s);
    assert!(o.open && o.allow_use == Some(true) && o.allow_sharing == Some(true));
    assert_eq!(
        [o.delivery.title, o.existing.title, o.scope.title],
        ["Protected placeholder", "Replace", "Requested routes"]
    );
    assert_eq!(titles(&s, ReviewPicker::Existing), ["Replace", "Add beside"]);
    assert_eq!(titles(&s, ReviewPicker::Scope), ["Requested routes", "Requested hosts", "Anywhere"]);
    // Raw delivery only with a credential that allows it.
    assert_eq!(titles(&s, ReviewPicker::Delivery), ["Protected placeholder"]);
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    assert_eq!(titles(&s, ReviewPicker::Delivery), ["Protected placeholder", "Raw env", "Raw file"]);
    let a11y = scene(s);
    says(&a11y, &["More options", "Allow use", "Allow sharing", "Delivery", "Existing access", "Scope"]);
    // A plain request has none.
    assert!(matches!(review(&reviewing("demo-request")).body, ReviewBody::Credential { options: None, .. }));
}

/// *Effect on existing access*, the conflict messages, *Keep existing access and add requested
/// use*.
#[test]
fn effect_on_existing_access_and_a_clash() {
    let mut s = super::approvals_bound::delegated_by_another_task();
    s.open_approvals();
    let key = key_of(&s, "demo-scoped");
    s.select_need(key);
    for t in 6..10 {
        s.tick(f64::from(t));
    }
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    let ReviewBody::Credential { options: Some(o), .. } = review(&s).body else { panic!() };
    assert_eq!(o.effect, "This grant replaces existing access for the same credential and variable.");
    assert_eq!(
        review(&s).note.as_deref(),
        Some("This task’s existing access was delegated by another task. This approval cannot replace that grant.")
    );
    let bound = o.keep_existing.expect("the way out is offered");
    let mut rt = runtime(s);
    press(&mut rt, &format!("review-keep-existing{bound}"));
    let ReviewBody::Credential { options: Some(o), .. } = review(&rt.state).body else { panic!() };
    assert_eq!(o.effect, "This grant is added beside the existing grant.");
    assert!(o.keep_existing.is_none());
}

/// *Full request*, *Reload*.
#[test]
fn full_request_and_reload() {
    let mut s = reviewing("demo-scoped");
    assert!(review(&s).full_request && review(&s).full.is_none());
    act(&mut s, r#"{"op":"toggle","toggle":"full"}"#);
    assert!(review(&s).full.unwrap().contains("\"id\": \"demo-scoped\""));
    assert_eq!(review(&s).reload, Some(false), "Reload, and it can be pressed");
    s.jobs.set_inline(false);
    act(&mut s, r#"{"op":"reload"}"#);
    assert!(review(&s).loading, "the context is read again");
    assert_eq!(review(&s).reload, Some(true));
    // Only a request scoped to routes reads a context to reload.
    assert_eq!(review(&reviewing("demo-request")).reload, None);
}

/// *Later*, *Deny*, and the button's own words.
#[test]
fn later_deny_and_the_buttons_words() {
    let mut s = reviewing("demo-scoped");
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    let words = |s: &State| review(s).approve.title;
    assert_eq!(words(&s), "Approve use & sharing");
    act(&mut s, r#"{"op":"toggle","toggle":"sharing"}"#);
    assert_eq!(words(&s), "Approve use only");
    act(&mut s, r#"{"op":"toggle","toggle":"use"}"#);
    assert_eq!(words(&s), "Approve");
    act(&mut s, r#"{"op":"toggle","toggle":"sharing"}"#);
    assert_eq!(words(&s), "Approve sharing");
    assert_eq!(review(&reviewing("demo-request")).approve.title, "Approve");
    let r = review(&s);
    assert_eq!(r.deny.title, "Deny");
    assert!(!r.later && !r.deny.disabled);
    let a11y = scene(s);
    says(&a11y, &["Later", "Deny", "Approve sharing"]);
    never_says(&a11y, &["Close", "Back to requests", "Review selected", "Done"]);
}

/// Certificate picker, fingerprint, *I reviewed the certificate and trust this host.*
#[test]
fn a_certificate_to_trust() {
    let mut s = reviewing("demo-trust");
    let ReviewBody::Trust { certificate, fingerprint, checked } = review(&s).body else { panic!("trust") };
    assert_eq!(certificate.title, "preview.example.test");
    assert_eq!(fingerprint.as_deref(), Some("4a00611bde40495298203be4edf10c55"));
    assert!(!checked);
    assert_eq!(titles(&s, ReviewPicker::Certificate), ["preview.example.test"]);
    assert!(review(&s).approve.disabled);
    assert_eq!(review(&s).note.as_deref(), Some("Review the certificate before allowing trust."));
    act(&mut s, r#"{"op":"toggle","toggle":"checked"}"#);
    assert!(!review(&s).approve.disabled);
    says(&scene(s), &["Certificate", "Fingerprint", "I reviewed the certificate and trust this host."]);
}

/// The consent text for leadership, API access and refresh, and *Read to the end to enable
/// approval.*
#[test]
fn consent_is_read_to_the_end() {
    let s = reviewing("demo-consent");
    let r = review(&s);
    assert!(matches!(r.body, ReviewBody::Consent { refresh: false }));
    assert_eq!((r.approve.title.as_str(), r.approve.disabled), ("Enable API access", true));
    assert_eq!(r.note.as_deref(), Some("Read to the end to enable approval."));
    assert!(r.duration.is_none() && !r.full_request);
    // Drawn, the text is short enough to end in view: approving is on.
    let mut rt = runtime(s);
    rt.frame(1.0);
    rt.frame(2.0);
    says(&rt.a11y_json(), &["The requester will be able to use the Discobox API."]);
    assert!(!review(&rt.state).approve.disabled);

    let s = reviewing_changed("demo-consent", |i| {
        if i.key.id == "demo-consent" {
            i.key.kind = "adoption".into();
        }
    });
    assert_eq!(review(&s).approve.title, "Allow leadership");
    says(&scene(s), &["This request lets the requester manage the task named below."]);

    let mut s = reviewing_changed("demo-consent", |i| {
        if i.key.id == "demo-consent" {
            i.key.kind = "refresh".into();
        }
    });
    let r = review(&s);
    assert!(matches!(r.body, ReviewBody::Consent { refresh: true }));
    assert_eq!((r.approve.title.as_str(), r.deny.title.as_str()), ("Update credential", "Dismiss request"));
    s.approvals.edit(ReviewEdit::ConsentPosition { position: 0.0, viewport: false });
    s.approvals.edit(ReviewEdit::ConsentPosition { position: 10.0, viewport: true });
    assert_eq!(review(&s).note.as_deref(), Some("Enter a replacement token of at most 64 KiB."));
    let a11y = scene(s);
    says(&a11y, &["Enter a replacement for the shared credential.", "Token"]);
}

/// The fingerprint check, and the message when the request changed.
#[test]
fn a_changed_context_is_refused_and_says_so() {
    let mut s = super::approvals_bound::read_in_an_older_context();
    s.open_approvals();
    let key = key_of(&s, "demo-scoped");
    s.select_need(key.clone());
    for t in 6..10 {
        s.tick(f64::from(t));
    }
    s.approvals.edit(ReviewEdit::PickSecret("demo-token".into()));
    let bound = review(&s).bound;
    act(&mut s, &format!(r#"{{"op":"answer","deny":false,"bound":"{bound}"}}"#));
    for t in 10..14 {
        s.tick(f64::from(t));
    }
    let r = review(&s);
    assert!(r.error.as_deref().is_some_and(|e| e.contains("changed")), "{:?}", r.error);
    assert!(s.approvals.rows().any(|row| row.key == key), "nothing was approved");
}

/// *This request has already been answered.*
#[test]
fn a_request_answered_elsewhere_while_reviewed() {
    let mut s = reviewing("demo-scoped");
    let items: Vec<_> = s.approvals.host_items("demo").filter(|i| i.key.id != "demo-scoped").cloned().collect();
    let generation = s.hosts[0].generation();
    s.apply(
        crate::features::approvals::ApprovalsMsg {
            host: "demo".into(),
            generation,
            update: crate::features::approvals::Update::Inbox(Ok(items)),
        }
        .into(),
        20.0,
    );
    let m = asks_page::model(&s);
    assert_eq!(m.answered.as_deref(), Some("This request has already been answered."));
    says(&scene(s), &["This request has already been answered.", "Next request"]);
}
