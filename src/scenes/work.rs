//! The Work page and the task rail (docs/design/new-shell/SPEC.md §5a, §2a).

use super::*;
use crate::features::task_rail::TaskTab;
use crate::features::work_inbox::InboxFilter;

const TASK: &str = "demo-api";

/// Boxes in every state under `demo-ui`, with issue and pull request links.
fn add_tasks(s: &mut State) {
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
}

/// `f` with jobs inline, then a few ticks.
fn inline(s: &mut State, now: f64, f: impl FnOnce(&mut State)) {
    s.jobs.set_inline(true);
    f(s);
    for _ in 0..4 {
        s.tick(now);
    }
    s.jobs.set_inline(false);
}

fn inbox(s: &mut State, filter: InboxFilter) {
    managers_scene(s, None);
    inline(s, 0.0, |s| {
        s.open_work();
        s.work_inbox.set_filter(filter);
    });
}

fn rail(s: &mut State) {
    managers_scene(s, None);
    inline(s, 0.0, |s| s.open_lead(app::BoxRef::new("demo", "demo-ui")));
}

/// The rail with the worker started and open on `tab`.
fn task(s: &mut State, tab: TaskTab) {
    rail(s);
    let child = app::BoxRef::new("demo", TASK);
    inline(s, 1.0, |s| s.box_action(&child, "start", None));
    inline(s, 1.0, |s| {
        s.open_task(child.clone());
        s.pick_task_tab(tab);
    });
    s.notice = None;
}

pub(super) const SCENES: Scenes<State> = &[
    ("work-inbox", |s| inbox(s, InboxFilter::All)),
    ("work-inbox-filtered", |s| inbox(s, InboxFilter::NeedsYou)),
    ("work-inbox-empty", |s| {
        inbox(s, InboxFilter::Working);
        if let Some(mut host) = s.edit_host_inventory("demo") {
            host.boxes_mut().retain(|b| b.id == "demo-tests");
        }
    }),
    // The same box before its tasks are asked for: the header's button is all that shows.
    ("task-rail-closed", |s| managers_scene(s, Some("demo-ui"))),
    ("task-rail", rail),
    ("task-rail-links", |s| {
        managers_scene(s, None);
        add_tasks(s);
        inline(s, 0.0, |s| s.open_lead(app::BoxRef::new("demo", "demo-ui")));
    }),
    ("task-rail-manager", |s| {
        managers_scene(s, None);
        let lead = s
            .work_families()
            .iter()
            .find(|f| f.has_tasks() && f.lead.b.id != "demo-ui" && features::managers::is_manager(&f.lead.b))
            .map(|f| app::BoxRef::new(&f.lead.host, &f.lead.b.id));
        inline(s, 0.0, |s| {
            if let Some(lead) = lead {
                s.open_lead(lead);
            }
        });
    }),
    ("task-maximized", |s| {
        rail(s);
        inline(s, 0.0, State::toggle_focus_mode);
    }),
    ("task-approval", |s| {
        rail(s);
        let client = client::DemoClient::new(false);
        client.set_worker_approval_pending(true);
        *s.hosts.each_edit().next().unwrap().client_mut() = std::sync::Arc::new(client);
        inline(s, 0.0, |s| {
            s.refresh_approvals();
            s.open_task(app::BoxRef::new("demo", TASK));
        });
    }),
    // The floating panel stays over the lead's terminal.
    ("task-panel", |s| {
        rail(s);
        inline(s, 0.0, |s| {
            s.open_task(app::BoxRef::new("demo", TASK));
            s.toggle_panel();
        });
    }),
    ("task-terminal", |s| {
        rail(s);
        inline(s, 0.0, |s| s.open_task(app::BoxRef::new("demo", TASK)));
    }),
    ("task-live-terminal", |s| task(s, TaskTab::Terminal)),
    ("task-files", |s| task(s, TaskTab::Files)),
    // Stopped while its files were listed: the listing stays, read only.
    ("task-files-saved", |s| {
        task(s, TaskTab::Files);
        inline(s, 2.0, |s| s.box_action(&app::BoxRef::new("demo", TASK), "stop", None));
        s.notice = None;
    }),
    ("task-changes", |s| task(s, TaskTab::Changes)),
    ("task-services", |s| task(s, TaskTab::Services)),
];
