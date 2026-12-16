use super::*;

/// The script draws again only when its model changes, and the terminal slot is Rust's: the
/// model has to move with the terminal, or the pane stays on "Loading the terminal…".
#[test]
fn step_two_draws_again_when_its_terminal_changes() {
    use std::hash::{Hash, Hasher};
    let mut s = on_step_two();
    let hash = |s: &State| {
        let (h, b) = crate::ui::psycho::onboarding::agent_box(s).expect("step 2 shows its task");
        let mut hasher = std::hash::DefaultHasher::new();
        crate::ui::psycho::onboarding::agent_step(s, h, b, false).hash(&mut hasher);
        hasher.finish()
    };
    let before = hash(&s);
    assert!(s.terminal().is_some(), "the demo task has a terminal here");
    s.terminal_mut().unwrap().output(b"hello from the agent");
    assert_ne!(before, hash(&s), "new terminal output moves the model");
}

fn drew_step_two(s: State) {
    let a11y = scene(s);
    says(&a11y, &["Getting started with Demo agent"]);
    never_says(&a11y, &["couldn’t be drawn"]);
}

/// After an app restart: nothing in memory but the box on the server. *Resume onboarding* (and
/// step 2 itself) finds it, selects it and draws it.
#[test]
fn step_two_after_a_restart_finds_the_box_from_the_server_and_resume_opens_it() {
    let mut s = on_step_two();
    let id = s.onboarding.agent().clone().unwrap();
    // A restart: no agent, no selection, Home.
    s.onboarding.put_agent(None);
    s.open_home();
    settle(&mut s, 200.0);
    assert_eq!(s.onboarding.agent().clone(), Some(id.clone()), "adopted from the inventory on startup");
    assert_eq!(s.shell.page(), crate::features::shell::Page::Home);
    // Resume.
    s.onboarding.put_agent(None);
    s.start_onboarding();
    assert!(s.on_onboarding_agent());
    assert_eq!(s.selection.selected().cloned(), Some(id.clone()));
    settle(&mut s, 260.0);
    drew_step_two(s);
    // Landing on step 2 with no agent and no selection (a page restored without them) heals.
    let mut s = on_step_two();
    s.onboarding.put_agent(None);
    s.selection.deselect();
    settle(&mut s, 200.0);
    assert!(s.on_onboarding_agent(), "adopted and selected on the next tick");
    drew_step_two(s);
}

/// A refresh that drops the selection, or a generation bump that empties the inventory while the
/// computer reconnects, never shows an error: it draws, then comes back to the box.
#[test]
fn a_dropped_selection_or_a_reconnect_returns_to_the_box_without_an_error() {
    let mut s = on_step_two();
    s.selection.deselect();
    settle(&mut s, 200.0);
    assert!(s.on_onboarding_agent(), "re-selected");
    drew_step_two(s);
    // The computer reconnects: its inventory is empty and unread for a moment.
    let mut s = on_step_two();
    let boxes = std::mem::take(s.hosts[0].boxes_mut());
    *s.hosts[0].loaded_mut() = false;
    s.selection.deselect();
    s.tick(300.0);
    assert_eq!(
        s.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent),
        "not bounced"
    );
    let a11y = scene(s);
    never_says(&a11y, &["couldn’t be drawn"]);
    let mut s = on_step_two();
    s.hosts[0].boxes_mut().clear();
    *s.hosts[0].loaded_mut() = false;
    s.selection.deselect();
    s.tick(300.0);
    *s.hosts[0].boxes_mut() = boxes;
    *s.hosts[0].loaded_mut() = true;
    settle(&mut s, 320.0);
    assert!(s.on_onboarding_agent(), "back on the task once it is listed again");
    drew_step_two(s);
}

/// Home and any other box leave step 2 cleanly; the Getting started row comes back to it.
#[test]
fn leaving_step_two_and_coming_back_through_the_sidebar_row() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    let other = s.hosts[0]
        .boxes()
        .iter()
        .find(|b| b.id != agent.id && b.tag("onboarding").is_none() && !b.is_archived())
        .map(|b| crate::app::BoxRef::new(s.hosts[0].id(), &b.id))
        .expect("another task");
    s.select(other.clone());
    settle(&mut s, 200.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Box, "another task leaves the page");
    assert_eq!(s.selection.selected().cloned(), Some(other));
    assert!(!s.on_onboarding_agent());
    // The Getting started row returns to step 2.
    s.select(agent.clone());
    settle(&mut s, 220.0);
    assert!(s.on_onboarding_agent());
    drew_step_two(s);
    // Home leaves it too, and the agent is remembered.
    let mut s = on_step_two();
    s.open_home();
    settle(&mut s, 200.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Home);
    assert!(s.selection.selected().is_none());
    assert!(!s.on_onboarding_agent());
}

/// A box that is only *named* Getting started (no tag, no recorded id) is not onboarding's: an
/// ordinary box can be called that (review #5). Onboarding asks before going on with it, never
/// records it, and never archives it when the manager is made.
#[test]
fn a_box_only_named_getting_started_is_asked_about_and_never_archived() {
    use crate::features::onboarding::Step;
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.meta.as_mut().unwrap().tags = None;
    }
    // The server keeps what it was told: an old build's box has no tag there either.
    let mut meta = crate::client::Request::new(crate::client::Operation::BoxAction)
        .project("demo")
        .sandbox(&agent.id)
        .action("meta");
    meta.name = Some("Getting started".into());
    meta.tags = Some(Default::default());
    s.hosts[0].transport().perform(&meta).unwrap();
    // A restart: nothing remembered.
    s.onboarding.put_agent(None);
    s.prefs.onboarding_box.clear();
    let address = s.hosts[0].server_key();
    s.ledger.forget(&address, &agent.id);
    s.selection.deselect();
    assert!(s.onboarding_box().is_none(), "a name alone is not onboarding's task");
    assert_eq!(s.onboarding_name_only().map(|(b, _)| b), Some(agent.clone()), "it is offered");
    settle(&mut s, 200.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(Step::Harness), "step 2 doesn't take it");
    assert!(
        s.prefs.onboarding_box.is_empty(),
        "nothing is recorded behind the person's back: {:?}",
        s.prefs.onboarding_box
    );
    let mut rt = runtime(s);
    rt.frame(0.5);
    says(&rt.a11y_json(), &["Continue this conversation"]);
    let mut s = rt.state;

    // The person says yes: it is used for this session, not recorded, and left alone at the end.
    s.adopt_onboarding_box();
    settle(&mut s, 200.0);
    assert_eq!(s.onboarding_box().map(|(b, _)| b), Some(agent.clone()));
    assert!(s.prefs.onboarding_box.is_empty(), "an adopted task is not recorded as onboarding's");
    assert!(s.onboarding_name_only().is_none());
    s.wind_down_onboarding(&BoxRef::new(&agent.host, "demo-manager"));
    let asked = s.boxes.pending().iter().any(|(b, a)| b == &agent && a == "archive");
    assert!(!asked, "winding down never archives a task onboarding didn't make");
    // Control: a box onboarding did make is archived.
    let mut t = on_step_two();
    let made = t.onboarding.agent().clone().unwrap();
    t.wind_down_onboarding(&BoxRef::new(&made.host, "demo-manager"));
    assert!(t.boxes.pending().iter().any(|(b, a)| b == &made && a == "archive"), "{:?}", t.boxes.pending());
}

/// A box that carries the `onboarding` tag, but not with this desktop's id (an older build's, or
/// another desktop's), proves nothing: a tag can be put on any box. It is asked about like a box
/// that is only named so, and never taken, recorded, opened on its own or archived.
#[test]
fn an_onboarding_tag_without_this_desktops_id_is_asked_about_and_never_taken() {
    use crate::features::onboarding::Step;
    // The last copies this desktop's own id, which is not a secret (sec:H2).
    for value in ["", "desktop-somebody-else", crate::ledger::desktop_id()] {
        let mut s = on_step_two();
        let agent = s.onboarding.agent().clone().unwrap();
        for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
            b.meta.as_mut().unwrap().tags = Some([("onboarding".to_owned(), value.to_owned())].into());
            b.display_name = "Something else".into();
            b.meta.as_mut().unwrap().name = Some("Something else".into());
        }
        // The server keeps what it was told.
        let mut meta = crate::client::Request::new(crate::client::Operation::BoxAction)
            .project("demo")
            .sandbox(&agent.id)
            .action("meta");
        meta.name = Some("Something else".into());
        meta.tags = Some([("onboarding".to_owned(), value.to_owned())].into());
        s.hosts[0].transport().perform(&meta).unwrap();
        s.onboarding.put_agent(None);
        s.prefs.onboarding_box.clear();
        let address = s.hosts[0].server_key();
        s.ledger.forget(&address, &agent.id);
        s.selection.deselect();
        assert!(s.onboarding_box().is_none(), "{value:?}: a tag alone is not onboarding's task");
        assert_eq!(s.onboarding_name_only().map(|(b, _)| b), Some(agent.clone()), "{value:?}: it is offered");
        settle(&mut s, 200.0);
        assert_eq!(
            s.shell.page(),
            crate::features::shell::Page::Onboarding(Step::Harness),
            "{value:?}: nothing opens it"
        );
        assert!(s.prefs.onboarding_box.is_empty(), "{value:?}: nothing is recorded");
        assert!(!s.ledger.has(&address, &agent.id, crate::ledger::Purpose::Onboarding), "{value:?}: never ledgered");
        s.adopt_onboarding_box();
        settle(&mut s, 200.0);
        assert!(s.prefs.onboarding_box.is_empty());
        s.wind_down_onboarding(&BoxRef::new(&agent.host, "demo-manager"));
        assert!(!s.boxes.pending().iter().any(|(b, a)| b == &agent && a == "archive"), "{value:?}: never archived");
    }
}

/// The id recorded when the box was made finds it even if it were renamed.
#[test]
fn the_recorded_id_finds_a_renamed_onboarding_box() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    assert_eq!(s.prefs.onboarding_box.get(&agent.host), Some(&agent.id), "recorded when it was made");
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.meta = None;
        b.display_name = "Renamed".into();
    }
    s.onboarding.put_agent(None);
    assert_eq!(s.onboarding_box().map(|(b, _)| b), Some(agent), "found by the recorded id");
}

/// Opening an untagged Getting started box from the sidebar goes to its step too, not to the
/// plain box page.
#[test]
fn the_sidebar_row_of_an_untagged_getting_started_box_opens_its_step() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.meta.as_mut().unwrap().tags = None;
    }
    s.open_home();
    s.onboarding.put_agent(None);
    s.prefs.onboarding_box.clear();
    s.select(agent.clone());
    settle(&mut s, 300.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent));
}

/// A Getting started box that has stopped (it idles out) is no dead end: step 2 says so and
/// offers to start it, and the terminal goes live again once it runs.
#[test]
fn step_two_with_a_stopped_box_says_so_and_offers_to_start_it() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.runtime.state = "ready".into();
        b.runtime.display_state = Some("stopped".into());
        b.runtime.runtime_state = Some("stopped".into());
    }
    let mut rt = rune::Runtime::new(s, crate::ui::view, (1320.0, 850.0), rune::Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let a11y = rt.a11y_json();
    says(&a11y, &["Getting started is stopped", "Start it"]);
    let mut s = rt.state;
    let before = s.boxes.pending().len();
    crate::ui::psycho::onboarding::apply(
        &mut s,
        crate::ui::psycho::model::Action::Onboarding {
            action: crate::features::onboarding::OnboardingAction::Resume {},
        },
    );
    assert!(s.boxes.pending().len() > before || s.notice.is_some(), "pressing it asks the task to start");
    assert!(s.onboarding.go_live(), "and the terminal goes live when it runs");
    let a11y = scene(on_step_two());
    never_says(&a11y, &["Start it", "is stopped"]);
}

/// The diagnostics log says which box was taken for Getting started and by which rule, or why
/// none was, and never a secret.
#[test]
fn the_diagnostics_log_explains_each_onboarding_box_decision() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.meta.as_mut().unwrap().tags = None;
    }
    s.onboarding.put_agent(None);
    s.prefs.onboarding_box.clear();
    settle(&mut s, 400.0);
    let log = crate::diag::lines().join("\n");
    assert!(log.contains("onboarding"), "{log}");
    assert!(log.contains(&agent.id) && log.contains("matched by name"), "{log}");
    assert!(log.contains("chose"), "{log}");
    // Archived: it says why it no longer counts.
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.runtime.state = "archived".into();
        b.runtime.display_state = Some("archived".into());
    }
    settle(&mut s, 500.0);
    let log = crate::diag::lines().join("\n");
    assert!(log.contains("not counted: archived") && log.contains("-> none"), "{log}");
}

#[test]
fn the_diagnostics_log_records_how_a_harness_sign_in_was_derived() {
    let s = shell();
    let (host, id) = s.onboarding_harness().unwrap();
    let config = s.offered_harnesses().iter().find(|o| o.config.id == id).unwrap().config.clone();
    let login = s.harness_login(&host, &config);
    let log = crate::diag::lines().join("\n");
    assert!(log.contains("signin") && log.contains("declared_secrets=[\"AGENT_TOKEN\"]"), "{log}");
    assert!(log.contains(login.title()), "{log}");
    assert!(!log.contains("ghp_"));
}

/// Step 1 with a Getting started box already there offers to continue in it, in words that say
/// what the button does ("Back to Claude Code" meant nothing to the person pressing it).
#[test]
fn step_one_with_an_existing_conversation_says_what_its_button_does() {
    let mut s = on_step_two();
    s.open_onboarding(crate::features::onboarding::Step::Harness);
    let a11y = scene(s);
    says(&a11y, &["Continue in Getting started"]);
    never_says(&a11y, &["Back to Demo agent", "Start onboarding with"]);
}

/// After a relaunch with a Getting started box still running, Home offers to continue in it,
/// and *New manager* goes straight to its conversation instead of through step 1 again.
#[test]
fn home_continues_in_an_existing_getting_started_box_and_skips_step_one() {
    let mut s = on_step_two();
    s.open_home();
    let model = super::home::model(&s, 1000.0, false);
    assert!(model.resume, "an existing task is offered");
    s.new_manager();
    assert!(s.on_onboarding_agent(), "straight to the conversation");
    assert!(matches!(
        s.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent)
    ));
}

#[test]
fn scene_home_offers_to_continue_in_getting_started() {
    let mut s = on_step_two();
    s.open_home();
    says(&scene(s), &["Continue in Getting started"]);
}

#[test]
fn home_starts_fresh_when_there_is_no_getting_started_box() {
    let mut s = shell();
    s.open_home();
    assert!(!super::home::model(&s, 1000.0, false).resume);
    s.new_manager();
    assert!(matches!(
        s.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness)
    ));
}
