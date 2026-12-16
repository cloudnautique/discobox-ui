use super::*;
use crate::app::State;

pub(super) const SCENES: Scenes<State> = &[
    ("demo", |s| demo_scene(s)),
    ("shell-sidebar", |s| managers_scene(s, Some("demo-ui"))),
    ("shell-box", |s| managers_scene(s, Some("demo-ui"))),
    ("shell-box-stopped", |s| managers_scene(s, Some("demo-worker-reviews"))),
    ("shell-manager", |s| managers_scene(s, Some("demo-manager"))),
    ("shell-manager-overview", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Overview)),
    ("shell-manager-reports", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Reports)),
    ("shell-manager-jobs", |s| manager_page_scene(s, crate::features::shell::ManagerTab::Jobs)),
    ("shell-panel", |s| {
        managers_scene(s, Some("demo-manager"));
        s.open_panel(crate::features::shell::PanelTab::Overview);
        read_manager_files(s);
    }),
    ("shell-panel-docked", |s| {
        managers_scene(s, Some("demo-manager"));
        s.dock_panel(true);
    }),
    ("shell-services-rail", |s| managers_scene(s, Some("demo-ui"))),
    ("shell-inspector", |s| {
        managers_scene(s, Some("demo-ui"));
        s.toggle_inspector();
    }),
    ("shell-rail-hidden", |s| {
        managers_scene(s, Some("demo-ui"));
        s.prefs.inspector_compact_rail = false;
    }),
    ("shell-files-split", |s| {
        managers_scene(s, Some("demo-ui"));
        s.jobs.set_inline(true);
        s.toggle_files();
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("shell-files-max", |s| {
        managers_scene(s, Some("demo-ui"));
        s.jobs.set_inline(true);
        s.toggle_files();
        s.toggle_files_max();
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("shell-panel-details", |s| {
        managers_scene(s, Some("demo-ui"));
        s.open_panel(crate::features::shell::PanelTab::Details);
    }),
    ("shell-panel-services", |s| {
        managers_scene(s, Some("demo-ui"));
        s.open_panel(crate::features::shell::PanelTab::Services);
    }),
    ("shell-worker-activity", |s| {
        // A worker with something waiting on it, something happening, and a past.
        managers_scene(s, None);
        if let Some(mut h) = s.edit_host_inventory("demo")
            && let Some(b) = h.boxes_mut().iter_mut().find(|b| b.id == "demo-ui")
        {
            b.parent_sandbox_id = Some("demo-manager".into());
            b.created_at = Some("2026-12-14T08:10:00Z".into());
            b.meta.get_or_insert_with(Default::default).description =
                Some("Native macOS workspace: fix the sidebar focus ring and cut a preview build.".into());
        }
        s.select(app::BoxRef::new("demo", "demo-ui"));
        let now = activity::now();
        for (mins, text) in [
            (4.0, "Native macOS workspace went to working"),
            (22.0, "Report: Sidebar states"),
            (65.0, "Native macOS workspace went to idle"),
            (140.0, "Native macOS workspace created"),
        ] {
            s.push_home_feed_box_for_test("demo", "demo-ui", text, now - mins * 60.0);
        }
        s.tick(1.0);
    }),
    ("shell-worker-activity-empty", |s| {
        managers_scene(s, None);
        if let Some(mut h) = s.edit_host_inventory("demo")
            && let Some(b) = h.boxes_mut().iter_mut().find(|b| b.id == "demo-worker-reviews")
        {
            b.created_at = None;
        }
        s.select(app::BoxRef::new("demo", "demo-worker-reviews"));
        s.tick(1.0);
    }),
    ("shell-worker-panel", |s| {
        managers_scene(s, Some("demo-worker-triage"));
        s.open_panel(crate::features::shell::PanelTab::Overview);
    }),
    ("shell-archived", |s| {
        managers_scene(s, Some("demo-ui"));
        s.archive_via_sheet(&[app::BoxRef::new("demo", "demo-api"), app::BoxRef::new("demo", "demo-tests")]);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.boxes.set_archived_open(true);
        s.boxes.set_picks(vec![app::BoxRef::new("demo", "demo-api")]);
    }),
    // Two boxes picked (⌘/Ctrl-click): the bulk bar above Setup, then its Archive sheet.
    ("shell-bulk-bar", |s| bulk_scene(s)),
    ("shell-bulk-archive", |s| {
        bulk_scene(s);
        let picked = s.visible_box_selection();
        s.open_box_action(features::boxes::Action::Archive, picked);
    }),
    ("shell-purge-two-computers", |s| {
        // Archived boxes on two computers, all ticked: one sheet purges one computer's, and
        // the sidebar says the other's stay ticked.
        managers_scene(s, Some("demo-ui"));
        let client = Arc::new(DemoClient::new(false).without_managers());
        s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..8 {
            s.tick(1.0);
        }
        let boxes: Vec<_> = ["demo", "lab"]
            .iter()
            .flat_map(|h| {
                let ids: Vec<_> =
                    s.host(h).map(|h| h.boxes().iter().take(2).map(|b| b.id.clone()).collect()).unwrap_or_default();
                ids.into_iter().map(move |id| app::BoxRef::new(h, &id))
            })
            .collect();
        s.archive_via_sheet(&boxes);
        for _ in 0..10 {
            s.refresh_host("demo");
            s.refresh_host("lab");
            s.tick(1.0);
        }
        s.boxes.set_archived_open(true);
        s.boxes.set_picks(boxes);
        ui::psycho::boxes::purge_picked(s);
        s.jobs.set_inline(false);
    }),
    ("shell-lights-and-icons", |s| {
        demo_scene(s);
        s.snap_kit = true;
    }),
    ("shell-signin-waiting", |s| signin_scene(s, 2)),
    ("shell-signin-ready", |s| signin_scene(s, 6)),
    ("shell-home", home_scene),
    ("shell-usage-card", usage::four_agents),
    ("shell-home-quiet", |s| {
        // Nothing waits: no requests and no box in error, and nothing has changed yet.
        managers_scene(s, None);
        s.hosts.replace(vec![Host::new("demo", "Demo computer", "demo://", true, Arc::new(DemoClient::new(false)))]);
        s.prefs.discobox_refresh_policy.manual = true;
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..8 {
            s.tick(0.0);
        }
        if let Some(mut h) = s.edit_host_inventory("demo") {
            h.boxes_mut().retain(|b| !b.needs_attention());
        }
        s.open_home();
        s.tick(1.0);
        s.jobs.set_inline(false);
    }),
    ("shell-home-many", home_scene),
    ("shell-home-busy", home::busy),
    ("shell-home-recognise", |s| {
        // Managers this desktop didn't make, listed by name and computer, one of them ticked.
        home_scene(s);
        let mut extra = Vec::new();
        if let Some(mut h) = s.edit_host_inventory("demo") {
            let template = h.boxes().iter().find(|b| features::managers::is_manager(b)).cloned();
            for (i, name) in ["infra-manager", "Release \u{202E}manager\nof records"].iter().enumerate() {
                let Some(mut b) = template.clone() else { break };
                b.id = format!("snap-manager-{i}");
                b.display_name = (*name).to_owned();
                extra.push(b.id.clone());
                h.boxes_mut().push(b);
            }
        }
        if let Some(id) = extra.first() {
            s.toggle_recognise_manager("demo".into(), id.clone());
        }
        s.tick(1.0);
    }),
    ("shell-home-card", home_card_scene),
    ("shell-home-answered", |s| {
        home_card_scene(s);
        let key = s.approvals.rows().last().map(|r| r.key.clone()).unwrap();
        s.jobs.set_inline(true);
        s.answer_inline(key, false);
        for _ in 0..6 {
            s.tick(1.0);
        }
        s.jobs.set_inline(false);
    }),
    ("shell-home-narrow", home::narrow),
    ("shell-home-wide", home::wide),
    ("shell-home-first-run", |s| {
        managers_scene(s, None);
        s.open_home();
        // No managers yet, and the harness the demo has is set up: step 1 is done.
        s.hosts
            .each_edit()
            .next()
            .unwrap()
            .boxes_mut()
            .retain(|b| !features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
    }),
    ("shell-home-none-ready", |s| {
        managers_scene(s, None);
        s.open_home();
        // Managers, but no harness is set up.
        s.set_harness_configs_for_test("demo", Vec::new());
    }),
    ("shell-harness-step", |s| {
        managers_scene(s, None);
        s.open_onboarding(features::onboarding::Step::Harness);
    }),
    ("shell-harness-step-two-computers", |s| {
        // Two computers, a Getting started box already on Lab: the first step names where
        // the manager runs, offers the other computer, and says where the old box is.
        managers_scene(s, None);
        let client = Arc::new(DemoClient::new(false).without_managers());
        s.hosts.add(Host::new("lab", "Lab", "demo://lab", true, client));
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..10 {
            s.tick(1.0);
        }
        let Some(mut old) = s.host("lab").and_then(|h| h.boxes().iter().find(|b| b.meta.is_some()).cloned()) else {
            return;
        };
        old.id = "lab-getting-started".into();
        old.display_name = "Getting started".into();
        if let Some(meta) = old.meta.as_mut() {
            meta.tags = Some(std::collections::BTreeMap::from([("onboarding".to_owned(), String::new())]));
        }
        if let Some(mut h) = s.edit_host_inventory("lab") {
            h.boxes_mut().push(old);
        }
        s.choose_onboarding_computer("demo");
        s.open_onboarding(features::onboarding::Step::Harness);
        s.jobs.set_inline(false);
    }),
    ("shell-onboarding-terminal", |s| {
        managers_scene(s, None);
        s.jobs.set_inline(true);
        s.open_onboarding(features::onboarding::Step::Harness);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        s.jobs.set_inline(false);
    }),
    ("shell-onboarding-handover", |s| {
        managers_scene(s, None);
        s.jobs.set_inline(true);
        s.open_onboarding(features::onboarding::Step::Harness);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        s.jobs.set_inline(false);
        // What the agent wrote, as the app reads it (set after the last read).
        s.onboarding.set_proposal(features::onboarding::Proposal::parse(
            r#"{"name":"terraform-manager","repo":"acme/terraform-provider-acme","watch":["acme/terraform-provider-acme","acme/terraform-docs"],"self":"you/terraform-manager","policies":26,"files":["manager.yaml","roles/manager-request.json","roles/github-create-repo.json","roles/github-push.json","README.md",".agents/skills/github/SKILL.md"],"ready":false}"#,
        ));
        s.onboarding.set_drafts(features::onboarding::Drafts {
            yaml: Some("owner: acme\ncoOwners: []\nrepos:\n  - name: acme/terraform-provider-acme\n    defaultBranch: main\n  - name: acme/terraform-docs\n    defaultBranch: main\n  - name: you/terraform-manager\n    defaultBranch: main\n    private: true\ngithub:\n  forkOwner: acme-bot\n".into()),
            diff: Some("-owner: you\n+owner: acme\n-  forkOwner: you-bot\n+  forkOwner: acme-bot\n".into()),
        });
    }),
    ("shell-onboarding-proposal-files", |s| {
        managers_scene(s, None);
        s.jobs.set_inline(true);
        s.open_onboarding(features::onboarding::Step::Harness);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        s.onboarding.set_api_unavailable(true);
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        s.jobs.set_inline(false);
        // A ready proposal with files, on the page's own card (the sheet dismissed).
        s.onboarding.set_proposal(features::onboarding::Proposal::parse(
            r#"{"name":"terraform-manager","repo":"acme/terraform-provider-acme","watch":["acme/terraform-provider-acme"],"self":"you/terraform-manager","files":["manager.yaml","roles/manager-request.json",".github/workflows/ci.yml"],"ready":true}"#,
        ));
        // The sheet opens once for it (a tick), and *Not now* leaves the card.
        s.tick(900.0);
        s.dismiss_proposal_sheet();
    }),
    ("shell-pool-resources", |s| {
        managers_scene(s, None);
        s.jobs.set_inline(true);
        s.open_pool_resources("demo");
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("shell-sidebar-collapsed", |s| {
        managers_scene(s, Some("demo-ui"));
        s.toggle_sidebar_section("boxes");
        s.toggle_sidebar_section("workers:demo/demo-manager");
    }),
    ("shell-sidebar-wide", |s| {
        managers_scene(s, Some("demo-ui"));
        s.prefs.shell_sidebar_width = Some(380.0);
    }),
    ("shell-sidebar-managers-collapsed", |s| {
        managers_scene(s, Some("demo-ui"));
        s.toggle_sidebar_section("managers");
    }),
    ("shell-onboarding-stopped", |s| {
        managers_scene(s, None);
        s.jobs.set_inline(true);
        s.open_onboarding(features::onboarding::Step::Harness);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        s.jobs.set_inline(false);
        if let Some(agent) = s.onboarding.agent().clone() {
            for mut h in s.hosts.each_edit() {
                for b in h.boxes_mut().iter_mut().filter(|b| b.id == agent.id) {
                    b.runtime.display_state = Some("stopped".into());
                    b.runtime.runtime_state = Some("stopped".into());
                }
            }
        }
    }),
];

fn bulk_scene(s: &mut State) {
    managers_scene(s, Some("demo-api"));
    s.click_box_row(app::BoxRef::new("demo", "demo-tests"), rune::Mods { cmd: true, ..rune::Mods::default() });
}
