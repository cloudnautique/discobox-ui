//! The asks lane's area (Act 6): the Needs you page and the cards beside the chat.
//!
//! Empty until the lane fills it: the model a view may show and the actions it may ask, in this
//! area's own files, so the lane adds no line to a shared one.

use crate::app::State;
use serde::{Deserialize, Serialize};

/// What the Needs you page may show.
#[derive(Clone, Debug, Default, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AsksModel {}

/// What a script may ask of the Needs you page (`Action::Asks`). None yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum AsksAction {}

/// The Needs you page's model.
pub fn model(_: &State) -> AsksModel {
    AsksModel {}
}

pub fn apply(_: &mut State, action: AsksAction) {
    match action {}
}
