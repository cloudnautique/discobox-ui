use super::*;

#[test]
fn scene_new_box() {
    let a11y = scene(new_box());
    says(
        &a11y,
        &[
            "New task",
            "Create a workspace for your agent. Want a manager to run it? Ask it in its chat.",
            "DESTINATION & AGENT",
            "Computer",
            "Pool",
            "Harness",
        ],
    );
    says(&a11y, &["Demo computer", "Development", "Demo agent · Default", "Recent repositories", "Starting prompt"]);
    says(&a11y, &["MANAGER ACCESS", "Discobox API access", "Harness default · Off", "Task secrets", "Optional"]);
    says(&a11y, &["55.0 GiB data disk available", "Details", "Cancel", "Create Task"]);
    // The keycap shows the New Box shortcut as this platform writes it.
    let s = new_box();
    let shortcut = super::new_box::model(&s, s.new_box.as_ref().unwrap(), 850.0).shortcut.expect("a shortcut");
    says(&a11y, &[&shortcut]);
    never_says(&a11y, &["Hide Details", "Remove secret", "Creating your task…", "Credential 1"]);
    assert!(item(&a11y, "Create Task")["dis"].is_null());
    for key in ["new-box-computer", "new-box-pool", "new-box-harness", "new-box-manager", "new-box-repositories"] {
        assert!(a11y.contains(key), "{key} missing");
    }
}

#[test]
fn scene_new_box_states() {
    for (name, make) in new_box_scenes() {
        let a11y = scene(make());
        match name {
            "new-box-loading" => {
                says(&a11y, &["Loading harnesses…"]);
                assert_eq!(item(&a11y, "Create Task")["dis"], true);
            }
            "new-box-creating" => {
                says(&a11y, &["Creating your task…"]);
                for label in ["Cancel", "Create Task", "Details", "Task secrets"] {
                    assert_eq!(item(&a11y, label)["dis"], true, "{label} while creating");
                }
            }
            "new-box-error" => says(&a11y, &["The selected pool is no longer accepting tasks."]),
            "new-box-pool-unknown" => says(&a11y, &["Resource availability is unverified"]),
            "new-box-pool-stale" => says(&a11y, &["Resource measurements are out of date"]),
            "new-box-pool-warning" => says(
                &a11y,
                &[
                    "Pool resources need attention",
                    "Data disk space is low.",
                    "Available memory is low.",
                    "CPU usage is high.",
                ],
            ),
            "new-box-pool-blocked" | "new-box-pool-blocked-disk" => {
                says(&a11y, &["Pool cannot accept a new task"]);
                assert_eq!(item(&a11y, "Create Task")["dis"], true);
            }
            "new-box-pool-error" => says(&a11y, &["The server answered 500 for pool resources."]),
            "new-box-details" => says(
                &a11y,
                &[
                    "Hide Details",
                    "Memory available 10.0 GiB · CPU",
                    "Cache free space is unavailable.",
                    "Manage Resources…",
                ],
            ),
            "new-box-details-no-pool" => {
                says(&a11y, &["Cache free space is unavailable."]);
                never_says(&a11y, &["Memory available"]);
            }
            "new-box-harness-legacy" => {
                says(&a11y, &["Legacy agent", "This host uses the legacy harness API."]);
                assert_eq!(item(&a11y, "Harness default · Off")["dis"], true);
            }
            "new-box-harness-unconfigured" => says(&a11y, &["Choose a configured harness.", "Unavailable agent"]),
            "new-box-harness-none" => says(&a11y, &["Choose a harness"]),
            "new-box-repository-remote" => {
                never_says(&a11y, &["Rune can’t"]);
                assert_ne!(item(&a11y, "Create Task")["dis"], true);
            }
            "new-box-repository-folder" => {
                says(&a11y, &["Enter a Git URL or owner/repo. Rune can’t send a folder from this computer yet."]);
            }
            "new-box-manager-on" => says(
                &a11y,
                &[
                    "Enable for this task",
                    "Create Manager Task",
                    "Creating this task also enables its Discobox API access",
                ],
            ),
            "new-box-manager-off" => says(&a11y, &["Off for this task", "Create Task"]),
            "new-box-manager-default-on" => says(&a11y, &["Harness default · Enabled", "Create Manager Task"]),
            "new-box-secrets-open" => says(
                &a11y,
                &["API keys and MCP tokens used by this task.", "Add secret", "Use ${VARIABLE} in your MCP headers."],
            ),
            "new-box-secret" => {
                says(&a11y, &["Task secret", "Remove secret", "Environment variable", "Allowed host", "Secret value"]);
                says(&a11y, &["Add another secret", "Token drafts are cleared when you change computers"]);
                says(&a11y, &["OBOT_MCP_TOKEN", "mcp.example.com"]);
                // The token's field is secure: its text isn't in the tree.
                never_says(&a11y, &["fixture-token"]);
            }
            "new-box-secret-invalid" => {
                says(&a11y, &["Credential 1: enter an environment variable such as OBOT_MCP_TOKEN."])
            }
            "new-box-secrets-closed" => {
                says(&a11y, &["Task secrets", "1"]);
                never_says(&a11y, &["Remove secret", "Add another secret"]);
            }
            "new-box-secrets-full" => never_says(&a11y, &["Add another secret", "Add secret"]),
            _ => {}
        }
    }
}

fn new_box_runtime(s: State) -> Runtime<State> {
    runtime(s)
}

/// Scrolls the sheet's form by `dy` points, from the repository field's row.
fn scroll_new_box(rt: &mut Runtime<State>, dy: f32) {
    let (x, y) = rt.find("new-box-repository").unwrap();
    rt.wheel(x, y, -dy);
    for _ in 0..30 {
        rt.frame(rt.state.now + 0.02);
    }
}

#[test]
fn the_scripted_new_box_sheet_toggles_and_edits_its_drafts() {
    let mut rt = new_box_runtime(new_box());
    press(&mut rt, "new-box-resources");
    assert!(rt.state.new_box.as_ref().unwrap().show_resources);
    says(&rt.a11y_json(), &["Hide Details", "Manage Resources…"]);
    press(&mut rt, "new-box-resources");
    assert!(!rt.state.new_box.as_ref().unwrap().show_resources);

    press(&mut rt, "new-box-secrets");
    assert!(rt.state.new_box.as_ref().unwrap().show_secrets);
    // The form scrolls: the buttons below the fold are reached by scrolling to them.
    scroll_new_box(&mut rt, 400.0);
    press(&mut rt, "new-box-add-secret");
    press(&mut rt, "new-box-add-secret");
    let ids: Vec<_> = rt.state.new_box.as_ref().unwrap().secrets.iter().map(|secret| secret.id).collect();
    assert_eq!(ids.len(), 2);
    // Each draft's fields are Rust text fields, found by their keys.
    for id in &ids {
        for key in ["new-box-environment-", "new-box-allowed-host-", "new-box-secret-value-"] {
            assert!(rt.find(&format!("{key}{id}")).is_some(), "{key}{id}");
        }
    }
    press(&mut rt, &format!("new-box-remove-secret-{}", ids[0]));
    let left: Vec<_> = rt.state.new_box.as_ref().unwrap().secrets.iter().map(|secret| secret.id).collect();
    assert_eq!(left, [ids[1]]);
    press(&mut rt, "new-box-secrets");
    assert!(!rt.state.new_box.as_ref().unwrap().show_secrets);
    assert_eq!(rt.state.new_box.as_ref().unwrap().secrets.len(), 1, "closing keeps the drafts");

    press(&mut rt, "new-box-cancel");
    assert!(rt.state.new_box.is_none());
}

#[test]
fn typing_in_a_new_box_field_draws_the_sheet_again() {
    use rune::{Ime, Key, KeyEvent, Mods};
    let mut rt = new_box_runtime(new_box());
    let (x, y) = rt.find("new-box-repository").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.ime(Ime::Commit("owner/repo".into()));
    rt.frame(1.0);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "owner/repo");
    assert!(rt.accessibility_json().to_string().contains("owner/repo"), "the field shows what was typed");
    // The footer follows the draft: outside the demo a repository blocks Create, and clearing it
    // frees Create again.
    rt.key(KeyEvent { key: Key::Backspace, mods: Mods::default() });
    rt.frame(1.1);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "owner/rep");
}

#[test]
fn a_secret_token_stays_out_of_the_model_and_its_hash() {
    use std::hash::{Hash, Hasher};
    let hash = |token: &str| {
        let mut s = new_box();
        secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", token);
        let d = s.new_box.as_ref().unwrap();
        let model = super::new_box::model(&s, d, 850.0);
        let json = serde_json::to_string(&model).unwrap();
        assert!(!json.contains(token), "the token is in the model: {json}");
        let mut h = std::hash::DefaultHasher::new();
        model.hash(&mut h);
        h.finish()
    };
    // Same length, different text: the sheet needn't draw again, and the token isn't hashed.
    assert_eq!(hash("secret-token-aaaa"), hash("secret-token-bbbb"));
    assert_ne!(hash("secret-token-aaaa"), hash("secret-token"));
}

#[test]
fn the_new_box_menus_are_rust_popups() {
    let mut rt = new_box_runtime(new_box());
    let items = |rt: &Runtime<State>, ids: &[&str]| {
        let menu = rt.popup_menu().expect("a menu opened");
        for id in ids {
            assert!(menu.find(id).is_some(), "{id} missing");
        }
    };
    // Pool: Automatic placement and each pool; picking one chooses it.
    press(&mut rt, "new-box-pool");
    items(&rt, &["", "local", "remote"]);
    rt.resolve_popup(Some("remote")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.new_box.as_ref().unwrap().pool, "remote");
    says(&rt.a11y_json(), &["Experiments", "Pool cannot accept a new task"]);
    // Harness: a harness that isn't configured is listed, but can't be chosen. Choosing one
    // resets the manager access.
    rt.state.new_box.as_mut().unwrap().manager = crate::features::new_box::ManagerAccess::On;
    press(&mut rt, "new-box-harness");
    let menu = rt.popup_menu().unwrap();
    assert!(menu.find("demo-unconfigured").is_some_and(|item| !item.is_enabled()));
    assert!(menu.find("demo-review").is_some_and(|item| item.is_enabled()));
    rt.resolve_popup(Some("demo-review")).unwrap();
    rt.frame(rt.state.now + 0.03);
    let d = rt.state.new_box.as_ref().unwrap();
    assert!(d.harness == "demo-review" && d.manager == crate::features::new_box::ManagerAccess::Default);
    // Manager access.
    press(&mut rt, "new-box-manager");
    items(&rt, &["default", "off", "on"]);
    rt.resolve_popup(Some("on")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert!(rt.state.new_box.as_ref().unwrap().manager == crate::features::new_box::ManagerAccess::On);
    says(&rt.a11y_json(), &["Create Manager Task", "Enable for this task"]);
    // Recent repositories: the selected box's repository, then the field has it.
    press(&mut rt, "new-box-repositories");
    items(&rt, &["current-heading", "https://github.com/acme/discobox-ui.git", ""]);
    rt.resolve_popup(Some("https://github.com/acme/discobox-ui.git")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "https://github.com/acme/discobox-ui.git");
    // Dismissing a menu changes nothing.
    press(&mut rt, "new-box-pool");
    rt.resolve_popup(None).unwrap();
    assert_eq!(rt.state.new_box.as_ref().unwrap().pool, "remote");
    // Computer: the one connected computer, already chosen.
    press(&mut rt, "new-box-computer");
    items(&rt, &["demo"]);
}

#[test]
fn the_scripted_new_box_sheet_manages_resources_and_creates_in_the_demo() {
    let mut rt = new_box_runtime(new_box());
    press(&mut rt, "new-box-resources");
    press(&mut rt, "new-box-manage-resources");
    assert!(rt.state.pool_resources.is_some(), "Manage Resources… opens the pool sheet");
    rt.state.close_pool_resources();

    let mut rt = new_box_runtime(new_box());
    rt.state.new_box.as_mut().unwrap().prompt = rune::TextEdit::new("Set up a workspace.");
    rt.invalidate();
    press(&mut rt, "new-box-create");
    assert!(rt.state.new_box.as_ref().unwrap().creating, "the Create slot starts the demo task");
    says(&rt.a11y_json(), &["Creating your task…"]);
    for _ in 0..4 {
        rt.state.tick(1.0);
    }
    assert!(rt.state.new_box.is_none());
    assert_eq!(rt.state.selected_box().unwrap().1.id, "demo-new-1");
}

#[test]
fn new_box_actions_are_checked_again() {
    for refused in [
        r#"{"type":"newBox","action":{"op":"menu"}}"#,
        r#"{"type":"newBox","action":{"op":"menu","picker":"project"}}"#,
        r#"{"type":"newBox","action":{"op":"menu","picker":"pool","id":"remote"}}"#,
        r#"{"type":"newBox","action":{"op":"removeSecret"}}"#,
        r#"{"type":"newBox","action":{"op":"removeSecret","id":-1}}"#,
        r#"{"type":"newBox","action":{"op":"removeSecret","id":"1"}}"#,
        r#"{"type":"newBox","action":{"op":"close","force":true}}"#,
        r#"{"type":"newBox","action":{"op":"addSecret","token":"x"}}"#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
    // Nothing runs without an open sheet.
    let mut s = demo("demo-ui");
    for action in [
        Action::NewBox { action: NewBoxAction::Close {} },
        Action::NewBox { action: NewBoxAction::ToggleSecrets {} },
        Action::NewBox { action: NewBoxAction::AddSecret {} },
    ] {
        apply(&mut s, action, None);
    }
    assert!(s.new_box.is_none());

    // While the box is created, nothing on the form changes and the sheet can't close.
    let mut s = new_box();
    secret(&mut s, "A", "a.example.com", "t");
    let id = draft(&mut s).secrets[0].id as u32;
    draft(&mut s).creating = true;
    for action in [
        Action::NewBox { action: NewBoxAction::Close {} },
        Action::NewBox { action: NewBoxAction::ToggleSecrets {} },
        Action::NewBox { action: NewBoxAction::AddSecret {} },
        Action::NewBox { action: NewBoxAction::RemoveSecret { id } },
        Action::NewBox { action: NewBoxAction::ToggleResources {} },
        Action::NewBox { action: NewBoxAction::ManageResources {} },
    ] {
        apply(&mut s, action, None);
    }
    let d = s.new_box.as_ref().unwrap();
    assert!(d.show_secrets && d.secrets.len() == 1 && !d.show_resources, "the drafts are unchanged");
    assert!(s.pool_resources.is_none());

    // A secret that isn't there is ignored, and the 16th draft is the last.
    let mut s = new_box();
    secret(&mut s, "A", "a.example.com", "t");
    apply(&mut s, Action::NewBox { action: NewBoxAction::RemoveSecret { id: 99 } }, None);
    assert_eq!(draft(&mut s).secrets.len(), 1);
    for _ in 0..20 {
        apply(&mut s, Action::NewBox { action: NewBoxAction::AddSecret {} }, None);
    }
    assert_eq!(draft(&mut s).secrets.len(), 16);
    // Add secret is only on the open card.
    let mut s = new_box();
    apply(&mut s, Action::NewBox { action: NewBoxAction::AddSecret {} }, None);
    assert!(draft(&mut s).secrets.is_empty());

    // Menus that the button disables don't open: loading, creating, a legacy harness, no catalog.
    let opened = |s: State, picker: &str| {
        let mut rt = new_box_runtime(s);
        let action =
            Action::decode(&json(&format!(r#"{{"type":"newBox","action":{{"op":"menu","picker":"{picker}"}}}}"#)))
                .unwrap();
        rt.update(|s, tx| apply(s, action, Some(tx)));
        rt.frame(rt.state.now + 0.03);
        rt.popup_menu().is_some()
    };
    assert!(opened(new_box(), "pool"));
    for picker in ["pool", "harness", "manager", "computer", "repositories"] {
        let mut s = new_box();
        draft(&mut s).creating = true;
        assert!(!opened(s, picker), "{picker} opened while creating");
    }
    for picker in ["pool", "harness"] {
        let mut s = new_box();
        draft(&mut s).loading = true;
        assert!(!opened(s, picker), "{picker} opened while loading");
    }
    let mut s = new_box();
    draft(&mut s).harness = "demo-legacy".into();
    assert!(!opened(s, "manager"), "a legacy harness can't grant API access");
    let mut s = new_box();
    draft(&mut s).harness = String::new();
    assert!(!opened(s, "manager"), "no harness, no manager access");
    let mut s = new_box();
    draft(&mut s).catalog.pools.clear();
    assert!(!opened(s, "pool"));
}
