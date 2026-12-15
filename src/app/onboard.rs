//! `State`'s side of onboarding (`features/onboarding`): the entry points the views, the tick and
//! the dispatcher call, each lending the feature a `Cx` and applying what it asked for afterwards.
//! Nothing here decides anything; the feature does.

use super::{BoxRef, State};
use crate::cx::Cx;
use crate::features::onboarding::{Around, Offered, Onboarding, OnboardingAction, OnboardingMsg, Step};
use crate::features::shell::Page;

impl State {
    /// Runs `f` on onboarding with a `Cx` over the rest of the app, then applies its effects.
    fn onboard<R>(&mut self, f: impl FnOnce(&mut Onboarding, &mut Cx) -> R) -> R {
        let mut cx = crate::cx!(self);
        let r = f(&mut self.onboarding, &mut cx);
        self.settle();
        r
    }

    /// What a person asked of onboarding.
    pub fn act_onboarding(&mut self, action: OnboardingAction) {
        let hue = crate::features::managers::next_hue(&self.hosts);
        let mut cx = crate::cx!(self);
        self.onboarding.act(&mut cx, Around { github: &self.github, hue }, action);
        self.settle();
    }

    /// What one of onboarding's jobs brought back.
    pub(crate) fn update_onboarding(&mut self, message: OnboardingMsg) {
        self.onboard(|o, cx| o.update(cx, message));
    }

    /// A person's choice about the manager's GitHub access.
    pub fn act_github(&mut self, action: crate::features::github::GithubAction) {
        let agent_host = self.onboarding.agent().as_ref().map(|a| a.host.clone());
        let mut cx = crate::cx!(self);
        self.github.act(&mut cx, action, agent_host.as_deref());
        self.settle();
    }

    /// Keeps onboarding's box, the selection and the page agreeing (every tick).
    pub(crate) fn sync_onboarding(&mut self) {
        self.onboard(|o, cx| o.sync(cx));
    }

    /// Notes requests, reads the proposal and the secrets while the conversation shows (every tick).
    pub(crate) fn tick_onboarding(&mut self) {
        let mut cx = crate::cx!(self);
        self.onboarding.tick(&mut cx, &self.github);
        self.settle();
        if self.onboarding.wants_secrets() {
            let host = self.onboarding.agent().as_ref().map(|a| a.host.clone());
            let mut cx = crate::cx!(self);
            self.github.read_secrets(&mut cx, host.as_deref());
            self.settle();
        }
    }

    /// Opens a step of onboarding in place of any box.
    pub fn open_onboarding(&mut self, step: Step) {
        self.shell.set_page(Page::Onboarding(step));
        self.selection.clear();
    }

    pub fn offered_harnesses(&self) -> Vec<Offered<'_>> {
        self.onboarding.offered_harnesses(&self.view())
    }

    pub fn onboarding_computer(&self) -> Option<String> {
        self.onboarding.computer(&self.view())
    }

    pub fn onboarding_computers(&self) -> Vec<(String, String)> {
        self.onboarding.computers(&self.view())
    }

    pub fn onboarding_harness(&self) -> Option<(String, String)> {
        self.onboarding.harness(&self.view())
    }

    pub fn onboarding_box(&self) -> Option<(BoxRef, String)> {
        self.onboarding.found_box(&self.view())
    }

    pub fn onboarding_box_elsewhere(&self) -> Vec<(BoxRef, String, String)> {
        self.onboarding.boxes_elsewhere(&self.view())
    }

    pub fn onboarding_name_only(&self) -> Option<(BoxRef, String)> {
        self.onboarding.name_only(&self.view())
    }

    pub fn agent_creates(&self) -> bool {
        self.onboarding.agent_creates(&self.view())
    }

    pub fn on_onboarding_agent(&self) -> bool {
        self.onboarding.on_agent(&self.view())
    }

    pub fn proposal_waiting(&self) -> Option<(BoxRef, String)> {
        self.onboarding.waiting(&self.view())
    }

    pub(crate) fn onboarding_row_selected(&self) -> Option<BoxRef> {
        self.onboarding.row_selected(&self.view())
    }

    pub(crate) fn proposal_reach(&self) -> Option<crate::features::github::Reach> {
        self.onboarding.reach()
    }

    pub fn choose_onboarding_harness(&mut self, host: &str, id: &str) {
        self.onboard(|o, cx| o.choose_harness(cx, host, id));
    }

    pub fn choose_onboarding_computer(&mut self, host: &str) {
        self.onboard(|o, cx| o.choose_computer(cx, host));
    }

    pub fn continue_onboarding_on(&mut self, host: &str) {
        self.onboard(|o, cx| o.continue_on(cx, host));
    }

    pub fn adopt_onboarding_box(&mut self) {
        self.onboard(|o, cx| o.adopt(cx));
    }

    pub fn start_onboarding(&mut self) {
        self.onboard(|o, cx| o.start(cx));
    }

    pub fn open_onboarding_agent(&mut self, target: &BoxRef) {
        self.onboard(|o, cx| o.open_agent(cx, target));
    }

    pub fn resume_onboarding_box(&mut self) {
        self.onboard(|o, cx| o.resume(cx));
    }

    /// What the card and the sheet would confirm now (`Onboarding::confirmation`).
    pub fn confirmation(&self) -> Option<String> {
        self.onboarding.confirmation(&self.view(), &self.github)
    }

    /// *Create it* for the proposal on screen, as its card sends it (tests, scenes).
    pub fn create_proposed_manager(&mut self) {
        let shown = self.confirmation();
        self.act_onboarding(OnboardingAction::Create { shown });
    }

    /// *Create it* on the sheet, which was drawn for `confirmation`. The sheet ignores it for a
    /// second after it opens (or after what it confirms changes), so an Enter meant for something
    /// else confirms nothing.
    pub fn confirm_proposal_sheet(&mut self, confirmation: String) {
        if self.confirmation().as_deref() != Some(confirmation.as_str()) {
            self.onboarding.refuse_create("The proposal or its GitHub choice changed. Look at it again.");
            return;
        }
        // The second counts for this confirmation, not for whatever was shown before the last tick.
        if self.onboarding.armed_for() != Some(confirmation.as_str()) {
            self.onboarding.arm_for(Some(confirmation), self.now);
            return;
        }
        if self.onboarding.sheet_armed(self.now) {
            self.act_onboarding(OnboardingAction::Create { shown: Some(confirmation) });
        }
    }

    /// Names and tags a box the server made (the sign-in box, too).
    pub(crate) fn spawn_meta(
        &mut self,
        target: &BoxRef,
        name: &str,
        tags: std::collections::BTreeMap<String, String>,
        manager: Option<crate::features::onboarding::Source>,
    ) {
        self.onboard(|o, cx| o.spawn_meta(cx, target, name, tags, manager));
    }

    pub fn open_created_manager(&mut self) {
        self.onboard(|o, cx| o.open_manager(cx));
    }

    pub fn review_proposal(&mut self) {
        let v = crate::view!(self);
        self.onboarding.review(&v);
        let confirmation = self.confirmation();
        self.onboarding.arm_for(confirmation, self.now);
    }

    pub fn dismiss_proposal_sheet(&mut self) {
        self.onboarding.dismiss_sheet();
    }
}

/// What the onboarding tests drive, as the dispatcher and the views would.
#[cfg(test)]
impl State {
    pub(crate) fn set_onboarding_agent(&mut self, target: &BoxRef) {
        self.onboard(|o, cx| o.set_agent(cx, target));
    }

    pub(crate) fn onboarding_source(&self) -> Option<crate::features::onboarding::Source> {
        self.onboarding.source()
    }

    pub(crate) fn wind_down_onboarding(&mut self, manager: &BoxRef) {
        self.onboard(|o, cx| o.wind_down(cx, manager));
    }

    pub(crate) fn find_handed_manager(&self) -> Option<BoxRef> {
        self.onboarding.handed_manager(&self.view())
    }

    pub(crate) fn apply_onboarding(&mut self, reply: crate::features::onboarding::Reply) {
        self.update_onboarding(OnboardingMsg::Started(Box::new(reply)));
    }

    pub(crate) fn apply_proposal(&mut self, reply: crate::features::onboarding::ProposalReply) {
        self.update_onboarding(OnboardingMsg::Proposal(Box::new(reply)));
    }

    pub(crate) fn apply_manager_created(&mut self, reply: crate::features::onboarding::CreatedReply) {
        self.update_onboarding(OnboardingMsg::Created(Box::new(reply)));
    }

    pub(crate) fn apply_onboarding_files(&mut self, reply: crate::features::onboarding::FilesReply) {
        self.update_onboarding(OnboardingMsg::Files(Box::new(reply)));
    }
}
