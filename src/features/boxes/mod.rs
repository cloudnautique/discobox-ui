//! What a person does to a box: start, stop, archive, restore, rename, purge and the rest, one
//! box at a time or a batch on one computer behind a confirmation sheet. The state is private:
//! views read it through accessors, and what a job brings back is a `BoxesMsg`. What the rest of
//! the app must do afterwards (open a section, drop a box from the inventory) is an `Effect`.

use crate::app::{BoxRef, Msg};
use crate::client::ClientError;
use crate::cx::{Cx, Effect, View};
use destroy::Confirmed;
pub use destroy::{Destruction, Reason};
use rune::TextEdit;

pub mod actions;
mod archive;
pub mod destroy;
mod flow;
mod sheet;

#[cfg(test)]
mod tests;

pub use actions::{Action, Summary, Target, valid_name};
pub use sheet::ActionSheet;
use sheet::Run;

/// What a job of this feature brings back.
pub enum BoxesMsg {
    /// The server answered an action on one box (`sheet`: the confirmation sheet it belongs to).
    Done { target: BoxRef, generation: u64, action: String, sheet: Option<u64>, result: Result<(), ClientError> },
}

impl From<BoxesMsg> for Msg {
    fn from(m: BoxesMsg) -> Msg {
        Msg::Boxes(Box::new(m))
    }
}

#[derive(Default)]
pub struct Boxes {
    /// Actions asked of the server and not answered yet, and what else is holding a box (`hold`).
    pending: Vec<(BoxRef, String)>,
    /// The confirmation sheet, when one is open.
    sheet: Option<ActionSheet>,
    sheet_id: u64,
    /// A batch being sent, one box at a time.
    run: Option<Run>,
    /// The sidebar's Archived section is open.
    archived_open: bool,
    /// Archived boxes ticked for Purge.
    picks: Vec<BoxRef>,
}

impl Boxes {
    pub fn pending(&self) -> &[(BoxRef, String)] {
        &self.pending
    }

    pub fn is_pending(&self, target: &BoxRef) -> bool {
        self.pending.iter().any(|(b, _)| b == target)
    }

    /// Marks a box as busy with something that isn't a box action (the editor starting it).
    pub fn hold(&mut self, target: &BoxRef, kind: &str) {
        self.pending.push((target.clone(), kind.to_owned()));
    }

    pub fn release(&mut self, target: &BoxRef, kind: &str) {
        self.pending.retain(|(t, k)| t != target || k != kind);
    }

    pub fn sheet(&self) -> Option<&ActionSheet> {
        self.sheet.as_ref()
    }

    pub fn sheet_mut(&mut self) -> Option<&mut ActionSheet> {
        self.sheet.as_mut()
    }

    #[cfg(test)]
    pub(crate) fn take_sheet(&mut self) -> Option<ActionSheet> {
        self.sheet.take()
    }

    pub fn close_sheet(&mut self) {
        self.sheet = None;
    }

    /// The sheet's name or confirmation text.
    pub fn sheet_input(&mut self) -> Option<&mut TextEdit> {
        self.sheet.as_mut().map(|s| &mut s.input)
    }

    /// When the open sheet next needs a look (it gives up waiting after ten seconds).
    pub fn wake(&self, now: f64) -> Option<f64> {
        let sheet = self.sheet.as_ref().filter(|s| s.working())?;
        sheet.started.map(|at| at + 10.0).filter(|at| *at > now)
    }

    /// What a job brought back.
    pub fn update(&mut self, cx: &mut Cx, msg: BoxesMsg) {
        match msg {
            BoxesMsg::Done { target, generation, action, sheet, result } => {
                self.done(cx, target, generation, action, sheet, result)
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn put_pending(&mut self, target: &BoxRef, kind: &str) {
        self.hold(target, kind);
    }

    #[cfg(test)]
    pub(crate) fn clear_pending(&mut self) {
        self.pending.clear();
    }
}

fn past_tense(action: &str) -> &'static str {
    match action {
        "start" => "Started",
        "stop" => "Stopped",
        "restart" => "Restarted",
        "archive" => "Archived",
        "unarchive" => "Restored",
        "rename" => "Renamed",
        "purge" => "Purged",
        "upgrade" => "Upgraded",
        "repair" => "Repaired",
        _ => "Updated",
    }
}

fn present_participle(action: &str) -> &'static str {
    match action {
        "start" => "Starting",
        "stop" => "Stopping",
        "restart" => "Restarting",
        "archive" => "Archiving",
        "unarchive" => "Restoring",
        "rename" => "Renaming",
        "purge" => "Purging",
        "upgrade" => "Upgrading",
        "repair" => "Repairing",
        _ => "Updating",
    }
}
