use super::*;

/// Home's harness line says how the harness is signed in as the Harnesses page does
/// (`harness_login(..).title()`), not a made-up "Signed in · not checked yet".
#[test]
fn homes_harness_line_uses_the_same_sign_in_words_as_the_harnesses_page() {
    let mut s = shell();
    for t in 0..4 {
        s.tick(500.0 + f64::from(t) * 70.0);
    }
    let config =
        s.harness.configs("demo").unwrap().configs().as_ref().unwrap().iter().find(|c| c.id == "demo-harness").unwrap();
    let title = s.harness_login("demo", config).title().to_owned();
    assert_eq!(title, "Signed in (saved login)");
    let home = crate::ui::psycho::home::model(&s, 1300.0, false);
    let note = home.harness.expect("a harness").note;
    assert_eq!(note, format!("{title} \u{b7} runs new managers"));
    let a11y = scene(s);
    never_says(&a11y, &["Signed in \u{b7} not checked yet"]);
}

/// The grid is even: every card is the same size, in rows of as many as fit, and one harness's
/// check results (a full-width row below its row of cards) never stretch or move a card.
#[test]
fn harness_cards_are_one_size_in_even_rows_and_check_results_sit_below_them() {
    let cards = [
        "harness-card-demo-demo-harness",
        "harness-card-demo-demo-review",
        "harness-card-demo-demo-legacy",
        "harness-card-demo-demo-unconfigured",
    ];
    let rects = |s: State, width: f32| -> Vec<[f32; 4]> {
        let mut rt = Runtime::new(s, crate::ui::view, (width, 900.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        cards.iter().map(|k| rt.presented(k).unwrap_or_else(|| panic!("no {k} at {width}")).0).collect()
    };
    for (width, columns) in [(1100.0, 1), (1400.0, 2), (2000.0, 3)] {
        assert_eq!(harnesses::columns(width - 232.0), columns, "{width}");
        let quiet = rects(harnesses_page(), width);
        let heights: Vec<f32> = quiet.iter().map(|r| r[3]).collect();
        assert!(heights.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "equal heights at {width}: {heights:?}");
        let widths: Vec<f32> = quiet.iter().map(|r| r[2]).collect();
        assert!(widths.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "equal widths at {width}: {widths:?}");
        // A row's cards share a top edge.
        for row in quiet.chunks(columns as usize) {
            assert!(row.iter().all(|r| (r[1] - row[0][1]).abs() < 0.5), "aligned tops at {width}: {row:?}");
        }
        // Opening one harness's check results changes no card's size.
        let mut s = harnesses_page();
        s.jobs.set_inline(true);
        s.run_harness_check("demo", "demo-harness");
        for t in 0..3 {
            s.tick(10.0 + f64::from(t));
        }
        let open = rects(s, width);
        let open_heights: Vec<f32> = open.iter().map(|r| r[3]).collect();
        assert_eq!(heights, open_heights, "a check's results don't stretch the cards at {width}");
        assert!(open.iter().zip(&quiet).take(columns as usize).all(|(a, b)| (a[1] - b[1]).abs() < 0.5));
    }
}

/// Pages use the width they are given: harness cards and usage cards wrap into as many
/// columns as fit, in a centred column of at most 1500, so a wide window isn't one narrow
/// column at the left. Positions, not text, so it holds with any font.
#[test]
fn wide_windows_get_more_columns_on_harnesses_and_usage() {
    let at = |s: State, width: f32, keys: &[&str]| -> Vec<(f32, f32)> {
        let mut rt = Runtime::new(s, crate::ui::view, (width, 900.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        keys.iter().map(|k| rt.find(k).unwrap_or_else(|| panic!("no {k} at {width}"))).collect()
    };
    let cards = ["harness-card-demo-demo-harness", "harness-card-demo-demo-review"];
    let narrow = at(harnesses_page(), 1100.0, &cards);
    let wide = at(harnesses_page(), 2800.0, &cards);
    assert!(narrow[1].1 > narrow[0].1 + 20.0, "one column in a narrow window: {narrow:?}");
    assert!((wide[1].1 - wide[0].1).abs() < 20.0 && wide[1].0 > wide[0].0 + 200.0, "two columns: {wide:?}");
    assert!(wide[1].0 < 2800.0 - 100.0, "inside the window");
    // Usage cards sit side by side once there is room for them.
    let mut u = shell();
    u.open_harnesses(crate::features::shell::HarnessTab::Usage);
    let usage = ["usage-limits-Demo agent", "usage-limits-Review agent"];
    let wide = at(u, 2000.0, &usage);
    assert!((wide[1].1 - wide[0].1).abs() < 20.0 && wide[1].0 > wide[0].0 + 200.0, "usage side by side: {wide:?}");
}

#[test]
fn scene_harnesses() {
    let a11y = scene(harnesses_page());
    says(&a11y, &["Harnesses", "Every manager and task runs a harness: the coding agent that works in it."]);
    says(&a11y, &["HARNESSES", "New managers run the default. A manager keeps the harness it started with."]);
    says(&a11y, &["Demo agent", "Default for new managers", "Review agent", "Legacy agent", "Unavailable agent"]);
    says(
        &a11y,
        &[
            "Signed in (saved login) · not checked yet",
            "Uses a credential · not checked yet",
            "Not set up",
            "Set up",
            "Make default",
            "Run the check",
            "Sign out",
        ],
    );
    says(&a11y, &["ONBOARDING", "Not set up with an agent", "Set up with an agent"]);
    // No harness is a Gemini the server doesn't offer, and no box is open.
    never_says(&a11y, &["Gemini", "Claude Code"]);
}

/// Whether a harness needs a sign-in comes from what its config DECLARES (`secrets`,
/// `saveBack.providers`), not from its name: OpenCode, GitHub Copilot, omp and pi all take a
/// key or a login. Only a harness that declares no credential at all needs none.
#[test]
fn a_harness_needs_a_sign_in_when_its_config_declares_a_credential() {
    use crate::features::harness::{HarnessConfig, needs_no_sign_in};
    let config = |json: serde_json::Value| serde_json::from_value::<HarnessConfig>(json).unwrap();
    for (id, name, key) in [
        ("opencode", "OpenCode", "OPENCODE_API_KEY"),
        ("copilot", "GitHub Copilot", "GH_TOKEN"),
        ("omp", "omp", "OMP_API_KEY"),
        ("pi", "pi", "PI_API_KEY"),
    ] {
        let c = config(serde_json::json!({"id": id, "name": name, "secrets": [{"name": key, "required": true}]}));
        assert!(!needs_no_sign_in(&c), "{name} declares {key}");
    }
    // A save-back sign-in provider counts too.
    let c = config(
        serde_json::json!({"id": "x", "name": "Pi", "saveBack": {"version": 1, "providers": [{"id": "p", "envName": "PI_TOKEN", "types": ["oauth"]}]}}),
    );
    assert!(!needs_no_sign_in(&c));
    // Shell declares nothing: it needs none, by its config and not by its name.
    assert!(needs_no_sign_in(&config(serde_json::json!({"id": "shell", "name": "Shell", "secrets": []}))));
    assert!(needs_no_sign_in(&config(serde_json::json!({"id": "shell", "name": "Shell"}))));
    // A harness NAMED Shell that declares a credential is not exempt.
    assert!(!needs_no_sign_in(&config(
        serde_json::json!({"id": "shell", "name": "Shell", "secrets": [{"name": "K"}]})
    )));
}

/// What the card says of a sign-in is what the server's bound secrets say, never "a config
/// exists": an `oauth` secret is a saved login, any other is a credential, none is not signed
/// in, a harness with no sign-in says so, and an unread or refused one says it is unknown.
#[test]
fn a_harness_is_only_signed_in_when_the_server_says_it_has_a_login() {
    use crate::features::harness::{HarnessConfig, Login, login_of, needs_no_sign_in};
    use serde_json::json;
    let now = crate::features::usage::unix_now() as f64;
    let secrets = json!([{"id":"o","type":"oauth","oauth":{"accessTokenExpiresAt": ((now + 3600.0) * 1000.0) as i64}},{"id":"t","type":"token"}]);
    let bound = |ids: &[(&str, bool)]| json!({"secrets": secrets, "bindings": ids.iter().map(|(id, used)| json!({"secretId": id, "use": used})).collect::<Vec<_>>()});
    assert_eq!(login_of(&bound(&[("o", true)]), now), Login::Saved);
    assert_eq!(login_of(&bound(&[("t", true)]), now), Login::Credential);
    assert_eq!(login_of(&bound(&[("t", true), ("o", true)]), now), Login::Saved);
    assert_eq!(login_of(&bound(&[("o", false)]), now), Login::NotSignedIn, "an unused binding isn’t a sign-in");
    assert_eq!(login_of(&bound(&[]), now), Login::NotSignedIn);
    assert_eq!(login_of(&json!({"bindings": null, "notice": "This server does not report…"}), now), Login::Unknown);
    // Only Shell declares no credential; every other harness here declares the variable it takes.
    let config = |id: &str, name: &str| HarnessConfig {
        id: id.into(),
        name: name.into(),
        secrets: (id != "shell").then(|| vec![crate::features::harness::DeclaredSecret { name: "KEY".into() }]),
        ..Default::default()
    };
    assert!(needs_no_sign_in(&config("shell", "Shell")));
    for (id, name) in
        [("x1", "OpenCode"), ("x2", "GitHub Copilot"), ("omp", "omp"), ("p", "pi"), ("claude", "Claude Code")]
    {
        assert!(!needs_no_sign_in(&config(id, name)), "{name}");
    }

    // On the page: Shell says it needs none and has no Sign out; Claude, read as unknown, says
    // so and has none either; only a saved login offers to be forgotten.
    let mut s = harnesses_page();
    s.set_harness_configs_for_test(
        "demo",
        vec![
            config("shell", "Shell"),
            config("demo-harness", "Demo agent"),
            config("demo-unread", "Mystery agent"),
            config("demo-review", "Review agent"),
        ],
    );
    for t in 0..4 {
        s.tick(500.0 + f64::from(t) * 70.0);
    }
    let model = harnesses::model(&s, crate::features::shell::HarnessTab::Harnesses, false, 1400.0);
    let card = |id: &str| model.cards.iter().find(|c| c.id == id).unwrap();
    assert!(card("shell").status.starts_with("No sign-in needed") && !card("shell").can_sign_out);
    assert!(card("demo-harness").status.starts_with("Signed in (saved login)") && card("demo-harness").can_sign_out);
    assert!(card("demo-unread").status.starts_with("Not signed in") && !card("demo-unread").can_sign_out);
    let a11y = scene(s);
    says(&a11y, &["No sign-in needed", "Signed in (saved login)", "Not signed in"]);
    never_says(&a11y, &["Signed in · not checked yet"]);
}

#[test]
fn the_check_says_what_it_does_and_what_a_pass_means() {
    let said = scene(harnesses_page());
    says(
        &said,
        &["asks it to say hello, then removes the task", "A pass means the harness started, signed in and answered"],
    );
    let said = scene(harness_step());
    says(&said, &["asks it to say hello, then removes the task"]);
}

#[test]
fn a_harness_the_server_wont_describe_is_unknown_not_signed_in() {
    struct Refuse(crate::client::DemoClient);
    impl crate::client::Client for Refuse {
        fn perform(&self, r: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
            if r.operation == crate::client::Operation::HarnessDetails {
                let mut e = crate::client::ClientError::new("This sign-in isn’t allowed to read that here.");
                e.http_status = Some(403);
                return Err(e);
            }
            self.0.perform(r)
        }
    }
    let mut s = harnesses_page();
    *s.hosts[0].client_mut() = std::sync::Arc::new(Refuse(crate::client::DemoClient::new(true)));
    for t in 0..4 {
        s.tick(500.0 + f64::from(t) * 70.0);
    }
    let model = harnesses::model(&s, crate::features::shell::HarnessTab::Harnesses, false, 1400.0);
    let card = model.cards.iter().find(|c| c.id == "demo-harness").unwrap();
    assert!(card.status.starts_with("Sign-in unknown"), "{}", card.status);
    assert!(!card.can_sign_out);
}

#[test]
fn the_sidebars_harnesses_icon_and_plus_without_a_harness_open_the_page() {
    let mut rt = runtime(shell());
    press(&mut rt, "nav-harnesses");
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Harnesses)
    );
    assert!(rt.state.selection.selected().is_none(), "the page replaces the task");
    let mut s = shell();
    s.set_harness_configs_for_test("demo", Vec::new());
    let mut rt = runtime(s);
    press(&mut rt, "side-manager-add");
    assert!(
        matches!(rt.state.shell.page(), crate::features::shell::Page::Onboarding(_)),
        "+ with no harness sets one up in onboarding's first step"
    );
}

#[test]
fn making_another_harness_the_default_enables_the_old_ones_sign_out() {
    let mut rt = runtime(harnesses_page());
    let card = |s: &State, id: &str| {
        harnesses::model(s, crate::features::shell::HarnessTab::Harnesses, false, 1400.0)
            .cards
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
    };
    assert!(card(&rt.state, "demo-harness").is_default && !card(&rt.state, "demo-review").is_default);
    rt.frame(0.5);
    let a11y = rt.a11y_json();
    says(&a11y, &["The default can’t be signed out. Make another harness the default first."]);
    press(&mut rt, "harness-default-demo-demo-review");
    for t in 0..4 {
        rt.state.tick(20.0 + f64::from(t));
    }
    assert!(card(&rt.state, "demo-review").is_default, "the server confirmed it");
    assert!(!card(&rt.state, "demo-harness").is_default);
    rt.invalidate();
    rt.frame(rt.state.now + 1.0);
    let a11y = rt.a11y_json();
    let sign_out = |id: &str| {
        let rows = item_rows(&a11y);
        let row = rows
            .iter()
            .find(|r| r["p"].as_str().is_some_and(|p| p.ends_with(&format!("harness-sign-out-demo-{id}"))))
            .unwrap_or_else(|| panic!("no sign out for {id}"));
        row["dis"].as_bool() == Some(true)
    };
    assert!(sign_out("demo-review"), "the new default can't be signed out");
    assert!(!sign_out("demo-harness"), "the old one can");
}

fn item_rows(a11y: &str) -> Vec<serde_json::Value> {
    fn walk(node: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match node {
            serde_json::Value::Array(items) => items.iter().for_each(|n| walk(n, out)),
            serde_json::Value::Object(map) => {
                out.push(node.clone());
                map.values().for_each(|n| walk(n, out));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&serde_json::from_str(a11y).unwrap(), &mut out);
    out
}

#[test]
fn running_the_check_shows_each_step_and_then_a_pass() {
    let mut rt = runtime(harnesses_page());
    press(&mut rt, "harness-check-demo-demo-harness");
    rt.state.tick(30.0);
    rt.invalidate();
    rt.frame(rt.state.now + 0.5);
    says(&rt.a11y_json(), &["Running its check…", "Start a harness-check task", "The harness starts"]);
    for t in 0..8 {
        rt.state.tick(31.0 + f64::from(t));
    }
    rt.invalidate();
    rt.frame(rt.state.now + 1.0);
    let a11y = rt.a11y_json();
    says(
        &a11y,
        &[
            "Signed in (saved login) · checked",
            "Ask it to say hello",
            "Read its answer",
            "Ready for your next message.",
        ],
    );
    says(&a11y, &["The check starts a short-lived task on this harness, asks it to say hello, then removes the task."]);
}

fn usage_page() -> State {
    let mut s = shell();
    for t in 0..6 {
        s.tick(5.0 + f64::from(t) * 25.0);
    }
    s.open_harnesses(crate::features::shell::HarnessTab::Usage);
    s
}

/// Usage's "No usage reported" list uses the Harnesses page's sign-in words, so a harness that
/// merely has a saved login, or has none, is never called signed in.
#[test]
fn usage_without_a_reading_says_how_it_is_signed_in_not_signed_in() {
    let a11y = scene(usage_page());
    says(&a11y, &["No usage reported", "Legacy agent"]);
    never_says(&a11y, &["signed in with"]);
}

/// A Getting started box that exists is offered back, not started again.
#[test]
fn harnesses_onboarding_offers_to_resume_a_getting_started_box() {
    let mut s = harnesses_page();
    s.hosts[0].boxes_mut().push(
        serde_json::from_value(serde_json::json!({"id":"sbx_ob","displayName":"Getting started","projectId":"p",
            "meta":{"tags":{"onboarding":crate::ledger::desktop_id()}},"runtime":{"state":"ready","displayState":"stopped"}}))
        .unwrap(),
    );
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, "sbx_ob", crate::ledger::Purpose::Onboarding);
    let a11y = scene(s);
    says(&a11y, &["Getting started is under way", "Resume onboarding"]);
    never_says(&a11y, &["Not set up with an agent"]);
}

#[test]
fn scene_usage() {
    let a11y = scene(usage_page());
    says(
        &a11y,
        &["Harnesses", "Usage", "Each harness’s limits and when they reset. Each harness runs on its own plan"],
    );
    // Two harnesses report, side by side, each with its windows and when they reset.
    says(&a11y, &["Demo agent", "Review agent", "5-hour window", "Weekly", "38%", "62%", "82%", "47%"]);
    says(&a11y, &["resets in 1 hr", "resets in 2 hr", "Last reading 3 min ago", "Last reading 5 min ago"]);
    // 82% of the 5-hour window is close to its limit; 38% is fine.
    says(&a11y, &["Close to its 5-hour limit", "Fine"]);
    // The others say so, and Where this comes from stays.
    says(&a11y, &["No usage reported", "Legacy agent", "Unavailable agent", "Set up"]);
    says(&a11y, &["Discobox only sees usage a provider reports in its answers: Claude and ChatGPT sign-ins today."]);
    says(&a11y, &["Where this comes from"]);
    never_says(&a11y, &["Weekly window, by day", "BY MANAGER"]);
}

#[test]
fn a_reading_at_80_percent_is_close_to_its_limit_and_turns_the_pill_accent() {
    let s = usage_page();
    let page = harnesses::model(&s, crate::features::shell::HarnessTab::Usage, false, 1400.0).usage.unwrap();
    let card = |name: &str| page.cards.iter().find(|c| c.name == name).unwrap();
    assert_eq!(card("Review agent").verdict, "Close to its 5-hour limit");
    assert!(card("Review agent").close && !card("Demo agent").close);
    assert_eq!(card("Demo agent").verdict, "Fine");
    // The worker on the Review agent has the accent usage pill.
    let (h, b) = {
        let h = s.host("demo").unwrap();
        (h, h.find("demo-worker-reviews").unwrap())
    };
    assert!(crate::ui::psycho::panel::usage(&s, h, b).hot);
}

#[test]
fn the_panels_usage_link_and_the_tabs_open_the_usage_tab() {
    let mut rt = runtime(usage_page());
    press(&mut rt, "harnesses-tab-harnesses");
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Harnesses)
    );
    press(&mut rt, "harnesses-tab-usage");
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Usage)
    );
    let mut s = open_box("demo-ui");
    s.open_panel(crate::features::shell::PanelTab::Overview);
    let mut rt = runtime(s);
    press(&mut rt, "panel-usage");
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Usage)
    );
}

/// The default harness can't sign out, so its settings (saved login, configuration, new-box
/// defaults) were unreachable from the new shell. Every card has *Settings…*, always enabled,
/// and it names that harness on that card's computer.
#[test]
fn every_harness_card_opens_that_harnesses_settings_even_the_default() {
    let mut s = harnesses_page();
    for t in 0..4 {
        s.tick(500.0 + f64::from(t) * 70.0);
    }
    let cards =
        crate::ui::psycho::harnesses::model(&s, crate::features::shell::HarnessTab::Harnesses, false, 1300.0).cards;
    assert!(cards.iter().any(|c| c.is_default), "the demo has a default harness");
    let mut rt = runtime(s);
    for c in &cards {
        let key = format!("harness-settings-{}-{}", c.host, c.id);
        let (button, _) = rt.presented(&key).unwrap_or_else(|| panic!("{} has no Settings… button", c.name));
        // It sits inside its card, whose row of buttons now has one more.
        let (card, _) = rt.presented(&format!("harness-card-{}-{}", c.host, c.id)).expect("the card");
        assert!(
            button[0] >= card[0] && button[0] + button[2] <= card[0] + card[2] + 0.5,
            "{}: the button {button:?} is outside its card {card:?}",
            c.name
        );
        let (snapshot, host, id, name) = crate::settings::harness_settings_request(&rt.state, &c.host, &c.id)
            .unwrap_or_else(|| panic!("{} has no settings to open", c.name));
        assert_eq!((host.as_str(), id.as_str(), name.as_str()), (c.host.as_str(), c.id.as_str(), c.name.as_str()));
        assert_eq!(snapshot.active_host.as_deref(), Some(c.host.as_str()));
    }
    // A harness the computer doesn't list has none.
    assert!(crate::settings::harness_settings_request(&rt.state, "demo", "nope").is_none());
    press(&mut rt, "harness-settings-demo-demo-harness");
}
