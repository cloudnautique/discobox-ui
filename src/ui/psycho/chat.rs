//! The chat lane's area (Act 6): a manager's conversation and its pane.
//!
//! Empty until the lane fills it: the model a view may show and the actions it may ask, in this
//! area's own files, so the lane adds no line to a shared one.

use crate::app::State;
use serde::{Deserialize, Serialize};

/// What the chat may show.
#[derive(Clone, Debug, Default, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ChatModel {}

/// What a script may ask of the chat (`Action::Chat`). None yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ChatAction {}

/// The chat's model.
pub fn model(_: &State) -> ChatModel {
    ChatModel {}
}

pub fn apply(_: &mut State, action: ChatAction) {
    match action {}
}
