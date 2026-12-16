use super::*;

/// The demo and a second computer, Lab, each offering the demo harness.
fn two_computers_for_onboarding() -> State {
    let mut s = shell();
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
    s.hosts.add(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
    s.connect_all();
    for t in 0..10 {
        s.tick(f64::from(t));
    }
    for h in ["demo", "lab"] {
        s.refresh_host(h);
    }
    s.tick(11.0);
    assert!(s.host("lab").unwrap().connection().is_connected());
    s
}

/// A Getting started box, stopped and not archived, on a computer.
fn plant_getting_started(s: &mut State, host: &str) -> crate::app::BoxRef {
    let mut b = s.host(host).unwrap().boxes().iter().find(|b| !b.is_archived() && b.meta.is_some()).unwrap().clone();
    b.id = format!("{host}-getting-started");
    b.display_name = "Getting started".into();
    b.meta.as_mut().unwrap().tags =
        Some(std::collections::BTreeMap::from([("onboarding".to_owned(), crate::ledger::desktop_id().to_owned())]));
    let address = s.host(host).unwrap().server_key();
    s.edit_host_inventory(host).unwrap().boxes_mut().push(b);
    // This desktop made it (its tag alone would prove nothing).
    s.ledger.record(&address, &format!("{host}-getting-started"), crate::ledger::Purpose::Onboarding);
    crate::app::BoxRef::new(host, &format!("{host}-getting-started"))
}

/// A Getting started box on one computer used to be every New manager's destination, whichever
/// computer was meant. Now it is found only on the computer a manager runs on, and the other
/// computers' are offered by name.
#[test]
fn a_getting_started_box_on_another_computer_does_not_hijack_new_manager() {
    let mut s = two_computers_for_onboarding();
    let old = plant_getting_started(&mut s, "lab");
    s.choose_onboarding_computer("demo");
    s.open_home();
    s.new_manager();
    assert!(matches!(
        s.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness)
    ));
    assert!(s.onboarding_box().is_none(), "none on Demo computer");
    assert_eq!(s.onboarding_computer().as_deref(), Some("demo"));
    let model = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert_eq!(model.elsewhere.len(), 1);
    assert_eq!(model.elsewhere[0].computer, "Lab");
    assert!(model.choices.iter().all(|c| c.host == "demo"), "only the picked computer's harnesses");
    assert_eq!(model.computers.len(), 2);
    let a11y = scene(s);
    says(&a11y, &["Getting started is already on Lab", "Continue on Lab", "Demo computer", "Lab"]);
    // Continuing it there goes to its conversation, on Lab.
    let mut s = two_computers_for_onboarding();
    plant_getting_started(&mut s, "lab");
    s.choose_onboarding_computer("demo");
    s.open_home();
    s.new_manager();
    s.continue_onboarding_on("lab");
    assert!(s.on_onboarding_agent());
    assert_eq!(s.onboarding.agent().clone(), Some(old));
}

/// With the computer picked, New manager resumes the Getting started box there, and the last
/// computer picked is where the next one starts.
#[test]
fn new_manager_resumes_on_the_picked_computer_and_remembers_it() {
    let mut s = two_computers_for_onboarding();
    let old = plant_getting_started(&mut s, "lab");
    s.choose_onboarding_computer("lab");
    s.open_home();
    s.new_manager();
    assert!(s.on_onboarding_agent());
    assert_eq!(s.onboarding.agent().clone(), Some(old));
    assert_eq!(s.prefs.shell_onboarding_computer.as_deref(), Some("lab"));
    // Without one on Lab, the harness step opens on Lab again, not on the first computer.
    let mut s = two_computers_for_onboarding();
    s.choose_onboarding_computer("lab");
    s.open_home();
    s.new_manager();
    assert_eq!(s.onboarding_harness().map(|(h, _)| h).as_deref(), Some("lab"));
    let model = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert!(model.computers.iter().any(|c| c.host == "lab" && c.selected));
    assert_eq!(model.computer.as_deref(), Some("Lab"));
    says(&scene(s), &["Harness on Lab", "Continue with Demo agent on Lab"]);
}

/// One computer, or one in scope: no picker, and that computer is the one.
#[test]
fn a_single_computer_in_scope_is_the_one_with_no_picker() {
    let s = shell();
    let model = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert!(model.computers.is_empty() && model.computer.is_none() && model.elsewhere.is_empty());
    let mut s = two_computers_for_onboarding();
    plant_getting_started(&mut s, "lab");
    s.choose_onboarding_computer("lab");
    s.set_scope(Some("demo".into()));
    assert_eq!(s.onboarding_computer().as_deref(), Some("demo"), "the scope decides");
    assert!(s.onboarding_box().is_none() && s.onboarding_box_elsewhere().is_empty());
    let model = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert!(model.computers.is_empty() && model.elsewhere.is_empty());
}

/// The box, the conversation, the confirmation and the manager are all on the picked computer.
#[test]
fn onboarding_runs_on_the_picked_computer_end_to_end() {
    let mut s = two_computers_for_onboarding();
    s.choose_onboarding_computer("lab");
    s.open_onboarding(crate::features::onboarding::Step::Harness);
    s.onboarding.set_api_unavailable(true);
    s.run_harness_check("lab", "demo-harness");
    for t in 0..30 {
        s.tick(10.0 + f64::from(t));
    }
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let agent = s.onboarding.agent().clone().expect("started");
    assert_eq!(agent.host, "lab");
    assert!(s.host("lab").unwrap().boxes().iter().any(|b| b.tag("onboarding").is_some()));
    assert!(s.host("demo").unwrap().boxes().iter().all(|b| b.tag("onboarding").is_none()));
    says(&scene_of(&mut s), &["Getting started with Demo agent", "on Lab"]);
    s.onboarding.set_proposal(Some(ready("lab manager")));
    s.tick(500.0);
    assert!(s.onboarding.sheet());
    says(&scene_of(&mut s), &["Create lab manager?", "Computer", "Lab"]);
    s.create_proposed_manager();
    for t in 0..10 {
        s.tick(600.0 + f64::from(t) * 5.0);
    }
    let made = |h: &str| s.host(h).unwrap().boxes().iter().any(|b| b.title() == "lab manager");
    assert!(made("lab") && !made("demo"), "the manager is made on the computer picked");
}

/// A manager that watches only the repository it works on doesn't say it twice.
#[test]
fn the_confirmation_does_not_repeat_works_on_as_watches() {
    let mut s = proposed_step();
    let p = s.onboarding.proposal_mut().as_mut().expect("proposed");
    p.watch = vec![p.repo.clone()];
    let a11y = scene(s);
    says(&a11y, &["Works on"]);
    never_says(&a11y, &["Watches"]);
}

/// *New manager* (Home, or the sidebar's +) starts from the default harness, whatever was picked
/// the last time.
#[test]
fn a_new_manager_starts_on_the_default_harness_not_the_last_pick() {
    let mut s = shell();
    let (host, default) = s.onboarding_harness().expect("a harness");
    let other = s.offered_harnesses().iter().find(|o| o.config.id != default).map(|o| o.config.id.clone()).unwrap();
    s.choose_onboarding_harness(&host, &other);
    assert_eq!(s.onboarding_harness().unwrap().1, other);
    s.open_home();
    s.new_manager();
    assert_eq!(s.onboarding_harness().unwrap().1, default);
}

/// The box was archived (or purged) while step 2 showed: step 1 with a note, not an error.
#[test]
fn an_archived_onboarding_box_sends_step_two_back_to_step_one_with_a_note() {
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    s.hosts[0].boxes_mut().retain(|b| b.id != agent.id);
    settle(&mut s, 200.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness));
    let a11y = scene(s);
    says(&a11y, &["The Getting started task is gone, so onboarding starts again here."]);
    never_says(&a11y, &["couldn’t be drawn"]);
    // Archived rather than gone is the same.
    let mut s = on_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    for b in s.hosts[0].boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
        b.runtime.state = "archived".into();
        b.runtime.display_state = Some("archived".into());
    }
    settle(&mut s, 200.0);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness));
}
