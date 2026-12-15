//! What the computers say about their harnesses: the configurations each lists, which is the
//! project's default, and whether each is signed in (read from its details while a page that
//! shows it is open). The Harnesses page, Home, onboarding and the sidebar all read this.

use super::Harness;
use crate::app::Msg;
use crate::client::{Operation, Request, Result, decode};
use crate::cx::{Cx, View};
use crate::features::harness::HarnessMsg;
use crate::features::shell::Page;
use serde::Deserialize;

/// How often a computer's harness configurations are read again.
const HARNESS_SECONDS: f64 = 30.0;
/// A sign-in that may not list harnesses isn't let in a few seconds later.
const REFUSED_SECONDS: f64 = 300.0;

/// One harness configuration, as `…/harness-configs` lists it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HarnessConfig {
    pub id: String,
    pub name: String,
    /// `false`: listed but not set up. Absent: sign-in happens inside a box.
    #[serde(default)]
    pub configured: Option<bool>,
    /// The environment variables the harness declares it takes (`HarnessConfig.secrets`).
    #[serde(default)]
    pub secrets: Option<Vec<DeclaredSecret>>,
    /// The sign-ins the harness saves back (`HarnessConfig.saveBack.providers`).
    #[serde(default)]
    pub save_back: Option<SaveBack>,
}

/// `HarnessConfigSecret`: a variable the harness expects.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct DeclaredSecret {
    #[serde(default)]
    pub name: String,
}

/// `HarnessConfigSaveBack`, as far as sign-in goes.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SaveBack {
    #[serde(default)]
    pub providers: Option<Vec<serde_json::Value>>,
}

impl HarnessConfig {
    /// The harness declares a credential: a secret it expects, or a sign-in it saves back.
    pub fn declares_credential(&self) -> bool {
        self.secrets.as_ref().is_some_and(|s| !s.is_empty())
            || self.save_back.as_ref().and_then(|b| b.providers.as_ref()).is_some_and(|p| !p.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DefaultProject {
    default_harness_config_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HarnessList {
    harness_configs: Option<Vec<HarnessConfig>>,
}

/// What the server says about how a harness is signed in. Nothing here is guessed from "a config
/// exists": a login is a saved `oauth` secret bound to the harness, a credential is any other
/// bound secret, and a harness with no sign-in of its own says so.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Login {
    /// A login saved from a box's sign-in (an `oauth` secret bound to the harness) that there is
    /// evidence for: its access token hasn't expired, or the last check ran on it. A saved secret
    /// alone is not a sign-in.
    Saved,
    /// A saved login whose access token has expired, with nothing to say it still works.
    Expired,
    /// A saved login the server's own records say it was refused with (a refresh that failed, a
    /// request it rejected).
    Refused,
    /// Bound to a secret that isn't a login: an API key or token.
    Credential,
    /// A harness that has no sign-in (a shell, or one that needs no account).
    NotNeeded,
    /// Read, and nothing is bound.
    NotSignedIn,
    /// Not read yet, or the server wouldn't say.
    Unknown,
}

impl Login {
    /// Signing in (again) is what this harness needs.
    pub fn needs_sign_in(self) -> bool {
        matches!(self, Login::NotSignedIn | Login::Expired | Login::Refused)
    }

    /// A saved login is there to sign out of, whether or not it still works.
    pub fn has_saved_login(self) -> bool {
        matches!(self, Login::Saved | Login::Expired | Login::Refused)
    }

    /// The button's words: a first sign-in, or one again.
    pub fn again(self) -> bool {
        matches!(self, Login::Expired | Login::Refused)
    }

    /// The words on a harness card.
    pub fn title(self) -> &'static str {
        match self {
            Login::Saved => "Signed in (saved login)",
            Login::Expired => "Saved login \u{b7} expired",
            Login::Refused => "Sign-in refused",
            Login::Credential => "Uses a credential",
            Login::NotNeeded => "No sign-in needed",
            Login::NotSignedIn => "Not signed in",
            Login::Unknown => "Sign-in unknown",
        }
    }
}

/// A harness needs no sign-in only when its config declares no credential at all (no `secrets`, no
/// `saveBack.providers`): Shell. A name proves nothing: OpenCode, GitHub Copilot, omp and pi all
/// take a key or a login.
pub fn needs_no_sign_in(config: &HarnessConfig) -> bool {
    !config.declares_credential()
}

/// When an `oauth` secret's access token goes stale, in seconds since the epoch. The spec's
/// `Secret.oauth.accessTokenExpiresAt` is an int64 in unix milliseconds, absent when unknown.
fn token_expiry(secret: &serde_json::Value) -> Option<f64> {
    let ms = secret["oauth"]["accessTokenExpiresAt"].as_i64().filter(|ms| *ms > 0)?;
    Some(ms as f64 / 1000.0)
}

/// Reads what a harness's details say. A saved-login secret existing is not being signed in, so
/// this looks for evidence, in this order:
///
/// 1. the server's rejection records for the secret (`list-secret-rejections`): refused;
/// 2. the secret's `oauth` metadata: an access token that hasn't expired is a sign-in, one that has
///    is an expired saved login unless it is `refreshable`, and a secret that says nothing is unknown.
///
/// The last check's result is weighed by the caller, who has it.
pub fn login_of(details: &serde_json::Value, now: f64) -> Login {
    let Some(bound) = details["bindings"].as_array() else { return Login::Unknown };
    let secrets = details["secrets"].as_array().cloned().unwrap_or_default();
    let secret = |binding: &serde_json::Value| -> Option<serde_json::Value> {
        let id = binding["secretId"].as_str()?;
        secrets.iter().find(|s| s["id"].as_str() == Some(id)).cloned()
    };
    // `SecretRejection`: live state, "a credential an upstream refused that this control plane
    // cannot renew", cleared when the credential is replaced or works again. Any record for the
    // secret (`unrefreshable`, `refresh-failed`, `rejected-after-refresh`) means a person has to
    // sign in again.
    let rejected = |id: &str| -> bool {
        let records = details["rejections"].as_array().cloned().unwrap_or_default();
        records.iter().any(|r| r["secretId"].as_str() == Some(id))
    };
    let used: Vec<_> = bound.iter().filter(|b| b["use"].as_bool() != Some(false)).collect();
    if used.is_empty() {
        return Login::NotSignedIn;
    }
    let found: Vec<serde_json::Value> = used.iter().filter_map(|b| secret(b)).collect();
    if found.iter().any(|s| s["id"].as_str().is_some_and(rejected)) {
        return Login::Refused;
    }
    let Some(login) = found.iter().find(|s| s["type"].as_str() == Some("oauth")) else {
        return if found.is_empty() { Login::Unknown } else { Login::Credential };
    };
    match token_expiry(login) {
        Some(at) if at > now => Login::Saved,
        // An access token that has gone stale renews itself when the secret is `refreshable`, so the
        // expiry says nothing against it; nothing says it worked either.
        Some(_) if login["oauth"]["refreshable"].as_bool() == Some(true) => Login::Unknown,
        Some(_) => Login::Expired,
        None => Login::Unknown,
    }
}

/// What a harness's details held, for the diagnostics log: secret names and kinds, whether each
/// is bound, its expiry, the server's rejection reasons. Never a value.
fn details_summary(details: &serde_json::Value, now: f64) -> String {
    let secrets = details["secrets"].as_array().cloned().unwrap_or_default();
    let name_of = |id: &str| {
        secrets.iter().find(|s| s["id"].as_str() == Some(id)).and_then(|s| s["name"].as_str()).unwrap_or(id).to_owned()
    };
    let bindings: Vec<String> = details["bindings"]
        .as_array()
        .map(|b| {
            b.iter()
                .map(|b| {
                    format!(
                        "{}(use={})",
                        name_of(b["secretId"].as_str().unwrap_or("?")),
                        b["use"].as_bool().map_or("-".to_owned(), |u| u.to_string())
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let kinds: Vec<String> = secrets
        .iter()
        .map(|s| {
            let expiry = token_expiry(s)
                .map(|at| format!(" expires_in={}s refreshable={}", at - now, s["oauth"]["refreshable"]))
                .unwrap_or_default();
            format!("{}:{}{expiry}", s["name"].as_str().unwrap_or("?"), s["type"].as_str().unwrap_or("?"))
        })
        .collect();
    let rejections: Vec<String> = details["rejections"]
        .as_array()
        .map(|r| {
            r.iter()
                .map(|r| {
                    format!(
                        "{}:{}",
                        name_of(r["secretId"].as_str().unwrap_or("?")),
                        r["reason"].as_str().unwrap_or("?")
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    format!(
        "bindings_present={} bindings=[{}] secrets=[{}] rejections=[{}]",
        details["bindings"].is_array(),
        bindings.join(", "),
        kinds.join(", "),
        rejections.join(", ")
    )
}

/// A harness's sign-in as last read.
#[derive(Default)]
pub struct LoginRead {
    login: Option<Login>,
    reading: bool,
    next: f64,
}

pub struct LoginReply {
    host: String,
    generation: u64,
    id: String,
    result: Result<Login>,
}

/// One computer's harness configurations, read for the sidebar's Harnesses icon.
#[derive(Default)]
pub struct Harnesses {
    /// Each harness's sign-in, read from its details while a page that shows it is open.
    logins: std::collections::HashMap<String, LoginRead>,
    generation: u64,
    reading: bool,
    next: f64,
    /// None until the first read lands.
    configs: Option<Vec<HarnessConfig>>,
    /// The project's default harness, as the server last said.
    default: Option<String>,
    error: Option<String>,
    /// A *Make default* in flight, for this harness.
    making_default: Option<String>,
    /// The last *Make default* failure.
    default_error: Option<String>,
}

pub struct Reply {
    pub(super) host: String,
    pub(super) generation: u64,
    pub(super) result: Result<(Vec<HarnessConfig>, Option<String>)>,
}

/// *Make default*'s answer.
pub struct DefaultReply {
    host: String,
    generation: u64,
    harness: String,
    result: Result<Option<String>>,
}

/// Where harnesses stand (DESIGN, "Harness first"). Slice 1 knows the first two; `pending` and
/// `refused` come with the harness check (slice 5) and the server's refused listing (slice 11).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Health {
    /// The first read hasn't landed.
    Loading,
    /// No harness is set up.
    None,
    /// Some harness is set up.
    Ready,
    /// The computer refused the read (this sign-in may not list harnesses): neither set up nor not.
    Unreadable,
}

impl Harnesses {
    /// The configurations the computer listed; `None` until the first read lands.
    pub fn configs(&self) -> &Option<Vec<HarnessConfig>> {
        &self.configs
    }

    /// The project's default harness, as the server last said.
    pub fn default(&self) -> &Option<String> {
        &self.default
    }

    /// Why the last read failed.
    pub fn error(&self) -> &Option<String> {
        &self.error
    }

    /// The harness a *Make default* is in flight for.
    pub fn making_default(&self) -> &Option<String> {
        &self.making_default
    }

    /// The last *Make default* failure.
    pub fn default_error(&self) -> &Option<String> {
        &self.default_error
    }

    /// A harness's sign-in, as last read.
    pub fn login(&self, harness: &str) -> Option<Login> {
        self.logins.get(harness).and_then(|r| r.login)
    }
}

impl Harness {
    /// One computer's harnesses, as last read.
    pub fn configs(&self, host: &str) -> Option<&Harnesses> {
        self.harnesses.get(host)
    }

    /// A computer whose harnesses haven't been read (tests).
    #[cfg(test)]
    pub(crate) fn forget_configs(&mut self, host: &str) {
        self.harnesses.remove(host);
    }

    /// Sets what a computer lists, for a test or a scene, and keeps it from being read again.
    pub fn set_configs(&mut self, host: &str, configs: Vec<HarnessConfig>) {
        if let Some(h) = self.harnesses.get_mut(host) {
            h.configs = Some(configs);
            h.next = f64::INFINITY;
        }
    }

    /// Where harnesses stand across the computers in scope that have listed their boxes.
    pub fn health(&self, v: &View) -> Health {
        let mut seen = false;
        for h in v.scoped_hosts().filter(|h| h.connection.is_connected()) {
            if let Some(configs) = self.configs(&h.id).and_then(|c| c.configs.as_ref()) {
                seen = true;
                if configs.iter().any(|c| c.configured != Some(false)) {
                    return Health::Ready;
                }
            }
        }
        if seen {
            return Health::None;
        }
        let refused = v
            .scoped_hosts()
            .filter(|h| h.connection.is_connected())
            .any(|h| self.configs(&h.id).is_some_and(|c| c.configs.is_none() && c.error.is_some()));
        if refused { Health::Unreadable } else { Health::Loading }
    }

    /// *Make default* on a harness card.
    pub fn make_default(&mut self, cx: &mut Cx, host: &str, harness: &str) {
        let Some(h) = cx.host(host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let Some(state) = self.harnesses.get_mut(host) else { return };
        let offered =
            state.configs.as_ref().is_some_and(|c| c.iter().any(|c| c.id == harness && c.configured != Some(false)));
        if !offered || state.making_default.is_some() || state.default.as_deref() == Some(harness) {
            return;
        }
        state.making_default = Some(harness.to_owned());
        state.default_error = None;
        let (host, harness) = (host.to_owned(), harness.to_owned());
        cx.spawn(move || {
            let mut request = Request::new(Operation::SetDefaultHarness).project(&project);
            request.harness_id = Some(harness.clone());
            let result = client
                .perform(&request)
                .and_then(|body| decode::<DefaultProject>(Operation::SetDefaultHarness, &body))
                .map(|p| p.default_harness_config_id);
            Msg::from(HarnessMsg::Default(DefaultReply { host, generation, harness, result }))
        });
    }

    pub(super) fn apply_default(&mut self, reply: DefaultReply) {
        let Some(state) = self.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        state.making_default = None;
        match reply.result {
            Ok(default) if default.as_deref() == Some(&reply.harness) => state.default = default,
            Ok(_) => state.default_error = Some("The server did not confirm the default harness. Try again.".into()),
            Err(error) => state.default_error = Some(error.message),
        }
    }

    /// Forgets the computers that have gone, reads the others' harnesses, and reads the sign-ins a
    /// page that shows them needs. Whether anything the person sees changed.
    pub fn tick_configs(&mut self, cx: &mut Cx) -> bool {
        let now = cx.now;
        let manual = cx.prefs().discobox_refresh_policy.manual;
        let mut changed = false;
        let live: Vec<String> =
            cx.hosts().iter().filter(|h| h.connection.is_connected()).map(|h| h.id.clone()).collect();
        let before = self.harnesses.len();
        let hosts = cx.hosts();
        self.harnesses.retain(|id, state| {
            hosts.iter().any(|h| h.id == *id && h.connection.is_connected() && h.generation == state.generation)
        });
        changed |= before != self.harnesses.len();
        for id in live {
            let Some(host) = cx.host(&id) else { continue };
            let Some(project) = host.project_id.clone() else { continue };
            let state = self.harnesses.entry(id.clone()).or_insert_with(|| Harnesses {
                generation: host.generation,
                next: now,
                ..Default::default()
            });
            if state.reading || state.next > now || (manual && state.configs.is_some()) {
                continue;
            }
            state.reading = true;
            let (client, generation) = (host.client.clone(), host.generation);
            cx.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Harnesses).project(&project))
                    .and_then(|body| decode::<HarnessList>(Operation::Harnesses, &body))
                    .map(|list| list.harness_configs.unwrap_or_default())
                    .map(|configs| {
                        // The default is a second read; without it the page just names none.
                        let default = client
                            .perform(&Request::new(Operation::DefaultProject))
                            .and_then(|body| decode::<DefaultProject>(Operation::DefaultProject, &body))
                            .ok()
                            .and_then(|p| p.default_harness_config_id);
                        (configs, default)
                    });
                Msg::from(HarnessMsg::Configs(Reply { host: id, generation, result }))
            });
        }
        changed |= self.tick_logins(cx);
        changed
    }

    fn tick_logins(&mut self, cx: &mut Cx) -> bool {
        let now = cx.now;
        if !matches!(cx.view().page(), Page::Harnesses(_) | Page::Home | Page::Onboarding(_)) {
            return false;
        }
        let mut jobs = Vec::new();
        for h in cx.hosts().iter().filter(|h| h.connection.is_connected()) {
            let (Some(project), Some(state)) = (h.project_id.clone(), self.harnesses.get(&h.id)) else {
                continue;
            };
            for c in state.configs.iter().flatten() {
                if c.configured == Some(false) || needs_no_sign_in(c) {
                    continue;
                }
                let read = state.logins.get(&c.id);
                if read.is_some_and(|r| r.reading || r.next > now) {
                    continue;
                }
                jobs.push((h.id.clone(), h.generation, h.client.clone(), project.clone(), c.id.clone()));
            }
        }
        let changed = !jobs.is_empty();
        for (host, generation, client, project, id) in jobs {
            let read = self.harnesses.get_mut(&host).unwrap().logins.entry(id.clone()).or_default();
            read.reading = true;
            let mut request = Request::new(Operation::HarnessDetails).project(&project);
            request.harness_id = Some(id.clone());
            cx.spawn(move || {
                let result = client
                    .perform(&request)
                    .and_then(|body| decode::<serde_json::Value>(Operation::HarnessDetails, &body))
                    .map(|details| {
                        let now = crate::usage::unix_now() as f64;
                        let login = login_of(&details, now);
                        crate::diag::log(
                            "signin",
                            format!("read {id}: {} -> {}", details_summary(&details, now), login.title()),
                        );
                        login
                    });
                if let Err(e) = &result {
                    crate::diag::log("signin", format!("read {id} failed: {}", e.message));
                }
                Msg::from(HarnessMsg::Login(Box::new(LoginReply { host, generation, id, result })))
            });
        }
        changed
    }

    /// Reads a harness's configuration and login again, now.
    pub fn reread(&mut self, host: &str, harness: &str) {
        if let Some(state) = self.harnesses.get_mut(host) {
            state.next = 0.0;
            if let Some(read) = state.logins.get_mut(harness) {
                read.next = 0.0;
                read.login = None;
            }
        }
    }

    pub(super) fn apply_login(&mut self, reply: LoginReply, now: f64) {
        let Some(state) = self.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        let read = state.logins.entry(reply.id).or_default();
        read.reading = false;
        match reply.result {
            Ok(login) => {
                read.login = Some(login);
                read.next = now + 2.0 * HARNESS_SECONDS;
            }
            // Refused, or unreadable: say Unknown and don't ask again for a while.
            Err(e) => {
                read.login = Some(Login::Unknown);
                let refused =
                    e.kind == crate::client::ErrorKind::Unauthorized || matches!(e.http_status, Some(401 | 403));
                read.next = now + if refused { REFUSED_SECONDS } else { 2.0 * HARNESS_SECONDS };
            }
        }
    }

    pub(super) fn apply_configs(&mut self, reply: Reply, now: f64) {
        let Some(state) = self.harnesses.get_mut(&reply.host).filter(|s| s.generation == reply.generation) else {
            return;
        };
        state.reading = false;
        state.next = now + HARNESS_SECONDS;
        match reply.result {
            Ok((configs, default)) => {
                state.configs = Some(configs);
                // A *Make default* in flight owns the answer until it lands.
                if state.making_default.is_none() {
                    state.default = default;
                }
                state.error = None;
            }
            Err(error) => {
                if error.kind == crate::client::ErrorKind::Unauthorized || matches!(error.http_status, Some(401 | 403))
                {
                    state.next = now + REFUSED_SECONDS;
                }
                state.error = Some(error.message);
            }
        }
    }

    /// When the next read is due.
    pub fn configs_wake(&self) -> Option<f64> {
        self.harnesses.values().filter(|h| !h.reading).map(|h| h.next).reduce(f64::min)
    }

    /// Whether a harness is signed in, with the evidence: what its details said, and a check that
    /// ran and got an answer.
    pub fn login(&self, host: &str, config: &HarnessConfig) -> Login {
        let login = self.login_decided(host, config);
        let declared: Vec<&str> = config.secrets.iter().flatten().map(|s| s.name.as_str()).collect();
        let read = self.harnesses.get(host).and_then(|h| h.logins.get(&config.id)).and_then(|r| r.login);
        let checked = self.check(host, &config.id).map(|c| format!("{:?}", c.outcome()));
        crate::diag::log_changed(
            &format!("signin.{host}.{}", config.id),
            "signin",
            format!(
                "{} ({}): declared_secrets={declared:?} declares_credential={} read={:?} last_check={:?} -> {}",
                config.id,
                config.name,
                config.declares_credential(),
                read.map(Login::title),
                checked,
                login.title()
            ),
        );
        login
    }

    fn login_decided(&self, host: &str, config: &HarnessConfig) -> Login {
        if needs_no_sign_in(config) {
            return Login::NotNeeded;
        }
        let read = self
            .harnesses
            .get(host)
            .and_then(|h| h.logins.get(&config.id))
            .and_then(|r| r.login)
            .unwrap_or(Login::Unknown);
        // A check that started the harness and got its answer is evidence it is signed in, for a
        // saved login that is expired or says nothing. A refusal the server recorded stands.
        let checked =
            self.check(host, &config.id).is_some_and(|c| c.outcome() == crate::features::harness::Outcome::Passed);
        if checked && matches!(read, Login::Expired | Login::Unknown) { Login::Saved } else { read }
    }
}
