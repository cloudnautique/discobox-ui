use super::*;
use crate::app::State;

pub(super) const SCENES: Scenes<State> = &[
    ("box-rename", |s| {
        demo_scene(s);
        let target = app::BoxRef::new("demo", "demo-ui");
        s.select(target.clone());
        s.open_box_action(features::boxes::Action::Rename, vec![target]);
    }),
    ("bulk-archive", |s| {
        demo_scene(s);
        let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
        s.selection.set_picks(targets.clone());
        s.open_box_action(features::boxes::Action::Archive, targets);
    }),
    ("bulk-purge", |s| {
        demo_scene(s);
        s.jobs.set_inline(true);
        let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
        s.archive_via_sheet(&targets);
        // The demo settles an archive a few seconds later; Purge is offered once it has.
        for step in 1..=4 {
            s.tick(10.0 * f64::from(step));
        }
        s.selection.set_picks(targets.clone());
        s.open_box_action(features::boxes::Action::Purge, targets);
        s.jobs.set_inline(false);
    }),
    ("editor", |s| editor_scene(s, "demo-ui", &[editor::Editor::VSCode])),
    ("editor-light", |s| {
        editor_scene(s, "demo-ui", &[editor::Editor::VSCode]);
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("editor-stopped", |s| editor_scene(s, "demo-api", &editor::Editor::ALL)),
    ("editor-manager", |s| editor_scene(s, "demo-manager", &[editor::Editor::Zed])),
    ("editor-start", |s| {
        demo_box_scene(s, "demo-api");
        s.demo_editor_confirmation(crate::features::box_editor::Stage::Start);
    }),
    ("editor-start-light", |s| {
        demo_box_scene(s, "demo-api");
        s.prefs.app_appearance = theme::Appearance::Light;
        s.demo_editor_confirmation(crate::features::box_editor::Stage::Start);
    }),
    ("editor-ssh", |s| {
        demo_scene(s);
        s.select(app::BoxRef::new("demo", "demo-ui"));
        s.demo_editor_confirmation(crate::features::box_editor::Stage::Ssh);
    }),
    ("editor-error", |s| {
        demo_scene(s);
        s.select(app::BoxRef::new("demo", "demo-ui"));
        s.demo_editor_confirmation(crate::features::box_editor::Stage::Error(
            editor::format_cli_failure(
                editor::Editor::VSCode,
                std::path::Path::new("/usr/local/bin/discobox"),
                &[std::path::PathBuf::from("/opt/homebrew/bin/discobox")],
                Some("client version v0.19.0"),
                "decode response: decode SandboxRuntime: unexpected field \"startedFrom\"\na command goes after --: discobox tools vscode -- discobox:///demo-ui",
            ),
        ));
    }),
    ("box-link", |s| {
        demo_scene(s);
        ui::editor::open_link_entry(s);
    }),
    ("box-link-stopped", |s| {
        demo_scene(s);
        s.jobs.set_inline(true);
        s.receive_box_link("discobox:///demo-api");
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("audit", |s| {
        extras_scene(s);
        s.open_audit();
        s.tick(0.0);
        s.read_audit_body(features::audit_tools::Part::Response);
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("tools", |s| {
        extras_scene(s);
        s.open_tools();
        s.tick(0.0);
        s.extras.tools.as_mut().unwrap().advanced = true;
        s.jobs.set_inline(false);
    }),
    ("tool-session", |s| {
        extras_scene(s);
        s.open_tools();
        s.tick(0.0);
        s.launch_tool(Some("ai.discobox.diff"), false);
        s.tick(0.0);
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("shells-stacked", |s| shell_scene(s, false)),
    ("shells-side-by-side", |s| shell_scene(s, true)),
    ("shell-close", |s| {
        shell_scene(s, false);
        s.request_shell_close("shell-2");
    }),
    ("shell-rename", |s| {
        shell_scene(s, false);
        s.request_shell_rename("shell-2");
    }),
    ("pool-resources", |s| pool_scene(s, false, false)),
    ("pool-resources-stopped", |s| pool_scene_with(s, false, false, false)),
    ("pool-resources-crowded", |s| {
        pool_scene_with(s, false, false, false);
        let (pools, boxes) = crate::features::pool_resources::crowded_pool();
        s.answer_pool_read(pools, boxes);
    }),
    ("pool-resources-crowded-warnings", |s| {
        pool_scene_with(s, false, false, false);
        let (pools, boxes) = crate::features::pool_resources::crowded_pool_with_warnings();
        s.answer_pool_read(pools, boxes);
    }),
    ("pool-network", |s| pool_scene(s, true, false)),
    ("pool-clear", |s| pool_scene(s, false, true)),
    ("stopped", |s| demo_box_scene(s, "demo-api")),
    ("stopped-archived", |s| box_state_scene(s, r#"{"state":"archived"}"#)),
    ("box-starting", |s| {
        box_state_scene(s, r#"{"state":"awaiting_source"}"#);
        s.source_deliveries.insert(app::BoxRef::new("demo", "demo-api"), features::new_box::SourceDelivery::Delivering);
    }),
    ("box-source-unknown", |s| box_state_scene(s, r#"{"state":"awaiting_source"}"#)),
    ("box-delivery-failed", |s| {
        box_state_scene(s, r#"{"state":"awaiting_source"}"#);
        s.source_deliveries.insert(
            app::BoxRef::new("demo", "demo-api"),
            features::new_box::SourceDelivery::Failed(
                "task demo-api was created but source delivery failed; do not create again: git.example.test/acme/api.git needs Git credentials to be read.".into(),
            ),
        );
    }),
    ("status-bar-paused", |s| {
        demo_box_scene(s, "demo-ui");
        s.prefs.discobox_refresh_policy.manual = true;
        s.prefs.sidebar_visible = false;
    }),
    ("status-bar-disconnected", |s| {
        demo_scene(s);
        s.disconnect("demo");
    }),
    ("commands", |s| {
        demo_scene(s);
        s.commands_open = true;
    }),
    ("key-store-failed", |s| {
        demo_scene(s);
        struct Locked;
        impl Client for Locked {
            fn perform(&self, _: &Request) -> client::Result<Vec<u8>> {
                Err(client::ClientError::new(
                    "Could not access the Discobox identity in the OS secure store: User interaction is not allowed",
                )
                .step(net::diagnosis::Step::KeyRead))
            }
        }
        s.hosts.add(Host::new("lab", "Lab", "discobox://d1-dtztd73", false, Arc::new(Locked)));
        s.jobs.set_inline(true);
        s.connect("lab");
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("recovering", |s| {
        demo_scene(s);
        struct Down;
        impl Client for Down {
            fn perform(&self, _: &Request) -> client::Result<Vec<u8>> {
                Err(client::ClientError::new("Couldn’t reach d1-dtztd73 over iroh: no answer within 30 seconds")
                    .kind(client::ErrorKind::Transport))
            }
        }
        s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(Down)));
        s.jobs.set_inline(true);
        s.connect("lab");
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("shell-search", |s| {
        managers_scene(s, Some("demo-ui"));
        s.sidebar.search_mut().replace_text("triage");
    }),
    ("shell-search-light", |s| {
        managers_scene(s, Some("demo-ui"));
        s.sidebar.search_mut().replace_text("triage");
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("shell-search-nothing", |s| {
        managers_scene(s, None);
        s.sidebar.search_mut().replace_text("no such task");
    }),
    ("shell-filters", |s| {
        managers_scene(s, Some("demo-ui"));
        filters_scene(s);
    }),
    ("shell-filters-light", |s| {
        managers_scene(s, Some("demo-ui"));
        filters_scene(s);
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("shell-filter-archived", |s| {
        managers_scene(s, Some("demo-ui"));
        s.jobs.set_inline(true);
        s.archive_via_sheet(&[app::BoxRef::new("demo", "demo-api"), app::BoxRef::new("demo", "demo-tests")]);
        for step in 1..=4 {
            s.tick(10.0 * f64::from(step));
        }
        s.jobs.set_inline(false);
        s.notice = None;
        s.sidebar.set_filter(features::sidebar::ActivityFilter::Archived);
    }),
    ("shell-grouped-repository", |s| {
        managers_scene(s, Some("demo-ui"));
        s.set_grouping(prefs::Grouping::Repository, None);
    }),
    ("shell-grouped-repository-light", |s| {
        managers_scene(s, Some("demo-ui"));
        s.set_grouping(prefs::Grouping::Repository, None);
        s.prefs.app_appearance = theme::Appearance::Light;
    }),
    ("shell-grouped-state", |s| {
        managers_scene(s, Some("demo-ui"));
        s.set_grouping(prefs::Grouping::State, None);
        s.toggle_group("Stopped");
    }),
];

/// A state and two tags, any of which will do.
fn filters_scene(s: &mut State) {
    s.sidebar.set_filter(features::sidebar::ActivityFilter::Running);
    s.sidebar.toggle_tag_filter("branch");
    s.sidebar.toggle_tag_filter("job=triage");
    s.sidebar.set_tag_match_all(false);
}
