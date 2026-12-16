//! cx4:t5, t20 and the remaining P3 controls on the GitHub page: each confirming control has a key
//! that follows what it was drawn for, so a press begun on one thing can't land on another.

use super::*;

fn keys(rt: &Runtime<Settings>, prefix: &str) -> Vec<String> {
    let mut found: Vec<String> =
        rt.elements().into_iter().filter_map(|e| e.key).filter(|k| k.starts_with(prefix)).collect();
    found.dedup();
    found
}

fn redraw(rt: &mut Runtime<Settings>, at: f64) {
    rt.invalidate();
    rt.frame(at);
    rt.frame(at + 0.25);
}

fn github(w: &Settings) -> crate::ui::psycho::github::GithubModel {
    area::model(w).and_then(|m| m.catalog).and_then(|c| c.github).expect("the GitHub page")
}

/// The demo's two Apps that can sign a login in (a third, deleted on GitHub, was made and removed).
fn two_apps() -> Settings {
    let mut w = catalog_window(Tab::Credentials);
    area::apply(&mut w, Action::IdentityAddApp {}, None);
    for _ in 0..3 {
        area::apply(&mut w, Action::IdentityAppStep {}, None);
    }
    let gone = github(&w).apps[1].client_id.clone();
    area::apply(&mut w, Action::IdentityRemoveApp { client_id: gone }, None);
    assert_eq!(github(&w).apps.len(), 2);
    w
}

/// A replacement question for the same App is another question: its buttons have other keys.
#[test]
fn the_chooser_buttons_change_key_when_the_question_is_asked_again() {
    let mut w = two_apps();
    area::apply(&mut w, Action::IdentityConnect { bot: true }, None);
    let mut rt = runtime(w, true);
    let before = keys(&rt, "choose-with-");
    assert!(before.len() >= 2, "one button for each App that can sign in: {before:?}");
    area::apply(&mut rt.state, Action::IdentityCancel {}, None);
    area::apply(&mut rt.state, Action::IdentityConnect { bot: true }, None);
    redraw(&mut rt, 1.0);
    let after = keys(&rt, "choose-with-");
    assert_eq!(before.len(), after.len());
    for (b, a) in before.iter().zip(&after) {
        assert_ne!(b, a, "the same App, asked again: another key");
    }
}

/// An explicit App that can't sign in any more is refused, not swapped for the one that is left.
#[test]
fn an_app_that_stopped_being_usable_is_refused_not_replaced() {
    let mut w = two_apps();
    area::apply(&mut w, Action::IdentityConnect { bot: true }, None);
    let choose = github(&w).flow.expect("the choice");
    assert_eq!(choose.apps.len(), 2);
    let (gone, left) = (choose.apps[0].client_id.clone(), choose.apps[1].client_id.clone());
    area::apply(&mut w, Action::IdentityRemoveApp { client_id: gone.clone() }, None);
    area::apply(
        &mut w,
        Action::IdentityConnectWith {
            client_id: gone,
            bot: true,
            again: None,
            scope: choose.scope.clone(),
            login: choose.login.clone().unwrap_or_default(),
            question: choose.question,
        },
        None,
    );
    let g = github(&w);
    assert!(g.flow.as_ref().is_none_or(|f| f.stage != "code"), "no code flow began for {left}");
    assert!(g.error.as_deref().is_some_and(|e| e.contains("can’t sign in any more")), "{:?}", g.error);
}

/// An App's buttons carry the bind of the row they were drawn from: its id, name, owner, status
/// and login count, so two different rows never share one and a changed row changes it.
#[test]
fn an_apps_buttons_carry_the_bind_of_their_row() {
    let w = two_apps();
    let apps = github(&w).apps;
    assert_ne!(apps[0].bind, apps[1].bind);
    let rt = runtime(w, true);
    for app in &apps {
        for button in ["app-remove", "app-continue", "app-check", "app-again"] {
            let key = format!("{button}-{}{}", app.client_id, app.bind);
            let drawn = keys(&rt, &format!("{button}-{}", app.client_id));
            // Which buttons a row offers depends on its state; each one offered carries the bind.
            assert!(drawn.is_empty() || drawn == [key.clone()], "{key}: {drawn:?}");
        }
        assert_eq!(keys(&rt, &format!("app-remove-{}", app.client_id)).len(), 1);
    }
}

/// *Save token* follows the scope and the token typed (as a keyed mark, never the token).
#[test]
fn save_token_changes_key_with_the_token_and_scope_and_never_holds_the_token() {
    let mut w = catalog_window(Tab::Credentials);
    area::apply(&mut w, Action::IdentityAddToken {}, None);
    w.github_token = rune::TextEdit::new("ghp_first_secret_value");
    let mut rt = runtime(w, true);
    let one = keys(&rt, "token-save");
    assert_eq!(one.len(), 1, "{one:?}");
    assert!(!one[0].contains("ghp_"), "no token in a key: {}", one[0]);
    rt.state.github_token = rune::TextEdit::new("ghp_second_secret_value");
    redraw(&mut rt, 1.0);
    let two = keys(&rt, "token-save");
    assert_eq!(two.len(), 1, "drawn after the token changed: {two:?}");
    assert_ne!(one, two, "another token");
    rt.state.github_scope = rune::TextEdit::new("acme/web");
    redraw(&mut rt, 2.0);
    let three = keys(&rt, "token-save");
    assert_eq!(three.len(), 1, "drawn after the scope changed: {three:?}");
    assert_ne!(two, three, "another scope");
}

/// The setup card's confirming buttons follow every field it shows.
#[test]
fn the_setup_cards_buttons_change_key_with_the_fields() {
    let mut w = catalog_window(Tab::Credentials);
    area::apply(&mut w, Action::IdentityAddApp {}, None);
    let mut rt = runtime(w, true);
    let before = keys(&rt, "app-create");
    assert_eq!(before.len(), 1, "{before:?}");
    area::apply(&mut rt.state, Action::IdentityToggleAdmin {}, None);
    redraw(&mut rt, 1.0);
    let after = keys(&rt, "app-create");
    assert_eq!(after.len(), 1, "drawn after the task was ticked: {after:?}");
    assert_ne!(before, after, "a ticked task is part of what Create confirms");
    rt.state.github_app_name = rune::TextEdit::new("another-name");
    redraw(&mut rt, 2.0);
    let renamed = keys(&rt, "app-create");
    assert_eq!(renamed.len(), 1, "drawn after the rename: {renamed:?}");
    assert_ne!(after, renamed, "so is the name");
}

/// sec4:N4. An answer to *Which GitHub app?* for another login, kind or asking is refused: this
/// fails when the `choosing` check is taken out of the handler.
#[test]
fn an_answer_to_another_question_is_refused() {
    for (what, edit) in [
        (
            "another login",
            (|a: &mut Action| {
                if let Action::IdentityConnectWith { login, .. } = a {
                    *login = "someone-else".into()
                }
            }) as fn(&mut Action),
        ),
        ("another kind", |a| {
            if let Action::IdentityConnectWith { bot, .. } = a {
                *bot = !*bot
            }
        }),
        ("another asking", |a| {
            if let Action::IdentityConnectWith { question, .. } = a {
                *question += 1
            }
        }),
    ] {
        let mut w = two_apps();
        area::apply(&mut w, Action::IdentityConnect { bot: true }, None);
        let choose = github(&w).flow.expect("the choice");
        let mut answer = Action::IdentityConnectWith {
            client_id: choose.apps[0].client_id.clone(),
            bot: true,
            again: None,
            scope: choose.scope.clone(),
            login: choose.login.clone().unwrap_or_default(),
            question: choose.question,
        };
        edit(&mut answer);
        area::apply(&mut w, answer, None);
        let g = github(&w);
        assert!(g.flow.as_ref().is_none_or(|f| f.stage == "choose"), "{what}: no sign-in began");
        assert!(g.error.as_deref().is_some_and(|e| e.contains("That computer changed")), "{what}: {:?}", g.error);
    }
}

/// cx5:t15. The chooser's keys follow what its rows say (the App's name and owner), not only the
/// client ids behind them.
#[test]
fn the_chooser_keys_follow_the_names_and_owners_of_the_apps() {
    let chooser = |name: &str, owner: &str| {
        let mut w = catalog_window(Tab::Credentials);
        area::apply(&mut w, Action::IdentityAddApp {}, None);
        w.github_app_name = rune::TextEdit::new(name);
        w.github_app_owner = rune::TextEdit::new(owner);
        for _ in 0..3 {
            area::apply(&mut w, Action::IdentityAppStep {}, None);
        }
        let gone = github(&w).apps[1].client_id.clone();
        area::apply(&mut w, Action::IdentityRemoveApp { client_id: gone }, None);
        area::apply(&mut w, Action::IdentityConnect { bot: true }, None);
        let rt = runtime(w, true);
        keys(&rt, "choose-with-")
    };
    let first = chooser("alpha-app", "acme");
    assert!(first.len() >= 2, "{first:?}");
    assert_ne!(first, chooser("beta-app", "acme"), "another name is another question");
    assert_ne!(first, chooser("alpha-app", "other-org"), "so is another owner");
}

/// cx5:t7. Start over carries the setup target it was drawn for: a held press can't forget another App.
#[test]
fn start_over_changes_key_with_the_setup_target() {
    let mut w = catalog_window(Tab::Credentials);
    area::apply(&mut w, Action::IdentityAddApp {}, None);
    area::apply(&mut w, Action::IdentityAppStep {}, None);
    let mut rt = runtime(w, true);
    let before = keys(&rt, "app-start-over");
    assert_eq!(before.len(), 1, "{before:?}");
    rt.state.github_app_name = rune::TextEdit::new("another-name");
    redraw(&mut rt, 1.0);
    assert_ne!(before, keys(&rt, "app-start-over"));
}
