//! The `settings` area (docs/PSYCHOSCRIPT.md, "Area models and actions"): the Settings window's
//! Appearance, Notifications and Diagnostics pages, drawn by `psycho/settings/pages.tsx`.
//!
//! The model is the preferences those pages show and what this launch started with; the
//! script lays them out with discobox-ui's copy. A change is a [`Pref`] set through
//! [`Action::SetPref`], which `apply` re-checks against what the page would have disabled and
//! saves through `Settings::patch`, so the main window applies and stores it.

use super::Action;
use crate::settings::{Settings, Tab};
use crate::theme::Appearance;
use rune::{PopupItem, PopupMenu, Tx};
use serde::{Deserialize, Serialize};

mod apply;
mod build;
mod sheets;
mod types;

pub use apply::apply;
pub use build::model;
pub use sheets::*;
pub use types::*;
