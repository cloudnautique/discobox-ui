//! The Work page's own state: the state filter and the sections folded shut.

use crate::work::WorkState;
use serde::{Deserialize, Serialize};

/// Which leads the page lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(rename_all = "camelCase")]
pub enum InboxFilter {
    #[default]
    All,
    NeedsYou,
    Working,
    Running,
    Stopped,
}

impl InboxFilter {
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

pub struct WorkInbox {
    filter: InboxFilter,
    /// Sections folded shut; Stopped starts folded.
    collapsed: Vec<WorkState>,
}

impl Default for WorkInbox {
    fn default() -> Self {
        Self { filter: InboxFilter::All, collapsed: vec![WorkState::Stopped] }
    }
}

impl WorkInbox {
    pub fn filter(&self) -> InboxFilter {
        self.filter
    }

    pub fn set_filter(&mut self, filter: InboxFilter) {
        self.filter = filter;
    }

    /// Filtered down to Stopped, its one section shows and doesn't fold: it is what was asked for.
    pub fn can_collapse(&self) -> bool {
        self.filter != InboxFilter::Stopped
    }

    pub fn is_collapsed(&self, state: WorkState) -> bool {
        self.can_collapse() && self.collapsed.contains(&state)
    }

    pub fn toggle(&mut self, state: WorkState) {
        if !self.can_collapse() {
            return;
        }
        if let Some(i) = self.collapsed.iter().position(|s| *s == state) {
            self.collapsed.remove(i);
        } else {
            self.collapsed.push(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_starts_folded_and_each_filter_admits_its_states() {
        let mut inbox = WorkInbox::default();
        let folded = |i: &WorkInbox| WorkState::ALL.into_iter().filter(|s| i.is_collapsed(*s)).collect::<Vec<_>>();
        assert_eq!(folded(&inbox), [WorkState::Stopped]);
        inbox.set_filter(InboxFilter::Stopped);
        assert!(folded(&inbox).is_empty(), "the stopped filter shows what it filtered to");
        inbox.toggle(WorkState::Stopped);
        inbox.set_filter(InboxFilter::All);
        assert_eq!(folded(&inbox), [WorkState::Stopped], "a press under the filter changes nothing");
        inbox.toggle(WorkState::Stopped);
        inbox.toggle(WorkState::Working);
        assert_eq!(folded(&inbox), [WorkState::Working]);

        let admitted = |f: InboxFilter| WorkState::ALL.into_iter().filter(|s| f.admits(*s)).collect::<Vec<_>>();
        assert_eq!(admitted(InboxFilter::All), WorkState::ALL);
        assert_eq!(admitted(InboxFilter::NeedsYou), [WorkState::NeedsYou]);
        assert_eq!(admitted(InboxFilter::Running), [WorkState::Working, WorkState::Ready, WorkState::Running]);
        assert_eq!(admitted(InboxFilter::Stopped), [WorkState::Stopped]);
    }
}
