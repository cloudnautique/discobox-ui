//! The box actions a person can ask for, and when each is available.

use crate::app::BoxRef;
use crate::model::Sandbox;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Archive,
    Restore,
    Upgrade,
    Repair,
    Purge,
    Rename,
}

impl Action {
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::Stop,
        Self::Restart,
        Self::Archive,
        Self::Restore,
        Self::Upgrade,
        Self::Repair,
        Self::Purge,
        Self::Rename,
    ];
    pub const BULK: [Self; 6] = [Self::Start, Self::Stop, Self::Archive, Self::Restore, Self::Upgrade, Self::Repair];

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Archive => "archive",
            Self::Restore => "unarchive",
            Self::Upgrade => "upgrade",
            Self::Repair => "repair",
            Self::Purge => "purge",
            Self::Rename => "rename",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Stop => "Stop",
            Self::Restart => "Restart",
            Self::Archive => "Archive",
            Self::Restore => "Restore",
            Self::Upgrade => "Upgrade",
            Self::Repair => "Repair",
            Self::Purge => "Purge",
            Self::Rename => "Rename",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::Start => "Start this task and its harness.",
            Self::Stop => "Stop this task and its running processes. Workspace data is kept.",
            Self::Restart => "Restart this task and its harness.",
            Self::Archive => {
                "Remove the container and keep its workspace data. You can restore the task from Archived. Running processes will end."
            }
            Self::Restore => "Recreate the container using its retained data. The restored task is left stopped.",
            Self::Upgrade => {
                "Rebuild on the harness’s current image. Workspace data, sources, caches, and secrets are kept. Running processes end; packages and files elsewhere in the container are lost."
            }
            Self::Repair => {
                "Rebuild and start this task on the harness’s current image. Workspace data and uncommitted changes survive. Running processes and disposable container state are replaced."
            }
            Self::Purge => {
                "Permanently delete this task, its workspace, configuration, and secrets. This cannot be undone."
            }
            Self::Rename => {
                "Set a name for this task. Renaming a stopped task starts it so the name can be written into its workspace."
            }
        }
    }

    pub fn available(self, b: &Sandbox) -> bool {
        if b.is_transitioning() || b.is_deleted() {
            return false;
        }
        if b.is_archived() {
            return matches!(self, Self::Restore | Self::Purge);
        }
        match self {
            Self::Start => !b.has_running_runtime() && b.runtime.state == "ready",
            Self::Stop | Self::Restart => b.is_running(),
            Self::Archive | Self::Rename | Self::Upgrade | Self::Repair => true,
            Self::Restore | Self::Purge => false,
        }
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

#[derive(Clone)]
pub struct Target {
    pub(crate) id: BoxRef,
    pub(crate) title: String,
    pub(crate) pool: Option<String>,
}

pub struct Summary {
    pub(crate) accepted: usize,
    pub(crate) failures: Vec<(String, String)>,
}
