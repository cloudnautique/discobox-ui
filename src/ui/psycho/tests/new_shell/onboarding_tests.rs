use super::*;

#[test]
fn scene_harness_step() {
    let a11y = scene(harness_step());
    says(
        &a11y,
        &[
            "Step 1 of 2",
            "Set up a harness",
            "Every manager and task runs a harness: the coding agent that works in it.",
        ],
    );
    says(&a11y, &["Harness", "Demo agent", "Review agent", "Sign Demo agent in", "Check it runs"]);
    says(&a11y, &["Run the check", "Continue with Demo agent", "Cancel", "Signed in"]);
    says(&a11y, &["Run the check first: onboarding starts once the harness has answered."]);
    never_says(&a11y, &["Welcome back"]);
}

#[test]
fn the_harness_step_picks_a_harness_runs_its_check_and_cancels_to_home() {
    let mut rt = runtime(harness_step());
    // The default is picked; picking another changes what is signed in and checked.
    press(&mut rt, "onboarding-harness-demo-demo-review");
    assert_eq!(rt.state.onboarding_harness(), Some(("demo".into(), "demo-review".into())));
    press(&mut rt, "onboarding-harness-demo-demo-harness");
    press(&mut rt, "onboarding-check");
    for t in 1..=40 {
        rt.state.tick(f64::from(t));
        std::thread::sleep(std::time::Duration::from_millis(30));
        if rt
            .state
            .harness_check("demo", "demo-harness")
            .is_some_and(|c| c.outcome() != crate::features::harness::Outcome::Running)
        {
            break;
        }
    }
    rt.invalidate();
    rt.frame(rt.state.now + 0.03);
    let a11y = rt.a11y_json();
    says(&a11y, &["Start a harness-check task", "Read its answer"]);
    never_says(&a11y, &["Run the check first"]);
    press(&mut rt, "onboarding-cancel");
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::Home);
    // With no manager there is nowhere to cancel to.
    let mut s = harness_step();
    s.hosts[0].boxes_mut().retain(|b| !crate::features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
    never_says(&scene(s), &["Cancel"]);
}

fn onboarding_boxes(s: &State) -> Vec<&crate::model::Sandbox> {
    s.hosts[0].boxes().iter().filter(|b| b.tag(crate::features::onboarding::TAG).is_some()).collect()
}

#[test]
fn starting_onboarding_makes_one_tagged_box_with_the_prompt_and_opens_its_terminal() {
    let mut s = checked_step();
    s.start_onboarding();
    for t in 0..6 {
        s.tick(60.0 + f64::from(t));
    }
    let boxes = onboarding_boxes(&s);
    assert_eq!(boxes.len(), 1, "one onboarding task");
    assert_eq!(boxes[0].title(), "Getting started");
    assert_eq!(boxes[0].config.harness_config_id.as_deref(), Some("demo-harness"));
    assert!(
        crate::features::onboarding::PROMPT.contains("~/.discobox/proposals/"),
        "the prompt asks for the proposal file"
    );
    assert!(boxes[0].parent_sandbox_id.is_none());
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent));
    assert_eq!(s.selection.selected().map(|b| b.id.as_str()), Some(boxes[0].id.as_str()));
    // Pressing Start again goes back to the box and makes no second one.
    s.open_home();
    s.start_onboarding();
    for t in 0..4 {
        s.tick(70.0 + f64::from(t));
    }
    assert_eq!(onboarding_boxes(&s).len(), 1);
    assert_eq!(s.shell.page(), crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent));
}

fn api_step_two() -> State {
    let mut s = checked_step();
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    assert!(s.on_onboarding_agent());
    s
}

/// Getting started has the Discobox API: its agent makes the manager, and the app says so,
/// shows the draft read-only and never opens the confirmation sheet.
#[test]
fn getting_started_can_create_boxes_and_the_agent_makes_the_manager() {
    let mut s = api_step_two();
    let agent = s.onboarding.agent().clone().unwrap();
    assert!(s.find_box(&agent).unwrap().discobox_api == Some(true), "made with the Discobox API");
    assert!(s.agent_creates());
    let a11y = scene_of(&mut s);
    says(&a11y, &["It can create tasks for you", "Only you can approve access"]);
    // It has no GitHub access: nothing asks for it, and the panel has no Read access row.
    never_says(&a11y, &["Create it", "Read access", "Access request"]);
    assert!(s.approvals.rows().all(|r| r.key.id != "demo-onboarding-read"));
    // The agent drafts: the app shows it, read-only, and the budget as repositories are added.
    s.onboarding.set_proposal(crate::features::onboarding::Proposal::parse(
        r#"{"name":"triage","repo":"acme/web","watch":["acme/web","acme/api"],"self":"acme/manager-triage","policies":28,"files":["manager.yaml","roles/manager-request.json"],"ready":true}"#,
    ));
    s.onboarding.set_drafts(crate::features::onboarding::Drafts {
        yaml: Some("owner: acme\nrepos:\n  - name: acme/web\n".into()),
        diff: Some("-owner: you\n+owner: acme\n".into()),
    });
    assert!(s.proposal_waiting().is_none() && !s.onboarding.sheet(), "no confirmation sheet");
    let a11y = scene_of(&mut s);
    says(
        &a11y,
        &[
            "manager.yaml, as drafted",
            "owner: acme",
            "What it changes",
            "acme/manager-triage",
            "Files it changes in its copy (2)",
            "roles/manager-request.json",
        ],
    );
    says(&a11y, &["Claude Code, fixed", "28 of 31 policies: close to the limit", "must hold no personal data"]);
    s.onboarding.proposal_mut().as_mut().unwrap().policies = Some(33);
    says(&scene_of(&mut s), &["33 of 31 policies: over the limit"]);
    // The agent made the manager and let go of it: the app finds it by who created it.
    let host = s.hosts[0].id().to_owned();
    s.hosts[0].boxes_mut().extend(
        serde_json::from_value::<Vec<crate::model::Sandbox>>(serde_json::json!([{"id":"sbx_m","displayName":"triage",
            "createdBySandboxId": agent.id, "parentSandboxId": agent.id, "discoboxApi": true,
            "meta":{"tags":{"manager":""}},"runtime":{"state":"ready","displayState":"running"}}]))
        .unwrap(),
    );
    // Still the agent's child: it hasn't finished copying and released it, so it isn't offered.
    assert!(s.find_handed_manager().is_none(), "not handed over while the agent still parents it");
    s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "sbx_m").unwrap().parent_sandbox_id = None;
    assert!(s.find_handed_manager().is_some(), "handed over once it is released");
    s.tick(210.0);
    assert_eq!(s.onboarding.created().clone(), Some(BoxRef::new(&host, "sbx_m")));
    says(&scene_of(&mut s), &["Manager created", "Open terraform-manager", "approve it once in Needs you"]);
}

/// The sheet-made manager gets the agent's edited files once it runs, so both ways end the same.
#[test]
fn the_sheet_made_manager_gets_the_agents_edited_files() {
    let mut s = shell();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    std::fs::write(dir.join("MANAGER-NOTES.md"), "owner: acme\n").unwrap();
    s.onboarding.put_agent(Some(BoxRef::new("demo", "demo-api")));
    s.onboarding.set_created(Some(BoxRef::new("demo", "demo-manager")));
    s.onboarding.set_staged(Some(crate::features::onboarding::Staged::new(tmp, vec!["MANAGER-NOTES.md".into()])));
    s.jobs.set_inline(true);
    s.tick(10.0);
    s.tick(11.0);
    // The offline demo has no file transfer, so the copy is tried once and the person told;
    // a real server takes it ("Copied 1 edited file into the manager.").
    assert!(s.onboarding.staged().is_none(), "tried once, so nothing keeps retrying");
    let note = s.onboarding.files_note().clone().expect("the person is told");
    assert!(note.starts_with("Couldn’t copy the edited files into the manager."), "{note}");
    s.tick(12.0);
    assert_eq!(s.onboarding.files_note().as_deref(), Some(note.as_str()), "and it is not tried again");
    // A failed copy keeps the files, and says where, rather than deleting what the agent edited.
    assert!(dir.exists(), "the local copy is kept after a failed copy");
    assert!(note.contains(&dir.display().to_string()), "and the note says where: {note}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scene_onboarding_terminal_with_the_agents_request_pinned_under_it() {
    let mut s = checked_step();
    s.onboarding.set_api_unavailable(true); // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let a11y = scene(s);
    says(&a11y, &["Getting started with Demo agent", "Step 2 of 2 \u{b7} its live session in the onboarding task"]);
    says(
        &a11y,
        &[
            "Terminal",
            "Harness settings",
            "So far",
            "Repositories",
            "Fork",
            "Its own repo",
            "Read access",
            "Manager",
            "Its access",
        ],
    );
    says(&a11y, &["What it may do", "Discobox creates what you confirm, as you"]);
    says(
        &a11y,
        &["Access request \u{b7} Getting started", "Approve GitHub access", "Details\u{2026}", "Waiting for you"],
    );
    never_says(&a11y, &["Chat", "Welcome back"]);
}

#[test]
fn answering_the_agents_request_settles_read_access() {
    let mut s = checked_step();
    s.onboarding.set_api_unavailable(true); // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").expect("the agent asked").key.clone();
    let step = s.shell.page();
    s.review_approval_row(key);
    for t in 0..6 {
        s.tick(120.0 + f64::from(t) * 5.0);
    }
    assert_eq!(crate::ui::psycho::asks_page::model(&s).back.as_deref(), Some("Back to Getting started"));
    s.answer_approval(false);
    for t in 0..8 {
        s.tick(160.0 + f64::from(t) * 5.0);
    }
    // The answer goes back to the step it was asked from, as the sheet did (R4).
    assert_eq!(s.shell.page(), step);
    s.dismiss_proposal_sheet();
    let a11y = scene(s);
    never_says(&a11y, &["Waiting for you"]);
    says(&a11y, &["Answered"]);
}

#[test]
fn scene_the_agents_proposal_shows_a_card_with_create_it() {
    let mut s = proposed_step();
    assert!(s.onboarding.proposal().is_some(), "the proposal was read");
    s.dismiss_proposal_sheet();
    let a11y = scene(s);
    says(&a11y, &["New manager", "terraform-manager", "Works on", "acme/terraform-provider-acme"]);
    says(&a11y, &["Standing job", "Triage new issues every morning", "Source", "discobox-ai/factory-demo"]);
    says(&a11y, &["Created by", "You, in a task of its own", "Create it"]);
    says(&a11y, &["Proposed by Demo agent. Discobox creates it as you; the agent can\u{2019}t create tasks."]);
}

#[test]
fn create_it_makes_one_manager_box_tagged_and_not_a_child_of_the_onboarding_box() {
    let mut s = proposed_step();
    let before = manager_count(&s);
    s.create_proposed_manager();
    s.create_proposed_manager();
    for t in 0..4 {
        s.tick(300.0 + f64::from(t) * 6.0);
    }
    assert_eq!(manager_count(&s), before + 1, "pressing it twice made one");
    let target = s.onboarding.created().clone().expect("created");
    let h = s.host(&target.host).unwrap();
    let b = h.find(&target.id).unwrap();
    assert_eq!(b.tag("manager"), Some(""));
    assert_eq!(b.tag("factory"), Some("discobox-ai/factory-demo"));
    assert_eq!(b.tag("repo"), Some("acme/terraform-provider-acme"));
    assert!(b.parent_sandbox_id.is_none(), "a task of its own");
    // Onboarding winds itself down: the new manager is open, and the Getting started box is
    // archived (after the create, never before).
    assert_eq!(s.selection.selected().cloned(), Some(target.clone()));
    assert_eq!(s.shell.page(), crate::features::shell::Page::Box);
    assert!(!s.onboarding.sheet());
    let agent = s.onboarding.agent().clone().unwrap();
    for t in 0..4 {
        s.tick(400.0 + f64::from(t) * 6.0);
    }
    assert!(s.find_box(&agent).is_none_or(|b| b.is_archived()), "the Getting started task was archived");
}

/// cc2:M7: a note that only informs never turns Continue off once the check has passed, and one
/// that blocks it (the check hasn't run) still does.
#[test]
fn an_informational_note_does_not_disable_continue_after_a_passed_check() {
    use crate::ui::psycho::onboarding::harness_step;
    let mut s = checked_step();
    s.onboarding.set_note_for_test(Some("Getting started continues on Lab.".into()));
    let m = harness_step(&s, false);
    assert!(m.can_start, "the check passed");
    assert_eq!(m.start_note.as_deref(), Some("Getting started continues on Lab."), "and the note is still said");
    let unchecked = harness_step_model_unchecked();
    assert!(!unchecked.can_start, "no check yet: Continue is off");
}

fn harness_step_model_unchecked() -> crate::ui::psycho::onboarding::HarnessStepModel {
    crate::ui::psycho::onboarding::harness_step(&harness_step(), false)
}
