use super::*;

pub(super) fn new_box_scenes() -> Vec<NewBoxScene> {
    let light = |mut s: State| {
        s.prefs.app_appearance = crate::theme::Appearance::Light;
        s
    };
    let long = "Review the workspace setup and trace how the application loads its settings. Update the setup guide with the steps a new contributor needs to run the demo locally. ".repeat(8);
    vec![
        ("new-box", Box::new(new_box)),
        ("new-box-light", Box::new(move || light(new_box()))),
        (
            "new-box-loading",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).loading = true;
                s
            }),
        ),
        (
            "new-box-catalog-not-loaded",
            Box::new(|| {
                let mut s = demo("demo-ui", "services");
                s.jobs.set_inline(false);
                s.open_new_box();
                s
            }),
        ),
        (
            "new-box-creating",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).creating = true;
                s
            }),
        ),
        (
            "new-box-creating-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).creating = true;
                light(s)
            }),
        ),
        (
            "new-box-error",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).error = Some("The selected pool is no longer accepting boxes.".into());
                s
            }),
        ),
        ("new-box-pool-unknown", Box::new(with_pool(serde_json::Value::Null))),
        ("new-box-pool-stale", Box::new(with_pool(reported(55.0, 10.0, 1.0, 600.0)))),
        ("new-box-pool-warning", Box::new(with_pool(reported(1.0, 0.1, 7.5, 1.0)))),
        ("new-box-pool-warning-light", Box::new(move || light(with_pool(reported(1.0, 0.1, 7.5, 1.0))()))),
        ("new-box-pool-blocked-disk", Box::new(with_pool(reported(0.0, 10.0, 1.0, 1.0)))),
        (
            "new-box-pool-blocked",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).pool = "remote".into();
                s
            }),
        ),
        (
            "new-box-pool-error",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).catalog.pool_error = Some("The server answered 500 for pool resources.".into());
                s
            }),
        ),
        (
            "new-box-details",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).show_resources = true;
                s
            }),
        ),
        (
            "new-box-details-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).show_resources = true;
                light(s)
            }),
        ),
        (
            "new-box-details-warning",
            Box::new(|| {
                let mut s = with_pool(reported(1.0, 0.1, 7.5, 1.0))();
                draft(&mut s).show_resources = true;
                s
            }),
        ),
        (
            "new-box-details-no-pool",
            Box::new(|| {
                let mut s = new_box();
                let d = draft(&mut s);
                d.show_resources = true;
                d.catalog.pools.clear();
                s
            }),
        ),
        (
            "new-box-harness-review",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-review".into();
                s
            }),
        ),
        (
            "new-box-harness-legacy",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-legacy".into();
                s
            }),
        ),
        (
            "new-box-harness-unconfigured",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-unconfigured".into();
                s
            }),
        ),
        (
            "new-box-harness-none",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = String::new();
                s
            }),
        ),
        (
            "new-box-pool-chosen",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).pool = "local".into();
                s
            }),
        ),
        (
            "new-box-repository",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).repository = rune::TextEdit::new("acme/discobox-ui");
                s
            }),
        ),
        (
            "new-box-repository-remote",
            Box::new(|| {
                let mut s = lab("demo-ui", "services");
                s.open_new_box();
                s.tick(0.0);
                draft(&mut s).repository = rune::TextEdit::new("acme/discobox-ui@main");
                s
            }),
        ),
        (
            "new-box-repository-folder",
            Box::new(|| {
                let mut s = lab("demo-ui", "services");
                s.open_new_box();
                s.tick(0.0);
                draft(&mut s).repository = rune::TextEdit::new("~/src/app");
                s
            }),
        ),
        (
            "new-box-prompt",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).prompt = rune::TextEdit::new("Review the new layout.");
                s
            }),
        ),
        (
            "new-box-prompt-focused",
            Box::new(|| {
                let mut s = new_box();
                let d = draft(&mut s);
                d.prompt = rune::TextEdit::new("Review the new layout.");
                d.prompt.focused = true;
                s
            }),
        ),
        (
            "new-box-long-prompt",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).prompt.replace_text(long.clone());
                s
            }),
        ),
        (
            "new-box-long-prompt-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).prompt.replace_text("Trace how the application loads its settings. ".repeat(40));
                light(s)
            }),
        ),
        (
            "new-box-manager-on",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).manager = crate::features::new_box::ManagerAccess::On;
                s
            }),
        ),
        (
            "new-box-manager-on-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).manager = crate::features::new_box::ManagerAccess::On;
                light(s)
            }),
        ),
        (
            "new-box-manager-off",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).manager = crate::features::new_box::ManagerAccess::Off;
                s
            }),
        ),
        (
            "new-box-manager-default-on",
            Box::new(|| {
                let mut s = new_box();
                let host = s.host("demo").unwrap();
                let key = crate::prefs::HarnessLaunchDefaults::key(
                    host.address(),
                    host.project_id().unwrap(),
                    "demo-harness",
                );
                s.prefs.harness_launch_defaults.set(key, true);
                s
            }),
        ),
        (
            "new-box-secrets-open",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).show_secrets = true;
                s
            }),
        ),
        (
            "new-box-secret",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                s
            }),
        ),
        (
            "new-box-secret-light",
            Box::new(move || {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                light(s)
            }),
        ),
        (
            "new-box-secret-invalid",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "1BAD", "https://mcp.example.com", "");
                s
            }),
        ),
        (
            "new-box-secrets-two",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                secret(&mut s, "OTHER_TOKEN", "api.example.com", "another-token");
                s
            }),
        ),
        (
            "new-box-secrets-closed",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                draft(&mut s).show_secrets = false;
                s
            }),
        ),
        (
            "new-box-secrets-creating",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                draft(&mut s).creating = true;
                s
            }),
        ),
        (
            "new-box-secrets-full",
            Box::new(|| {
                let mut s = new_box();
                for i in 0..16 {
                    secret(&mut s, &format!("TOKEN_{i}"), "mcp.example.com", "t");
                }
                s
            }),
        ),
        (
            "new-box-everything",
            Box::new(|| {
                let mut s = with_pool(reported(1.0, 0.1, 7.5, 1.0))();
                let d = draft(&mut s);
                d.show_resources = true;
                d.manager = crate::features::new_box::ManagerAccess::On;
                d.repository = rune::TextEdit::new("acme/discobox-ui");
                d.prompt = rune::TextEdit::new("Review the new layout.\nThen the next one.");
                d.error = Some("The selected pool is no longer accepting boxes.".into());
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "");
                s
            }),
        ),
    ]
}
