//! The tasks lane's area (Act 6): the Tasks page (`Page::Taskboard`; `tasks` is the task rail's).
//!
//! Empty until the lane fills it: the model a view may show and the actions it may ask, in this
//! area's own files, so the lane adds no line to a shared one.

use crate::app::State;
use serde::{Deserialize, Serialize};

/// What the Tasks page may show.
#[derive(Clone, Debug, Default, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskboardModel {}

/// What a script may ask of the Tasks page (`Action::Taskboard`). None yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/taskboard.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum TaskboardAction {}

/// The Tasks page's model.
pub fn model(_: &State) -> TaskboardModel {
    TaskboardModel {}
}

pub fn apply(_: &mut State, action: TaskboardAction) {
    match action {}
}
