//! The asks lane's `--snap` scenes (Act 6, SPEC §8): each one it adds, light and dark, goes here.

use super::*;
use crate::ledger::Purpose;

pub(super) const SCENES: Scenes<State> = &[
    ("needs-you-managers", |s| needs_you_scene(s, false)),
    ("needs-you-answered", |s| needs_you_scene(s, true)),
    ("review-options", review_options),
    ("review-narrow", review_narrow),
    ("review-credential", review_credential),
    ("review-github-setup", review_github_setup),
];

/// *Connect GitHub* on web-manager's request with no App that can sign in (board 29): the App's
/// setup in the review's place, owned by acme as the request needs.
fn review_github_setup(s: &mut State) {
    review_credential(s);
    s.prefs.github_apps = vec![crate::prefs::GithubApp {
        client_id: "Iv23old".into(),
        slug: "discobox-old".into(),
        name: "discobox-old".into(),
        stage: "ready".into(),
        missing: true,
        ..Default::default()
    }];
    s.jobs.set_inline(true);
    s.open_github_setup(crate::features::github::in_review::SetupStart::Connect { bot: false });
    // The name a person would see, not this machine's user's.
    s.github_setup.form.app_name = rune::TextEdit::new("discobox-acme");
    hold(s, 0.0, 2);
    s.jobs.set_inline(false);
}

/// web-manager's GitHub request reviewed on the Needs you page (board 28): two logins reach all
/// it asks for, so none is chosen; one sign-in ended; a token reaches acme/web only.
pub(crate) fn review_credential(s: &mut State) {
    demo_scene(s);
    let client = Arc::new(DemoClient::new(false).with_credential_choice());
    s.hosts.replace(vec![Host::new("demo", "Demo computer", "demo://", true, client)]);
    connect_demo(s, 4);
    let server = s.hosts[0].server_key();
    for id in ["demo-manager", "demo-web-manager"] {
        s.ledger.record(&server, id, Purpose::Manager);
    }
    let app = |slug: &str, logins: &[&str]| crate::prefs::GithubApp {
        client_id: format!("Iv23{slug}"),
        slug: slug.into(),
        name: slug.into(),
        stage: "ready".into(),
        logins: logins.iter().map(|l| (*l).to_owned()).collect(),
        ..Default::default()
    };
    s.prefs.github_apps =
        vec![app("discobox-acme", &["github-bill", "github-bot-acme-bot"]), app("discobox", &["github-bill-oss"])];
    s.jobs.set_inline(true);
    s.open_needs_you();
    hold(s, 0.0, 2);
    let key = s.approvals.rows().find(|r| r.key.id == "demo-ask-github").map(|r| r.key.clone());
    if let Some(key) = key {
        s.select_need(key);
        hold(s, 0.0, 2);
    }
    s.jobs.set_inline(false);
}

/// A request scoped to routes reviewed on the Needs you page (SPEC §5, board 31): a credential
/// chosen and *More options* open.
pub(crate) fn review_options(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_approvals();
    hold(s, 0.0, 2);
    let key = s.approvals.rows().find(|r| r.key.id == "demo-scoped").map(|r| r.key.clone());
    if let Some(key) = key {
        s.select_need(key);
        hold(s, 0.0, 2);
        s.approvals.edit(crate::features::approvals::ReviewEdit::PickSecret("demo-token".into()));
        s.approvals.edit(crate::features::approvals::ReviewEdit::ToggleAdvanced);
    }
    s.jobs.set_inline(false);
}

/// [`review_options`] with the sidebar as wide as it goes, so the review has little room.
fn review_narrow(s: &mut State) {
    review_options(s);
    s.set_shell_sidebar_width(Some(600.0), 1320.0, false);
    s.tick(1.0);
}

/// The demo with terraform-manager's and web-manager's tasks asking (`DemoClient::with_asks`),
/// both managers made on this desktop.
pub(crate) fn needs_you_demo(s: &mut State) {
    demo_scene(s);
    let client = Arc::new(DemoClient::new(false).with_asks());
    s.hosts.replace(vec![Host::new("demo", "Demo computer", "demo://", true, client)]);
    connect_demo(s, 4);
    let server = s.hosts[0].server_key();
    for id in ["demo-manager", "demo-web-manager"] {
        s.ledger.record(&server, id, Purpose::Manager);
    }
    s.jobs.set_inline(false);
}

/// The Needs you page on its first request; `answered`, after it was approved in its sheet.
pub(crate) fn needs_you_scene(s: &mut State, answered: bool) {
    needs_you_demo(s);
    s.jobs.set_inline(true);
    s.open_needs_you();
    hold(s, 0.0, 2);
    if answered && let Some(key) = s.needs_you.selected().cloned() {
        approve_in_review(s, key);
    }
    s.jobs.set_inline(false);
}

/// `key` reviewed on the page, the demo's token picked (the demo's review offers only that one),
/// and approved: the page is left to say what happened.
pub(crate) fn approve_in_review(s: &mut State, key: crate::features::approvals::Key) {
    s.review_approval_row(key);
    hold(s, 0.0, 2);
    s.approvals.edit(crate::features::approvals::ReviewEdit::PickSecret("demo-token".into()));
    s.answer_approval(false);
    hold(s, 0.0, 4);
}

/// A second computer, `Lab`, with the same managers and asks, terraform-manager made here.
pub(crate) fn add_asks_lab(s: &mut State) {
    let client = Arc::new(DemoClient::new(false).with_asks());
    s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
    s.jobs.set_inline(true);
    s.connect("lab");
    hold(s, 0.0, 6);
    let server = s.host("lab").expect("the lab").server_key();
    s.ledger.record(&server, "demo-manager", Purpose::Manager);
    s.jobs.set_inline(false);
}

/// The demo's credential choice from a client that says it is a computer, so the GitHub setup
/// writes preferences as on a real one. It reaches no server and no GitHub (the tests).
#[cfg(test)]
pub(crate) fn posing_as_computer(s: &mut State) {
    let client = DemoClient::new(false).with_credential_choice().posing_as_computer();
    *s.hosts[0].client_mut() = Arc::new(client);
}

/// The demo computer's requests, each read again (`ApprovalContext`) as asking for somewhere else
/// than the list said (the tests).
#[cfg(test)]
pub(crate) fn request_moves_when_read_again(s: &mut State) {
    struct Moved(Arc<dyn crate::client::Client>);
    impl crate::client::Client for Moved {
        fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
            let body = self.0.perform(request)?;
            if request.operation != crate::client::Operation::ApprovalContext {
                return Ok(body);
            }
            let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
            v["request"]["use"] = serde_json::json!({"routes": ["GET api.github.com/repos/other/place/**"]});
            Ok(serde_json::to_vec(&v).unwrap_or(body))
        }
    }
    let inner = s.hosts[0].transport().clone();
    *s.hosts[0].client_mut() = Arc::new(Moved(inner));
}
