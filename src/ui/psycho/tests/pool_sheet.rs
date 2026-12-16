use super::*;

/// A named way to build a pool sheet state.
type PoolScene = (&'static str, Box<dyn Fn() -> State>);

fn pool_scenes() -> Vec<PoolScene> {
    vec![
        ("pool-running", Box::new(|| pool_sheet(true))),
        (
            "pool-running-light",
            Box::new(|| {
                let mut s = pool_sheet(true);
                s.prefs.app_appearance = crate::theme::Appearance::Light;
                s
            }),
        ),
        ("pool-stopped", Box::new(|| pool_sheet(false))),
        (
            "pool-selected",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.toggle_resource_box("demo-ui".into());
                s
            }),
        ),
        (
            "pool-sorted-by-cpu",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().sort = crate::resources::Sort::Cpu;
                s
            }),
        ),
        (
            "pool-confirm-stop",
            Box::new(|| {
                let mut s = pool_sheet(true);
                s.toggle_resource_box("demo-api".into());
                s.review_pool_action(false);
                s
            }),
        ),
        (
            "pool-confirm-clear",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.review_pool_action(true);
                s
            }),
        ),
        (
            "pool-confirm-clear-light",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.prefs.app_appearance = crate::theme::Appearance::Light;
                s.review_pool_action(true);
                s
            }),
        ),
        (
            "pool-busy",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().busy = true;
                s
            }),
        ),
        (
            "pool-reading",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let r = s.pool_resources.as_mut().unwrap();
                r.snapshot.pools.clear();
                r.busy = true;
                s
            }),
        ),
        (
            "pool-none",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().snapshot.pools.clear();
                s
            }),
        ),
        (
            "pool-error-and-notice",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let r = s.pool_resources.as_mut().unwrap();
                r.error = Some("The server answered 500".into());
                r.notice = Some("2 tasks stopped.".into());
                s
            }),
        ),
        (
            "pool-notice-reconnected",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().notice = Some("Caches cleared. 1 tasks stopped.".into());
                *s.hosts[0].generation_mut() += 1;
                s
            }),
        ),
        (
            "pool-reconnected-confirm",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.review_pool_action(true);
                *s.hosts[0].generation_mut() += 1;
                s
            }),
        ),
        (
            "pool-not-demo-unplaced",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let mut unplaced = s.hosts[0].boxes()[0].clone();
                unplaced.id = "elsewhere".into();
                unplaced.pool_id = None;
                s.hosts[0].boxes_mut().push(unplaced);
                let r = s.pool_resources.as_mut().unwrap();
                r.demo = false;
                assert!(r.snapshot.pools.len() > 1);
                s
            }),
        ),
    ]
}

#[test]
fn scene_pool_resources() {
    let a11y = scene(pool_sheet(false));
    says(&a11y, &["Pool resources", "Pool · Development…", "Network & Trust…", "Sort by Disk…", "Healthy"]);
    says(&a11y, &["Tasks in this pool", "Stop Selected…", "Clear Caches…", "Close", "Refresh"]);
    // Two boxes fit: no note about hidden rows.
    never_says(&a11y, &["Showing", "Scroll this window"]);
    // The stopped box is listed with its disk, idle, and can't be selected.
    let stopped = item(&a11y, "Review API pagination, lead Native macOS workspace");
    assert_eq!((stopped["o"].as_str(), stopped["dis"].as_bool()), (Some("checkbox"), Some(true)), "{stopped}");
    let rows = pool::model(&pool_sheet(false), 850.0).pool.unwrap().boxes;
    let row = |id: &str| rows.iter().find(|b| b.id == id).unwrap();
    let api = row("demo-api");
    assert_eq!(
        (api.running, api.cpu.as_str(), api.memory.as_str(), api.disk.as_str()),
        (false, "Idle", "Idle", "5.0 GiB")
    );
    let ui = row("demo-ui");
    assert_eq!(
        (ui.running, ui.cpu.as_str(), ui.memory.as_str(), ui.disk.as_str()),
        (true, "1.20 cores", "2.0 GiB", "3.0 GiB")
    );
    let running = item(&a11y, "Native macOS workspace");
    assert_eq!(running["o"], "checkbox");
    assert!(running["dis"].is_null(), "{running}");
    assert_eq!(item(&a11y, "Stop Selected…")["dis"], true);

    let mut s = pool_sheet(false);
    s.toggle_resource_box("demo-ui".into());
    let details = pool::model(&s, 850.0).pool.unwrap().boxes.into_iter().find(|b| b.id == "demo-ui").unwrap().details;
    assert_eq!(
        details.map(|d| (d.sources, d.data, d.resident)),
        Some(("1.0 GiB".into(), "2.0 GiB".into(), "1.5 GiB".into()))
    );
    let a11y = scene(s);
    assert!(item(&a11y, "Stop Selected…")["dis"].is_null());
}

#[test]
fn scene_pool_resources_states() {
    for (name, make) in pool_scenes() {
        let a11y = scene(make());
        match name {
            "pool-confirm-stop" => {
                says(&a11y, &["Stop selected tasks?", "Stop the selected demo tasks.", "Stop Tasks", "Cancel"])
            }
            "pool-confirm-clear" => {
                says(&a11y, &["Clear pool caches?", "Demo computer · Development", "Stop Tasks & Clear Caches"])
            }
            "pool-reading" => says(&a11y, &["Reading stored pool reports…"]),
            "pool-none" => says(&a11y, &["No pools reported."]),
            "pool-error-and-notice" => says(&a11y, &["The server answered 500", "2 tasks stopped.", "Stale"]),
            "pool-notice-reconnected" => says(
                &a11y,
                &["Caches cleared. 1 tasks stopped.", "The computer reconnected. Reopen this view to continue."],
            ),
            "pool-not-demo-unplaced" => {
                says(&a11y, &["1 tasks have no reported pool."]);
                never_says(&a11y, &["Stop Selected…", "Clear Caches…"]);
            }
            _ => {}
        }
    }
}

#[test]
fn the_scripted_pool_sheet_selects_stops_and_opens_menus() {
    let mut rt = runtime(pool_sheet(false));
    // A stopped box can't be selected; a running one can, and Stop stops it.
    press(&mut rt, "pool-box-demo-api");
    assert!(rt.state.pool_resources.as_ref().unwrap().selected.is_empty());
    press(&mut rt, "pool-box-demo-ui");
    assert!(rt.state.pool_resources.as_ref().unwrap().selected.contains("demo-ui"));
    press(&mut rt, "pool-stop");
    assert!(rt.state.pool_resources.as_ref().unwrap().confirm.is_some());
    press(&mut rt, "pool-confirm");
    for _ in 0..3 {
        rt.state.tick(2.0);
    }
    rt.invalidate();
    let r = rt.state.pool_resources.as_ref().unwrap();
    assert!(r.confirm.is_none());
    assert_eq!(r.notice.as_deref(), Some("1 tasks stopped."));
    assert!(rt.state.resource_boxes().iter().all(|b| !b.is_running()));

    press(&mut rt, "pool-sort");
    assert!(rt.popup_menu().unwrap().find("CPU").is_some());
    rt.resolve_popup(Some("CPU")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.pool_resources.as_ref().unwrap().sort, crate::resources::Sort::Cpu);
    // Network & Trust is the Rust page; Close goes back, and Close again closes the sheet.
    press(&mut rt, "pool-network");
    rt.state.tick(3.0);
    rt.invalidate();
    rt.frame(rt.state.now + 0.03);
    let r = rt.state.pool_resources.as_ref().unwrap();
    assert!(r.network.is_some(), "busy {} error {:?} current {}", r.busy, r.error, rt.state.pool_resources_current());
    assert!(rt.a11y_json().contains("Pool network & trust"));
    press(&mut rt, "pool-close");
    assert!(rt.state.pool_resources.as_ref().unwrap().network.is_none());
    press(&mut rt, "select-pool");
    rt.resolve_popup(Some("remote")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.pool_resources.as_ref().unwrap().pool.as_deref(), Some("remote"));

    press(&mut rt, "pool-close");
    assert!(rt.state.pool_resources.is_none());
}

#[test]
fn pool_actions_are_checked_again() {
    for refused in [
        r#"{"type":"pool","action":{"op":"toggleBox"}}"#,
        r#"{"type":"pool","action":{"op":"toggleBox","id":"demo-ui","host":"demo"}}"#,
        r#"{"type":"pool","action":{"op":"commit","ids":["demo-ui"]}}"#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
    let mut s = pool_sheet(false);
    // A stopped box isn't selectable, and nothing selected means nothing to stop.
    apply(&mut s, Action::Pool { action: PoolAction::ToggleBox { id: "demo-api".into() } }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ToggleBox { id: "unknown".into() } }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ReviewStop {} }, None);
    assert!(s.pool_resources.as_ref().unwrap().selected.is_empty());
    assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
    // Busy or reconnected: no network read, no confirmation, no commit.
    s.pool_resources.as_mut().unwrap().busy = true;
    apply(&mut s, Action::Pool { action: PoolAction::Network {} }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ReviewClear {} }, None);
    apply(&mut s, Action::Pool { action: PoolAction::Close {} }, None);
    let r = s.pool_resources.as_ref().unwrap();
    assert!(r.network.is_none() && r.confirm.is_none());
    s.pool_resources.as_mut().unwrap().busy = false;
    *s.hosts[0].generation_mut() += 1;
    apply(&mut s, Action::Pool { action: PoolAction::Network {} }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ReviewClear {} }, None);
    let r = s.pool_resources.as_ref().unwrap();
    assert!(r.network.is_none() && r.confirm.is_none());
    // Outside the demo, Stop and Clear Caches are refused.
    let mut s = pool_sheet(false);
    s.pool_resources.as_mut().unwrap().demo = false;
    apply(&mut s, Action::Pool { action: PoolAction::ToggleBox { id: "demo-ui".into() } }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ReviewStop {} }, None);
    apply(&mut s, Action::Pool { action: PoolAction::ReviewClear {} }, None);
    assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
}
