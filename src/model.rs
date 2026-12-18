//! Server shapes, decoded leniently: only the fields the app reads are typed, so a newer server's
//! additions never stop a box from being listed (as `Models.swift` decodes them).

use crate::activity::{Activity, ActivityState, Power};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sandbox {
    pub id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub parent_sandbox_id: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub config: Configuration,
    #[serde(default)]
    pub runtime: Runtime,
    #[serde(default)]
    pub meta: Option<Metadata>,
    #[serde(default)]
    pub pool_id: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub discobox_api: Option<bool>,
    /// The box that made this one, when a box did (a person's own client leaves it empty).
    #[serde(default)]
    pub created_by_sandbox_id: Option<String>,
    /// The harness configuration the listing embeds, read for its `name`: only that is kept.
    #[serde(default, deserialize_with = "harness_name_only")]
    pub harness_config: Option<Value>,
    #[serde(default)]
    pub preparation_status: Option<String>,
    #[serde(skip)]
    pub project_program: Option<Program>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Program {
    pub state: String,
    pub kind: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    pub name: Option<String>,
    pub model: Option<String>,
    pub harness_config_id: Option<String>,
    pub source: Option<Value>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Runtime {
    #[serde(default)]
    pub state: String,
    pub runtime_state: Option<String>,
    pub error_message: Option<String>,
    pub error_reason: Option<String>,
    pub last_active_at: Option<String>,
    pub state_reported_at: Option<String>,
    /// When the state last changed: for an archived box, when it was archived.
    pub state_changed_at: Option<String>,
    pub display_state: Option<String>,
    /// The agent's report, with only the parts the app reads ([`AGENT_STATUS_READ`]).
    #[serde(default, deserialize_with = "agent_status_read")]
    pub agent_status: Option<Value>,
    pub resources: Option<Value>,
    pub upgrade: Option<Upgrade>,
}

/// What the app reads of a box's agent report: when it was observed, its sessions (the activity
/// light and message), its sources (the branch) and its ports (services). A real report also
/// carries every process with its command line, skills and more: ~10 KB a box at the median, up
/// to ~65 KB, which every copy and comparison of a computer's list would pay for.
pub const AGENT_STATUS_READ: [&str; 4] = ["observedAt", "sessions", "sources", "ports"];

fn agent_status_read<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Ok(Option::<Value>::deserialize(d)?.map(|v| match v {
        Value::Object(mut m) => {
            m.retain(|k, _| AGENT_STATUS_READ.contains(&k.as_str()));
            Value::Object(m)
        }
        other => other,
    }))
}

fn harness_name_only<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Ok(Option::<Value>::deserialize(d)?.map(|v| match v {
        Value::Object(mut m) => {
            m.retain(|k, _| k == "name");
            Value::Object(m)
        }
        other => other,
    }))
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Upgrade {
    #[serde(default)]
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Metadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub tags: Option<std::collections::BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SandboxList {
    #[serde(default)]
    pub sandboxes: Vec<Sandbox>,
}

/// What a box is doing, as the sidebar and the workspace header say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Running,
    Starting,
    Stopping,
    Stopped,
    Paused,
    Archived,
    Failed,
    Provisioning,
    Unknown,
}

impl Lifecycle {
    pub fn title(self) -> &'static str {
        match self {
            Lifecycle::Running => "Running",
            Lifecycle::Starting => "Starting",
            Lifecycle::Stopping => "Stopping",
            Lifecycle::Stopped => "Stopped",
            Lifecycle::Paused => "Paused",
            Lifecycle::Archived => "Archived",
            Lifecycle::Failed => "Needs attention",
            Lifecycle::Provisioning => "Preparing",
            Lifecycle::Unknown => "Unknown",
        }
    }
}

impl Sandbox {
    /// The box's lifecycle as one value, as discobox-ui reads it: the server's `displayState`
    /// when it reports one; otherwise `state`, refined by `runtimeState` once ready.
    fn raw_lifecycle(&self) -> std::borrow::Cow<'_, str> {
        let r = &self.runtime;
        let raw = match (&r.display_state, r.state.as_str()) {
            (Some(d), _) if !d.is_empty() => d.as_str(),
            (_, "ready") => r.runtime_state.as_deref().unwrap_or(""),
            (_, state) => state,
        };
        if raw.bytes().any(|b| b.is_ascii_uppercase()) { raw.to_ascii_lowercase().into() } else { raw.into() }
    }

    /// A transition in progress, or still pending (`BoxLifecycle.isTransitioning`, `.pending`).
    pub fn is_transitioning(&self) -> bool {
        matches!(
            self.raw_lifecycle().as_ref(),
            "starting"
                | "restarting"
                | "stopping"
                | "archiving"
                | "deleting"
                | "repairing"
                | "pending"
                | "provisioning"
                | "creating"
        )
    }

    pub fn lifecycle(&self) -> Lifecycle {
        match self.raw_lifecycle().as_ref() {
            "running" => Lifecycle::Running,
            "starting" | "restarting" => Lifecycle::Starting,
            "stopping" => Lifecycle::Stopping,
            "stopped" | "exited" | "suspended" => Lifecycle::Stopped,
            "paused" => Lifecycle::Paused,
            "archived" | "archiving" | "deleted" | "deleting" => Lifecycle::Archived,
            "failed" | "error" => Lifecycle::Failed,
            "pending" | "provisioning" | "creating" | "repairing" => Lifecycle::Provisioning,
            _ => Lifecycle::Unknown,
        }
    }

    /// Failed, errored, or carrying an error message: what the Attention filter shows.
    pub fn needs_attention(&self) -> bool {
        self.lifecycle() == Lifecycle::Failed || self.runtime.error_message.as_deref().is_some_and(|m| !m.is_empty())
    }

    /// Created with a repository and not started: the pool is still taking its source.
    pub fn is_awaiting_source(&self) -> bool {
        self.runtime.state == "awaiting_source"
    }

    pub fn is_running(&self) -> bool {
        self.lifecycle() == Lifecycle::Running
    }

    /// Gate operations that can wake the agent on both lifecycle and runtime state.
    ///
    /// The server's project events carry `displayState` always and `runtimeState` only
    /// sometimes, so a box that is running by its `displayState` may have no `runtimeState` at
    /// all. Absent says nothing against it; only a `runtimeState` that is something other than
    /// running does (a box the sidebar calls Running but whose terminal said *stopped*).
    pub fn has_running_runtime(&self) -> bool {
        self.is_running() && self.runtime.runtime_state.as_deref().is_none_or(|state| state == "running")
    }

    /// The same, but only when the record says so itself: a `runtimeState` of `running`. The
    /// guards that read a box fresh before waking it (opening files, attaching, a service's port)
    /// use this one: a box that only an event called running must not pass them and be started
    /// by the attach (cc:F12, cc:t52).
    pub fn runtime_confirmed_running(&self) -> bool {
        self.is_running() && self.runtime.runtime_state.as_deref() == Some("running")
    }

    /// The power state as the server words it (`Models.swift` status).
    pub fn status(&self) -> String {
        let r = &self.runtime;
        if let Some(d) = r.display_state.as_deref().filter(|d| !d.is_empty()) {
            return capitalized(d);
        }
        if r.state != "ready" {
            return capitalized(&r.state.replace('_', " "));
        }
        r.runtime_state.as_deref().map(capitalized).unwrap_or_else(|| "Power unknown".to_string())
    }

    /// Archived for good: not still archiving, which `is_archived` also says. The server refuses to
    /// purge a box until it is.
    pub fn can_purge(&self) -> bool {
        self.is_archived() && !self.is_transitioning() && !self.is_deleted()
    }

    pub fn is_deleted(&self) -> bool {
        self.raw_lifecycle() == "deleted"
    }

    /// When it was archived (unix seconds), if the server said.
    pub fn archived_at(&self) -> Option<i64> {
        let at = self.runtime.state_changed_at.as_deref()?;
        chrono::DateTime::parse_from_rfc3339(at).ok().map(|t| t.timestamp())
    }

    pub fn is_archived(&self) -> bool {
        self.lifecycle() == Lifecycle::Archived
    }

    /// The ungrouped lifecycle used by Swift's indicator and maintenance views.
    fn reported_lifecycle(&self) -> &str {
        self.runtime.display_state.as_deref().unwrap_or_else(|| {
            if self.runtime.state == "ready" {
                self.runtime.runtime_state.as_deref().unwrap_or("")
            } else {
                &self.runtime.state
            }
        })
    }

    pub fn archived_or_deleted(&self) -> bool {
        let lifecycle = self.reported_lifecycle();
        lifecycle.eq_ignore_ascii_case("archived")
            || lifecycle.eq_ignore_ascii_case("deleted")
            || self.runtime.state.eq_ignore_ascii_case("deleted")
    }

    fn maintenance_state(&self) -> &str {
        self.runtime.display_state.as_deref().unwrap_or(&self.runtime.state)
    }

    pub fn running_warning(&self) -> Option<&str> {
        if !self.reported_lifecycle().eq_ignore_ascii_case("running") {
            return None;
        }
        self.runtime.error_message.as_deref().map(str::trim).filter(|message| !message.is_empty())
    }

    pub fn is_repairing(&self) -> bool {
        !self.archived_or_deleted() && self.maintenance_state() == "repairing"
    }

    pub fn needs_repair(&self) -> bool {
        !self.archived_or_deleted() && matches!(self.maintenance_state(), "failed" | "error")
    }

    pub fn upgrade_available(&self) -> bool {
        self.runtime.upgrade.as_ref().is_some_and(|upgrade| upgrade.available)
            && !self.archived_or_deleted()
            && !matches!(
                self.reported_lifecycle().to_ascii_lowercase().as_str(),
                "starting" | "restarting" | "stopping" | "archiving" | "deleting" | "repairing"
            )
    }

    pub fn repair_tooltip(&self) -> Option<String> {
        if self.is_repairing() {
            return Some(
                "Repair in progress. Discobox is rebuilding this task while keeping its workspace data.".into(),
            );
        }
        if !self.needs_repair() {
            return None;
        }
        let instruction = if self.runtime.error_reason.as_deref() == Some("image_unavailable")
            && self.upgrade_available()
        {
            "The pinned image is unavailable. Right-click this task and choose Upgrade… to rebuild on the current harness."
        } else {
            "Right-click this task and choose Repair… to rebuild it while keeping its workspace data."
        };
        let reason = self.runtime.error_message.as_deref().map(str::trim).filter(|message| !message.is_empty());
        Some(["Needs repair.".into(), reason, Some(instruction)].into_iter().flatten().collect::<Vec<_>>().join("\n"))
    }

    pub fn upgrade_tooltip(&self) -> Option<&'static str> {
        self.upgrade_available().then_some(
            "Upgrade available. Right-click this task and choose Upgrade… to update its harness and runtime.",
        )
    }

    pub fn tag(&self, key: &str) -> Option<&str> {
        self.meta.as_ref()?.tags.as_ref()?.get(key).map(String::as_str)
    }

    pub fn description(&self) -> Option<&str> {
        self.meta.as_ref()?.description.as_deref().filter(|d| !d.is_empty())
    }

    /// The repository a box was made from, as `owner/repo`: the source URL; else the pool's
    /// cache key (`remote/github.com/owner/repo`), which names the remote even for a source sent
    /// from a local checkout; else that checkout's folder name; else the `repository` tag.
    pub fn repository(&self) -> Option<String> {
        let source = self.config.source.as_ref();
        let field = |k: &str| source.and_then(|s| s.get(k)).and_then(Value::as_str).filter(|v| !v.is_empty());
        let from_cache = || {
            let rest = field("cacheKey")?.strip_prefix("remote/")?;
            Some(rest.split_once('/').map(|(_, path)| path).unwrap_or(rest).to_string())
        };
        let folder = || {
            let dir = field("localDirectory")?.trim_end_matches(['/', '\\']);
            dir.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).map(str::to_string)
        };
        let raw = field("url")
            .map(str::to_string)
            .or_else(from_cache)
            .or_else(folder)
            .or_else(|| self.tag("repository").filter(|v| !v.is_empty()).map(str::to_string))?;
        let mut value = if let Some((_, after)) = raw.split_once("://") {
            after.split_once('/').map(|(_, path)| path).unwrap_or("").trim_matches('/').to_string()
        } else if raw.starts_with("git@") {
            raw.split_once(':').map(|(_, path)| path.to_string()).unwrap_or(raw)
        } else {
            raw
        };
        if value.ends_with(".git") {
            value.truncate(value.len() - 4);
        }
        (!value.is_empty()).then_some(value)
    }

    /// The primary source's branch as the agent reports it, else the `branch` tag.
    pub fn branch(&self) -> Option<String> {
        let reported = self
            .runtime
            .agent_status
            .as_ref()
            .and_then(|a| a.get("sources"))
            .and_then(Value::as_array)
            .and_then(|srcs| srcs.iter().find(|s| s.get("slug").and_then(Value::as_str) == Some("primary")))
            .and_then(|s| s.get("branch"))
            .and_then(Value::as_str);
        reported.or_else(|| self.tag("branch")).filter(|b| !b.is_empty()).map(str::to_string)
    }

    /// The pool the box is placed on, if the listing reports one (an empty id is none).
    pub fn reported_pool(&self) -> Option<&str> {
        self.pool_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
    }

    /// The name to show: the server's name, else the id, without bidi controls (a name can't
    /// reorder what is drawn around it). Renaming starts from this too.
    pub fn title(&self) -> std::borrow::Cow<'_, str> {
        without_bidi(if self.display_name.is_empty() { &self.id } else { &self.display_name })
    }

    /// Case-insensitive search over the name, id, description, repository and tags.
    /// The harness's name as the listing embeds it, else the model (`Models.swift` harnessName).
    pub fn harness_name(&self) -> Option<String> {
        self.harness_config
            .as_ref()
            .and_then(|c| c.get("name"))
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .map(str::to_string)
            .or_else(|| self.config.model.clone())
    }

    pub fn matches_search(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let hay = self.search_fields();
        q.split_whitespace().all(|term| hay.iter().any(|field| field.contains(term)))
    }

    pub(crate) fn search_fields(&self) -> Vec<String> {
        let mut fields = vec![self.display_name.clone(), self.id.clone()];
        fields.extend(self.repository());
        fields.extend(self.branch());
        fields.extend(self.description().map(str::to_string));
        fields.extend(self.harness_name());
        fields.extend(self.config.model.clone());
        if let Some(tags) = self.meta.as_ref().and_then(|m| m.tags.as_ref()) {
            fields.extend(tags.values().cloned());
        }
        fields.into_iter().map(|field| field.to_lowercase()).collect()
    }
}

/// The sidebar's light: power is the steady signal; attention and failures win over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorState {
    On,
    Off,
    Attention,
    Error,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indicator {
    pub state: IndicatorState,
    pub is_working: bool,
}

impl Indicator {
    pub fn of(b: &Sandbox, activity: &Activity, reachable: bool, power: &Power) -> Self {
        use IndicatorState::*;
        let lifecycle = b.reported_lifecycle();
        let state = if !reachable || !power.current {
            Unavailable
        } else if b.archived_or_deleted() {
            Off
        } else if b.needs_repair() || activity.state == ActivityState::Failed {
            Error
        } else if activity.needs_you() || b.running_warning().is_some() || b.is_repairing() {
            Attention
        } else if lifecycle.eq_ignore_ascii_case("running") {
            On
        } else if lifecycle.eq_ignore_ascii_case("stopped")
            || b.runtime.runtime_state.as_deref().is_some_and(|state| state.eq_ignore_ascii_case("stopped"))
        {
            Off
        } else {
            Unavailable
        };
        Self { state, is_working: state == On && activity.is_working() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(json: &str) -> Sandbox {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_listed_box_keeps_what_the_app_reads_of_its_reports_and_drops_the_bulk() {
        let processes: Vec<_> = (0..20).map(|i| serde_json::json!({"pid": i, "command": "x".repeat(2_000)})).collect();
        let json = serde_json::json!({"id":"b","harnessConfig":{"name":"Claude","spec":{"notes":"x".repeat(11_000)}},
            "runtime":{"state":"ready","runtimeState":"running","agentStatus":{
                "observedAt":"2026-12-18T10:00:00Z",
                "sessions":[{"primary":true,"execStatus":"running","programStatus":{"state":"working","msg":"Testing"}}],
                "sources":[{"slug":"primary","branch":"main"}],
                "ports":[{"port":3000,"protocol":"http"}],
                "resources":{"processes":processes},"autostop":{"idle":false},"installedSkillNames":["a"]},
            "resources":{"storage":{"totalBytes":5}}}});
        let b: Sandbox = serde_json::from_value(json).unwrap();
        assert_eq!(b.harness_name().as_deref(), Some("Claude"));
        assert_eq!(b.branch().as_deref(), Some("main"));
        let status = b.runtime.agent_status.as_ref().unwrap();
        let mut kept: Vec<&str> = status.as_object().unwrap().keys().map(String::as_str).collect();
        kept.sort();
        assert_eq!(kept, ["observedAt", "ports", "sessions", "sources"]);
        assert_eq!(status["sessions"][0]["programStatus"]["msg"], "Testing");
        assert_eq!(b.runtime.resources.as_ref().unwrap()["storage"]["totalBytes"], 5, "box resources are kept");
        assert!(format!("{b:?}").len() < 4_000, "the process list and the harness spec are gone");
        // A box without reports decodes as before.
        let bare = decode(r#"{"id":"c","harnessConfig":null,"runtime":{"agentStatus":null}}"#);
        assert!(bare.harness_config.is_none() && bare.runtime.agent_status.is_none());
    }

    #[test]
    fn a_name_loses_its_bidi_controls_and_keeps_everything_else() {
        let b = decode(r#"{"id":"b","displayName":"Release \u202emanager\u202c of \u2066records\u2069\u200f\u061c"}"#);
        assert_eq!(b.title(), "Release manager of records");
        let plain = decode(r#"{"id":"b","displayName":"Review PR #93 \u2014 caf\u00e9"}"#);
        assert!(matches!(plain.title(), std::borrow::Cow::Borrowed("Review PR #93 \u{2014} caf\u{e9}")));
        assert_eq!(decode(r#"{"id":"\u202eb"}"#).title(), "b", "an id stands in for the name, cleaned too");
    }

    #[test]
    fn unknown_fields_and_missing_optionals_still_list() {
        let b = decode(r#"{"id":"x","runtime":{"state":"ready","runtimeState":"running","future":1},"later":true}"#);
        assert_eq!(b.lifecycle(), Lifecycle::Running);
        assert_eq!(b.title(), "x");
    }

    /// The server's project events always carry `displayState` and only sometimes `runtimeState`;
    /// the demo's listing always carries both, so it never showed a box the sidebar calls Running
    /// whose terminal said it was stopped.
    #[test]
    fn a_box_running_by_its_display_state_alone_has_a_running_runtime() {
        let event = decode(r#"{"id":"x","runtime":{"state":"ready","displayState":"running"}}"#);
        assert!(event.is_running() && event.has_running_runtime());
        let held =
            decode(r#"{"id":"x","runtime":{"state":"ready","displayState":"running","runtimeState":"stopped"}}"#);
        assert!(held.is_running() && !held.has_running_runtime(), "a runtime that says otherwise still counts");
        let stopped = decode(r#"{"id":"x","runtime":{"state":"ready","displayState":"stopped"}}"#);
        assert!(!stopped.has_running_runtime());
        assert!(!event.runtime_confirmed_running(), "the fresh-read guards want the runtime to say so");
        let said =
            decode(r#"{"id":"x","runtime":{"state":"ready","displayState":"running","runtimeState":"running"}}"#);
        assert!(said.runtime_confirmed_running());
    }

    fn indicator_for(b: &Sandbox, approvals: usize, reachable: bool, now: f64) -> Indicator {
        let activity = Activity::of(b, approvals, reachable, now);
        Indicator::of(b, &activity, reachable, &Power::of(b, reachable, now))
    }

    #[test]
    fn running_lights_stay_on_and_only_working_animates() {
        for state in [Some("working"), Some("idle"), Some("done"), Some("future-state"), None] {
            let b = decode(
                &serde_json::json!({
                    "id": "box",
                    "runtime": {"state":"ready","runtimeState":"running","agentStatus":{"sessions":[
                        {"primary":true,"execStatus":"running","programStatus":{"state":state}}
                    ]}}
                })
                .to_string(),
            );
            assert_eq!(
                indicator_for(&b, 0, true, 0.0),
                Indicator { state: IndicatorState::On, is_working: state == Some("working") },
            );
            assert_eq!(indicator_for(&b, 2, true, 0.0).state, IndicatorState::Attention);
        }
    }

    #[test]
    fn indicator_precedence_matches_swift() {
        use IndicatorState::*;
        for (runtime, approvals, reachable, expected) in [
            (r#"{"state":"ready","runtimeState":"running","errorMessage":"warning"}"#, 0, true, Attention),
            (r#"{"state":"failed","displayState":"repairing"}"#, 0, true, Attention),
            (r#"{"state":"failed","runtimeState":"running"}"#, 2, true, Error),
            (r#"{"state":"failed","runtimeState":"running"}"#, 2, false, Unavailable),
            (r#"{"state":"ready","runtimeState":"stopped"}"#, 0, true, Off),
            (r#"{"state":"ready","runtimeState":"stopped","displayState":"starting"}"#, 0, true, Off),
            (r#"{"state":"archived","stateReportedAt":"stale"}"#, 2, true, Off),
            (r#"{"state":"deleted","displayState":"running","stateReportedAt":"stale"}"#, 2, true, Off),
            (r#"{"state":"archiving"}"#, 0, true, Unavailable),
            (r#"{"state":"deleting"}"#, 0, true, Unavailable),
            (r#"{"state":"pending","displayState":"starting"}"#, 0, true, Unavailable),
            (r#"{"state":"ready","runtimeState":"paused"}"#, 0, true, Unavailable),
            (
                r#"{"state":"ready","runtimeState":"running","stateReportedAt":"1970-01-01T00:00:00Z"}"#,
                2,
                true,
                Unavailable,
            ),
        ] {
            let b = decode(&format!(r#"{{"id":"box","runtime":{runtime}}}"#));
            assert_eq!(
                indicator_for(&b, approvals, reachable, 121.0),
                Indicator { state: expected, is_working: false },
                "{runtime}",
            );
        }
        for (state, kind, expected) in [
            ("blocked", "permission", Attention),
            ("blocked", "question", Attention),
            ("blocked", "auth", Attention),
            ("blocked", "other", Attention),
            ("error", "", Error),
        ] {
            let b = decode(
                &serde_json::json!({
                    "id": "box",
                    "runtime": {"state":"ready","runtimeState":"running","agentStatus":{"sessions":[
                        {"primary":true,"execStatus":"running","programStatus":{"state":state,"kind":kind}}
                    ]}}
                })
                .to_string(),
            );
            assert_eq!(indicator_for(&b, 0, true, 0.0), Indicator { state: expected, is_working: false });
        }
    }

    #[test]
    fn maintenance_uses_the_reported_state_and_swift_help() {
        let b = decode(
            r#"{"id":"box","runtime":{"state":"failed","displayState":"repairing","errorMessage":"Old failure","upgrade":{"available":true}}}"#,
        );
        assert!(!b.needs_repair() && !b.upgrade_available());
        assert_eq!(
            b.repair_tooltip().as_deref(),
            Some("Repair in progress. Discobox is rebuilding this task while keeping its workspace data."),
        );
        let b = decode(
            r#"{"id":"box","runtime":{"state":"failed","errorReason":"image_unavailable","errorMessage":" Pinned image was removed. ","upgrade":{"available":true}}}"#,
        );
        assert_eq!(
            b.repair_tooltip().as_deref(),
            Some(
                "Needs repair.\nPinned image was removed.\nThe pinned image is unavailable. Right-click this task and choose Upgrade… to rebuild on the current harness."
            ),
        );
        assert_eq!(
            b.upgrade_tooltip(),
            Some("Upgrade available. Right-click this task and choose Upgrade… to update its harness and runtime."),
        );
        let b = decode(
            r#"{"id":"box","runtime":{"state":"failed","displayState":"running","errorMessage":" Optional background setup failed "}}"#,
        );
        assert!(!b.needs_repair());
        assert_eq!(b.running_warning(), Some("Optional background setup failed"));
    }

    #[test]
    fn search_reads_tags_and_description() {
        let b = decode(
            r#"{"id":"x","displayName":"Native","meta":{"description":"Desktop","tags":{"repository":"discobox-ui"}}}"#,
        );
        assert!(b.matches_search("DISCOBOX-ui"));
        assert!(b.matches_search("desk"));
        assert!(!b.matches_search("nothing"));
    }

    #[test]
    fn harness_name_prefers_the_embedded_config_then_the_model() {
        let named = decode(
            r#"{"id":"x","config":{"model":"sonnet","harnessConfigId":"h1"},"harnessConfig":{"id":"h1","name":"Claude Code"}}"#,
        );
        assert_eq!(named.harness_name().as_deref(), Some("Claude Code"));
        assert!(named.matches_search("claude code"));
        let model = decode(r#"{"id":"x","config":{"model":"sonnet","harnessConfigId":"h1"}}"#);
        assert_eq!(model.harness_name().as_deref(), Some("sonnet"));
        assert_eq!(decode(r#"{"id":"x"}"#).harness_name(), None);
    }
}

#[cfg(test)]
mod server_shape {
    use super::*;

    /// The fields a real server listing carries, trimmed: power in `runtime`, the branch in the
    /// agent's status, and a source sent from a local checkout (no URL, a pool cache key).
    #[test]
    fn reads_a_server_listing() {
        let list: SandboxList = serde_json::from_value(serde_json::json!({"sandboxes": [{
            "id": "sbx_1", "projectId": "default", "displayName": "billing feature",
            "config": {"name": "joyful_mcclintock", "source": {"kind": "git", "url": null,
                "cacheKey": "remote/github.com/acme/stats", "localDirectory": "/home/me/src/stats"}},
            "runtime": {"state": "ready", "runtimeState": "running", "displayState": "running",
                "agentStatus": {"sources": [{"slug": "primary", "branch": "billing"}]}},
            "meta": {"tags": {}}, "unknownField": true
        }]}))
        .unwrap();
        let b = &list.sandboxes[0];
        assert_eq!(b.lifecycle(), Lifecycle::Running);
        assert_eq!(b.repository().as_deref(), Some("acme/stats"));
        assert_eq!(b.branch().as_deref(), Some("billing"));
        assert!(b.matches_search("stats billing"));
        assert!(!b.matches_search("stats nope"));
    }
}

/// A process in a box: the agent's terminal, a shell, a service or a tool session.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Exec {
    pub id: String,
    pub status: String,
    pub command: Vec<String>,
    pub startup_command: Vec<String>,
    pub workdir: Option<String>,
    pub tty: bool,
    pub primary: bool,
    pub harness_id: Option<String>,
    pub current_harness_id: Option<String>,
    pub metadata: std::collections::BTreeMap<String, String>,
    /// Set when the server answered from the box's last report because the box isn't running.
    pub observed_at: Option<String>,
}

impl Exec {
    pub fn is_harness(&self) -> bool {
        self.primary
            || self.harness_id.as_deref().is_some_and(|h| !h.is_empty())
            || self.current_harness_id.as_deref().is_some_and(|h| !h.is_empty())
    }

    /// A shell the person opened: a terminal that is neither the agent, a tool, nor a service.
    pub fn is_shell(&self) -> bool {
        self.tty
            && !self.is_harness()
            && !self.metadata.contains_key("tool")
            && !self.metadata.contains_key("serviceId")
            && !self.metadata.contains_key("monitorName")
    }

    pub fn is_running(&self) -> bool {
        self.status == "running" && self.observed_at.is_none()
    }

    /// The tab's title, as discobox-ui names terminals.
    pub fn title(&self) -> String {
        if self.is_harness() {
            return "Agent".into();
        }
        if self.metadata.get("tool").map(String::as_str) == Some("ai.discobox.diff") {
            return "Changes".into();
        }
        let cmd = self.startup_command.first().or(self.command.first()).cloned().unwrap_or_else(|| "Shell".into());
        cmd.rsplit('/').next().unwrap_or(&cmd).to_string()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExecList {
    pub execs: Vec<Exec>,
    pub observed_at: Option<String>,
}

/// A terminal's screen as text: what `/screen` answers. Reading it never attaches, resizes,
/// counts as activity, or starts a box.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Screen {
    pub rows: usize,
    pub cols: usize,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub cursor_visible: bool,
    pub title: Option<String>,
    pub alt_screen: bool,
    pub lines: Vec<String>,
    pub scrollback: Vec<String>,
    pub exited: bool,
    pub observed_at: Option<String>,
}

/// Each word with its first letter upper-case and the rest lower-case (`String.capitalized`).
pub fn capitalized(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Bidi controls: embeddings and overrides (U+202A–U+202E), isolates (U+2066–U+2069), the
/// left-to-right and right-to-left marks (U+200E, U+200F) and the Arabic letter mark (U+061C).
pub fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// `text` without bidi controls; borrowed when it has none.
pub fn without_bidi(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().any(is_bidi_control) {
        std::borrow::Cow::Owned(text.chars().filter(|c| !is_bidi_control(*c)).collect())
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}
