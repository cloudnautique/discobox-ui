//! GitHub in Settings ▸ Credentials: Apps added and set up, and the accounts listed.

use super::*;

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
    w.github_form.existing_url = rune::TextEdit::new("https://example.com/apps/lab");
    w.github_form.existing_id = rune::TextEdit::new("Iv23liLab1");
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
    w.github_form.existing_owner = rune::TextEdit::new("a b");
    assert!(page(&w).existing_owner_problem.is_some());
    w.act_identity(IdentityAction::ToggleExistingOrg {});
    assert!(!page(&w).card_public);
    w.github_form.existing_url = rune::TextEdit::new("https://github.com/apps/lab");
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
    w.github_form.app_owner = rune::TextEdit::new("acme");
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
    w.github_form.token = rune::TextEdit::new("ghp_secret");
    w.github_form.scope = rune::TextEdit::new("not a scope!");
    w.act_identity(IdentityAction::SaveToken {});
    assert!(w.github.error().is_some_and(|e| e.contains("acme/web")), "a scope is needed");
    assert!(w.github_form.token.text.is_empty(), "the pasted token is not kept in the field");
    w.github_form.token = rune::TextEdit::new("ghp_secret");
    w.github_form.scope = rune::TextEdit::new("acme/web");
    w.act_identity(IdentityAction::SaveToken {});
    w.tick();
    w.tick(); // the read that follows a save
    let g = page(&w).github.unwrap();
    assert_eq!(by(&g, "github-acme-web").map(|a| (a.kind, a.orgs)), Some(("pasted token".into(), vec!["acme".into()])));
    assert!(w.github_form.token.text.is_empty() && !g.token_form);
}
