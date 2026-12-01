//! Server shapes, decoded leniently: only the fields the app reads are typed, so a newer server's
//! additions never stop a box from being listed (as `Models.swift` decodes them).

use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, PartialEq)]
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
    pub display_state: Option<String>,
    pub agent_status: Option<Value>,
    pub resources: Option<Value>,
    pub upgrade: Option<Upgrade>,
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
    pub fn lifecycle(&self) -> Lifecycle {
        let r = &self.runtime;
        if r.state == "archived" || r.display_state.as_deref() == Some("archived") {
            return Lifecycle::Archived;
        }
        if r.state == "failed" || r.state == "error" {
            return Lifecycle::Failed;
        }
        if r.state == "provisioning" || r.state == "pending" {
            return Lifecycle::Provisioning;
        }
        match r.runtime_state.as_deref().or(r.display_state.as_deref()) {
            Some("running") => Lifecycle::Running,
            Some("starting") => Lifecycle::Starting,
            Some("stopping") => Lifecycle::Stopping,
            Some("stopped") | Some("exited") => Lifecycle::Stopped,
            Some("paused") => Lifecycle::Paused,
            _ => Lifecycle::Unknown,
        }
    }

    pub fn is_running(&self) -> bool {
        self.lifecycle() == Lifecycle::Running
    }

    pub fn is_archived(&self) -> bool {
        self.lifecycle() == Lifecycle::Archived
    }

    pub fn needs_repair(&self) -> bool {
        self.lifecycle() == Lifecycle::Failed
    }

    pub fn tag(&self, key: &str) -> Option<&str> {
        self.meta.as_ref()?.tags.as_ref()?.get(key).map(String::as_str)
    }

    pub fn description(&self) -> Option<&str> {
        self.meta.as_ref()?.description.as_deref().filter(|d| !d.is_empty())
    }

    /// The repository a box was made from: its `repository` tag, else its config name.
    pub fn repository(&self) -> Option<&str> {
        self.tag("repository").or(self.config.name.as_deref())
    }

    pub fn title(&self) -> &str {
        if self.display_name.is_empty() { &self.id } else { &self.display_name }
    }

    /// Case-insensitive search over the name, id, description, repository and tags.
    pub fn matches_search(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let mut hay = vec![self.display_name.as_str(), self.id.as_str()];
        hay.extend(self.description());
        hay.extend(self.config.name.as_deref());
        if let Some(tags) = self.meta.as_ref().and_then(|m| m.tags.as_ref()) {
            hay.extend(tags.values().map(String::as_str));
        }
        hay.iter().any(|h| h.to_lowercase().contains(&q))
    }
}

/// The sidebar's light: power is the steady signal; attention and failures win over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indicator {
    On,
    Off,
    Attention,
    Error,
    Unavailable,
}

impl Indicator {
    pub fn of(box_: &Sandbox, reachable: bool) -> Indicator {
        if !reachable {
            return Indicator::Unavailable;
        }
        match box_.lifecycle() {
            Lifecycle::Archived => Indicator::Off,
            Lifecycle::Failed => Indicator::Error,
            Lifecycle::Running => Indicator::On,
            Lifecycle::Stopped | Lifecycle::Paused => Indicator::Off,
            Lifecycle::Starting | Lifecycle::Stopping | Lifecycle::Provisioning => Indicator::Attention,
            Lifecycle::Unknown => Indicator::Unavailable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(json: &str) -> Sandbox {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn unknown_fields_and_missing_optionals_still_list() {
        let b = decode(r#"{"id":"x","runtime":{"state":"ready","runtimeState":"running","future":1},"later":true}"#);
        assert_eq!(b.lifecycle(), Lifecycle::Running);
        assert_eq!(b.title(), "x");
    }

    #[test]
    fn failure_outranks_power() {
        let b = decode(r#"{"id":"x","runtime":{"state":"failed","runtimeState":"running"}}"#);
        assert_eq!(Indicator::of(&b, true), Indicator::Error);
        assert_eq!(Indicator::of(&b, false), Indicator::Unavailable);
    }

    #[test]
    fn search_reads_tags_and_description() {
        let b = decode(r#"{"id":"x","displayName":"Native","meta":{"description":"Desktop","tags":{"repository":"discobox-ui"}}}"#);
        assert!(b.matches_search("DISCOBOX-ui"));
        assert!(b.matches_search("desk"));
        assert!(!b.matches_search("nothing"));
    }
}
