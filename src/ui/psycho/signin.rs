//! The sign-in page of the new shell (docs/design/new-shell/RESEARCH-8-10.md, item 8), drawn by
//! `psycho/signin/view.tsx`: the sign-in box's own terminal (Rust, in the `signin-terminal`
//! slot) under a header, with what to do and what is about to be saved beside it.

use crate::app::State;
use crate::features::harness::{Phase, Retry};
use crate::features::shell::Page;
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harness.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SignInModel {
    /// The harness: *Claude Code*.
    pub harness: String,
    /// `starting`, `signing`, `ready`, `saving` or `removing`.
    pub phase: String,
    /// What it is doing or waiting for, in a line.
    pub status: String,
    /// What *Save this sign-in* would save: names and kinds, never a value.
    pub saves: Vec<String>,
    /// Plain words for what went wrong.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// *Try again* would do something.
    pub can_retry: bool,
    pub can_save: bool,
    pub can_cancel: bool,
    /// This computer can't tell when the sign-in is done.
    pub cannot_watch: bool,
    pub animate: bool,
    /// A hash of what the terminal slot would show now (`onboarding::terminal_key`). The slot is
    /// Rust's: without it in the model, a terminal that attaches while the phase is unchanged is
    /// never drawn, and the login prompt stays on "Loading the terminal…" (cx2:t89).
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub terminal: u64,
}

/// The sign-in page is the page showing.
pub fn shown(s: &State) -> bool {
    s.shell.page() == Page::SignIn && s.signin().is_some()
}

pub fn model(s: &State, animate: bool) -> SignInModel {
    let flow = s.signin().expect("a sign-in");
    let name = flow.name().to_owned();
    let (phase, status) = match flow.phase() {
        Phase::Starting => ("starting", "Starting a task for the sign-in…".to_owned()),
        Phase::Signing => ("signing", format!("Sign {name} in, in the terminal. Discobox is watching for it.")),
        Phase::Ready => {
            ("ready", format!("{name} is signed in here. Save it, and every manager and task that runs it has it."))
        }
        Phase::Saving => ("saving", "Saving the sign-in…".to_owned()),
        Phase::Removing => ("removing", "Removing the sign-in task…".to_owned()),
    };
    let failed = flow.error().is_some();
    let terminal = match s.selected_box() {
        Some((h, b)) if s.on_signin() => super::onboarding::terminal_key(s, &crate::app::BoxRef::new(h.id(), &b.id)),
        _ => 0,
    };
    SignInModel {
        harness: name,
        phase: phase.into(),
        status,
        saves: flow.summary(),
        error: flow.error().as_ref().map(|(_, why)| why.clone()),
        can_retry: flow.error().as_ref().is_some_and(|(r, _)| match r {
            // A read that failed is tried again on its own; the button reads now.
            Retry::Start | Retry::Save | Retry::Remove => true,
        }),
        can_save: flow.phase() == Phase::Ready && !failed,
        can_cancel: match flow.phase() {
            Phase::Signing | Phase::Ready => true,
            Phase::Starting => failed,
            Phase::Saving => false,
            Phase::Removing => failed,
        },
        cannot_watch: s.signin_cannot_watch(),
        animate,
        terminal,
    }
}
