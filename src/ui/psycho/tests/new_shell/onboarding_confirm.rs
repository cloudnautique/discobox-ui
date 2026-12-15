use super::*;

/// The agent marks its proposal ready while any page shows: the confirmation opens over it.
#[test]
fn the_confirmation_opens_over_whatever_page_shows_when_the_proposal_becomes_ready() {
    use crate::app::shell::HarnessTab;
    type Go = fn(&mut State);
    let pages: [(&str, Go); 4] = [
        ("step two", |_| {}),
        ("Home", |s| s.open_home()),
        ("Harnesses", |s| s.open_harnesses(HarnessTab::Harnesses)),
        ("another box", |s| {
            let agent = s.shell.onboarding.agent.clone().unwrap();
            let other = s.hosts[0]
                .boxes
                .iter()
                .find(|b| b.id != agent.id && b.tag("onboarding").is_none())
                .map(|b| crate::app::BoxRef::new(&s.hosts[0].id, &b.id))
                .unwrap();
            s.select(other);
        }),
    ];
    for (page, go) in pages {
        let mut s = on_step_two();
        go(&mut s);
        assert!(!s.shell.onboarding.sheet, "{page}: not before it is ready");
        s.shell.onboarding.proposal = Some(ready("home-lab manager"));
        s.tick(500.0);
        assert!(s.shell.onboarding.sheet, "{page}: the sheet opened");
        let a11y = scene(s);
        says(&a11y, &["Create home-lab manager?", "Create it", "Not now"]);
    }
}

/// Ready while the app was closed: the next start finds the box from the server, reads the
/// proposal and opens the sheet on Home.
#[test]
fn a_proposal_marked_ready_while_the_app_was_closed_opens_the_sheet_on_startup() {
    let mut s = proposed_step();
    s.dismiss_proposal_sheet();
    // A restart: nothing in memory, Home showing.
    let o = &mut s.shell.onboarding;
    o.proposal = None;
    o.agent = None;
    o.sheet = false;
    o.sheet_seen = None;
    s.open_home();
    for t in 0..6 {
        s.tick(700.0 + f64::from(t) * 7.0);
    }
    assert!(s.shell.onboarding.sheet, "opened from the proposal file on the box");
    assert_eq!(s.shell.page, crate::app::shell::Page::Home, "over Home, not instead of it");
    says(&scene(s), &["Create terraform-manager?", "Not now"]);
}

/// *Not now* closes the sheet and leaves *Needs you* items, in the sidebar and on Home, whose
/// *Review* reopens it; the Getting started row shows the proposal card with *Create it*.
#[test]
fn not_now_leaves_a_needs_you_item_that_reopens_the_sheet() {
    let mut s = proposed_step();
    assert!(s.shell.onboarding.sheet);
    s.dismiss_proposal_sheet();
    assert!(!s.shell.onboarding.sheet);
    for t in 0..4 {
        s.tick(800.0 + f64::from(t) * 7.0);
    }
    assert!(!s.shell.onboarding.sheet, "a later read doesn’t reopen what was put off");
    let need = crate::ui::psycho::shell::proposal_need(&s).expect("a Needs you item");
    assert_eq!((need.kind.as_str(), need.short.as_str()), ("proposal", "Manager proposal ready: terraform-manager"));
    // On Home and in the sidebar.
    let mut home = proposed_step();
    home.dismiss_proposal_sheet();
    home.open_home();
    let a11y = scene(home);
    says(&a11y, &["Manager proposal ready: terraform-manager", "Review"]);
    // Review reopens the sheet, from the same key the row dispatches.
    let mut s2 = proposed_step();
    s2.dismiss_proposal_sheet();
    s2.open_home();
    let key = crate::approvals::Key { host: need.host.clone(), kind: need.kind.clone(), id: need.id.clone() };
    s2.review_approval_row(key);
    assert!(s2.shell.onboarding.sheet);
    // The Getting started row: step 2 with the proposal card.
    let mut s3 = proposed_step();
    s3.dismiss_proposal_sheet();
    let agent = s3.shell.onboarding.agent.clone().unwrap();
    s3.open_home();
    s3.select(agent);
    for t in 0..3 {
        s3.tick(900.0 + f64::from(t) * 7.0);
    }
    says(&scene(s3), &["New manager", "Create it"]);
}

/// The Getting started box is archived only after the manager is made; a failed create keeps
/// it, shows the plain error and *Try again*, and the retry then winds onboarding down.
#[test]
fn create_it_archives_the_onboarding_box_only_after_the_manager_exists() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let agent_box = agent_of(&s);
    let agent = s.shell.onboarding.agent.clone().unwrap();
    let server = on_a_connected_computer(&mut s, false);
    server.fail_once.lock().unwrap().push(Operation::CreateBox);
    create_and_settle(&mut s);
    let archives = |server: &Server| {
        server
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.action.as_deref() == Some("archive") && r.sandbox_id.as_deref() == Some(agent.id.as_str()))
            .count()
    };
    assert!(s.shell.onboarding.created.is_none());
    assert_eq!(archives(&server), 0, "a failed create keeps the Getting started box");
    assert!(s.shell.onboarding.sheet, "the sheet stays, with the error");
    let said = s.shell.onboarding.create_error.clone().unwrap();
    assert!(said.contains("Couldn’t create the manager") && said.contains("the pool is busy"), "{said}");
    let a11y = scene_of_sheet(&s);
    says(&a11y, &["Couldn’t create the manager.", "Try again"]);
    restore_agent(&mut s, &agent_box);
    create_and_settle(&mut s);
    let manager = s.shell.onboarding.created.clone().expect("the retry made it");
    assert_eq!(s.selected, Some(manager), "the new manager is open");
    assert_eq!(archives(&server), 1, "then the Getting started box is archived, once");
    let order: Vec<_> = server.asked.lock().unwrap().iter().map(|r| (r.operation, r.action.clone())).collect();
    let create = order.iter().rposition(|(op, _)| *op == Operation::CreateBox).unwrap();
    let archive = order.iter().position(|(_, a)| a.as_deref() == Some("archive")).unwrap();
    assert!(create < archive, "created first");
}

/// The sheet's text, from a copy of the state's page.
fn scene_of_sheet(s: &State) -> String {
    let mut copy = proposed_step();
    copy.shell.onboarding.create_error = s.shell.onboarding.create_error.clone();
    scene(copy)
}

#[test]
fn scene_the_confirmation_offers_github_access_and_says_what_each_choice_grants() {
    let mut s = proposed_step();
    s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
    let a11y = scene(s);
    says(&a11y, &["Create terraform-manager?", "Works on", "acme/terraform-provider-acme", "Harness", "Demo agent"]);
    says(&a11y, &["The Discobox API, on the boxes it leads only."]);
    // What it watches, whether its work goes through a fork, and its own repo.
    says(
        &a11y,
        &[
            "Watches",
            "acme/terraform-provider-acme, acme/terraform-docs",
            "Fork",
            "you/terraform-provider-acme: it pushes branches there and opens pull requests upstream",
            "Its own repo",
            "you/terraform-manager",
            "Source",
            "discobox-ai/factory-demo",
        ],
    );
    says(&a11y, &["GitHub access", "No GitHub access", "Use github-acme", "Paste a token", "Create it", "Not now"]);
    says(&a11y, &["No GitHub access. It can use the Discobox API on the boxes it leads, and nothing else."]);
    let mut s = proposed_step();
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    let a11y = scene(s);
    says(&a11y, &["GitHub token", "Saves your token as github-acme-terraform-provider-acme"]);
    says(&a11y, &["GH_TOKEN", "The token never enters the box."]);
    says(
        &a11y,
        &[
            "read and push to you/terraform-provider-acme, you/terraform-manager",
            "read acme/terraform-provider-acme, acme/terraform-docs",
            "open pull requests on acme/terraform-provider-acme, acme/terraform-docs",
        ],
    );
}

/// The card on step 2 says the same as the sheet.
#[test]
fn scene_the_proposal_card_shows_what_it_watches_its_fork_and_its_own_repo() {
    let a11y = scene(proposed_step());
    says(
        &a11y,
        &[
            "Watches",
            "Fork",
            "you/terraform-provider-acme: it pushes branches there and opens pull requests upstream",
            "Its own repo",
            "you/terraform-manager",
        ],
    );
}

#[test]
fn when_tagging_the_manager_fails_try_again_finishes_it_without_a_second_box() {
    use crate::client::Operation;
    let mut s = proposed_step();
    let server = on_a_connected_computer(&mut s, true);
    s.create_proposed_manager();
    for t in 0..6 {
        s.tick(300.0 + f64::from(t) * 6.0);
    }
    assert!(s.shell.onboarding.created.is_none());
    let said = s.shell.onboarding.create_error.clone().expect("the card says why");
    assert!(said.contains("the pool is busy") && said.contains("won’t make a second box"), "{said}");
    s.create_proposed_manager();
    for t in 0..6 {
        s.tick(400.0 + f64::from(t) * 6.0);
    }
    assert!(s.shell.onboarding.created.is_some(), "the retry finished it");
    let asked = server.asked.lock().unwrap().clone();
    assert_eq!(asked.iter().filter(|r| r.operation == Operation::CreateBox).count(), 1);
}

#[test]
fn a_failed_create_says_why_in_plain_words_and_can_be_tried_again() {
    let mut s = checked_step();
    struct Refuse;
    impl crate::client::Client for Refuse {
        fn perform(&self, _: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
            Err(crate::client::ClientError::new("HTTP 503: no pool is accepting boxes."))
        }
    }
    s.hosts[0].client = std::sync::Arc::new(Refuse);
    s.start_onboarding();
    for t in 0..4 {
        s.tick(60.0 + f64::from(t));
    }
    let said = s.shell.onboarding.error.clone().expect("the card says why");
    assert!(said.starts_with("Couldn’t start onboarding.") && said.contains("no pool is accepting boxes"), "{said}");
    assert!(!s.shell.onboarding.starting, "and it can be pressed again");
}

#[test]
fn onboarding_goes_live_with_the_keyboard_once_the_box_runs() {
    let mut s = checked_step();
    s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let agent = s.shell.onboarding.agent.clone().unwrap();
    assert!(s.find_box(&agent).unwrap().has_running_runtime());
    assert!(!s.shell.onboarding.go_live, "it went live");
    assert_eq!(s.live_selection.as_ref(), Some(&agent), "not a saved screen");
}

/// A proposal with many files lists them (count and paths) in a body that scrolls, so *Create it*
/// stays on the sheet; a file that would not be copied is marked.
#[test]
fn the_sheet_lists_the_files_and_keeps_its_buttons_in_view() {
    let mut s = proposed_step();
    let mut p = ready("many-files");
    p.files = (0..60).map(|i| format!("roles/role-{i}.json")).collect();
    p.files.push(".github/workflows/ci.yml".into());
    p.job = "y".repeat(400);
    s.shell.onboarding.proposal = Some(p);
    let mut rt = runtime(s);
    rt.frame(0.5);
    let a11y = rt.a11y_json();
    says(&a11y, &["61 files are copied into it", "roles/role-0.json", "is a GitHub workflow", "Create it", "Not now"]);
    let (create, _) = rt.presented("proposal-create").expect("Create it is drawn");
    assert!(create[1] + create[3] <= 850.0, "the button is on screen: {create:?}");
}
