//! Settings ▸ Credentials, GitHub section: the logins Discobox may act as and the pasted tokens
//! (`accounts` holds the flows; this is the window's side of them).

pub use crate::features::github::accounts::IdentityAction;
use crate::features::github::accounts::{Ax, Env, Update};
use crate::settings::{Msg, Settings, Tab};

fn wrap(update: Update) -> Msg {
    Msg::Github(Box::new(update))
}

impl Settings {
    pub fn github_env(&self) -> Env {
        Env::for_form(self.catalog_project().cloned(), &self.github_form)
    }

    /// Shown (or the computer changed): take the saved app and read the accounts.
    pub fn show_github(&mut self) {
        if self.tab != Tab::Credentials {
            return;
        }
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        let saved = self.prefs.github_apps.clone();
        self.github.load_removed(&self.prefs.github_removed_logins.clone());
        self.github.show(&mut Ax::new(&env, &mut self.jobs, wrap), &saved);
    }

    /// The pasted token and where it may be used are never kept past the form: not on Cancel, not
    /// on leaving the tab, not when the computer changes.
    pub fn clear_github_drafts(&mut self) {
        self.github_form.clear_drafts();
    }

    pub fn apply_github(&mut self, update: Update) {
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        self.github.apply(&mut Ax::new(&env, &mut self.jobs, wrap), update);
        self.save_github_app();
    }

    /// Writes the app to preferences, here and in the main window, when it changed.
    pub fn save_github_app(&mut self) {
        let changed = self.github.take_apps_changed();
        // The offline demo's Apps are made up (`Iv23demo-…`): whatever is done to them in the demo
        // is never written to the preferences file the real app reads, nor to this window's copy.
        if changed && !self.github_env().demo() && !self.github.on_demo() {
            let apps = self.github.apps().to_vec();
            let removed = self.github.removed_logins().to_vec();
            // What this window last saw, so only what it changed is written (cx:t46).
            let seen = self.prefs.github_apps.clone();
            let seen_removed = self.prefs.github_removed_logins.clone();
            self.patch(move |p| {
                merge_apps(&mut p.github_apps, &seen, &apps);
                merge_removed(&mut p.github_removed_logins, &seen_removed, &removed);
            });
        }
    }

    pub fn act_identity(&mut self, action: IdentityAction) {
        let env = self.github_env();
        if self.github.sync_scope(&env) {
            self.clear_github_drafts();
        }
        crate::features::github::accounts::act(
            &mut self.github,
            &mut self.github_form,
            &env,
            &mut self.jobs,
            wrap,
            action,
        );
        self.save_github_app();
    }
}

/// Writes this window's changes to the Apps into `current` (the main window's list, which may have
/// changed since this window read it): Apps it removed go, Apps it added join, and an App both
/// changed is merged field by field (`merge_app`). Every App it did not touch stays as `current`
/// has it.
pub(crate) fn merge_apps(
    current: &mut Vec<crate::prefs::GithubApp>,
    seen: &[crate::prefs::GithubApp],
    mine: &[crate::prefs::GithubApp],
) {
    current.retain(|c| {
        !(seen.iter().any(|s| s.client_id == c.client_id) && !mine.iter().any(|m| m.client_id == c.client_id))
    });
    for app in mine {
        let was = seen.iter().find(|s| s.client_id == app.client_id);
        if was == Some(app) {
            continue;
        }
        match current.iter_mut().find(|c| c.client_id == app.client_id) {
            Some(slot) => merge_app(slot, was, app),
            None => current.push(app.clone()),
        }
    }
}

/// One App both windows may have changed since `seen`: a field this window changed is its own; one
/// it didn't keeps `current`'s. Setup only goes forward when both moved it (a window that read the
/// App earlier can't take back a step the other finished), and the logins signed in through it are
/// both windows' (only one this window dropped goes).
fn merge_app(
    current: &mut crate::prefs::GithubApp,
    seen: Option<&crate::prefs::GithubApp>,
    mine: &crate::prefs::GithubApp,
) {
    fn rank(stage: &str) -> u8 {
        match stage {
            "device" => 1,
            "install" => 2,
            "ready" => 3,
            _ => 0,
        }
    }
    let Some(seen) = seen else {
        *current = mine.clone();
        return;
    };
    macro_rules! field {
        ($f:ident) => {
            if mine.$f != seen.$f {
                current.$f = mine.$f.clone();
            }
        };
    }
    field!(slug);
    field!(name);
    field!(owner);
    field!(missing);
    field!(public);
    if mine.stage != seen.stage && (current.stage == seen.stage || rank(&mine.stage) >= rank(&current.stage)) {
        current.stage = mine.stage.clone();
    }
    current.logins.retain(|l| !(seen.logins.contains(l) && !mine.logins.contains(l)));
    for l in &mine.logins {
        if !current.logins.contains(l) {
            current.logins.push(l.clone());
        }
    }
}

/// The same for the logins whose App was removed: what this window added or dropped, nothing else.
pub(crate) fn merge_removed(current: &mut Vec<String>, seen: &[String], mine: &[String]) {
    current.retain(|c| !(seen.contains(c) && !mine.contains(c)));
    for key in mine {
        if !seen.contains(key) && !current.contains(key) {
            current.push(key.clone());
        }
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    use crate::prefs::GithubApp;

    fn app(id: &str, stage: &str) -> GithubApp {
        GithubApp { client_id: id.into(), stage: stage.into(), ..GithubApp::default() }
    }

    #[test]
    fn an_app_both_windows_changed_keeps_both_changes() {
        let seen = vec![GithubApp { logins: vec!["github-old".into()], ..app("x", "device") }];
        // Settings meanwhile finished x's Device Flow step and signed bill in through it.
        let mut current =
            vec![GithubApp { logins: vec!["github-old".into(), "github-bill".into()], ..app("x", "install") }];
        // The review, still holding x as it read it, signed acme-bot in and renamed it.
        let mine = vec![GithubApp {
            name: "discobox-acme".into(),
            logins: vec!["github-old".into(), "github-bot-acme-bot".into()],
            ..app("x", "device")
        }];
        merge_apps(&mut current, &seen, &mine);
        let x = &current[0];
        assert_eq!((x.stage.as_str(), x.name.as_str()), ("install", "discobox-acme"));
        assert_eq!(x.logins, ["github-old", "github-bill", "github-bot-acme-bot"]);
        // A step the other window took is never taken back; one this window went further on is.
        merge_apps(&mut current, &[app("x", "device")], &[app("x", "ready")]);
        assert_eq!(current[0].stage, "ready");
        // A login only this window dropped goes.
        let seen = current.clone();
        let mut mine = current.clone();
        mine[0].logins.retain(|l| l != "github-old");
        merge_apps(&mut current, &seen, &mine);
        assert_eq!(current[0].logins, ["github-bill", "github-bot-acme-bot"]);
    }

    #[test]
    fn a_stale_window_changes_only_what_it_changed() {
        let seen = vec![app("a", "ready"), app("b", "ready")];
        // The main window meanwhile made App c and finished setting up b.
        let mut current = vec![app("a", "ready"), app("b", "done"), app("c", "ready")];
        // This window removes a and leaves b as it saw it.
        merge_apps(&mut current, &seen, &[app("b", "ready")]);
        assert_eq!(current, vec![app("b", "done"), app("c", "ready")], "c and the newer b survive; a is gone");
        // It changes b itself: its change wins for b only.
        merge_apps(&mut current, &seen, &[app("a", "ready"), app("b", "mine")]);
        assert_eq!(current.iter().find(|a| a.client_id == "b").unwrap().stage, "mine");
        assert!(current.iter().any(|a| a.client_id == "c"));
    }

    #[test]
    fn orphaned_logins_merge_the_same_way() {
        let mut current = vec!["x".to_owned(), "new".to_owned()];
        merge_removed(&mut current, &["x".to_owned(), "y".to_owned()], &["x".to_owned(), "mine".to_owned()]);
        assert_eq!(current, vec!["x".to_owned(), "new".to_owned(), "mine".to_owned()]);
    }
}
