use super::*;

/// The agent marks its proposal ready while any page shows: the confirmation opens over it.
#[test]
fn the_confirmation_opens_over_whatever_page_shows_when_the_proposal_becomes_ready() {
    use crate::features::shell::HarnessTab;
    type Go = fn(&mut State);
    let pages: [(&str, Go); 4] = [
        ("step two", |_| {}),
        ("Home", |s| s.open_home()),
        ("Harnesses", |s| s.open_harnesses(HarnessTab::Harnesses)),
        ("another task", |s| {
            let agent = s.onboarding.agent().clone().unwrap();
            let other = s.hosts[0]
                .boxes()
                .iter()
                .find(|b| b.id != agent.id && b.tag("onboarding").is_none())
                .map(|b| crate::app::BoxRef::new(s.hosts[0].id(), &b.id))
                .unwrap();
            s.select(other);
        }),
    ];
    for (page, go) in pages {
        let mut s = on_step_two();
        go(&mut s);
        assert!(!s.onboarding.sheet(), "{page}: not before it is ready");
        s.onboarding.set_proposal(Some(ready("home-lab manager")));
        s.tick(500.0);
        assert!(s.onboarding.sheet(), "{page}: the sheet opened");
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
    s.onboarding.forget_proposal();
    s.open_home();
    for t in 0..6 {
        s.tick(700.0 + f64::from(t) * 7.0);
    }
    assert!(s.onboarding.sheet(), "opened from the proposal file on the task");
    assert_eq!(s.shell.page(), crate::features::shell::Page::Home, "over Home, not instead of it");
    says(&scene(s), &["Create terraform-manager?", "Not now"]);
}

/// *Not now* closes the sheet and leaves *Needs you* items, in the sidebar and on Home, whose
/// *Review* reopens it; the Getting started row shows the proposal card with *Create it*.
#[test]
fn not_now_leaves_a_needs_you_item_that_reopens_the_sheet() {
    let mut s = proposed_step();
    assert!(s.onboarding.sheet());
    s.dismiss_proposal_sheet();
    assert!(!s.onboarding.sheet());
    for t in 0..4 {
        s.tick(800.0 + f64::from(t) * 7.0);
    }
    assert!(!s.onboarding.sheet(), "a later read doesn’t reopen what was put off");
    let need = crate::ui::psycho::shell::proposal_need(&s).expect("a Needs you item");
    assert_eq!((need.kind.as_str(), need.short.as_str()), ("proposal", "Manager proposal ready: terraform-manager"));
    // On the Needs you page.
    let mut page = proposed_step();
    page.dismiss_proposal_sheet();
    page.open_needs_you();
    page.select_need(crate::features::approvals::Key {
        host: need.host.clone(),
        kind: need.kind.clone(),
        id: need.id.clone(),
    });
    let a11y = scene(page);
    says(&a11y, &["Manager proposal ready: terraform-manager", "Review"]);
    // Review reopens the sheet, from the same key the row dispatches.
    let mut s2 = proposed_step();
    s2.dismiss_proposal_sheet();
    s2.open_home();
    let key = crate::features::approvals::Key { host: need.host.clone(), kind: need.kind.clone(), id: need.id.clone() };
    s2.review_approval_row(key);
    assert!(s2.onboarding.sheet());
    // The Getting started row: step 2 with the proposal card.
    let mut s3 = proposed_step();
    s3.dismiss_proposal_sheet();
    let agent = s3.onboarding.agent().clone().unwrap();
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
    let agent = s.onboarding.agent().clone().unwrap();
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
    assert!(s.onboarding.created().is_none());
    assert_eq!(archives(&server), 0, "a failed create keeps the Getting started task");
    assert!(s.onboarding.sheet(), "the sheet stays, with the error");
    let said = s.onboarding.create_error().clone().unwrap();
    assert!(said.contains("Couldn’t create the manager") && said.contains("the pool is busy"), "{said}");
    let a11y = scene_of_sheet(&s);
    says(&a11y, &["Couldn’t create the manager.", "Try again"]);
    restore_agent(&mut s, &agent_box);
    create_and_settle(&mut s);
    let manager = s.onboarding.created().clone().expect("the retry made it");
    assert_eq!(s.selection.selected().cloned(), Some(manager), "the new manager is open");
    assert_eq!(archives(&server), 1, "then the Getting started task is archived, once");
    let order: Vec<_> = server.asked.lock().unwrap().iter().map(|r| (r.operation, r.action.clone())).collect();
    let create = order.iter().rposition(|(op, _)| *op == Operation::CreateBox).unwrap();
    let archive = order.iter().position(|(_, a)| a.as_deref() == Some("archive")).unwrap();
    assert!(create < archive, "created first");
}

/// The sheet's text, from a copy of the state's page.
fn scene_of_sheet(s: &State) -> String {
    let mut copy = proposed_step();
    copy.onboarding.set_create_error(s.onboarding.create_error().clone());
    scene(copy)
}

#[test]
fn scene_the_confirmation_offers_github_access_and_says_what_each_choice_grants() {
    let mut s = proposed_step();
    s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
    let a11y = scene(s);
    says(&a11y, &["Create terraform-manager?", "Works on", "acme/terraform-provider-acme", "Harness", "Demo agent"]);
    says(&a11y, &["The Discobox API, on the tasks it leads only."]);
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
    says(&a11y, &["No GitHub access. It can use the Discobox API on the tasks it leads, and nothing else."]);
    let mut s = proposed_step();
    s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
    let a11y = scene(s);
    says(&a11y, &["GitHub token", "Saves your token as github-acme-terraform-provider-acme"]);
    says(&a11y, &["GH_TOKEN", "The token never enters the task."]);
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
    assert!(s.onboarding.created().is_none());
    let said = s.onboarding.create_error().clone().expect("the card says why");
    assert!(said.contains("the pool is busy") && said.contains("won’t make a second task"), "{said}");
    s.create_proposed_manager();
    for t in 0..6 {
        s.tick(400.0 + f64::from(t) * 6.0);
    }
    assert!(s.onboarding.created().is_some(), "the retry finished it");
    let asked = server.asked.lock().unwrap().clone();
    assert_eq!(asked.iter().filter(|r| r.operation == Operation::CreateBox).count(), 1);
}

#[test]
fn a_failed_create_says_why_in_plain_words_and_can_be_tried_again() {
    let mut s = checked_step();
    struct Refuse;
    impl crate::client::Client for Refuse {
        fn perform(&self, _: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
            Err(crate::client::ClientError::new("HTTP 503: no pool is accepting tasks."))
        }
    }
    *s.hosts[0].client_mut() = std::sync::Arc::new(Refuse);
    s.start_onboarding();
    for t in 0..4 {
        s.tick(60.0 + f64::from(t));
    }
    let said = s.onboarding.error().clone().expect("the card says why");
    assert!(said.starts_with("Couldn’t start onboarding.") && said.contains("no pool is accepting tasks"), "{said}");
    assert!(!s.onboarding.starting(), "and it can be pressed again");
}

#[test]
fn onboarding_goes_live_with_the_keyboard_once_the_box_runs() {
    let mut s = checked_step();
    s.onboarding.set_api_unavailable(true); // the confirmation sheet's way
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let agent = s.onboarding.agent().clone().unwrap();
    assert!(s.find_box(&agent).unwrap().has_running_runtime());
    assert!(!s.onboarding.go_live(), "it went live");
    assert_eq!(s.selection.live(), Some(&agent), "not a saved screen");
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
    s.onboarding.set_proposal(Some(p));
    let mut rt = runtime(s);
    rt.frame(0.5);
    let a11y = rt.a11y_json();
    says(&a11y, &["61 files are copied into it", "roles/role-0.json", "is a GitHub workflow", "Create it", "Not now"]);
    let create_key = key_starting(&rt, "proposal-create~").expect("Create it is drawn");
    let (create, _) = rt.presented(&create_key).expect("Create it is drawn");
    assert!(create[1] + create[3] <= 850.0, "the button is on screen: {create:?}");
}

/// The page's own *Create it* (after the sheet was dismissed) shows what it will upload before it
/// does, one cleaned line per file, never the agent's raw text; what isn't a GitHub repository is
/// not created; and a proposal rewritten since the card was drawn is not what gets made.
#[test]
fn the_card_lists_the_files_it_will_upload_cleaned_and_creates_only_what_it_showed() {
    use crate::features::onboarding::OnboardingAction;
    let stage = || {
        let mut s = proposed_step();
        let mut p = ready("lab-manager");
        p.files = vec!["roles/a.json".into(), "evil\u{202E}\nfake line.md".into(), ".git/config".into()];
        s.onboarding.set_proposal(Some(p));
        s.dismiss_proposal_sheet();
        s
    };
    let mut s = stage();
    let agent = s.onboarding.agent().clone().unwrap();
    let (h, b) = (s.host(&agent.host).unwrap(), s.host(&agent.host).unwrap().find(&agent.id).unwrap());
    let card = crate::ui::psycho::onboarding::agent_step(&s, h, b, false).proposal.expect("the card");
    assert_eq!(card.files.len(), 3, "{:?}", card.files);
    assert!(card.files.iter().all(|l| !l.chars().any(|c| c.is_control() || c == '\u{202E}')), "{:?}", card.files);
    assert!(
        card.files.iter().any(|l| l.starts_with(".git/config ") && l.len() > ".git/config ".len()),
        "why not: {:?}",
        card.files
    );
    says(&scene(stage()), &["3 edited files are copied into it", "roles/a.json"]);

    // A stale card is refused: the agent rewrote the proposal after it was drawn.
    let shown = card.signature.clone();
    assert!(!shown.is_empty());
    let mut changed = ready("lab-manager");
    changed.job = "something else entirely".into();
    s.onboarding.set_proposal(Some(changed));
    s.act_onboarding(OnboardingAction::Create { shown: Some(shown) });
    assert!(!s.onboarding.creating() && s.onboarding.created().is_none());
    assert!(
        s.onboarding.create_error().as_deref().is_some_and(|e| e.contains("changed")),
        "{:?}",
        s.onboarding.create_error()
    );
}

/// What the agent wrote as a repository or a source is GitHub's `owner/name` or it is shown
/// cleaned and refused.
#[test]
fn a_repository_or_source_that_is_not_github_s_is_cleaned_and_refused() {
    use crate::features::onboarding::Proposal;
    let parse = |repo: &str, factory: &str| {
        Proposal::parse(&format!(
            r#"{{"name":"m","repo":{},"factory":{},"job":"j","ready":true}}"#,
            serde_json::json!(repo),
            serde_json::json!(factory)
        ))
        .unwrap()
    };
    let good = parse("acme/web", "discobox-ai/factory-demo");
    assert!(good.can_create());
    let evil = parse("acme/we\u{202E}b\nSigned off", "evil\u{7} source");
    assert!(!evil.can_create(), "not a repository");
    for shown in [&evil.repo, &evil.factory] {
        assert!(!shown.chars().any(|c| c.is_control() || c == '\u{202E}'), "{shown:?}");
    }
    assert!(!parse("acme/web", "not a source at all").can_create(), "a source nobody can start from");
    assert!(parse("acme/web", "").can_create());
}

/// sec2:t46/t8: a Create that says nothing of what it showed can't have agreed to it.
#[test]
fn a_create_that_carries_no_signature_is_refused() {
    let mut s = proposed_step();
    s.act_onboarding(crate::features::onboarding::OnboardingAction::Create { shown: None });
    assert!(!s.onboarding.creating() && s.onboarding.created().is_none());
    assert!(s.onboarding.create_error().is_some(), "it says to look again");
    // The sheet's own button sends what it drew, so the proposal still goes through.
    let mut s = proposed_step();
    let shown = s.confirmation().expect("a ready proposal has one");
    s.now = 1000.0;
    s.confirm_proposal_sheet(shown);
    assert!(s.onboarding.creating());
}

/// sec2:t46/t8: an Enter that lands as the sheet appears confirms nothing; it counts a second
/// later. The clock is the app's own, so nothing here waits.
#[test]
fn the_sheet_ignores_create_for_a_second_after_it_opens() {
    let mut s = proposed_step();
    let shown = s.confirmation().unwrap();
    s.dismiss_proposal_sheet();
    s.tick(2000.0);
    s.review_proposal();
    assert!(s.onboarding.sheet());
    for (at, creates) in [(2000.0, false), (2000.5, false), (2000.999, false), (2001.0, true)] {
        s.now = at;
        s.confirm_proposal_sheet(shown.clone());
        assert_eq!(s.onboarding.creating(), creates, "at {at}");
    }
}

/// The sheet is drawn for one proposal and sends its signature: another one is not created.
#[test]
fn the_sheet_creates_only_the_proposal_it_drew() {
    let mut s = proposed_step();
    let shown = s.confirmation().unwrap();
    let mut changed = ready("lab-manager");
    changed.job = "something else entirely".into();
    s.onboarding.set_proposal(Some(changed));
    s.now = 5000.0;
    s.confirm_proposal_sheet(shown);
    assert!(!s.onboarding.creating());
    assert!(s.onboarding.create_error().as_deref().is_some_and(|e| e.contains("changed")));
}

/// P3 (cx3:t1/t9): the proposal sheet's Create it has a key bound to the proposal it was drawn
/// for, so a held press can't confirm a rewritten one.
#[test]
fn create_it_changes_key_when_the_proposal_changes() {
    let mut s = proposed_step();
    s.tick(3000.0);
    let mut rt = runtime(s);
    rt.frame(0.5);
    let before = key_starting(&rt, "proposal-create~").expect("Create it is drawn");
    let mut changed = ready("lab-manager");
    changed.job = "something else".into();
    rt.state.onboarding.set_proposal(Some(changed));
    rt.invalidate();
    rt.frame(0.75);
    let after = key_starting(&rt, "proposal-create~").expect("Create it is drawn");
    assert_ne!(before, after);
}

/// cx3:t7. A text that holds the old separator can't make two different proposals alike.
#[test]
fn the_signature_is_structural_and_names_the_source_agent() {
    let mut s = proposed_step();
    let sign = |s: &mut State, files: &[&str]| {
        let mut p = ready("lab-manager");
        p.files = files.iter().map(|f| (*f).to_owned()).collect();
        s.onboarding.set_proposal(Some(p));
        s.onboarding.signature(&s.view()).unwrap()
    };
    let joined = sign(&mut s, &["a\u{2}b"]);
    let split = sign(&mut s, &["a", "b"]);
    assert_ne!(joined, split, "one file named a<U+0002>b is not the files a and b");
    let agent = s.onboarding.agent().clone().unwrap();
    assert!(split.contains(&agent.id) && split.contains(&agent.host), "the task that wrote it is part of it: {split}");
}

/// cx3:t8, cc3:F3. The agent rewrites its proposal while the sheet has been open longer than the
/// guard: Enter in flight confirms nothing until the new one has had its second.
#[test]
fn a_proposal_replaced_under_an_open_sheet_gets_its_second_again() {
    let mut s = proposed_step();
    s.tick(3000.0);
    assert!(s.onboarding.sheet());
    assert!(s.onboarding.sheet_armed(3000.5), "the first one has been open for ages");
    let mut b = ready("lab-manager");
    b.job = "something the person has not read".into();
    s.onboarding.set_proposal(Some(b));
    // One second on: before the next read of the agent's folder, so the replacement stands.
    s.now = 3001.0;
    s.tick_onboarding();
    let drawn = s.confirmation().unwrap();
    s.now = 3001.5;
    s.confirm_proposal_sheet(drawn.clone());
    assert!(!s.onboarding.creating(), "Enter in flight right after the replacement confirms nothing");
    s.now = 3002.0;
    s.confirm_proposal_sheet(drawn);
    assert!(s.onboarding.creating(), "a second later it counts");
}

/// The GitHub choice the sheet was drawn with is part of what was shown.
#[test]
fn a_changed_github_choice_refuses_the_drawn_create() {
    let mut s = proposed_step();
    let shown = s.confirmation().unwrap();
    s.github.set_secrets(vec![("sec".into(), "github-x".into())], true);
    s.act_github(crate::features::github::GithubAction::Choose { choice: "sec".into() });
    s.now = 5000.0;
    s.confirm_proposal_sheet(shown);
    assert!(!s.onboarding.creating());
    assert!(s.onboarding.create_error().as_deref().is_some_and(|e| e.contains("GitHub choice changed")));
}

/// sec3:t11. The agent flips the proposal not ready and ready again: the sheet closed in between
/// and opens as a new ask, so an Enter in flight confirms nothing.
#[test]
fn a_proposal_that_hides_and_shows_again_opens_an_unarmed_sheet() {
    let mut s = proposed_step();
    s.tick(3000.0);
    assert!(s.onboarding.sheet() && s.onboarding.sheet_armed(3005.0));
    s.onboarding.set_proposal(None);
    s.now = 3010.0;
    s.tick_onboarding();
    assert!(!s.onboarding.sheet(), "the sheet closes when the proposal stops being ready");
    s.onboarding.set_proposal(Some(ready("lab-manager")));
    s.now = 3020.0;
    s.tick_onboarding();
    assert!(s.onboarding.sheet(), "ready again opens it");
    let drawn = s.confirmation().unwrap();
    s.now = 3020.3;
    s.confirm_proposal_sheet(drawn.clone());
    assert!(!s.onboarding.creating(), "Enter right after it reopened confirms nothing");
    s.now = 3021.0;
    s.confirm_proposal_sheet(drawn);
    assert!(s.onboarding.creating());
}

/// cx4:t3, t4, t19. Paste a token, hold Create it, edit the token (or change the choice), release:
/// the press lands on nothing, and the control's key moved with what it confirms. The token itself
/// is never in a key.
#[test]
fn a_held_create_it_does_not_land_after_the_token_or_the_choice_changes() {
    use crate::features::github::GithubAction;
    for edit in ["token", "choice"] {
        let mut s = proposed_step();
        s.act_github(GithubAction::Choose { choice: "paste".into() });
        s.github.set_token("ghp_first_secret_value");
        s.tick(3000.0);
        let mut rt = runtime(s);
        rt.state.now = 3100.0;
        rt.frame(3100.1);
        let before = key_starting(&rt, "proposal-create~").expect("Create it is drawn");
        assert!(!before.contains("ghp_"), "no token in a key: {before}");
        let (x, y) = rt.find(&before).unwrap();
        rt.pointer_down(x, y);
        if edit == "token" {
            rt.state.github.set_token("ghp_second_secret_value");
        } else {
            rt.state.act_github(GithubAction::Choose { choice: "none".into() });
        }
        rt.invalidate();
        rt.frame(3100.2);
        rt.pointer_up(x, y);
        rt.frame(3100.3);
        assert!(!rt.state.onboarding.creating(), "{edit}: the held press confirmed nothing");
        let after = key_starting(&rt, "proposal-create~").expect("drawn again");
        assert_ne!(before, after, "{edit}");
    }
}

fn card_bind(s: &State) -> String {
    let (h, b) = crate::ui::psycho::onboarding::agent_box(s).expect("the agent's task");
    crate::ui::psycho::onboarding::agent_step(s, h, b, false).proposal.expect("the proposal card").bind
}

/// The second the sheet ignores Create it starts again when the token is edited or the choice
/// changes, and the card's Create it is bound to the same confirmation.
#[test]
fn a_token_edit_gives_the_sheet_its_second_again_and_moves_the_cards_key() {
    use crate::features::github::GithubAction;
    let mut s = proposed_step();
    s.act_github(GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_first_secret_value");
    s.tick(3000.0);
    assert!(s.onboarding.sheet_armed(3005.0));
    let before = card_bind(&s);
    s.github.set_token("ghp_second_secret_value");
    s.now = 3010.0;
    s.tick_onboarding();
    assert!(!s.onboarding.sheet_armed(3010.5), "an edit restarts the guard");
    assert!(s.onboarding.sheet_armed(3011.0));
    assert_ne!(before, card_bind(&s));
}

/// cx4:t19. The harness the manager would run is part of what is confirmed.
#[test]
fn the_effective_harness_is_part_of_the_confirmation() {
    let mut s = proposed_step();
    let before = s.confirmation().unwrap();
    let agent = s.onboarding.agent().clone().unwrap();
    s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == agent.id).unwrap().config.harness_config_id =
        Some("another-harness".into());
    assert_ne!(before, s.confirmation().unwrap());
}

/// cx5:t4. The sheet's second is counted for the confirmation it was shown: after the token is
/// edited, a press for the new confirmation that arrives before the next tick still has to wait.
#[test]
fn a_confirmation_that_changed_since_the_last_tick_gets_its_own_second() {
    use crate::features::github::GithubAction;
    let mut s = proposed_step();
    s.act_github(GithubAction::Choose { choice: "paste".into() });
    s.github.set_token("ghp_first_secret_value");
    s.tick(3000.0);
    assert!(s.onboarding.sheet_armed(3005.0));
    s.github.set_token("ghp_second_secret_value");
    let new = s.confirmation().unwrap();
    s.now = 3010.0;
    s.confirm_proposal_sheet(new.clone());
    assert!(!s.onboarding.creating(), "no tick has seen the edit: the press starts its second, not a create");
    s.now = 3010.5;
    s.confirm_proposal_sheet(new.clone());
    assert!(!s.onboarding.creating(), "half a second later still waits");
    s.now = 3011.1;
    s.confirm_proposal_sheet(new);
    assert!(s.onboarding.creating(), "after its own second it counts");
}

/// cx5:t8, t12. Not now is keyed by what the sheet shows, and the person's own credential change
/// doesn't bring back a sheet they put off; the agent rewriting its proposal does.
#[test]
fn a_local_credential_change_does_not_reopen_a_dismissed_sheet_but_a_new_proposal_does() {
    use crate::features::github::GithubAction;
    let mut s = proposed_step();
    s.tick(3000.0);
    let mut rt = runtime(s);
    rt.frame(0.5);
    let before = key_starting(&rt, "proposal-not-now~");
    assert!(before.is_some(), "Not now carries a bound suffix");
    rt.state.act_github(GithubAction::Choose { choice: "paste".into() });
    rt.state.tick(3010.0);
    rt.invalidate();
    rt.frame(0.75);
    let after = key_starting(&rt, "proposal-not-now~");
    assert_ne!(before, after, "a choice that changes what Create confirms changes Not now's key");
    let s = &mut rt.state;
    s.dismiss_proposal_sheet();
    s.github.set_token("ghp_local_edit_value");
    for t in 0..4 {
        s.tick(3020.0 + f64::from(t) * 7.0);
    }
    assert!(!s.onboarding.sheet(), "a token edit doesn't reopen what was put off");
    s.act_github(GithubAction::Choose { choice: "none".into() });
    s.tick(3100.0);
    assert!(!s.onboarding.sheet(), "nor does another choice");
    for t in 0..5 {
        s.tick(3100.0 + f64::from(t) * 0.1);
    }
    s.onboarding.set_proposal(Some(ready("a different manager")));
    s.tick(3100.6);
    assert!(s.onboarding.sheet(), "the agent's rewrite is a new ask");
}
