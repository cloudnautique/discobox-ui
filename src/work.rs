//! What a box is doing as far as the person is concerned: the state its attention notification
//! and its rows read.

use crate::activity::{Activity, ActivityState, Power};
use crate::model::{Lifecycle, Sandbox};

/// Sections in the order the inbox shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorkState {
    NeedsYou,
    Transitioning,
    Working,
    Ready,
    Running,
    Stopped,
    Unknown,
}

impl WorkState {
    pub const ALL: [WorkState; 7] = [
        WorkState::NeedsYou,
        WorkState::Transitioning,
        WorkState::Working,
        WorkState::Ready,
        WorkState::Running,
        WorkState::Stopped,
        WorkState::Unknown,
    ];
}

fn has_tag(b: &Sandbox, key: &str) -> bool {
    b.tag(key).is_some()
}

pub(crate) fn state_for(b: &Sandbox, activity: Option<&Activity>, power: &Power) -> WorkState {
    if let Some(a) = activity
        && a.approvals > 0
        && a.state == ActivityState::Approval
    {
        return WorkState::NeedsYou;
    }
    if !power.current {
        return WorkState::Unknown;
    }
    if b.needs_attention()
        || activity.is_some_and(Activity::needs_you)
        || has_tag(b, "needs-input")
        || has_tag(b, "blocked")
    {
        return WorkState::NeedsYou;
    }
    if b.is_transitioning() || b.is_awaiting_source() {
        return WorkState::Transitioning;
    }
    if has_tag(b, "ready") {
        return WorkState::Ready;
    }
    if activity.is_some_and(Activity::is_working) {
        return WorkState::Working;
    }
    if power.running {
        return WorkState::Running;
    }
    if b.lifecycle() == Lifecycle::Stopped {
        return WorkState::Stopped;
    }
    WorkState::Unknown
}
