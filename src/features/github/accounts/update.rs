//! What a finished job changes: answers applied, logins saved.

use super::*;
use crate::features::github::app::{self as gh, Endpoints, Failure};
use crate::jobs::Jobs;
use crate::settings_catalog::Project;
use serde_json::json;

impl Accounts {
    pub fn apply<M: Send + 'static>(&mut self, ax: &mut Ax<M>, update: Update) {
        let (env, jobs, wrap) = ax.parts();
        match update {
            Update::AppMade(attempt, _)
            | Update::DeviceChecked(attempt, ..)
            | Update::ExistingChecked(attempt, ..)
            | Update::Signed(attempt, ..)
            | Update::Code { attempt, .. }
                if attempt != self.attempt =>
            {
                // Cancelled or replaced since it was started.
            }
            Update::AppMade(_, result) => {
                self.making_app = false;
                self.end_flow();
                self.busy = None;
                match result {
                    Ok(app) => {
                        self.save_app(Some(&app), Setup::DeviceFlow);
                        self.setup = Setup::DeviceFlow;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Update::ExistingChecked(_, app, result) => self.taken(*app, result),
            Update::DeviceChecked(_, client_id, result) => {
                self.end_flow();
                self.busy = None;
                match result {
                    Ok(()) => {
                        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
                            self.save_app(None, Setup::Install);
                            self.setup = Setup::Install;
                        }
                    }
                    Err(Failure::Gone) => {
                        self.mark_missing(&client_id);
                        self.error = Some(Failure::Gone.to_string());
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            Update::Code { code, uri, .. } => {
                self.busy = Some("Waiting for you to approve on GitHub…".into());
                if let Flow::Code { code: c, uri: u, .. } = &mut self.flow {
                    *c = code;
                    *u = uri;
                }
            }
            Update::Signed(_, client_id, result) => {
                self.end_flow();
                self.busy = None;
                match result {
                    Err(failure) => {
                        self.flow = Flow::Idle;
                        if failure == Failure::Gone {
                            self.mark_missing(&client_id);
                        }
                        self.error = Some(failure.to_string());
                    }
                    Ok(signed) => self.save_login(&mut Ax::new(env, jobs, wrap), *signed),
                }
            }
            Update::Probed(client_id, result) => match result {
                Err(Failure::Gone) => {
                    if !self.suspected.contains(&client_id) {
                        self.suspected.push(client_id);
                    }
                }
                Ok(()) => self.suspected.retain(|id| *id != client_id),
                Err(_) => {}
            },
            Update::Rechecked(client_id, result) => {
                self.checking.retain(|id| *id != client_id);
                match result {
                    Err(Failure::Gone) => {
                        self.suspected.retain(|id| *id != client_id);
                        self.mark_missing(&client_id);
                    }
                    Ok(()) => {
                        self.suspected.retain(|id| *id != client_id);
                        if let Some(app) = self.app_mut(&client_id).filter(|a| a.missing) {
                            app.missing = false;
                            self.apps_changed = true;
                        }
                        self.error = None;
                    }
                    Err(e) => {
                        self.error = Some(format!("Couldn’t reach GitHub to check: {e}. The app was left as it was."));
                    }
                }
            }
            Update::Saved { scope, login, result, after } => {
                // Kept for the computer it was saved on, whichever one is showing now.
                if let (true, Some((client_id, name)), false) =
                    (result.is_ok() || after.new_saved, &after.link, after.demo)
                {
                    self.record_login(&scope.host, client_id, name, after.secret_id.as_deref());
                }
                if env.scope() != Some(&scope) {
                    return;
                }
                self.busy = None;
                match result {
                    Ok(()) => {
                        if let Some(id) = &after.rotated {
                            // The login works again: it is no longer one the server refused.
                            self.demo_rejected.retain(|r| r != id);
                        }
                        self.flow = Flow::Connected { login };
                        self.token_form = false;
                        if after.rebind {
                            self.error = Some(
                                if after.new_routes {
                                    "The login was saved as a new one, because it now reaches other organisations and a saved login’s routes can’t be changed. Boxes that used the old login need to be bound to it again."
                                } else {
                                    "The login was saved as a new one, because the old one couldn’t be renewed in place. Boxes that used the old login need to be bound to it again."
                                }
                                .into(),
                            );
                        }
                        self.read(&mut Ax::new(env, jobs, wrap));
                    }
                    Err(e) => {
                        self.flow = Flow::Idle;
                        self.error = Some(e);
                        if after.new_saved {
                            self.read(&mut Ax::new(env, jobs, wrap));
                        }
                    }
                }
            }
            Update::Read { scope, seq, removed, secrets, rejections, removal_error } => {
                if env.scope() != Some(&scope) {
                    return;
                }
                // What a delete said is true whichever read it came with, so it is applied apart
                // from the read's number: a refusal is always said, an accepted delete always
                // takes the row away.
                if let Some(id) = &removed {
                    self.accounts.retain(|a| &a.id != id);
                }
                if let Some(e) = &removal_error {
                    self.say(format!("Couldn’t remove it: {e}"));
                }
                if seq < self.read_seen {
                    return;
                }
                self.read_seen = seq;
                self.scope = Some(scope);
                match secrets {
                    Ok(secrets) => {
                        self.read = true;
                        let mut rejections = match rejections {
                            Ok(r) => r,
                            Err(e) => {
                                self.error = Some(format!(
                                    "Couldn’t check which logins have ended, so one may be shown as refreshing: {e}"
                                ));
                                Vec::new()
                            }
                        };
                        rejections.extend(self.demo_rejected.iter().map(|id| json!({"secretId": id})));
                        self.accounts = accounts_of(&secrets, &rejections);
                        if !env.demo {
                            self.probe_apps_of_ended_logins(jobs, wrap);
                        }
                    }
                    // The list from the last good read stays, with the reason it may be old.
                    Err(e) => self.say(format!("Couldn’t read this computer’s GitHub logins: {e}")),
                }
            }
        }
    }

    /// Says `line`. A removal that was refused keeps its line beside any that come after it, so
    /// two refusals, or a refusal and a failed read, are all there to read.
    fn say(&mut self, line: String) {
        match self.error.as_mut() {
            Some(old) if old.starts_with("Couldn’t remove it") => {
                if !old.lines().any(|l| l == line) {
                    old.push('\n');
                    old.push_str(&line);
                }
            }
            _ => self.error = Some(line),
        }
    }

    /// The server refreshes logins and only says that one was refused, not why. So when a login
    /// has ended, ask GitHub once whether the App it came through still exists.
    pub fn check_again<M: Send + 'static>(&mut self, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, client_id: &str) {
        if self.checking.iter().any(|id| id == client_id) || self.app_mut(client_id).is_none() {
            return;
        }
        // The demo never reaches GitHub, as the automatic check doesn't either.
        if self.on_demo {
            self.error = Some("This is the demo computer, so nothing was asked of GitHub.".into());
            return;
        }
        self.checking.push(client_id.to_owned());
        self.error = None;
        let endpoints = Endpoints::from_env();
        let id = client_id.to_owned();
        self.probes.extend(jobs.spawn_cancellable(async move {
            let result = gh::probe(&endpoints, &id).await;
            wrap(Update::Rechecked(id, result))
        }));
    }

    fn probe_apps_of_ended_logins<M: Send + 'static>(&mut self, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        let ids = ended_apps_to_probe(self);
        for client_id in ids {
            self.probed.push(client_id.clone());
            let endpoints = Endpoints::from_env();
            self.probes.extend(jobs.spawn_cancellable(async move {
                let result = gh::probe(&endpoints, &client_id).await;
                wrap(Update::Probed(client_id, result))
            }));
        }
    }

    /// Hands a new login to the computer as an `oauth` secret; a reconnect then removes the one it
    /// replaces. The tokens leave this app here and are not kept.
    pub(super) fn save_login<M: Send + 'static>(&mut self, ax: &mut Ax<M>, signed: Signed) {
        let (env, jobs, wrap) = ax.parts();
        let Signed { project, client_id, tokens, login, mut installs, bot, again } = signed;
        // The login is kept on the computer it was begun for, never on whichever is showing now.
        if env.scope() != Some(&project.scope) {
            self.flow = Flow::Idle;
            self.error = Some("You switched computers before approving, so nothing was connected.".into());
            return;
        }
        let endpoints = Endpoints::from_env();
        if !installs.iter().any(|o| o.eq_ignore_ascii_case(&login.login)) {
            installs.insert(0, login.login.clone());
        }
        let name = if bot { format!("github-bot-{}", login.login) } else { format!("github-{}", login.login) };
        let metadata = json!({"name": name, "type": "oauth", "routes": secret_routes(&installs)});
        let value = secret_value(&tokens, &client_id, &endpoints);
        self.busy = Some(format!("Saving {} on this computer…", login.login));
        let who = login.login.clone();
        // Whether the organisations the login reaches differ from those of the secret it renews.
        // (The login's own account is always among them, so it is left out of the comparison.)
        let own = login.login.to_ascii_lowercase();
        let owners = |list: &[String]| {
            let mut v: Vec<String> = list.iter().map(|o| o.to_ascii_lowercase()).filter(|o| *o != own).collect();
            v.sort();
            v.dedup();
            v
        };
        let installs_changed = again.as_ref().is_some_and(|old| {
            self.accounts.iter().find(|a| a.id == *old).is_some_and(|a| owners(&a.orgs) != owners(&installs))
        });
        jobs.spawn(move || {
            let create = |project: &Project| {
                project
                    .api()
                    .secrets()
                    .create(metadata.clone(), value.clone())
                    .map_err(|e| format!("Couldn’t save the login: {}", e.message()))
            };
            let mut after =
                Aftermath { link: Some((client_id, name)), demo: project.client.is_demo(), ..Aftermath::default() };
            // The old secret goes once the new one is saved. Boxes bound to it need binding again.
            let replace = |after: &mut Aftermath, old: String| {
                after.rebind = true;
                let mut result = create(&project).map(|id| after.secret_id = id);
                after.new_saved = result.is_ok();
                if result.is_ok()
                    && let Err(e) = project.api().secrets().delete(&old)
                {
                    result =
                        Err(format!("The new login is saved, but the old one couldn’t be removed: {}", e.message()));
                }
                result
            };
            let result = match again {
                // A secret's routes can't be changed while renewing it, so a login that now reaches
                // other organisations is saved as a new secret.
                Some(old) if installs_changed => {
                    after.new_routes = true;
                    replace(&mut after, old)
                }
                // Otherwise a reconnect renews the secret it replaces where it is, so every box
                // bound to it keeps its GitHub.
                Some(old) => {
                    match project.api().secrets().rotate(&old, json!({"type": "oauth"}), value.clone()) {
                        Ok(_) => {
                            after.secret_id = Some(old.clone());
                            after.rotated = Some(old);
                            Ok(())
                        }
                        // Only a definite refusal falls back: after an unconfirmed one (a server
                        // error, or no answer) the secret may already hold the new login, and a
                        // second copy would only confuse.
                        Err(e) if is_refusal(e.status()) => replace(&mut after, old),
                        Err(e) => Err(format!(
                            "Couldn’t confirm the login was renewed: {} Try again; the earlier login is unchanged until it is.",
                            e.message()
                        )),
                    }
                }
                None => create(&project).map(|id| after.secret_id = id),
            };
            wrap(Update::Saved { scope: project.scope.clone(), login: who, result, after })
        });
    }
}

/// The statuses by which a server says it will not rotate a secret in place (or doesn't offer it):
/// the answers after which replacing it is the way to renew. A 5xx, or no answer at all, says
/// nothing about whether it happened.
fn is_refusal(status: Option<u16>) -> bool {
    matches!(status, Some(400 | 404 | 405 | 409 | 422))
}

/// The Apps whose logins have ended and that haven't been asked about yet this visit.
pub(super) fn ended_apps_to_probe(a: &Accounts) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for account in a.accounts.iter().filter(|x| x.kind != Kind::Token && x.status == Status::Ended) {
        let Some(app) = a.app_of(account).filter(|app| !app.missing && app.stage == "ready") else { continue };
        if !a.probed.contains(&app.client_id) && !ids.contains(&app.client_id) {
            ids.push(app.client_id.clone());
        }
    }
    ids
}
