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
        s.sidebar.set_mode(app::SidebarMode::Boxes);
        let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
        s.selection.set_picks(targets.clone());
        s.open_box_action(features::boxes::Action::Archive, targets);
    }),
    ("bulk-purge", |s| {
        demo_scene(s);
        s.sidebar.set_mode(app::SidebarMode::Boxes);
        s.jobs.set_inline(true);
        let targets = vec![app::BoxRef::new("demo", "demo-ui"), app::BoxRef::new("demo", "demo-api")];
        s.archive_via_sheet(&targets);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.sidebar.set_filter(app::ActivityFilter::Archived);
        s.selection.set_picks(targets.clone());
        s.open_box_action(features::boxes::Action::Purge, targets);
        s.jobs.set_inline(false);
    }),
    ("task-rail", |s| {
        task_scene(s);
        s.jobs.set_inline(false);
    }),
    ("task-rail-links", |s| {
        // Issue and pull request links, an idle and a working task, and a failed one.
        demo_scene(s);
        s.jobs.set_inline(true);
        let running = |program: serde_json::Value| {
            serde_json::json!({"state": "ready", "runtimeState": "running", "agentStatus": {"sessions":
                [{"primary": true, "execStatus": "running", "programStatus": program}]}})
        };
        let tasks = [
            (
                "task-working",
                "Implement pagination",
                serde_json::json!({"repo": "acme/discobox", "issue": "12", "pr": "18", "job": "implement"}),
                running(serde_json::json!({"state": "working", "msg": "Writing the cursor tests"})),
            ),
            (
                "task-idle",
                "Update the docs",
                serde_json::json!({"repo": "acme/discobox", "pr": "21"}),
                running(serde_json::json!({"state": "idle"})),
            ),
            (
                "task-failed",
                "Bump the toolchain",
                serde_json::json!({"repo": "acme/discobox", "pr": "22"}),
                serde_json::json!({"state": "failed", "errorMessage": "Source delivery needs attention."}),
            ),
        ];
        if let Some(mut host) = s.edit_host_inventory("demo") {
            for (id, name, tags, runtime) in tasks {
                let task = serde_json::json!({"id": id, "projectId": "demo", "parentSandboxId": "demo-ui", "displayName": name,
                    "runtime": runtime, "meta": {"tags": tags}, "poolId": "local"});
                host.boxes_mut().push(serde_json::from_value(task).expect("a demo task"));
            }
        }
        s.open_lead(app::BoxRef::new("demo", "demo-ui"));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.jobs.set_inline(false);
    }),
    ("task-approval", |s| {
        task_scene(s);
        let client = client::DemoClient::new(false);
        client.set_worker_approval_pending(true);
        *s.hosts.each_edit().next().unwrap().client_mut() = std::sync::Arc::new(client);
        s.refresh_approvals();
        s.open_task(app::BoxRef::new("demo", "demo-api"));
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("task-terminal", |s| {
        task_scene(s);
        s.open_task(app::BoxRef::new("demo", "demo-api"));
        s.tick(0.0);
        s.jobs.set_inline(false);
    }),
    ("task-live-terminal", |s| {
        task_scene(s);
        let child = app::BoxRef::new("demo", "demo-api");
        s.box_action(&child, "start", None);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.open_task(child);
        s.tick(1.0);
        s.jobs.set_inline(false);
    }),
    ("task-files", |s| {
        task_scene(s);
        let child = app::BoxRef::new("demo", "demo-api");
        s.box_action(&child, "start", None);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.open_task(child);
        s.pick_task_tab(crate::features::task_rail::Tab::Files);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.jobs.set_inline(false);
    }),
    ("task-services", |s| {
        task_scene(s);
        let child = app::BoxRef::new("demo", "demo-api");
        s.box_action(&child, "start", None);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.open_task(child);
        s.pick_task_tab(crate::features::task_rail::Tab::Services);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.jobs.set_inline(false);
    }),
    ("task-network", |s| {
        task_scene(s);
        s.toggle_task_services();
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.jobs.set_inline(false);
    }),
    ("task-changes", |s| {
        task_scene(s);
        let child = app::BoxRef::new("demo", "demo-api");
        s.box_action(&child, "start", None);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.open_task(child);
        s.pick_task_tab(crate::features::task_rail::Tab::Changes);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.jobs.set_inline(false);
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
    ("stopped", |s| {
        demo_box_scene(s, "demo-api");
    }),
    ("stopped-without-snapshot", |s| {
        demo_box_scene(s, "demo-api");
        s.details.without_saved_screen("No saved terminal screen");
    }),
    ("commands", |s| {
        demo_scene(s);
        s.commands_open = true;
    }),
    ("archived", |s| {
        demo_scene(s);
        s.sidebar.set_filter(app::ActivityFilter::Archived);
    }),
    ("parents", |s| {
        demo_scene(s);
        s.prefs.box_grouping = prefs::Grouping::Parent;
    }),
    ("two-computers", |s| {
        demo_scene(s);
        s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(DemoClient::new(false))));
        s.jobs.set_inline(true);
        s.connect("lab");
        s.tick(0.0);
        s.tick(0.0);
        s.jobs.set_inline(false);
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
];
