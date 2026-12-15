//! "Use an existing GitHub App": the person pastes the App's address and client ID, and GitHub is
//! asked whether it knows the App and has Device Flow on.

use super::*;
use crate::features::github::app::{self as gh, Endpoints, Failure};
use crate::prefs::GithubApp;

impl Accounts {
    /// The setup card is asking for an App that already exists, not making one.
    pub fn using_existing(&self) -> bool {
        self.existing
    }

    /// Switches the card between making an App and using one the person has.
    pub fn toggle_existing(&mut self) {
        self.existing = !self.existing;
        self.error = None;
    }

    /// The button: reads the two fields, then asks GitHub (in the demo, nothing is asked).
    pub fn add_existing<M: Send + 'static>(
        &mut self,
        ax: &mut Ax<M>,
        address: &str,
        client_id: &str,
        owner: Option<&str>,
    ) {
        let (env, jobs, wrap) = ax.parts();
        self.error = None;
        let endpoints = Endpoints::from_env();
        let read = match gh::parse_existing(
            address,
            client_id,
            owner,
            if env.demo { "github.com" } else { endpoints.web_host() },
        ) {
            Ok(read) => read,
            Err(problem) => {
                self.error = Some(problem.into());
                return;
            }
        };
        if self.apps.iter().any(|a| a.client_id == read.client_id) {
            self.error = Some("That app is already in your list.".into());
            return;
        }
        if let Some(other) = self.apps.iter().find(|a| a.slug.eq_ignore_ascii_case(&read.slug) && !a.slug.is_empty()) {
            self.error = Some(format!("{} already uses that address. Remove it first to add it again.", other.name));
            return;
        }
        let app = GithubApp {
            client_id: read.client_id.clone(),
            slug: read.slug.clone(),
            name: read.slug,
            owner: read.owner,
            public: env.app_public,
            ..GithubApp::default()
        };
        if env.demo {
            self.taken(app, Ok(()));
            return;
        }
        if self.task.is_some() || !self.lease_for(env, &app.client_id) {
            return;
        }
        self.attempt += 1;
        let attempt = self.attempt;
        self.busy = Some("Asking GitHub about this app…".into());
        let client_id = app.client_id.clone();
        self.task = jobs.spawn_cancellable(async move {
            let result = gh::probe(&endpoints, &client_id).await;
            wrap(Update::ExistingChecked(attempt, Box::new(app), result))
        });
    }

    /// GitHub's answer about the App just added. Only an App GitHub knows is kept.
    pub(super) fn taken(&mut self, mut app: GithubApp, result: Result<(), Failure>) {
        self.end_flow();
        self.busy = None;
        let stage = match result {
            Ok(()) => Setup::Install,
            Err(Failure::DeviceFlowOff) => Setup::DeviceFlow,
            Err(Failure::Gone) => {
                self.error = Some("Not found on GitHub. Check the address and the client ID.".into());
                return;
            }
            Err(other) => {
                self.error = Some(other.to_string());
                return;
            }
        };
        app.stage = stage.stage().into();
        self.apps.push(app.clone());
        self.app = Some(app);
        self.setup = stage;
        self.existing = false;
        self.apps_changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::Jobs;
    use crate::settings_catalog::{Project, Scope};
    use std::sync::Arc;

    fn env() -> Env {
        Env {
            project: Some(Project {
                scope: Scope { host: "demo".into(), generation: 1, project: "p".into() },
                client: Arc::new(crate::client::DemoClient::new(false)),
            }),
            demo: true,
            app_name: String::new(),
            app_owner: String::new(),
            app_public: false,
            app_admin: false,
        }
    }

    fn add(a: &mut Accounts, address: &str, id: &str) {
        add_as(a, address, id, None, false);
    }

    fn add_as(a: &mut Accounts, address: &str, id: &str, owner: Option<&str>, public: bool) {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let mut env = env();
        env.app_public = public;
        a.add_existing(&mut Ax::new(&env, &mut jobs, |u| u), address, id, owner);
    }

    fn the_app() -> GithubApp {
        GithubApp { client_id: "Iv23liAbC".into(), slug: "mine".into(), name: "mine".into(), ..GithubApp::default() }
    }

    #[test]
    fn an_existing_app_is_kept_with_its_slug_owner_and_client_id_and_no_secret() {
        let mut a = Accounts::default();
        a.toggle_existing();
        add_as(&mut a, "https://github.com/organizations/acme/settings/apps/mine", "Iv23liAbC", Some("acme"), false);
        assert_eq!(a.apps.len(), 1, "{:?}", a.error);
        let app = &a.apps[0];
        assert_eq!((app.client_id.as_str(), app.slug.as_str(), app.owner.as_str()), ("Iv23liAbC", "mine", "acme"));
        assert_eq!(app.stage, "install");
        assert!(!app.public, "never assumed public");
        assert!(a.apps_changed && a.setup == Setup::Install);
        assert!(!a.using_existing(), "the card goes on to step 3");
    }

    #[test]
    fn who_can_install_it_is_what_the_form_says() {
        let mut a = Accounts::default();
        add_as(&mut a, "mine", "Iv23liAbC", None, true);
        assert!(a.apps[0].public && a.apps[0].owner.is_empty());
    }

    #[test]
    fn a_bad_address_or_client_id_adds_nothing_and_says_why() {
        let mut a = Accounts::default();
        add(&mut a, "https://example.com/apps/mine", "Iv23liAbC");
        assert!(a.apps.is_empty() && a.error.as_deref().is_some_and(|e| e.contains("address")));
        add(&mut a, "https://github.com/apps/mine", "nope");
        assert!(a.apps.is_empty() && a.error.as_deref().is_some_and(|e| e.contains("client ID")));
    }

    #[test]
    fn the_same_app_is_not_added_twice() {
        let mut a = Accounts::default();
        add(&mut a, "https://github.com/apps/mine", "Iv23liAbC");
        add(&mut a, "https://github.com/apps/other", "Iv23liAbC");
        assert_eq!(a.apps.len(), 1);
        assert!(a.error.as_deref().is_some_and(|e| e.contains("already")));
    }

    #[test]
    fn githubs_answer_decides_the_stage_and_an_unknown_app_is_not_kept() {
        let mut a = Accounts::default();
        a.taken(the_app(), Err(Failure::Gone));
        assert!(
            a.apps.is_empty()
                && a.error.as_deref() == Some("Not found on GitHub. Check the address and the client ID.")
        );
        a.taken(the_app(), Err(Failure::Other("offline".into())));
        assert!(a.apps.is_empty() && a.error.as_deref() == Some("offline"), "a network failure keeps nothing either");
        a.taken(the_app(), Err(Failure::DeviceFlowOff));
        assert_eq!((a.apps[0].stage.as_str(), a.setup), ("device", Setup::DeviceFlow));
        let mut b = Accounts::default();
        b.taken(the_app(), Ok(()));
        assert_eq!((b.apps[0].stage.as_str(), b.setup), ("install", Setup::Install));
    }

    #[test]
    fn a_stale_answer_for_an_app_added_before_cancel_is_dropped() {
        let mut a = Accounts::default();
        let mut jobs = Jobs::<Update>::new();
        let env = env();
        let old = a.attempt;
        a.cancel();
        a.attempt += 1;
        a.apply(&mut Ax::new(&env, &mut jobs, |u| u), Update::ExistingChecked(old, Box::new(the_app()), Ok(())));
        assert!(a.apps.is_empty());
    }
}
