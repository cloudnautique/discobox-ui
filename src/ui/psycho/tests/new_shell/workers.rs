use super::*;

#[test]
fn a_worker_opens_on_activity_and_other_boxes_keep_terminal_first() {
    use crate::features::shell::WorkerTab;
    let mut s = open_box("demo-worker-triage");
    assert_eq!(s.worker_tab(), Some(WorkerTab::Activity));
    // A manager this desktop has no record of making is not named (L9); a recorded one is.
    never_says(&scene(open_box("demo-worker-triage")), &["Asked to"]);
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, "demo-manager", crate::ledger::Purpose::Manager);
    let a11y = scene(s);
    says(&a11y, &["Activity", "Terminal", "Files", "What it did", "Asked to", "This task", "Open the terminal"]);
    // A manager and a plain box have no Activity tab: a manager opens on its chat (Act 6), a plain
    // box stays on its terminal.
    let manager = open_box("demo-manager");
    assert_eq!(manager.worker_tab(), None);
    assert_eq!(manager.manager_tab(), crate::features::shell::ManagerTab::Chat);
    let plain = open_box("demo-api");
    assert_eq!(plain.worker_tab(), None);
    never_says(&scene(plain), &["What it did", "box-tab-Activity"]);
}

#[test]
fn a_workers_tabs_switch_between_activity_and_its_panes() {
    use crate::features::shell::WorkerTab;
    let mut rt = runtime(open_box("demo-worker-triage"));
    press(&mut rt, "box-tab-Terminal");
    assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Terminal));
    assert!(!rt.state.files.visible() && !rt.state.worker_page());
    press(&mut rt, "box-tab-Files");
    assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Files));
    assert!(rt.state.files.visible());
    press(&mut rt, "box-tab-Activity");
    assert!(rt.state.worker_page());
    press(&mut rt, "open-terminal");
    assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Terminal));
    // Another worker opens on Activity again.
    rt.state.select(BoxRef::new("demo", "demo-worker-reviews"));
    assert!(rt.state.worker_page());
}

#[test]
fn an_activity_with_nothing_to_show_says_so() {
    let mut s = open_box("demo-worker-reviews");
    let mut h = s.edit_host_inventory("demo").unwrap();
    let b = h.boxes_mut().iter_mut().find(|b| b.id == "demo-worker-reviews").unwrap();
    b.created_at = None;
    b.config.source = None;
    let a11y = scene(s);
    says(&a11y, &["Nothing yet. Steps show here as it works."]);
}

#[test]
fn the_oldest_steps_fold_after_twenty_until_asked_for() {
    let mut s = open_box("demo-worker-triage");
    let now = crate::activity::now();
    for i in 0..30 {
        s.push_home_feed_box_for_test(
            "demo",
            "demo-worker-triage",
            "Triage 4 new issues went to idle",
            now - f64::from(i) * 60.0,
        );
    }
    let h = s.host("demo").unwrap();
    let b = h.find("demo-worker-triage").unwrap();
    let m = activity::model(&s, h, b, false);
    assert_eq!(m.steps.len(), activity::SHOWN);
    assert!(m.earlier > 0);
    // The link sits below the fold of a 850 pt window: send its action.
    let mut rt = runtime(s);
    rt.frame(0.25);
    says(&rt.a11y_json(), &[&format!("Show {} earlier steps", m.earlier)]);
    activity::apply(&mut rt.state, ActivityAction::ShowEarlier {});
    let h = rt.state.host("demo").unwrap();
    let m = activity::model(&rt.state, h, h.find("demo-worker-triage").unwrap(), false);
    assert_eq!(m.earlier, 0);
    assert!(m.steps.len() > activity::SHOWN);
}

/// The credential a request's words name: what follows *with your*.
fn credential(s: &State, item: &crate::features::approvals::Item) -> String {
    let words = s.describe_request(item).words;
    words.split_once(" with your ").unwrap_or_else(|| panic!("no credential in {words:?}")).1.to_owned()
}

#[test]
fn a_request_names_the_credential_it_would_use() {
    let mut s = inline_state();
    let item = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    // Before the computer's credentials are known: just GitHub.
    s.home.credentials_mut().clear();
    assert_eq!(credential(&s, &item), "GitHub");
    s.home.credentials_mut().insert(
        "demo".into(),
        vec![crate::features::home::Credential {
            id: "id-github-acme".into(),
            name: "github-acme".into(),
            well_known: "github".into(),
            hosts: vec!["api.github.com".into()],
        }],
    );
    assert_eq!(credential(&s, &item), "GitHub token github-acme", "the only one is the one");
    s.home.credentials_mut().insert(
        "demo".into(),
        vec![
            crate::features::home::Credential {
                id: "id-github-other".into(),
                name: "github-other".into(),
                well_known: "github".into(),
                hosts: vec!["api.github.com".into()],
            },
            crate::features::home::Credential {
                id: "id-Work token".into(),
                name: "Work token".into(),
                well_known: "github".into(),
                hosts: vec!["api.github.com".into()],
            },
        ],
    );
    assert_eq!(credential(&s, &item), "GitHub", "two could be, so it doesn’t guess");
    // One that is not GitHub's, or whose routes don't reach the request's hosts, is not it, and
    // the box's own name for the request never names one.
    s.home.credentials_mut().insert(
        "demo".into(),
        vec![
            crate::features::home::Credential {
                id: "id-github-acme".into(),
                name: "github-acme".into(),
                well_known: String::new(),
                hosts: vec!["api.github.com".into()],
            },
            crate::features::home::Credential {
                id: "id-github-web".into(),
                name: "github-web".into(),
                well_known: "github".into(),
                hosts: vec!["github.com".into()],
            },
        ],
    );
    assert_eq!(credential(&s, &item), "GitHub");
    let mut named = item.clone();
    named.data["name"] = serde_json::json!("Your bank password");
    named.data["secretName"] = serde_json::json!("bank");
    assert_eq!(credential(&s, &named), "GitHub", "the task's words are not used");
    // The demo reads the credentials by itself while the card shows.
    let mut s = inline_state();
    for t in 6..12 {
        s.tick(f64::from(t));
    }
    let item = s.approvals.rows().find(|r| r.key.id == "demo-request").unwrap().clone();
    assert_eq!(credential(&s, &item), "GitHub token", "the one made for GitHub, by its own name");
}

#[test]
fn a_request_waiting_on_a_worker_is_a_step_with_its_answers() {
    let mut s = open_box("demo-worker-triage");
    // Make the box with requests a worker, and open it.
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-ui")
        .unwrap()
        .parent_sandbox_id = Some("demo-manager".into());
    s.select(BoxRef::new("demo", "demo-ui"));
    s.tick(0.0);
    let h = s.host("demo").unwrap();
    let m = activity::model(&s, h, h.find("demo-ui").unwrap(), false);
    let requests: Vec<_> = m.steps.iter().filter_map(|st| st.request.as_ref()).collect();
    assert!(requests.len() >= 2 && m.steps[0].state == "waiting", "requests lead the timeline");
    assert!(requests.iter().any(|r| r.inline), "a GitHub one for a single repository answers in place");
    assert!(requests.iter().any(|r| !r.inline), "a trust request only opens the sheet");
    says(&scene(s), &["Wants to trust", "Review"]);
}

/// A memoised page keeps its view's own root key: a memo keyed otherwise renames the root, which
/// rune warns about in debug builds and which a lookup by the view's key would then miss.
#[test]
fn memoised_pages_keep_their_views_root_key() {
    let has = |s: State, key: &str| {
        let rt = runtime(s);
        rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key))
    };
    assert!(has(open_box("demo-worker-triage"), "js:ui:workerActivity"), "a worker's Activity");
    let mut reports = open_box("demo-manager");
    reports.set_manager_tab(crate::features::shell::ManagerTab::Reports);
    assert!(has(reports, "js:ui:managerPage"), "a manager's Reports");
    assert!(has(open_box("demo-manager"), "manager-chat"), "a manager's chat");
}
