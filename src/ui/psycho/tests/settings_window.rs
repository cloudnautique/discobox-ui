use super::super::settings::{self as area, Pref, Theme};
use super::*;
use crate::settings::{Settings, Tab};

const SIZE: (u32, u32) = (640, 680);

/// What the main window's demo sends Settings: the demo computer and a disconnected Lab.
fn window(tab: Tab) -> Settings {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    let mut w = Settings::new(Prefs::default());
    w.load(s.settings_snapshot());
    w.hosts[0].reads = crate::read_counts::ReadCounts { in_flight: 1, finished: 12, cancelled: 2 };
    w.legacy_identity_used = false;
    w.tab = tab;
    w
}

fn runtime(w: Settings, dark: bool) -> Runtime<Settings> {
    let mut rt = Runtime::new(w, crate::ui::settings::view, (SIZE.0 as f32, SIZE.1 as f32), Env::new(dark, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script().error() {
        panic!("script error: {error}");
    }
    rt
}

fn scene(w: Settings) -> String {
    runtime(w, true).a11y_json()
}

/// The mouse wheel scrolls a settings page that is taller than the window.
#[test]
fn the_wheel_scrolls_the_diagnostics_page() {
    let mut rt = runtime(window(Tab::Diagnostics), true);
    let y_of = |rt: &Runtime<Settings>| {
        rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Terminal recovery")).expect("a section").rect[1]
    };
    let before = y_of(&rt);
    rt.wheel(320.0, 400.0, -600.0);
    for i in 0..30 {
        rt.frame(1.0 + f64::from(i) * 0.02);
    }
    assert!(y_of(&rt) < before - 20.0, "the page scrolled: {before} -> {}", y_of(&rt));
}

fn press(rt: &mut Runtime<Settings>, key: &str) {
    let Some((x, y)) = rt.find(key) else { panic!("no {key} in {}", rt.a11y_json()) };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.5);
}

/// The demo and a saved, disconnected Lab (the `--snap` connections scene).
fn two_computers() -> Settings {
    use crate::app::Host;
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false));
    s.hosts.add(Host::new("lab", "Lab", "discobox://d1-lab", false, client));
    s.prefs.saved_connections = vec![crate::prefs::ConnectionProfile {
        name: "Lab".into(),
        endpoint: "discobox://d1-lab".into(),
        ..Default::default()
    }];
    s.jobs.set_inline(true);
    s.connect_all();
    s.disconnect("lab");
    for _ in 0..4 {
        s.tick(0.0);
    }
    let mut w = Settings::new(s.prefs.clone());
    w.load(s.settings_snapshot());
    w.tab = Tab::Connections;
    w
}

#[test]
fn connections_select_and_refuse_what_the_page_disables() {
    let mut rt = runtime(two_computers(), true);
    press(&mut rt, "connection-1");
    assert_eq!(rt.state.selected.as_deref(), Some("lab"));
    let page = area::model(&rt.state).and_then(|m| m.connections).unwrap();
    assert!(page.rows[1].selected && !page.rows[0].selected);
    // A secondary press selects the row and opens its Rust menu.
    let Some((x, y)) = rt.find("connection-0") else { panic!("no connection-0") };
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0);
    assert_eq!(rt.state.selected.as_deref(), Some("demo"));

    let mut w = two_computers();
    apply_settings(
        &mut w,
        SettingsAction::Connections { action: ConnectionsAction::Select { id: "nowhere".into() } },
        None,
    );
    assert_ne!(w.selected.as_deref(), Some("nowhere"), "selected an unknown computer");
    w.selected = Some("lab".into());
    let saved = w.selected_row().and_then(|h| h.saved);
    apply_settings(&mut w, SettingsAction::Connections { action: ConnectionsAction::Remove {} }, None);
    assert_eq!(w.removing, saved, "Remove… opens the confirmation only for a saved computer");
    apply_settings(&mut w, SettingsAction::Connections { action: ConnectionsAction::Edit {} }, None);
    assert_eq!(w.editor.is_some(), saved.is_some());
    w.editor = None;
    apply_settings(&mut w, SettingsAction::Connections { action: ConnectionsAction::Add {} }, None);
    assert!(w.editor.is_some());
}

/// The `--snap` catalog scenes: the demo's catalog read inline.
fn catalog_window(tab: Tab) -> Settings {
    let mut w = two_computers();
    w.jobs.set_inline(true);
    w.set_tab(tab);
    w.tick();
    w
}

#[test]
fn scene_catalog_pages() {
    says(
        &scene(catalog_window(Tab::Harnesses)),
        &["Demo computer", "Shared logins, settings and launch defaults", "Manage…"],
    );
    let a11y = scene(catalog_window(Tab::Credentials));
    says(&a11y, &["Stored credentials on the selected computer.", "Search credentials", "Rotate token…", "Delete…"]);
    let mut w = catalog_window(Tab::Credentials);
    w.catalog.search = rune::TextEdit::new("zzzz");
    says(&scene(w), &["No matching credentials"]);
    let mut w = catalog_window(Tab::Harnesses);
    w.catalog_host = Some("lab".into());
    says(&scene(w), &["Connect to Discobox", "Choose a server in Connection settings."]);
}

/// "Use an existing app": the card asks for an address and a client ID, refuses a bad pair with a
/// reason, and an App GitHub knows joins the list and goes on to step 3 (the demo asks nobody).
#[test]
fn an_existing_github_app_is_added_from_its_address_and_client_id() {
    let mut w = catalog_window(Tab::Credentials);
    let page = |w: &Settings| area::model(w).and_then(|m| m.catalog).unwrap().github.unwrap();
    w.act_identity(IdentityAction::AddApp {});
    assert!(!page(&w).existing);
    w.act_identity(IdentityAction::UseExisting {});
    assert!(page(&w).existing);
    w.github_existing_url = rune::TextEdit::new("https://example.com/apps/lab");
    w.github_existing_id = rune::TextEdit::new("Iv23liLab1");
    // Each field says what is wrong with it as it is typed; an untouched one says nothing.
    let g = page(&w);
    assert!(
        g.existing_address_problem.is_some() && g.existing_id_problem.is_none() && g.existing_owner_problem.is_none()
    );
    assert_eq!(g.existing_checklist.len(), 6);
    w.act_identity(IdentityAction::AddExisting {});
    assert!(page(&w).error.is_some_and(|e| e.contains("address")));
    assert_eq!(page(&w).apps.len(), 2);
    // An organisation owner needs its login; who can install it is Only the owner unless chosen.
    w.act_identity(IdentityAction::ToggleExistingOrg {});
    w.github_existing_owner = rune::TextEdit::new("a b");
    assert!(page(&w).existing_owner_problem.is_some());
    w.act_identity(IdentityAction::ToggleExistingOrg {});
    assert!(!page(&w).card_public);
    w.github_existing_url = rune::TextEdit::new("https://github.com/apps/lab");
    w.act_identity(IdentityAction::AddExisting {});
    let g = page(&w);
    assert_eq!((g.app.as_str(), g.existing, g.apps.len()), ("install", false, 3));
    assert!(g.apps.iter().any(|a| a.name == "lab"));
}

/// GitHub logins and pasted tokens live in Settings ▸ Credentials: the list shows them, the
/// app is set up in three steps, a login is connected, ends and is reconnected, and a token is
/// added, all against the offline demo computer (only its GitHub steps are stand-ins).
#[test]
fn github_accounts_live_in_settings_credentials() {
    let mut w = catalog_window(Tab::Credentials);
    let page = |w: &Settings| area::model(w).and_then(|m| m.catalog).unwrap();
    let g = page(&w).github.expect("the GitHub section");
    // The demo starts with two Apps: yours, ready, and an org's that GitHub no longer has.
    assert_eq!((g.app.as_str(), g.apps.len(), g.ready), ("closed", 2, true));
    let (mine, acme) = (&g.apps[0], &g.apps[1]);
    assert_eq!((mine.owner.as_str(), mine.status.as_str(), mine.missing), ("Your account", "Ready", false));
    assert_eq!((acme.owner.as_str(), acme.status.as_str(), acme.missing), ("acme", "Not found on GitHub", true));
    let login =
        |g: &super::super::github::GithubModel, l: &str| g.accounts.iter().find(|a| a.login == l).cloned().unwrap();
    assert_eq!((login(&g, "you").app.as_str(), login(&g, "you").needs_app), ("discobox-demo", false));
    let bot = login(&g, "acme-bot");
    assert_eq!((bot.app.as_str(), bot.needs_app, bot.status.as_str()), ("acme-discobox", true, "Needs a new app"));
    let by = |g: &super::super::github::GithubModel, login: &str| g.accounts.iter().find(|a| a.login == login).cloned();
    assert_eq!(by(&g, "you").map(|a| a.kind), Some("user login".into()));
    assert_eq!(by(&g, "acme-bot").map(|a| a.kind), Some("bot login".into()));
    assert_eq!(by(&g, "GitHub token").map(|a| a.kind), Some("pasted token".into()));
    let others: Vec<_> = page(&w).credentials.iter().map(|c| c.name.clone()).collect();
    assert_eq!(others, ["Registry token"], "GitHub secrets are listed once, in the GitHub section");

    let says_app = |w: &Settings, app: &str| assert_eq!(page(w).github.unwrap().app, app);
    // Add another App: three steps, "Start over" at any of them, and it joins the list.
    w.act_identity(IdentityAction::AddApp {});
    says_app(&w, "start");
    for stage in ["device", "install"] {
        w.act_identity(IdentityAction::AppStep {});
        says_app(&w, stage);
    }
    w.act_identity(IdentityAction::StartOver {});
    says_app(&w, "start");
    assert_eq!(page(&w).github.unwrap().apps.len(), 2, "started over: the App was forgotten");
    // Private unless "Let other accounts install it" is ticked.
    let card = page(&w).github.unwrap();
    assert!(!card.card_public && card.card_install.starts_with("Only "), "{}", card.card_install);
    assert!(card.card_warn, "your own private app can't be installed on the org your logins reach");
    w.github_app_owner = rune::TextEdit::new("acme");
    let card = page(&w).github.unwrap();
    assert_eq!(card.card_install, "Only acme can install it.");
    assert!(!card.card_warn, "an org-owned app is installed on the org");
    w.act_identity(IdentityAction::TogglePublic {});
    assert_eq!(page(&w).github.unwrap().card_install, "Any account can install it.");
    w.act_identity(IdentityAction::TogglePublic {});
    // The card names every permission it will ask for; administration only once ticked.
    let card = page(&w).github.unwrap();
    assert!(!card.card_admin && !card.card_permissions.contains("administration"), "{}", card.card_permissions);
    w.act_identity(IdentityAction::ToggleAdmin {});
    let card = page(&w).github.unwrap();
    assert!(card.card_admin && card.card_permissions.contains("administration"), "{}", card.card_permissions);
    w.act_identity(IdentityAction::ToggleAdmin {});
    for stage in ["device", "install", "closed"] {
        w.act_identity(IdentityAction::AppStep {});
        says_app(&w, stage);
    }
    let g = page(&w).github.unwrap();
    assert_eq!(g.apps.len(), 3);
    assert_eq!(g.apps[2].owner, "acme");
    assert!(!g.apps[2].public, "the app was made private");
    assert!(w.prefs.github_apps.is_empty(), "the demo's made-up Apps never reach the preferences");
    // Remove the deleted one, which GitHub no longer has.
    let gone = g.apps[1].client_id.clone();
    w.act_identity(IdentityAction::RemoveApp { client_id: gone });
    assert_eq!(page(&w).github.unwrap().apps.len(), 2);

    // A bot login: the code, then the approval, then it is kept on the computer.
    // Two Apps can sign in now, so Connect asks which.
    w.act_identity(IdentityAction::Connect { bot: true });
    let choose = page(&w).github.unwrap().flow.expect("the choice");
    assert_eq!((choose.stage.as_str(), choose.apps.len()), ("choose", 2));
    let with = choose.apps[0].client_id.clone();
    w.act_identity(IdentityAction::ConnectWith {
        client_id: with,
        bot: true,
        again: None,
        scope: choose.scope.clone(),
        login: choose.login.clone().unwrap_or_default(),
        question: choose.question,
    });
    let flow = page(&w).github.unwrap().flow.expect("the code");
    assert_eq!((flow.stage.as_str(), flow.bot, flow.code.is_empty()), ("code", true, false));
    w.act_identity(IdentityAction::Approve {});
    w.tick();
    w.tick(); // the read that follows a save
    let g = page(&w).github.unwrap();
    assert_eq!(g.flow.as_ref().map(|f| f.stage.as_str()), Some("connected"), "{:?}", g.error);
    assert_eq!(g.accounts.iter().filter(|a| a.kind == "bot login").count(), 2, "the new bot login is listed");

    // A login that GitHub no longer accepts says so, and Reconnect replaces it.
    w.act_identity(IdentityAction::Cancel {});
    w.act_identity(IdentityAction::Break {});
    let ended = page(&w).github.unwrap().ended.expect("the banner");
    assert_eq!(ended.login, "you");
    let scope = page(&w).github.unwrap().accounts.iter().find(|a| a.id == ended.id).unwrap().scope.clone();
    w.act_identity(IdentityAction::Reconnect { id: ended.id.clone(), scope });
    w.act_identity(IdentityAction::Approve {});
    w.tick();
    w.tick(); // the read that follows a save
    let g = page(&w).github.unwrap();
    assert!(g.ended.is_none(), "reconnected");
    assert!(g.accounts.iter().any(|a| a.id == ended.id), "the same secret, renewed in place");

    // Add a token: it is held to where it may be used, and the pasted text is cleared.
    w.act_identity(IdentityAction::Cancel {});
    w.act_identity(IdentityAction::TokenForm {});
    assert!(page(&w).github.unwrap().token_form);
    w.github_token = rune::TextEdit::new("ghp_secret");
    w.github_scope = rune::TextEdit::new("not a scope!");
    w.act_identity(IdentityAction::SaveToken {});
    assert!(w.github.error().is_some_and(|e| e.contains("acme/web")), "a scope is needed");
    assert!(w.github_token.text.is_empty(), "the pasted token is not kept in the field");
    w.github_token = rune::TextEdit::new("ghp_secret");
    w.github_scope = rune::TextEdit::new("acme/web");
    w.act_identity(IdentityAction::SaveToken {});
    w.tick();
    w.tick(); // the read that follows a save
    let g = page(&w).github.unwrap();
    assert_eq!(by(&g, "github-acme-web").map(|a| (a.kind, a.orgs)), Some(("pasted token".into(), vec!["acme".into()])));
    assert!(w.github_token.text.is_empty() && !g.token_form);
}

#[test]
fn catalog_buttons_open_sheets_and_refuse_when_busy() {
    use super::super::settings::CredentialMode;
    let mut rt = runtime(catalog_window(Tab::Credentials), true);
    // The GitHub section above the list pushes the first Details… below the window's fold: scroll
    // to it, then press it as a person does (cc:t18).
    for _ in 0..6 {
        if rt.find("Details…").is_some_and(|(_, y)| y < 560.0) {
            break;
        }
        rt.wheel(320.0, 400.0, -600.0);
        for i in 0..20 {
            rt.frame(1.0 + f64::from(i) * 0.02);
        }
    }
    press(&mut rt, "Details…");
    let e = rt.state.credentials.editor.as_ref().expect("the credential sheet");
    assert!(e.mode == crate::credentials::Mode::Details);
    rt.state.tick();
    let shown = rt.state.credentials.editor.as_ref().unwrap().original["name"].clone();
    let listed = area::model(&rt.state).and_then(|m| m.catalog).unwrap().credentials[0].name.clone();
    assert_eq!(shown, listed, "the sheet shows the credential whose button was pressed (cx:t88)");

    let mut w = catalog_window(Tab::Credentials);
    let id = area::model(&w).and_then(|m| m.catalog).unwrap().credentials[0].id.clone();
    apply_settings(
        &mut w,
        SettingsAction::Catalog {
            action: CatalogAction::OpenCredential { id: "nowhere".into(), mode: CredentialMode::Delete },
        },
        None,
    );
    assert!(w.credentials.editor.is_none(), "opened an unknown credential");
    w.catalog.busy = true;
    apply_settings(
        &mut w,
        SettingsAction::Catalog {
            action: CatalogAction::OpenCredential { id: id.clone(), mode: CredentialMode::Delete },
        },
        None,
    );
    assert!(w.credentials.editor.is_none(), "opened while busy");
    w.catalog.busy = false;
    apply_settings(
        &mut w,
        SettingsAction::Catalog { action: CatalogAction::OpenCredential { id, mode: CredentialMode::Delete } },
        None,
    );
    assert!(w.credentials.editor.as_ref().is_some_and(|e| e.mode == crate::credentials::Mode::Delete));

    let mut w = catalog_window(Tab::Harnesses);
    let page = area::model(&w).and_then(|m| m.catalog).unwrap();
    assert!(page.harnesses.iter().filter(|h| h.is_default).count() <= 1);
    w.catalog.busy = true;
    apply_settings(&mut w, SettingsAction::Catalog { action: CatalogAction::Refresh {} }, None);
    assert!(w.catalog.busy && w.catalog.error.is_none());
}

/// Credentials, with the demo token's sheet open on its loaded details.
fn credential_window() -> Settings {
    use super::super::settings::CredentialMode;
    let mut w = catalog_window(Tab::Credentials);
    // The demo's GitHub token: the one with lifetime limits to edit (the first of the generic
    // list is the registry token, which the server reports none for).
    apply_settings(
        &mut w,
        SettingsAction::Catalog {
            action: CatalogAction::OpenCredential { id: "demo-token".into(), mode: CredentialMode::Details },
        },
        None,
    );
    w.tick();
    assert!(w.credentials.editor.as_ref().is_some_and(|e| !e.original.is_null()), "the details loaded");
    w
}

fn credential(f: impl Fn(&mut crate::credentials::Editor)) -> impl Fn() -> Settings {
    move || {
        let mut w = credential_window();
        let e = w.credentials.editor.as_mut().unwrap();
        // The default expiry is a day from now; pin it so both renders agree.
        e.expiry = rune::TextEdit::new("2030-01-01T00:00:00Z");
        f(e);
        w
    }
}

const PEER: &str = "d1-abcdefg-hijkmnp-qrstvwx-yz01234-56789ab-cdefghj-kmnpqrs-tvwxyz0";

#[test]
fn scene_connection_editor() {
    let mut w = two_computers();
    w.edit(None);
    let e = w.editor.as_mut().unwrap();
    e.enrollment = true;
    e.peer_id = Some(PEER.into());
    e.tested = Some("Lab".into());
    let a11y = scene(w);
    says(&a11y, &["Add connection", "Remote computer", "Authorize this computer", PEER, "Copy Enrollment Command"]);
    says(&a11y, &["Connection to Lab verified", "Save now and finish setup later.", "connection-save"]);
}

/// In a short window the editor's body scrolls with the wheel and the buttons stay put.
#[test]
fn the_connection_editor_body_scrolls_and_its_buttons_stay_pinned() {
    let mut w = two_computers();
    w.edit(None);
    w.editor.as_mut().unwrap().enrollment = true;
    let mut rt = Runtime::new(w, crate::ui::settings::view, (640.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let at = |rt: &Runtime<Settings>, key: &str| rt.find(key).unwrap_or_else(|| panic!("no {key}")).1;
    let (address, save) = (at(&rt, "connection-address"), at(&rt, "connection-save"));
    let (x, y) = rt.find("connection-address").unwrap();
    rt.wheel(x, y, -300.0);
    for i in 0..30 {
        rt.frame(1.0 + f64::from(i) * 0.02);
    }
    assert!(at(&rt, "connection-address") < address - 20.0, "the body scrolled");
    assert_eq!(at(&rt, "connection-save"), save, "Save stays where it was");
}

#[test]
fn the_editor_toggles_and_types_through_the_script() {
    let mut w = two_computers();
    w.edit(None);
    let mut rt = runtime(w, true);
    press(&mut rt, "enrollment");
    assert!(rt.state.editor.as_ref().unwrap().enrollment);
    press(&mut rt, "advanced");
    assert!(rt.state.editor.as_ref().unwrap().advanced);
    press(&mut rt, "direct-only");
    assert!(rt.state.editor.as_ref().unwrap().direct_only);
    press(&mut rt, "connection-name");
    rt.paste("Studio");
    rt.frame(1.0);
    assert_eq!(rt.state.editor.as_ref().unwrap().name.text, "Studio");
    says(&rt.a11y_json(), &["Show My Peer ID"]);

    // Refusals: no editor, or an identity already loading.
    let mut w = two_computers();
    apply_settings(&mut w, SettingsAction::Connections { action: ConnectionsAction::ToggleAdvanced {} }, None);
    assert!(w.editor.is_none());
    w.edit(None);
    w.editor.as_mut().unwrap().loading_identity = true;
    apply_settings(&mut w, SettingsAction::Connections { action: ConnectionsAction::ShowPeerId {} }, None);
    assert!(w.editor.as_ref().unwrap().peer_id.is_none());
}

#[test]
fn scene_credential_sheet() {
    says(
        &scene(credential_window()),
        &["Credential details", "GitHub token", "Shared project credential · token", "Edit routes…"],
    );
    says(&scene(credential_window()), &["GET api.github.com/repos/example/project/**", "credential-save"]);
    let w = credential(|e| e.mode = crate::credentials::Mode::Delete)();
    says(&scene(w), &["Delete credential?", "Delete GitHub token from this server?", "credential-delete"]);
}

#[test]
fn the_credential_sheet_presses_and_types_through_the_script() {
    use crate::credentials::Mode;
    let mut rt = runtime(credential_window(), true);
    press(&mut rt, "credential-limit");
    rt.paste("1");
    rt.frame(1.0);
    assert_eq!(rt.state.credentials.editor.as_ref().unwrap().limit.text, "288001");
    press(&mut rt, "credential-edit-routes");
    assert!(rt.state.credentials.editor.as_ref().unwrap().mode == Mode::EditRoutes);
    says(&rt.a11y_json(), &["Edit routes", "Enter one Discobox route per line.", "Use these routes"]);

    let mut rt = runtime(credential(|e| e.mode = Mode::Rotate)(), true);
    press(&mut rt, "credential-expiry-toggle");
    assert!(rt.state.credentials.editor.as_ref().unwrap().expires);
    says(&rt.a11y_json(), &["Expires", "credential-expiry"]);

    // Refusals: routes on another step, routes it can't edit, and the expiry while busy.
    let mut w = credential(|e| e.mode = Mode::Rotate)();
    apply_settings(&mut w, SettingsAction::Catalog { action: CatalogAction::EditRoutes {} }, None);
    assert!(w.credentials.editor.as_ref().unwrap().mode == Mode::Rotate);
    let mut w = credential(|e| e.routes_valid = false)();
    apply_settings(&mut w, SettingsAction::Catalog { action: CatalogAction::EditRoutes {} }, None);
    assert!(w.credentials.editor.as_ref().unwrap().mode == Mode::Details);
    let mut w = credential(|e| {
        e.mode = Mode::Rotate;
        e.busy = true;
    })();
    apply_settings(&mut w, SettingsAction::Catalog { action: CatalogAction::ToggleExpiry {} }, None);
    assert!(!w.credentials.editor.as_ref().unwrap().expires);
    let mut w = credential_window();
    apply_settings(&mut w, SettingsAction::Catalog { action: CatalogAction::ToggleExpiry {} }, None);
    assert!(!w.credentials.editor.as_ref().unwrap().expires, "toggled the expiry outside Rotate");
}

#[test]
fn the_credential_model_never_carries_the_token() {
    let w = credential(|e| {
        e.mode = crate::credentials::Mode::Rotate;
        e.token = rune::TextEdit::new("ghp_secret_value");
    })();
    let model = area::credential_sheet(w.credentials.editor.as_ref().unwrap());
    let json = serde_json::to_string(&model).unwrap();
    assert!(!json.contains("ghp_secret_value"), "{json}");
}

#[test]
fn scene_remove_dialog() {
    let mut w = two_computers();
    w.removing = Some(0);
    says(&scene(w), &["Remove saved computer?", "Remove Lab? This removes the saved address.", "remove-confirm"]);
}

#[test]
fn a_tab_press_switches_the_page() {
    let mut rt = runtime(window(Tab::Appearance), true);
    press(&mut rt, "tab-diagnostics");
    assert_eq!(rt.state.tab, Tab::Diagnostics);
    says(&rt.a11y_json(), &["Automatic refresh"]);
    let tabs = area::tabs_model(&rt.state).tabs;
    assert_eq!(tabs.iter().filter(|t| t.selected).count(), 1);
}

#[test]
fn typing_in_a_keybinding_field_edits_its_draft_and_shows() {
    let mut w = window(Tab::Keybindings);
    let id = w.shortcut_drafts[0].0.id();
    w.shortcut_drafts[0].1 = rune::TextEdit::new("");
    let mut rt = runtime(w, true);
    press(&mut rt, &format!("shortcut-{id}"));
    rt.paste("mod+shift+y");
    rt.frame(1.0);
    assert_eq!(rt.state.shortcut_drafts[0].1.text, "mod+shift+y");
    // The script drew again with the new text: the slot isn't stale. (A focused field is
    // left out of the accessibility tree, so look once focus moves on.)
    rt.pointer_down(8.0, 300.0);
    rt.pointer_up(8.0, 300.0);
    rt.frame(1.5);
    says(&rt.a11y_json(), &["\"v\":\"mod+shift+y\""]);
    let k = area::model(&rt.state).and_then(|m| m.keybindings).unwrap();
    assert_eq!(k.can_save, rt.state.keybindings_valid() && rt.state.keybindings_changed());
}

#[test]
fn keybindings_save_only_valid_changed_drafts() {
    let mut w = window(Tab::Keybindings);
    let saved = w.prefs.app_shortcuts.clone();
    apply_settings(&mut w, SettingsAction::Keybindings { action: KeybindingsAction::Save {} }, None);
    assert_eq!(w.prefs.app_shortcuts, saved, "saved unchanged drafts");
    w.shortcut_drafts[0].1 = rune::TextEdit::new("shift+q");
    assert!(!w.keybindings_valid());
    apply_settings(&mut w, SettingsAction::Keybindings { action: KeybindingsAction::Save {} }, None);
    assert_eq!(w.prefs.app_shortcuts, saved, "saved invalid drafts");
    let k = area::model(&w).and_then(|m| m.keybindings).unwrap();
    assert!(!k.can_save && k.shortcuts[0].error.is_some());
    apply_settings(&mut w, SettingsAction::Keybindings { action: KeybindingsAction::Restore {} }, None);
    assert!(w.keybindings_valid());
    assert_eq!(w.shortcut_drafts[0].1.text, w.shortcut_drafts[0].0.default_chord());
}

#[test]
fn settings_switches_and_buttons_act_through_the_script() {
    let mut rt = runtime(window(Tab::Appearance), true);
    let before = rt.state.prefs.confirm_shell_close;
    press(&mut rt, "confirm-shell-close");
    assert_eq!(rt.state.prefs.confirm_shell_close, !before);
    press(&mut rt, "appearance-theme-2");
    assert_eq!(rt.state.prefs.app_appearance, crate::theme::Appearance::Dark);

    let mut w = window(Tab::Diagnostics);
    w.prefs.discobox_refresh_policy.manual = true;
    w.prefs.disable_terminal_recovery = true;
    let mut rt = runtime(w, true);
    press(&mut rt, "pause-details");
    assert!(!rt.state.prefs.discobox_refresh_policy.pause_details, "a disabled switch pressed");
    press(&mut rt, "restore-refresh");
    let p = &rt.state.prefs;
    assert!(!p.discobox_refresh_policy.manual && !p.disable_terminal_recovery);
}

#[test]
fn scene_settings_pages() {
    let a11y = scene(window(Tab::Appearance));
    says(&a11y, &["Theme", "Confirm before closing a shell", "Show compact rail", "confirm-shell-close"]);
    let mut w = window(Tab::Notifications);
    w.notification_test = Some(Err("blocked".into()));
    says(&scene(w), &["Approval notifications", "Test Notification", "Couldn’t send the test notification: blocked"]);
    let a11y = scene(window(Tab::Diagnostics));
    says(&a11y, &["Demo computer", "1 in flight · 12 finished · 2 cancelled", "Restore normal refresh"]);
    never_says(&a11y, &["Clear launch override for next launch", "Iroh identity"]);
    let mut w = window(Tab::Diagnostics);
    w.launch_guest_reads_disabled = true;
    w.prefs.disable_automatic_guest_reads = true;
    w.legacy_identity_used = true;
    says(&scene(w), &["Clear launch override for next launch", "Iroh identity"]);
    // With no secure store, the identity file is named, and where it is.
    crate::net::identity::TEST_FILE.with(|f| *f.borrow_mut() = Some("/state/discobox/desktop-identity.pem".into()));
    let a11y = scene(window(Tab::Diagnostics));
    says(&a11y, &["Iroh identity", "kept in a private file: /state/discobox/desktop-identity.pem"]);
    assert!(
        crate::settings::diagnostics_text(&window(Tab::Diagnostics))
            .contains("Key: kept in /state/discobox/desktop-identity.pem because the OS secure store was unavailable.")
    );
    crate::net::identity::TEST_FILE.with(|f| *f.borrow_mut() = None);
    // A computer that failed to connect says which step, the route tried and the error.
    let mut w = window(Tab::Diagnostics);
    w.hosts[0].status = crate::settings::RowStatus::Issue;
    let error = crate::client::ClientError::new("The store is locked").step(crate::net::diagnosis::Step::KeyRead);
    w.hosts[0].diagnosis = Some(crate::net::diagnosis::report("https://lab.example.com", &error));
    let a11y = scene(w);
    says(&a11y, &["Connections", "Connection issue", "Copy Diagnostics", "Reveal diagnostics log", "Route: "]);
    says(&a11y, &["Step that failed: Key store: reading the key", "Route tried: HTTPS https://lab.example.com"]);
    says(&a11y, &["Error: The store is locked"]);
    let mut w = window(Tab::Diagnostics);
    w.hosts[0].diagnosis = Some("Step that failed: Route: reaching the server".into());
    let text = crate::settings::diagnostics_text(&w);
    assert!(text.starts_with("Discobox ") && text.contains("Route: ") && text.contains("Step that failed: Route"));
    // What is copied out is scrubbed: a short secret and a password in an address don't go with it.
    w.hosts[0].diagnosis = Some("Error: refused password=hunter2 at https://bob:pw@lab.example.com/".into());
    let text = crate::settings::diagnostics_text(&w);
    assert!(!text.contains("hunter2") && !text.contains("bob:pw") && text.contains("lab.example.com"), "{text}");
    let a11y = scene(window(Tab::Keybindings));
    says(&a11y, &["App Shortcuts · No Leader Required", "Start a command with", "Control–A", "Save Keybindings"]);
    says(&a11y, &["\"o\":\"textbox\"", "Restore Defaults"]);
    let a11y = scene(two_computers());
    says(&a11y, &["Demo computer (This computer)", "\"t\":\"Lab\""]);
    says(&a11y, &["Add Connection", "This computer’s name", "Show Tasks returns to the main window"]);
}

// ---- The harness window (`harness.rs`, `psycho/settings/harness.tsx`) ----------------------

const HARNESS_SIZE: (u32, u32) = (760, 700);

/// The demo agent's window, saving from the running demo-ui box.
fn harness() -> Settings {
    let mut w = catalog_window(Tab::Harnesses);
    w.open_harness("demo-harness".into(), "Demo agent".into(), Some("demo-ui".into()));
    w.tick();
    assert!(w.harness_manager.current.as_ref().is_some_and(|m| !m.details.is_null()), "the details loaded");
    w
}

/// The same, reviewing the box's changes.
fn harness_review() -> Settings {
    let mut w = harness();
    w.review_harness();
    w.tick();
    assert!(w.harness_manager.current.as_ref().is_some_and(|m| m.preview.is_some()), "the changes loaded");
    w
}

fn manager(w: &mut Settings) -> &mut crate::harness_management::Manager {
    w.harness_manager.current.as_mut().unwrap()
}

fn with(w: impl Fn() -> Settings, f: impl Fn(&mut Settings)) -> impl Fn() -> Settings {
    move || {
        let mut w = w();
        f(&mut w);
        w
    }
}

fn harness_runtime(w: Settings) -> Runtime<Settings> {
    let size = (HARNESS_SIZE.0 as f32, HARNESS_SIZE.1 as f32);
    let mut rt = Runtime::new(w, crate::ui::settings::harness::window, size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script().error() {
        panic!("script error: {error}");
    }
    rt
}

#[test]
fn scene_harness_window() {
    let a11y = harness_runtime(harness()).a11y_json();
    says(&a11y, &["Demo agent", "Saved login", "Agent subscription", "Enable Discobox API access", "harness-review"]);
    let a11y = harness_runtime(harness_review()).a11y_json();
    says(
        &a11y,
        &["1 credential update · 1 file change", "Demo subscription", "Share these login and configuration changes"],
    );
    let a11y = harness_runtime(with(harness_review, |w| manager(w).confirm_discard = true)()).a11y_json();
    says(&a11y, &["Discard unsaved changes?", "confirm-harness-discard"]);
}

#[test]
fn the_harness_window_presses_through_the_script() {
    let mut rt = harness_runtime(harness());
    press(&mut rt, "binding-login");
    assert_eq!(manager(&mut rt.state).expanded.as_deref(), Some("binding-login"));
    says(&rt.a11y_json(), &["Login saved · Refreshable OAuth", "Environment variable · AGENT_TOKEN"]);
    press(&mut rt, "binding-login");
    assert_eq!(manager(&mut rt.state).expanded, None);
    let before = rt.state.harness_default_enabled();
    press(&mut rt, "manager-default");
    assert_ne!(rt.state.harness_default_enabled(), before, "the switch's row toggles the default");
    rt.state.tick();
    rt.frame(2.0);
    press(&mut rt, "harness-review");
    rt.state.tick();
    assert!(manager(&mut rt.state).preview.is_some(), "Review changes loads the task's changes");

    let mut rt = harness_runtime(harness_review());
    press(&mut rt, "change-0");
    assert_eq!(manager(&mut rt.state).expanded.as_deref(), Some("change-0"));
    press(&mut rt, "reviewed-harness");
    assert!(manager(&mut rt.state).reviewed);
}

#[test]
fn the_harness_window_refuses_what_its_body_disables() {
    use super::super::harness;
    // A section the body doesn't show, and the review's toggle on the overview.
    let mut w = harness();
    harness::apply(&mut w, HarnessWindowAction::ToggleSection { key: "change-9".into() }, None);
    assert_eq!(manager(&mut w).expanded, None);
    harness::apply(&mut w, HarnessWindowAction::ToggleReviewed {}, None);
    assert!(!manager(&mut w).reviewed);
    // Busy: nothing toggles, loads or opens.
    let mut w = harness();
    manager(&mut w).busy = true;
    let before = w.harness_default_enabled();
    harness::apply(&mut w, HarnessWindowAction::ToggleManagerDefault {}, None);
    harness::apply(&mut w, HarnessWindowAction::Review {}, None);
    assert_eq!(w.harness_default_enabled(), before);
    assert!(manager(&mut w).preview.is_none());
    // A legacy harness can't review from a box.
    let mut w = harness();
    manager(&mut w).details["harness"]["configured"] = serde_json::json!(true);
    harness::apply(&mut w, HarnessWindowAction::Review {}, None);
    w.tick();
    assert!(manager(&mut w).preview.is_none());
    // While reviewing, the overview's actions don't apply; the toggle does once saveable.
    let mut w = harness_review();
    let before = w.harness_default_enabled();
    harness::apply(&mut w, HarnessWindowAction::ToggleManagerDefault {}, None);
    assert_eq!(w.harness_default_enabled(), before);
    harness::apply(&mut w, HarnessWindowAction::ToggleReviewed {}, None);
    assert!(manager(&mut w).reviewed);
    manager(&mut w).preview.as_mut().unwrap()["changes"] = serde_json::json!({"state": "idle"});
    harness::apply(&mut w, HarnessWindowAction::ToggleReviewed {}, None);
    assert!(manager(&mut w).reviewed, "toggled with nothing to save");
    // With no harness open, nothing runs.
    let mut w = catalog_window(Tab::Harnesses);
    harness::apply(&mut w, HarnessWindowAction::ToggleManagerDefault {}, None);
    assert!(w.harness_manager.current.is_none());
}

/// Typed text has ink in the light theme in Connections and its editor.
#[test]
fn typed_text_shows_in_light_connections() {
    use crate::ui::parity;
    let Some(gpu) = parity::gpu() else { return };
    let mut w = two_computers();
    w.computer_name = rune::TextEdit::new("Studio Mac");
    let system_name = w.system_computer_name;
    let frame = parity::render_view(&gpu, w, crate::ui::settings::view, SIZE, false);
    parity::keep("light-typed-connections", &frame);
    let mut seen = vec![("computer-name", parity::darkest_in(&frame, system_name))];

    let mut w = two_computers();
    w.edit(None);
    let e = w.editor.as_mut().unwrap();
    e.name = rune::TextEdit::new("Studio");
    e.address = rune::TextEdit::new("discobox://d1-lab");
    e.relays = rune::TextEdit::new("https://relay.example.test");
    e.advanced = true;
    let frame = parity::render_view(&gpu, w, crate::ui::settings::view, SIZE, false);
    parity::keep("light-typed-editor", &frame);
    // The name field is focused, which leaves it out of the tree; the relays field is the same
    // `field`.
    for key in ["Server address", "Optional, comma-separated"] {
        seen.push((key, parity::darkest_in(&frame, key)));
    }
    let invisible: Vec<String> = seen
        .into_iter()
        .map(|(key, darkest)| (key, darkest.unwrap_or_else(|| panic!("no text task {key}"))))
        .filter(|(_, darkest)| *darkest >= 128)
        .map(|(key, darkest)| format!("{key} (darkest {darkest})"))
        .collect();
    assert!(invisible.is_empty(), "typed text is invisible in light: {}", invisible.join(", "));
}

mod github_binds;
mod github_scope;

#[test]
fn settings_apply_rechecks_what_the_page_disables() {
    let mut w = window(Tab::Diagnostics);
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::ConfirmShellClose, on: false } },
        None,
    );
    assert!(!w.prefs.confirm_shell_close);
    apply_settings(&mut w, SettingsAction::Page { action: PageAction::SetTheme { theme: Theme::Light } }, None);
    assert_eq!(w.prefs.app_appearance, crate::theme::Appearance::Light);
    // Manual refresh fixes the finer pauses on.
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::ManualRefresh, on: true } },
        None,
    );
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::PauseUsage, on: true } },
        None,
    );
    assert!(!w.prefs.discobox_refresh_policy.pause_usage, "a disabled switch changed");
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::ManualRefresh, on: false } },
        None,
    );
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::PauseUsage, on: true } },
        None,
    );
    assert!(w.prefs.discobox_refresh_policy.pause_usage);
    // The launch override is only ever cleared, and only while this launch has it.
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::GuestReadsOverride, on: true } },
        None,
    );
    assert!(!w.prefs.disable_automatic_guest_reads);
    w.prefs.disable_automatic_guest_reads = true;
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::GuestReadsOverride, on: false } },
        None,
    );
    assert!(w.prefs.disable_automatic_guest_reads, "cleared without a launch override");
    w.launch_guest_reads_disabled = true;
    apply_settings(
        &mut w,
        SettingsAction::Page { action: PageAction::SetPref { pref: Pref::GuestReadsOverride, on: false } },
        None,
    );
    assert!(!w.prefs.disable_automatic_guest_reads);
    for tab in Tab::ALL {
        w.tab = tab;
        assert!(area::model(&w).is_some(), "{tab:?} has no scripted model");
    }
}

#[test]
fn when_the_inspector_is_collapsed_is_a_choice_of_the_rail_or_nothing() {
    let mut rt = runtime(window(Tab::Appearance), true);
    assert!(rt.state.prefs.inspector_compact_rail, "the rail is the default");
    let picks = [(1.0, "hidden", false, "Hide completely"), (2.0, "rail", true, "Show compact rail")];
    for (at, pick, rail, title) in picks {
        let (x, y) = rt.find("inspector-collapsed").expect("the row's menu");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(at);
        let menu = rt.popup_menu().expect("the choices");
        assert!(menu.find("rail").is_some() && menu.find("hidden").is_some());
        rt.resolve_popup(Some(pick)).unwrap();
        rt.frame(at + 0.1);
        assert_eq!(rt.state.prefs.inspector_compact_rail, rail);
        says(&rt.a11y_json(), &[title]);
    }
}
