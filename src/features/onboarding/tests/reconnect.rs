//! Rule 1: an answer to something the server already did is recorded even when the connection it
//! came back on has been replaced; only what to show is decided afterwards.
use super::*;

fn connected() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    s
}

/// A Start whose answer arrives after the computer reconnected still records the box it made, opens
/// it, and leaves nothing for a second Start to duplicate.
#[test]
fn a_start_answered_over_a_new_connection_is_still_recorded_and_opened() {
    let mut s = connected();
    s.mark_check_passed("demo", "demo-harness");
    let mut made = s.hosts[0].boxes()[0].clone();
    made.id = "demo-started".into();
    let reply = started_on(&mut s, "demo", Ok(made));
    *s.hosts[0].generation_mut() += 1;
    s.apply_onboarding(reply);
    let address = s.hosts[0].server_key();
    assert!(s.ledger.has(&address, "demo-started", crate::ledger::Purpose::Onboarding), "recorded");
    assert_eq!(s.onboarding.agent, Some(BoxRef::new("demo", "demo-started")), "and it is the conversation");
    assert!(s.hosts[0].boxes().iter().any(|b| b.id == "demo-started"), "and listed");
    assert!(s.onboarding.starting.is_none(), "so Start isn't offered again");
    assert_eq!(s.onboarding_box().map(|(b, _)| b.id), Some("demo-started".into()), "found by the next Start");
}

/// The computer is gone when the answer comes: the box is still recorded for its server.
#[test]
fn a_start_answered_after_its_computer_was_removed_is_still_recorded() {
    let mut s = connected();
    s.mark_check_passed("demo", "demo-harness");
    let mut made = s.hosts[0].boxes()[0].clone();
    made.id = "demo-started".into();
    let reply = started_on(&mut s, "demo", Ok(made));
    let address = s.hosts[0].server_key();
    *s.hosts[0].id_mut() = "other".into();
    s.apply_onboarding(reply);
    assert!(s.ledger.has(&address, "demo-started", crate::ledger::Purpose::Onboarding));
}

fn creating(s: &mut State) -> (crate::features::onboarding::CreatedReply, std::path::PathBuf) {
    let live: Vec<_> = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).map(|b| b.id.clone()).collect();
    let agent = BoxRef::new("demo", &live[0]);
    // This desktop made it, so the sync that runs on every tick keeps it as the conversation.
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &agent.id, crate::ledger::Purpose::Onboarding);
    s.set_onboarding_agent(&agent);
    s.apply_proposal(reply_for(s, agent, s.onboarding.attempt, Some(ready())));
    let source = s.onboarding_source().unwrap();
    s.onboarding.creating = true;
    let p = ready();
    let dir = crate::features::onboarding::stage_dir().unwrap();
    std::fs::write(dir.path().join("x.md"), "edited").unwrap();
    let staged = crate::features::onboarding::Staged::new(dir, vec!["x.md".into()]);
    let folder = staged.path().to_path_buf();
    let mut made = s.hosts[0].boxes()[0].clone();
    made.id = "demo-new-manager".into();
    made.meta = Some(crate::model::Metadata {
        name: Some(p.name.clone()),
        tags: Some(crate::features::onboarding::manager_tags(&p)),
        ..Default::default()
    });
    let reply = crate::features::onboarding::CreatedReply {
        host: "demo".into(),
        generation: s.hosts[0].generation(),
        server: s.hosts[0].server_key(),
        project: s.hosts[0].project_id().unwrap().to_owned(),
        source,
        tags: crate::features::onboarding::manager_tags(&p),
        proposal: p,
        staged: Some(staged),
        made: None,
        left_behind: Vec::new(),
        result: Ok(made),
    };
    (reply, folder)
}

/// *Create it* answered after a reconnect: the manager is recorded, its files are kept for the
/// copy, it is listed and shown, and "Create it" does not offer a second one.
#[test]
fn a_create_answered_over_a_new_connection_keeps_the_manager_and_its_files() {
    let mut s = connected();
    let (reply, folder) = creating(&mut s);
    *s.hosts[0].generation_mut() += 1;
    s.apply_manager_created(reply);
    let address = s.hosts[0].server_key();
    assert!(s.ledger.has(&address, "demo-new-manager", crate::ledger::Purpose::Manager));
    assert_eq!(s.onboarding.created, Some(BoxRef::new("demo", "demo-new-manager")), "no second create");
    assert!(s.onboarding.staged.is_some(), "the edited files wait for the copy");
    assert!(folder.exists());
    assert!(s.hosts[0].boxes().iter().any(|b| b.id == "demo-new-manager"));
    assert!(!s.onboarding.creating);
}

/// cx4:t2. The peer moves to project B before project A's manager answers: the server did make
/// it, so it is recorded, but it is not listed, selected, named or delivered in B.
#[test]
fn a_manager_answered_after_the_computer_moved_to_another_project_is_not_published() {
    let mut s = connected();
    let (mut reply, folder) = creating(&mut s);
    // The server made it without its tags: in A, the app would go on to name it.
    reply.result = reply.result.map(|mut b| {
        b.meta = None;
        b
    });
    *s.hosts[0].project_id_mut() = Some("another-project".into());
    s.apply_manager_created(reply);
    let address = s.hosts[0].server_key();
    assert!(s.ledger.has(&address, "demo-new-manager", crate::ledger::Purpose::Manager), "rule 1: recorded");
    assert!(!s.hosts[0].boxes().iter().any(|b| b.id == "demo-new-manager"), "not listed in B");
    assert!(s.onboarding.created.is_none() && !s.onboarding.creating, "not this conversation's manager");
    assert!(s.pending_deliveries.is_empty(), "no delivery is queued");
    assert!(folder.exists(), "its files are kept");
    let (note, _) = s.notice.clone().expect("it says what exists");
    assert!(note.contains("no longer on"), "{note}");
}

/// Refuses every naming and records the project each one was sent to.
struct NamingRefused {
    inner: Arc<dyn crate::client::Client>,
    projects: std::sync::Mutex<Vec<Option<String>>>,
}

impl crate::client::Client for NamingRefused {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        if request.operation == crate::client::Operation::BoxAction && request.action.as_deref() == Some("meta") {
            self.projects.lock().unwrap().push(request.project_id.clone());
            return Err(crate::client::ClientError::new("naming refused"));
        }
        self.inner.perform(request)
    }
}

/// cx5:t1. Naming fails in project A; the computer moves to B; Try again must not name A's box
/// through B.
#[test]
fn a_naming_retry_goes_only_to_the_project_the_box_was_made_in() {
    let mut s = connected();
    let inner = s.hosts[0].transport().clone();
    let client = Arc::new(NamingRefused { inner, projects: Default::default() });
    *s.hosts[0].client_mut() = client.clone();
    let (mut reply, _folder) = creating(&mut s);
    reply.result = reply.result.map(|mut b| {
        b.meta = None;
        b
    });
    s.apply_manager_created(reply);
    s.tick(1.0);
    assert_eq!(client.projects.lock().unwrap().len(), 1, "the first naming was tried, in A");
    assert!(s.onboarding.create_error.is_some() && !s.onboarding.creating);
    let a = client.projects.lock().unwrap()[0].clone();
    *s.hosts[0].project_id_mut() = Some("another-project".into());
    s.now += 10.0;
    s.tick_onboarding();
    s.act_onboarding(crate::features::onboarding::OnboardingAction::Create { shown: s.confirmation() });
    assert_eq!(client.projects.lock().unwrap().as_slice(), [a], "nothing was sent to B");
    assert!(!s.onboarding.creating, "and nothing says it is under way");
}

/// F2. A naming that can't be retried where the computer is now offers Dismiss: the press drops
/// the pending naming and says so, sends nothing, and the card goes back to a plain *Create it*.
#[test]
fn a_refused_naming_retry_offers_dismiss_and_dismissing_drops_it() {
    let mut s = connected();
    let inner = s.hosts[0].transport().clone();
    let client = Arc::new(NamingRefused { inner, projects: Default::default() });
    *s.hosts[0].client_mut() = client.clone();
    let (mut reply, _folder) = creating(&mut s);
    reply.result = reply.result.map(|mut b| {
        b.meta = None;
        b
    });
    s.apply_manager_created(reply);
    s.tick(1.0);
    assert!(!s.onboarding.naming_blocked(&s.view()), "where it was made, Try again can work");
    let before = s.confirmation();
    *s.hosts[0].project_id_mut() = Some("another-project".into());
    assert!(s.onboarding.naming_blocked(&s.view()), "elsewhere, it can't");
    assert_ne!(before, s.confirmation(), "the press is bound to Dismiss, not to Try again");
    s.notice = None;
    s.act_onboarding(crate::features::onboarding::OnboardingAction::Create { shown: s.confirmation() });
    assert_eq!(client.projects.lock().unwrap().len(), 1, "nothing was sent");
    assert!(s.onboarding.manager_meta.is_none() && s.onboarding.create_error.is_none(), "dropped");
    assert!(!s.onboarding.naming_blocked(&s.view()));
    assert!(s.notice.is_some(), "it says what it did");
}

/// cx5:t2. A secret saved in A, with the box made or not, is not adopted by B's GitHub state: the
/// reply says what exists and the choice for B is untouched.
#[test]
fn a_secret_saved_in_another_project_is_not_kept_for_this_one() {
    for failed in [false, true] {
        let mut s = connected();
        let (mut reply, _folder) = creating(&mut s);
        reply.made = Some(("secret-a".into(), "github-a".into()));
        reply.left_behind = vec![("old-secret".into(), "delete refused".into())];
        if failed {
            reply.result = Err(crate::client::ClientError::new("create refused"));
        }
        *s.hosts[0].project_id_mut() = Some("another-project".into());
        s.apply_manager_created(reply);
        assert!(s.github.made().is_none(), "failed {failed}: secret-a is not B's to retry with or delete");
        assert!(!s.onboarding.creating, "failed {failed}");
        let (note, _) = s.notice.clone().expect("it says what exists");
        assert!(note.contains("github-a"), "failed {failed}: {note}");
        assert!(note.contains("old-secret") && note.contains("delete refused"), "failed {failed}, left behind: {note}");
    }
}

/// The computer is gone when the create answers: the files are kept and the person is told.
#[test]
fn a_create_answered_after_its_computer_went_keeps_the_files_and_says_so() {
    let mut s = connected();
    let (reply, folder) = creating(&mut s);
    let address = s.hosts[0].server_key();
    *s.hosts[0].id_mut() = "other".into();
    s.apply_manager_created(reply);
    assert!(s.ledger.has(&address, "demo-new-manager", crate::ledger::Purpose::Manager));
    assert!(folder.exists(), "the folder isn't deleted with the reply");
    let (note, _) = s.notice.clone().expect("it says what exists");
    assert!(note.contains(&folder.display().to_string()), "{note}");
}

/// Naming and tagging the manager finishing on another connection still ends "Creating…".
#[test]
fn a_naming_answered_over_a_new_connection_ends_creating() {
    let mut s = connected();
    let (mut reply, _folder) = creating(&mut s);
    // The server made it without its tags, so the app names it.
    let known = s.hosts[0].boxes().iter().filter(|b| !b.is_archived()).nth(1).unwrap().id.clone();
    reply.result = reply.result.map(|mut b| {
        b.meta = None;
        b.id = known.clone();
        b
    });
    s.apply_manager_created(reply);
    assert!(s.onboarding.creating, "naming is under way");
    *s.hosts[0].generation_mut() += 1;
    s.tick(1.0);
    s.tick(2.0);
    assert!(!s.onboarding.creating, "the card isn't stuck on Creating…");
    assert_eq!(s.onboarding.created, Some(BoxRef::new("demo", &known)));
}

/// A manager made from a repository waits in `awaiting_source` until the server is asked to take
/// it: the onboarding create asks, as the New box sheet does (cx2:t14, t88).
#[test]
fn a_manager_made_from_a_cached_repository_has_its_source_delivered() {
    cached_delivery(false);
}

/// cx3:t20, t21. A sparse inventory event lists the box before the create's reply: the delivery
/// still goes out, because the receipt (not the sparse row) says it is cache-backed.
#[test]
fn a_cache_delivery_is_sent_when_an_inventory_event_listed_the_box_first() {
    cached_delivery(true);
}

fn cached_delivery(event_first: bool) {
    use crate::client::{Client, Operation, Request};
    use std::sync::Mutex;

    struct Recording {
        demo: crate::client::DemoClient,
        delivered: Mutex<Vec<Option<String>>>,
    }
    impl Client for Recording {
        fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
            if request.operation == Operation::DeliverSource {
                self.delivered.lock().unwrap().push(request.sandbox_id.clone());
                return Ok(b"{}".to_vec());
            }
            self.demo.perform(request)
        }
    }

    let server = Arc::new(Recording { demo: crate::client::DemoClient::new(false), delivered: Mutex::new(Vec::new()) });
    let host = crate::app::Host::new("demo", "Demo computer", "demo://", true, server.clone());
    let mut s = State::new(vec![host], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    s.tick(0.0);
    s.tick(0.0);
    let (mut reply, _folder) = creating(&mut s);
    reply.result = reply.result.map(|mut b| {
        b.config.source =
            Some(serde_json::json!({"kind": "git", "delivery": "cache", "url": "https://example.test/o/p.git"}));
        b
    });
    if event_first {
        let mut sparse = s.hosts[0].boxes()[0].clone();
        sparse.id = "demo-new-manager".into();
        sparse.config.source = None;
        s.hosts[0].boxes_mut().push(sparse);
    }
    // After a reconnect too: the delivery is asked of the connection that stands.
    *s.hosts[0].generation_mut() += 1;
    s.apply_manager_created(reply);
    for _ in 0..3 {
        s.tick(0.0);
    }
    assert_eq!(*server.delivered.lock().unwrap(), vec![Some("demo-new-manager".to_owned())]);
}
