//! `State`'s side of the harness feature (`features/harness`): each entry point lends it a `Cx`
//! (without the feature itself in it) and applies what it asked for afterwards. Nothing here
//! decides anything.

use super::State;
use crate::cx::Cx;
use crate::features::harness::{Check, Harness, HarnessAction, HarnessMsg, SignIn};

impl State {
    /// Runs `f` on the harness feature with a `Cx` over the rest of the app, then applies its effects.
    fn harnessed<R>(&mut self, f: impl FnOnce(&mut Harness, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self, without_harness);
        let r = f(&mut self.harness, &mut cx);
        self.settle();
        r
    }

    /// What a person asked of a harness's check or sign-in.
    pub fn act_harness(&mut self, action: HarnessAction) {
        self.harnessed(|h, cx| h.act(cx, action));
    }

    /// What one of the feature's jobs brought back.
    pub(crate) fn update_harness(&mut self, message: HarnessMsg) {
        self.harnessed(|h, cx| h.update(cx, message));
    }

    /// Every tick while the new shell shows.
    pub(super) fn tick_harness(&mut self) {
        self.harnessed(|h, cx| h.tick(cx));
    }

    pub fn harness_check(&self, host: &str, harness: &str) -> Option<&Check> {
        self.harness.check(host, harness)
    }

    pub fn run_harness_check(&mut self, host: &str, harness: &str) {
        self.act_harness(HarnessAction::RunCheck { host: host.to_owned(), id: harness.to_owned() });
    }

    pub fn signin(&self) -> Option<&SignIn> {
        self.harness.signin()
    }

    /// The sign-in page is showing, on its box.
    pub fn on_signin(&self) -> bool {
        self.harness.on_signin(&self.view())
    }

    /// A sign-in for this harness is under way.
    pub fn signing_in(&self, host: &str, harness: &str) -> bool {
        self.harness.signing_in(host, harness)
    }

    pub fn start_sign_in(&mut self, host: &str, harness: &str) {
        self.act_harness(HarnessAction::SignIn { host: host.to_owned(), id: harness.to_owned() });
    }

    pub fn save_sign_in(&mut self) {
        self.act_harness(HarnessAction::SignInSave {});
    }

    pub fn cancel_sign_in(&mut self) {
        self.act_harness(HarnessAction::SignInCancel {});
    }

    pub fn retry_sign_in(&mut self) {
        self.act_harness(HarnessAction::SignInRetry {});
    }

    /// `unsupported` for long enough that the person should be told.
    pub fn signin_cannot_watch(&self) -> bool {
        self.harness.signin_cannot_watch(&self.view())
    }
}

/// What the harness tests drive.
#[cfg(test)]
impl State {
    /// A check that passed, without running one.
    pub(crate) fn mark_check_passed(&mut self, host: &str, harness: &str) {
        let generation = self.host(host).map_or(0, |h| h.generation);
        self.harness.mark_passed(host, harness, generation);
    }
}
