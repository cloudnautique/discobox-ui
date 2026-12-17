//! Harnesses, from the new shell's side (docs/design/new-shell/SPEC.md §6 and the sign-in item of
//! RESEARCH-8-10): the *check* that a harness runs (a short-lived box that says hello), and
//! *signing in* to one (a box of its own with its terminal live). Both make boxes on a computer
//! and both must remove them, so they share the removal and the leftovers sweep. The rest of the
//! app asks and reads through `Harness`'s methods; what it needs of others it asks for with
//! `Effect`s.

use crate::app::Msg;
use crate::cx::Cx;
use serde::{Deserialize, Serialize};

mod agent;
mod check;
mod configs;
#[cfg(test)]
mod configs_tests;
mod signin;
pub use agent::AgentKind;
use check::Checks;
pub use check::{Check, Outcome, STEPS, TAG as CHECK_TAG, Update as CheckUpdate};
#[cfg(test)]
pub use configs::{DeclaredSecret, login_of, needs_no_sign_in};
pub use configs::{DefaultReply, HarnessConfig, Harnesses, Health, Login, LoginReply, Reply as ConfigsReply};
use signin::Flow;
pub use signin::{Phase, Retry, SignIn, TAG as SIGNIN_TAG, Update as SignInUpdate};

/// What a person can do about a harness's check or sign-in (from the views).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harness.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HarnessAction {
    /// *Run the check* on a harness card.
    RunCheck { host: String, id: String },
    /// *Sign X in*: a box of its own on the harness, with its terminal live.
    SignIn { host: String, id: String },
    /// *Save this sign-in*, for every box that runs the harness.
    SignInSave {},
    /// *Cancel*: nothing is saved, and the sign-in box is removed.
    SignInCancel {},
    /// *Try again*, after a failure.
    SignInRetry {},
}

/// What a job of this feature brings back. A stale one (another connection, another run) is
/// dropped by the code that applies it, though the box it names is still removed.
pub enum HarnessMsg {
    Check(CheckUpdate),
    SignIn(Box<SignInUpdate>),
    /// A computer's harness configurations were read.
    Configs(ConfigsReply),
    /// A harness's sign-in was read.
    Login(Box<LoginReply>),
    /// *Make default* answered.
    Default(DefaultReply),
}

impl HarnessMsg {
    /// The connection a read was asked of. A check or a sign-in answers a change the server has
    /// already made (a box, its removal), so those are for the feature to record first.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            HarnessMsg::Configs(r) => Some((&r.host, r.generation)),
            HarnessMsg::Login(r) => Some(r.asked_of()),
            HarnessMsg::Default(r) => Some(r.asked_of()),
            HarnessMsg::Check(_) | HarnessMsg::SignIn(_) => None,
        }
    }
}

impl From<HarnessMsg> for Msg {
    fn from(m: HarnessMsg) -> Msg {
        Msg::Harness(Box::new(m))
    }
}

#[derive(Default)]
pub struct Harness {
    /// The last check of each harness, and the counter that numbers runs.
    checks: Checks,
    /// The box each running check made, until it is removed.
    check_boxes: std::collections::BTreeMap<(String, String), String>,
    /// Boxes (computer, id) of checks that were abandoned when their computer disconnected, kept
    /// until that computer is connected again and they are removed.
    retired: Vec<(String, String)>,
    /// The connections whose leftover check boxes were already cleared.
    check_swept: std::collections::HashSet<(String, u64)>,
    /// Leftover check boxes already listed to the person (computer, box): said once, not on every connect.
    leftovers_listed: std::collections::HashSet<(String, String)>,
    /// Signing a harness in, from a box of its own.
    signin: Flow,
    /// What each computer lists as harnesses, its default, and each one's sign-in.
    harnesses: std::collections::BTreeMap<String, Harnesses>,
}

impl Harness {
    /// The flow under way, to set up what a test needs.
    #[cfg(test)]
    pub(crate) fn signin_mut(&mut self) -> Option<&mut SignIn> {
        self.signin.current.as_mut()
    }

    /// The flow is forgotten without removing its box, as a restart would leave it.
    #[cfg(test)]
    pub(crate) fn abandon_signin(&mut self) {
        self.signin.current = None;
    }

    /// What a person asked for.
    pub fn act(&mut self, cx: &mut Cx, action: HarnessAction) {
        match action {
            HarnessAction::RunCheck { host, id } => self.run_check(cx, &host, &id),
            HarnessAction::SignIn { host, id } => self.start_signin(cx, &host, &id),
            HarnessAction::SignInSave {} => self.save_signin(cx),
            HarnessAction::SignInCancel {} => self.cancel_signin(cx),
            HarnessAction::SignInRetry {} => self.retry_signin(cx),
        }
    }

    /// What a job brought back.
    pub fn update(&mut self, cx: &mut Cx, msg: HarnessMsg) {
        match msg {
            HarnessMsg::Check(update) => self.apply_check(cx, update),
            HarnessMsg::SignIn(update) => self.apply_signin(cx, *update),
            HarnessMsg::Configs(reply) => self.apply_configs(reply, cx.now),
            HarnessMsg::Login(reply) => self.apply_login(*reply, cx.now),
            HarnessMsg::Default(reply) => self.apply_default(reply),
        }
    }

    /// Every tick while the new shell shows: the sign-in box is watched, and boxes a check left
    /// behind are cleared once per connection.
    pub fn tick(&mut self, cx: &mut Cx) {
        self.tick_signin(cx);
        self.remove_retired(cx);
        self.sweep(cx);
    }
}
