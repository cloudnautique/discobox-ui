use super::*;
use crate::app::State;

pub(super) const SCENES: Scenes<State> = &[
    ("shell-onboarding-proposal", |s| {
        proposal_scene(s);
    }),
    ("shell-proposal-sheet", proposal_scene),
    ("shell-proposal-needs-you", |s| {
        proposal_scene(s);
        s.dismiss_proposal_sheet();
        s.open_home();
    }),
    ("shell-onboarding-github", |s| {
        proposal_scene(s);
        s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
        s.act_github(crate::features::github::GithubAction::Choose { choice: "paste".into() });
        s.github.set_token("ghp_demo_token_value");
    }),
    ("shell-onboarding-github-existing", |s| {
        proposal_scene(s);
        s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
        s.act_github(crate::features::github::GithubAction::Choose { choice: "demo-github".into() });
    }),
    ("shell-onboarding-github-given", |s| {
        proposal_scene(s);
        s.jobs.set_inline(true);
        s.github.set_secrets(vec![("demo-github".into(), "github-acme".into())], false);
        s.act_github(crate::features::github::GithubAction::Choose { choice: "demo-github".into() });
        s.create_proposed_manager();
        for t in 0..8 {
            s.tick(300.0 + f64::from(t) * 6.0);
        }
        s.jobs.set_inline(false);
    }),
    ("shell-harnesses-resume", |s| {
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
        s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    }),
    ("shell-onboarding-created", |s| {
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
        let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").map(|r| r.key.clone());
        if let Some(key) = key {
            s.review_approval_row(key);
            for t in 0..6 {
                s.tick(120.0 + f64::from(t) * 5.0);
            }
            s.answer_approval(false);
            s.close_approvals();
        }
        for t in 0..12 {
            s.tick(160.0 + f64::from(t) * 6.0);
        }
        s.create_proposed_manager();
        for t in 0..4 {
            s.tick(300.0 + f64::from(t) * 6.0);
        }
        s.jobs.set_inline(false);
    }),
    ("shell-refused-home", |s| {
        refused_scene(s);
        s.open_home();
    }),
    ("shell-refused-manager", |s| {
        refused_scene(s);
        s.select(app::BoxRef::new("demo", "demo-manager"));
        s.set_manager_tab(crate::features::shell::ManagerTab::Overview);
        read_manager_files(s);
    }),
    ("shell-refused-files", |s| {
        refused_scene(s);
        s.select(app::BoxRef::new("demo", "demo-manager"));
        s.set_manager_tab(crate::features::shell::ManagerTab::Files);
        s.jobs.set_inline(true);
        for t in 0..4 {
            s.tick(40.0 + f64::from(t));
        }
        s.jobs.set_inline(false);
    }),
    ("shell-refused-box", |s| {
        refused_scene(s);
        s.select(app::BoxRef::new("demo", "demo-ui"));
        s.jobs.set_inline(true);
        for t in 0..4 {
            s.tick(40.0 + f64::from(t));
        }
        s.jobs.set_inline(false);
    }),
    ("shell-own-box", |s| {
        refused_scene(s);
        s.own_box = Some("demo-ui".into());
        s.select(app::BoxRef::new("demo", "demo-ui"));
        s.jobs.set_inline(true);
        for t in 0..4 {
            s.tick(40.0 + f64::from(t));
        }
        s.jobs.set_inline(false);
    }),
    ("shell-refused-usage", |s| {
        refused_scene(s);
        s.open_harnesses(crate::features::shell::HarnessTab::Usage);
    }),
    ("shell-harnesses", |s| {
        managers_scene(s, None);
        s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    }),
    ("shell-usage", |s| {
        managers_scene(s, None);
        // Both harnesses' readings, read a few polls apart.
        s.jobs.set_inline(true);
        for t in 0..6 {
            s.tick(5.0 + f64::from(t) * 25.0);
        }
        s.jobs.set_inline(false);
        s.open_harnesses(crate::features::shell::HarnessTab::Usage);
    }),
    ("shell-harness-check", |s| {
        managers_scene(s, None);
        s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
        // Two steps in, the third running; never reaches the server.
        s.jobs.set_inline(true);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..2 {
            s.tick(10.0 + f64::from(t));
        }
        s.jobs.set_inline(false);
    }),
    ("terminal", |s| {
        demo_box_scene(s, "demo-ui");
        if let Some(term) = s.terminal_mut() {
            term.select_demo_title_scene();
        }
    }),
    ("terminal-history", |s| {
        demo_box_scene(s, "demo-ui");
        if let Some(term) = s.terminal_mut() {
            for line in 1..=120 {
                term.output(format!("Build log · line {line:03}\r\n").as_bytes());
            }
            term.scroll(rune::WheelEvent::new(0.0, 84.0 * terminal::CELL_HEIGHT).precise(true));
        }
    }),
    ("terminal-connecting", |s| {
        demo_box_scene(s, "demo-ui");
        s.terminal_scene(client::attach::Status::Connecting);
    }),
    ("terminal-reconnecting", |s| {
        demo_box_scene(s, "demo-ui");
        s.terminal_scene(client::attach::Status::Reconnecting("The terminal connection closed".into()));
    }),
    ("terminal-disconnected", |s| {
        demo_box_scene(s, "demo-ui");
        s.terminal_scene(client::attach::Status::Disconnected("The terminal connection closed".into()));
    }),
    ("terminal-stalled", |s| {
        demo_box_scene(s, "demo-ui");
        s.terminal_scene(client::attach::Status::Stalled);
    }),
    ("terminal-previous", |s| {
        demo_box_scene(s, "demo-ui");
        s.terminal_scene(client::attach::Status::Disconnected(String::new()));
        s.terminals.set_previous_open(Some(features::terminals::Slot::Workspace));
    }),
    ("terminal-saved", |s| {
        demo_box_scene(s, "demo-ui");
        if let Some(details) = s.details.current() {
            let mut execs = details.execs().clone();
            for exec in &mut execs {
                exec.status = "exited".into();
            }
            s.jobs.set_inline(true);
            s.apply(details.demo_exec_snapshot(execs), s.now);
            s.tick(s.now);
            s.jobs.set_inline(false);
        }
    }),
    ("desktop", |s| service_scene(s, true)),
    ("indicators", indicators_scene),
    ("indicators-chooser", |s| {
        indicators_scene(s);
        s.open_chooser();
    }),
    ("indicators-tasks", |s| {
        indicators_scene(s);
        s.sidebar.set_mode(app::SidebarMode::Inbox);
        s.open_lead(app::BoxRef::new("demo", "indicator-working"));
    }),
    ("services", |s| service_scene(s, true)),
    ("service-rail", |s| service_scene(s, false)),
    ("services-light", |s| {
        service_scene(s, true);
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("inspector-box", |s| {
        service_scene(s, true);
        s.prefs.inspector_section = "box".into();
    }),
    ("inspector-tags", |s| {
        service_scene(s, true);
        s.prefs.inspector_section = "tags".into();
    }),
    ("approvals", |s| approval_scene(s, None)),
    ("approval-review", |s| approval_scene(s, Some("demo-request"))),
    ("approval-scoped", |s| approval_scene(s, Some("demo-scoped"))),
    ("approval-trust", |s| approval_scene(s, Some("demo-trust"))),
    ("approval-consent", |s| approval_scene(s, Some("demo-consent"))),
    ("files", files_scene),
    ("file-preview-markdown", |s| file_preview_scene(s, "Preview.md")),
    ("file-preview-code", |s| file_preview_scene(s, "preview.rs")),
    ("file-preview-image", |s| file_preview_scene(s, "Discobox.png")),
    ("file-preview-unsupported", |s| file_preview_scene(s, "preview.bin")),
    ("files-conflict", |s| {
        files_scene(s);
        s.files.set_conflict(Some(crate::features::files::Conflict::demo()));
    }),
    ("usage", |s| {
        demo_scene(s);
        s.usage.set_details(true);
    }),
    ("dark", |s| {
        demo_scene(s);
        s.prefs.app_appearance = theme::Appearance::Dark;
    }),
    ("light", |s| {
        demo_scene(s);
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("chooser", |s| {
        demo_scene(s);
        s.open_chooser();
    }),
    ("new-box", new_box_scene),
    ("new-box-long-prompt", |s| {
        new_box_scene(s);
        let prompt = &mut s.new_box.as_mut().unwrap().prompt;
        prompt.replace_text(
            "Review the workspace setup and trace how the application loads its settings. Update the setup guide with the steps a new contributor needs to run the demo locally. "
                .repeat(8),
        );
    }),
    ("new-box-blocked", |s| {
        new_box_scene(s);
        s.new_box.as_mut().unwrap().pool = "remote".into();
    }),
    ("new-box-secrets", |s| {
        new_box_scene(s);
        let d = s.new_box.as_mut().unwrap();
        d.show_secrets = true;
        for (name, host) in [("OBOT_MCP_TOKEN", "mcp.example.com"), ("", "")] {
            d.add_secret();
            let item = d.secrets.last_mut().unwrap();
            item.environment = rune::TextEdit::new(name);
            item.host = rune::TextEdit::new(host);
        }
        d.secrets[0].token = rune::TextEdit::new("fixture-token");
    }),
    ("new-box-details", |s| {
        new_box_scene(s);
        let d = s.new_box.as_mut().unwrap();
        d.show_resources = true;
        d.manager = crate::features::new_box::ManagerAccess::On;
        d.error = Some("The selected pool is no longer accepting boxes.".into());
    }),
    ("new-box-creating", |s| {
        new_box_scene(s);
        let d = s.new_box.as_mut().unwrap();
        d.prompt = rune::TextEdit::new("Review the new layout.");
        d.creating = true;
    }),
];
