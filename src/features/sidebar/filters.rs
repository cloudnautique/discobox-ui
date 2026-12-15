//! What the sidebar can be asked to show: its two views and the filters of each.

use crate::model::Sandbox;
use crate::work::WorkState;

/// The sidebar's two views.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SidebarMode {
    /// Work grouped by orchestrator and issue (the work inbox).
    #[default]
    Inbox,
    Boxes,
}

/// The inbox's state filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InboxFilter {
    #[default]
    All,
    NeedsYou,
    Working,
    Running,
    Stopped,
}

impl InboxFilter {
    pub const ALL: [InboxFilter; 5] =
        [InboxFilter::All, InboxFilter::NeedsYou, InboxFilter::Working, InboxFilter::Running, InboxFilter::Stopped];

    pub fn title(self) -> &'static str {
        match self {
            InboxFilter::All => "All",
            InboxFilter::NeedsYou => "Needs you",
            InboxFilter::Working => "Working",
            InboxFilter::Running => "Running",
            InboxFilter::Stopped => "Stopped",
        }
    }

    pub fn admits(self, state: WorkState) -> bool {
        match self {
            InboxFilter::All => true,
            InboxFilter::NeedsYou => state == WorkState::NeedsYou,
            InboxFilter::Working => state == WorkState::Working,
            InboxFilter::Running => matches!(state, WorkState::Working | WorkState::Ready | WorkState::Running),
            InboxFilter::Stopped => state == WorkState::Stopped,
        }
    }
}

/// Which boxes the Boxes view lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActivityFilter {
    #[default]
    All,
    Running,
    NeedsAttention,
    Archived,
}

impl ActivityFilter {
    pub const ALL: [ActivityFilter; 4] =
        [ActivityFilter::All, ActivityFilter::Running, ActivityFilter::NeedsAttention, ActivityFilter::Archived];

    pub fn title(self) -> &'static str {
        match self {
            ActivityFilter::All => "All",
            ActivityFilter::Running => "Running",
            ActivityFilter::NeedsAttention => "Attention",
            ActivityFilter::Archived => "Archived",
        }
    }

    pub fn admits(self, b: &Sandbox) -> bool {
        match self {
            ActivityFilter::All => !b.is_archived(),
            ActivityFilter::Running => b.is_running(),
            ActivityFilter::NeedsAttention => !b.is_archived() && b.needs_attention(),
            ActivityFilter::Archived => b.is_archived(),
        }
    }
}
