//! Setting up an App and connecting a login: each step the person takes.

use super::*;
use crate::features::github::app::{self as gh, Endpoints};
use crate::prefs::GithubApp;
use serde_json::json;

impl Accounts {
    /// The setup card's button: each press does the step it is on.
    pub fn app_step<M: Send + 'static>(&mut self, ax: &mut Ax<M>) {
        let (env, jobs, wrap) = ax.parts();
        self.error = None;
        // The name and owner are asked for before the app is made, in the demo as for real.
        if self.setup == Setup::Start {
            let problem = gh::name_problem(&env.app_name).or_else(|| gh::owner_problem(&env.app_owner));
            if let Some(problem) = problem {
                self.error = Some(problem.into());
                return;
            }
            let name = env.app_name.trim();
            if self.apps.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
                self.error = Some("You already have an app with that name here. Give this one another name.".into());
                return;
            }
            self.making_owner = self.owner_of(&env.app_owner);
            self.making_public = env.app_public;
            self.making_admin = env.app_admin;
        }
        if env.demo {
            let name = env.app_name.trim().to_owned();
            if self.app.is_none() {
                let slug = name.to_lowercase().replace(' ', "-");
                self.app = Some(GithubApp {
                    client_id: format!("Iv23demo-{slug}"),
                    slug,
                    name,
                    owner: self.making_owner.clone(),
                    public: self.making_public,
                    ..GithubApp::default()
                });
            }
            self.setup = match self.setup {
                Setup::Start => Setup::DeviceFlow,
                Setup::DeviceFlow => Setup::Install,
                Setup::Install | Setup::Ready => Setup::Ready,
            };
            self.save_app(None, self.setup);
            if self.setup == Setup::Ready {
                self.close_card();
            }
            return;
        }
        if self.task.is_some() {
            return;
        }
        let endpoints = Endpoints::from_env();
        self.attempt += 1;
        let attempt = self.attempt;
        match self.setup {
            Setup::Start => {
                if !self.lease_for(env, &format!("manifest:{}", env.app_name.trim().to_lowercase())) {
                    return;
                }
                self.making_app = true;
                self.busy = Some("Waiting for you to finish creating the app in your browser…".into());
                let name = env.app_name.trim().to_owned();
                let owner = self.making_owner.clone();
                let public = self.making_public;
                let admin = self.making_admin;
                self.task = jobs.spawn_cancellable(async move {
                    let result = async {
                        let listener = gh::listen(endpoints.clone(), name.clone(), owner, public, admin).await?;
                        let launcher = listener.launcher()?;
                        gh::open_file(launcher.path())?;
                        let code = tokio::time::timeout(BROWSER_WAIT, listener.code)
                            .await
                            .map_err(|_| "GitHub didn’t come back within ten minutes. Try again.".to_owned())?
                            .map_err(|_| "The sign-in page closed before GitHub came back.".to_owned())?;
                        gh::convert(&endpoints, &code, &name).await
                    }
                    .await;
                    wrap(Update::AppMade(attempt, result))
                });
            }
            Setup::DeviceFlow => {
                let Some(client_id) = self.app.as_ref().map(|a| a.client_id.clone()) else { return };
                if !self.lease_for(env, &client_id) {
                    return;
                }
                self.busy = Some("Asking GitHub for a sign-in code…".into());
                self.task = jobs.spawn_cancellable(async move {
                    let result = gh::probe(&endpoints, &client_id).await;
                    wrap(Update::DeviceChecked(attempt, client_id, result))
                });
            }
            Setup::Install => {
                self.save_app(None, Setup::Ready);
                self.close_card();
            }
            Setup::Ready => {}
        }
    }

    pub fn open_settings(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&gh::app_settings_url(&Endpoints::from_env(), &app.owner, &app.slug));
        }
    }

    pub fn open_install(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&format!("{}/apps/{}/installations/new", Endpoints::from_env().web, app.slug));
        }
    }

    /// Starts a sign-in. With more than one App it asks which to use, unless `with` names one or
    /// the login being reconnected already says.
    pub fn connect<M: Send + 'static>(
        &mut self,
        ax: &mut Ax<M>,
        bot: bool,
        again: Option<String>,
        with: Option<String>,
    ) {
        let (env, jobs, wrap) = ax.parts();
        self.error = None;
        let old = again.as_ref().and_then(|id| self.accounts.iter().find(|a| &a.id == id)).cloned();
        let bot = old.as_ref().map_or(bot, |a| a.kind == Kind::Bot);
        let usable: Vec<String> = self.usable().iter().map(|a| a.client_id.clone()).collect();
        let through_old = old.as_ref().and_then(|a| self.app_of(a)).map(|a| a.client_id.clone());
        // An App the person picked that can't sign in any more is refused: the answer is not
        // quietly given to whichever other App is left (cx4:t5).
        if with.as_ref().is_some_and(|id| !usable.contains(id)) {
            self.error = Some("That GitHub app can’t sign in any more. Nothing was changed; choose again.".into());
            return;
        }
        let chosen = with
            .or(through_old)
            .filter(|id| usable.contains(id))
            .or_else(|| if usable.len() == 1 { usable.first().cloned() } else { None });
        let Some(client_id) = chosen else {
            if usable.is_empty() {
                self.error = Some(if self.apps.is_empty() {
                    "Set up your GitHub app first.".into()
                } else {
                    "None of your GitHub apps can sign in. Finish setting one up, or set up again.".into()
                });
            } else {
                let scope = env.scope().map(|s| s.key()).unwrap_or_default();
                let login = old.as_ref().map(|a| a.login.clone()).unwrap_or_default();
                self.questions = self.questions.wrapping_add(1);
                self.flow = Flow::Choose { bot, again, scope, login, question: self.questions };
            }
            return;
        };
        let Some(project) = env.project.clone() else {
            self.error = Some("Connect to a computer first: the login is kept there.".into());
            return;
        };
        if env.demo {
            let code = CODES[self.next as usize % CODES.len()].to_owned();
            self.flow = Flow::Code {
                bot,
                client_id,
                code,
                uri: "https://github.com/login/device".into(),
                opened: false,
                again,
            };
            return;
        }
        if !self.lease_for(env, &client_id) {
            return;
        }
        let expect = old.as_ref().map(|a| a.login.clone());
        self.attempt += 1;
        let attempt = self.attempt;
        self.flow = Flow::Code {
            bot,
            client_id: client_id.clone(),
            code: String::new(),
            uri: String::new(),
            opened: false,
            again: again.clone(),
        };
        self.busy = Some("Asking GitHub for a sign-in code…".into());
        let endpoints = Endpoints::from_env();
        let publish = jobs.publisher();
        self.task = jobs.spawn_cancellable(async move {
            let announce = move |code: String, uri: String| publish(wrap(Update::Code { attempt, code, uri }));
            let result =
                sign_in(project, &endpoints, &client_id, announce, bot, again, expect.as_deref()).await.map(Box::new);
            wrap(Update::Signed(attempt, client_id, result))
        });
    }

    pub fn open_device(&mut self, env: &Env) {
        if let Flow::Code { opened, uri, .. } = &mut self.flow {
            if !env.demo && !uri.is_empty() {
                let _ = gh::open_url(uri);
            }
            *opened = true;
        }
    }

    /// The offline demo's stand-in for approving the code on github.com: the login is made and
    /// saved on the demo computer the way a real one is.
    pub fn approve<M: Send + 'static>(&mut self, ax: &mut Ax<M>) {
        let (env, jobs, wrap) = ax.parts();
        let Flow::Code { bot, client_id, again, .. } = self.flow.clone() else { return };
        if !env.demo {
            return;
        }
        let Some(project) = env.project.clone() else { return };
        self.next += 1;
        // A reconnect signs in as the same account it replaces.
        let same = again.as_ref().and_then(|id| self.accounts.iter().find(|a| &a.id == id)).map(|a| a.login.clone());
        let login = gh::Login {
            login: same.unwrap_or_else(|| if bot { format!("acme-bot-{}", self.next) } else { "you".into() }),
            kind: "User".into(),
        };
        let tokens = gh::Tokens {
            access: zeroize::Zeroizing::new("ghu_demo".into()),
            refresh: Some(zeroize::Zeroizing::new("ghr_demo".into())),
            expires_in: Some(28800),
            refresh_expires_in: Some(15_897_600),
        };
        let installs = if bot { vec!["acme".to_owned()] } else { vec!["acme".to_owned(), "discobox-ai".to_owned()] };
        self.save_login(
            &mut Ax::new(env, jobs, wrap),
            Signed { project, client_id, tokens, login, installs, bot, again },
        );
    }

    /// The flow is over (finished, failed, cancelled or replaced): its task and lease go.
    pub(super) fn end_flow(&mut self) {
        self.task = None;
        self.lease = None;
    }

    /// Takes the lease to run a flow for `what` on this window's computer, or says why not.
    pub(super) fn lease_for(&mut self, env: &Env, what: &str) -> bool {
        self.lease = None;
        let server = env.project.as_ref().map(|p| p.scope.host.as_str()).unwrap_or_default();
        match crate::features::github::flows::FlowLease::take(server, what) {
            Ok(lease) => {
                self.lease = Some(lease);
                true
            }
            Err(busy) => {
                self.error = Some(busy.into());
                false
            }
        }
    }

    pub fn cancel(&mut self) {
        self.attempt += 1;
        self.flow = Flow::Idle;
        self.end_flow();
        self.making_app = false;
        self.busy = None;
        self.token_form = false;
    }

    /// Saves a pasted token, held to `owner` or `owner/repo`, as a `token` secret.
    pub fn add_token<M: Send + 'static>(&mut self, ax: &mut Ax<M>, token: zeroize::Zeroizing<String>, scope: &str) {
        let (env, jobs, wrap) = ax.parts();
        let scope = scope.trim().trim_matches('/').to_owned();
        self.error = None;
        if token.trim().is_empty() {
            self.error = Some("Paste the token first.".into());
            return;
        }
        if !valid_scope(&scope) {
            self.error =
                Some("Say where it may be used: an owner such as acme, or one repository such as acme/web.".into());
            return;
        }
        let name = format!("github-{}", scope.replace('/', "-"));
        let Some(project) = env.project.clone() else {
            self.error = Some("Connect to a computer first: the token is kept there.".into());
            return;
        };
        self.busy = Some(format!("Saving {name} on this computer…"));
        let metadata = json!({"name": name, "type": "token", "routes": token_routes(&scope)});
        jobs.spawn(move || {
            let result = project
                .api()
                .secrets()
                .create(metadata, zeroize::Zeroizing::new(token.trim().to_owned()))
                .map_err(|e| format!("Couldn’t save the token: {}", e.message()));
            let after = Aftermath { secret_id: result.as_ref().ok().cloned().flatten(), ..Aftermath::default() };
            wrap(Update::Saved { scope: project.scope.clone(), login: name, result: result.map(drop), after })
        });
    }

    pub fn remove<M: Send + 'static>(&mut self, ax: &mut Ax<M>, id: &str) {
        let (env, jobs, wrap) = ax.parts();
        let Some(project) = env.project.clone() else { return };
        // A row from another computer is never acted on.
        if self.scope.as_ref() != Some(&project.scope) || !self.accounts.iter().any(|a| a.id == id) {
            return;
        }
        let id = id.to_owned();
        let login = self.accounts.iter().find(|a| a.id == id).map(|a| a.login.clone()).unwrap_or_default();
        let counter = self.read_counter();
        jobs.spawn(move || {
            // Each refusal names the login it is about, so two at once say both (cx4:t10).
            let refused = project.api().secrets().delete(&id).err().map(|e| format!("{login}: {}", e.message()));
            // Numbered when it starts, after the delete: a slower delete reads later than a quick
            // one that began after it, and keeps its result either way.
            let seq = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            let removed = refused.is_none().then(|| id.clone());
            wrap(read_job(&project, seq, removed, refused))
        });
    }
}
