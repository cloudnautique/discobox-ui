use super::*;

pub struct Reply {
    pub(super) host: String,
    /// The harness it was started with: a retry and a late answer keep the computer and harness
    /// that were confirmed, whatever step 1 shows by then.
    pub(super) harness: String,
    pub(super) generation: u64,
    /// The create asked for `discoboxApi`.
    pub(super) with_api: bool,
    /// `picks` when it began: a different count at the answer means the person chose again.
    pub(super) picks: u64,
    pub(super) result: Result<Sandbox>,
}

impl State {
    /// The *Getting started* box already made on the computer a new manager runs on, and its name.
    /// The server is the record, not this session: the box this session started if it is still
    /// there and not archived, else the newest box tagged `onboarding` there. So a restart, another
    /// desktop, a refresh or a reconnect all find the same one. A box on another computer is not
    /// this one (`onboarding_box_elsewhere`).
    pub fn onboarding_box(&self) -> Option<(BoxRef, String)> {
        // Step 2 is on its box's computer, whichever one that is.
        let computer = match (&self.shell.onboarding.agent, self.shell.page) {
            (Some(a), Page::Onboarding(Step::Agent)) => Some(a.host.clone()),
            _ => self.onboarding_computer(),
        }?;
        self.onboarding_box_on(&computer)
    }

    /// The Getting started boxes on computers other than the one a new manager runs on:
    /// `(box, name, computer)`.
    pub fn onboarding_box_elsewhere(&self) -> Vec<(BoxRef, String, String)> {
        let here = self.onboarding_computer();
        self.onboarding_computers()
            .into_iter()
            .filter(|(id, _)| Some(id) != here.as_ref())
            .filter_map(|(id, name)| self.onboarding_box_on(&id).map(|(b, title)| (b, title, name)))
            .collect()
    }

    /// Whether a box is a Getting started box this desktop has the right to use: it recorded the
    /// id, or the tag's value carries this desktop's id, or the person chose it this session. A
    /// tag alone proves nothing (any box, on any desktop, can carry one).
    fn owns_onboarding_box(&self, h: &Host, b: &Sandbox) -> bool {
        !b.is_archived()
            && (b.tag(TAG) == Some(crate::ledger::desktop_id())
                || self.prefs.onboarding_box.get(&h.id) == Some(&b.id)
                || self.shell.onboarding.adopted.as_ref().is_some_and(|a| a.host == h.id && a.id == b.id))
    }

    fn onboarding_box_on(&self, computer: &str) -> Option<(BoxRef, String)> {
        let found = |h: &Host, b: &Sandbox| (BoxRef::new(&h.id, &b.id), b.title().to_owned());
        // A box this app made is recognised by its tag or the id it recorded, never by its name
        // alone (an ordinary box can be called anything): a name-only match is offered to the
        // person (`onboarding_name_only`), and counts once they have chosen it.
        let is_one = |h: &Host, b: &Sandbox| self.owns_onboarding_box(h, b);
        if let Some(a) = &self.shell.onboarding.agent
            && a.host == computer
            && let Some(h) = self.host(&a.host).filter(|h| h.connection.is_connected())
            && let Some(b) = h.find(&a.id).filter(|b| is_one(h, b))
        {
            return Some(found(h, b));
        }
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        self.scoped_hosts()
            .filter(|h| h.id == computer && h.connection.is_connected())
            .flat_map(|h| h.boxes.iter().filter(|b| is_one(h, b)).map(move |b| (h, b)))
            // The recorded one first, then the newest.
            .max_by_key(|(h, b)| (self.prefs.onboarding_box.get(&h.id) == Some(&b.id), made(b)))
            .map(|(h, b)| found(h, b))
    }

    /// An active box only *named* Getting started, or tagged `onboarding` without this desktop's
    /// id, on the computer a new manager runs on: nothing records that this desktop made it, so
    /// it is asked about (*Continue this conversation?*) and never taken.
    pub fn onboarding_name_only(&self) -> Option<(BoxRef, String)> {
        let computer = self.onboarding_computer()?;
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        self.scoped_hosts()
            .filter(|h| h.id == computer && h.connection.is_connected())
            .flat_map(|h| h.boxes.iter().map(move |b| (h, b)))
            .filter(|(h, b)| {
                !b.is_archived()
                    && (b.tag(TAG).is_some() || b.title() == "Getting started")
                    && !self.owns_onboarding_box(h, b)
            })
            .max_by_key(|(_, b)| made(b))
            .map(|(h, b)| (BoxRef::new(&h.id, &b.id), b.title().to_owned()))
    }

    /// *Continue this conversation*: the person says the box named Getting started is the one. It
    /// is used for this session only, and winding down leaves it alone.
    pub fn adopt_onboarding_box(&mut self) {
        let Some((target, _)) = self.onboarding_name_only() else { return };
        self.shell.onboarding.adopted = Some(target);
        self.start_onboarding();
    }

    /// Keeps onboarding's box, the selection and the page agreeing, from what the server lists. Runs
    /// every tick: the box is adopted on startup and after a reconnect, step 2 re-selects it when a
    /// refresh dropped the selection, and with no onboarding box left (archived, purged) step 2 goes
    /// back to step 1 with a note, never an error.
    pub(in crate::app) fn sync_onboarding(&mut self) {
        crate::diag::log_changed("onboarding.resolve", "onboarding", self.onboarding_resolution());
        match self.onboarding_box() {
            Some((found, _)) => {
                if self.shell.onboarding.agent.as_ref() != Some(&found) {
                    self.set_onboarding_agent(&found);
                    if self.shell.onboarding.adopted.as_ref() != Some(&found) {
                        self.remember_onboarding_box(&found);
                    }
                }
                if self.shell.page == Page::Onboarding(Step::Agent) && self.selected.is_none() {
                    self.shell.onboarding.go_live = true;
                    self.select(found);
                }
            }
            None => {
                if self.shell.page == Page::Onboarding(Step::Agent) && self.inventory_settled() {
                    self.shell.onboarding.agent = None;
                    self.shell.onboarding.note =
                        Some("The Getting started box is gone, so onboarding starts again here.".into());
                    self.open_onboarding(Step::Harness);
                }
            }
        }
    }

    /// The onboarding box may call the Discobox API, so its agent creates the manager itself and
    /// Discobox only shows what it drafted. Without it, the confirmation sheet makes the manager.
    pub fn agent_creates(&self) -> bool {
        let o = &self.shell.onboarding;
        o.agent.as_ref().and_then(|a| self.find_box(a)).is_some_and(|b| b.discobox_api == Some(true))
    }

    /// The manager the onboarding box made and released: a `manager` box it created, not archived.
    pub(crate) fn find_handed_manager(&self) -> Option<BoxRef> {
        let agent = self.shell.onboarding.agent.as_ref()?;
        let h = self.host(&agent.host)?;
        h.boxes
            .iter()
            .find(|b| {
                b.created_by_sandbox_id.as_deref() == Some(agent.id.as_str())
                    // Until the agent lets go of it, it is still its child: its files aren't all
                    // there yet, and the person can't open it.
                    && b.parent_sandbox_id.as_deref() != Some(agent.id.as_str())
                    && !b.is_archived()
                    && b.tag(crate::app::managers::MANAGER_TAG).is_some()
            })
            .map(|b| BoxRef::new(&h.id, &b.id))
    }

    /// The manager is made: open it, and wind onboarding down by archiving the Getting started box.
    /// Only here, after the create succeeded; a failure keeps the box.
    pub(crate) fn wind_down_onboarding(&mut self, manager: &BoxRef) {
        if let Some(source) = self.onboarding_source() {
            self.finish_onboarding(manager, &source);
        }
    }

    /// The manager exists: the conversation it came from is done. For the conversation still on
    /// screen the manager opens; for one that was left meanwhile only its box is archived, and
    /// whatever is on screen now is not touched.
    pub(super) fn finish_onboarding(&mut self, manager: &BoxRef, source: &Source) {
        // A conversation that was left keeps its Getting started box: what the person edited in it
        // may be the only copy, and nothing on screen is theirs to change now.
        if source.attempt != self.shell.onboarding.attempt {
            return;
        }
        self.shell.onboarding.sheet = false;
        self.select(manager.clone());
        self.shell.page = Page::Box;
        // A box the person only said to continue, which onboarding didn't make, is theirs to keep.
        if source.agent != *manager && !source.adopted {
            if self.shell.onboarding.staged.is_some() {
                // The edited files are still to be copied in; the box holds the only copy until
                // they are, so it is archived when that has worked, and kept if it hasn't.
                self.shell.onboarding.pending_archive = Some(source.clone());
            } else {
                self.box_action(&source.agent, "archive", None);
            }
        }
    }

    /// Records the Getting started box's id for the computer, so a restart finds it by id.
    fn remember_onboarding_box(&mut self, target: &BoxRef) {
        if self.prefs.onboarding_box.get(&target.host) != Some(&target.id) {
            self.prefs.onboarding_box.insert(target.host.clone(), target.id.clone());
            self.prefs_changed();
        }
    }

    /// Makes `target` the conversation's box. Moving to a different box (another computer, or
    /// another Getting started box on the same one) starts a new attempt with nothing carried over:
    /// the proposal, the credential choices, the sheet and the staged files belong to the box they
    /// were read from, and a late answer for the old one is dropped by `apply_proposal`.
    pub(in crate::app) fn set_onboarding_agent(&mut self, target: &BoxRef) {
        if self.shell.onboarding.owner.as_ref() != Some(target) {
            if self.shell.onboarding.owner.is_some() {
                self.reset_conversation();
            }
            self.shell.onboarding.owner = Some(target.clone());
            self.shell.onboarding.attempt += 1;
            self.github.begin(&target.host);
        }
        self.shell.onboarding.agent = Some(target.clone());
    }

    /// The conversation as it is now, for work that must finish against it later.
    pub(super) fn onboarding_source(&self) -> Option<Source> {
        let o = &self.shell.onboarding;
        let agent = o.agent.clone()?;
        Some(Source { adopted: o.adopted.as_ref() == Some(&agent), agent, attempt: o.attempt })
    }

    /// A new Getting started conversation starts clean.
    fn reset_conversation(&mut self) {
        let o = &mut self.shell.onboarding;
        o.drafts = Drafts::default();
        // An upload in flight belongs to the conversation that began it.
        o.copying = false;
        o.proposal_reading = None;
        o.proposal_next = 0.0;
        o.files_note = None;
        o.seen_request = false;
        o.pending_archive = None;
        // Dropping the files removes their folder, once a copy in flight has finished with it. If a
        // manager was made (or is being made) they are the only copy of what the agent edited, so
        // the folder is kept and the person is told where it is.
        if let Some(staged) = o.staged.take()
            && (o.created.is_some() || o.creating)
        {
            self.notice = Some((
                format!(
                    "The files the agent edited weren’t copied into the manager before you left its setup. They are saved in {} on this computer.",
                    staged.keep().display()
                ),
                true,
            ));
        }
        let o = &mut self.shell.onboarding;
        o.proposal = None;
        o.created = None;
        o.creating = false;
        o.create_error = None;
        o.manager_meta = None;
        o.sheet = false;
        o.sheet_seen = None;
        self.github.reset();
    }

    /// Opening the Getting started box from the sidebar goes to its step, not to the plain box page.
    pub(in crate::app) fn onboarding_row_selected(&self) -> Option<BoxRef> {
        let sel = self.selected.clone()?;
        let b = self.find_box(&sel)?;
        let h = self.host(&sel.host)?;
        (self.owns_onboarding_box(h, b) && self.shell.page == Page::Box).then_some(sel)
    }

    /// What the proposal on screen would have the manager reach on GitHub.
    pub(in crate::app) fn proposal_reach(&self) -> Option<crate::features::github::Reach> {
        self.shell.onboarding.proposal.as_ref().map(crate::features::github::Reach::of)
    }

    /// A person's choice about the manager's GitHub access.
    pub fn act_github(&mut self, action: crate::features::github::GithubAction) {
        let agent_host = self.shell.onboarding.agent.as_ref().map(|a| a.host.clone());
        let mut cx = crate::cx!(self);
        self.github.act(&mut cx, action, agent_host.as_deref());
        self.settle();
    }

    /// Opens a step of onboarding in place of any box.
    pub fn open_onboarding(&mut self, step: Step) {
        self.shell.page = Page::Onboarding(step);
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }

    /// *Start onboarding with <Agent>*: creates the onboarding box on the harness, with the
    /// onboarding prompt, and opens the conversation. The harness must have passed its
    /// check. The box is made on the server, named and tagged, and its terminal goes live once it runs. Pressing it again goes back to the box.
    pub fn start_onboarding(&mut self) {
        if let Some((agent, _)) = self.onboarding_box() {
            self.open_onboarding_agent(&agent);
            return;
        }
        let Some((host, harness)) = self.onboarding_harness() else { return };
        let picks = self.shell.onboarding.picks;
        self.start_onboarding_on(host, harness, picks);
    }

    /// The same, on the computer and harness that were confirmed.
    fn start_onboarding_on(&mut self, host: String, harness: String, picks: u64) {
        let passed = self
            .harness_check(&host, &harness)
            .is_some_and(|c| c.outcome == crate::app::harness_check::Outcome::Passed);
        if !passed || self.shell.onboarding.starting {
            return;
        }
        let Some(h) = self.host(&host).filter(|h| h.connection.is_connected()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (api, generation) = (Api::new(h.client.clone(), project), h.generation);
        let mut new = NewBox { harness: Some(harness.clone()), ..NewBox::default() };
        // The agent creates the manager itself when it may (`discoboxApi`, which only a person
        // sets, and this app acts as the person). When the server won't, the sheet is the way.
        let with_api = !self.shell.onboarding.api_unavailable;
        new.discobox_api = with_api.then_some(true);
        new.prompt = Some(if with_api { AGENT_PROMPT } else { PROMPT }.into());
        new.name = Some("Getting started".into());
        new.tags = Some(BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]));
        self.shell.onboarding.starting = true;
        self.shell.onboarding.error = None;
        self.jobs.spawn(move || {
            let result = api.boxes().create(new).map_err(crate::client::ClientError::from);
            Msg::Onboarding(Box::new(Reply { host, harness, generation, with_api, picks, result }))
        });
    }

    pub(in crate::app) fn apply_onboarding(&mut self, reply: Reply) {
        self.shell.onboarding.starting = false;
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                let wanted = BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]);
                let named = !meta_missing(&b, "Getting started", &wanted);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                self.remember_onboarding_box(&target);
                // The person picked another computer while this was being made: the box stays
                // (and is named, and found by its tag), but it doesn't take over their choice or
                // the screen.
                let still_wanted = reply.picks == self.shell.onboarding.picks;
                if !still_wanted {
                    if !named {
                        self.spawn_meta(&target, "Getting started", wanted, None);
                    }
                    self.refresh_host(&reply.host);
                    return;
                }
                self.reset_conversation();
                self.remember_onboarding_computer(&target.host);
                self.set_onboarding_agent(&target);
                self.shell.onboarding.seen_request = false;
                self.shell.onboarding.go_live = true;
                if !named {
                    self.spawn_meta(&target, "Getting started", wanted, None);
                }
                self.refresh_host(&reply.host);
                self.open_onboarding_agent(&target);
            }
            // The server won't let this box call the Discobox API: start it again the old way, where
            // the agent proposes and the person confirms.
            Err(e) if reply.with_api && refuses_api(&e.message) => {
                self.shell.onboarding.api_unavailable = true;
                self.start_onboarding_on(reply.host, reply.harness, reply.picks);
            }
            Err(e) => self.shell.onboarding.error = Some(format!("Couldn’t start onboarding. {}", e.message)),
        }
    }

    /// Step 2 is showing, on the onboarding box.
    pub fn on_onboarding_agent(&self) -> bool {
        self.shell.page == Page::Onboarding(Step::Agent)
            && self.selected.is_some()
            && self.selected == self.shell.onboarding.agent
    }

    /// Step 2: the onboarding box's terminal, under the conversation's header.
    pub fn open_onboarding_agent(&mut self, target: &BoxRef) {
        // Each time the step opens, its terminal goes live once the box runs, whether the box was
        // just made, or the app restarted, or the step was left and reopened.
        self.shell.onboarding.go_live = true;
        self.shell.onboarding.note = None;
        // The box and the selection are set together, so the page can always draw.
        self.set_onboarding_agent(target);
        self.select(target.clone());
        self.shell.page = Page::Onboarding(Step::Agent);
    }

    /// *Start it* on step 2: the Getting started box stopped (it idles out). Its terminal goes live
    /// again once it runs.
    pub fn resume_onboarding_box(&mut self) {
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        self.shell.onboarding.go_live = true;
        self.box_action(&agent, "start", None);
    }

    /// Notes that a request for the onboarding box has been seen, so *Read access* can settle, and
    /// reads the agent's proposal while its conversation shows.
    pub(in crate::app) fn tick_onboarding(&mut self, now: f64) {
        let Some(agent) = self.shell.onboarding.agent.clone() else { return };
        if self.approvals.count_for_box(&agent.host, &agent.id) > 0 {
            self.shell.onboarding.seen_request = true;
        }
        self.copy_staged_files();
        if self.shell.onboarding.created.is_none()
            && self.agent_creates()
            && let Some(manager) = self.find_handed_manager()
        {
            // The agent made it and let go of it: it is the person's box now, and what Home lists.
            self.shell.onboarding.created = Some(manager);
        }
        if self.shell.onboarding.proposal.as_ref().is_some_and(Proposal::can_create) {
            let agent_host = self.shell.onboarding.agent.as_ref().map(|a| a.host.clone());
            let mut cx = crate::cx!(self);
            self.github.read_secrets(&mut cx, agent_host.as_deref());
            self.settle();
        }
        // The agent marked the proposal ready: ask, over whatever page shows (once for each).
        if let Some(sig) = self.ready_signature()
            && self.shell.onboarding.sheet_seen.as_ref() != Some(&sig)
        {
            self.shell.onboarding.sheet_seen = Some(sig);
            self.shell.onboarding.sheet = true;
        }
        // A box made a moment ago is still starting. Once it runs, its terminal goes live with the
        // keyboard in it, so the person can type to the agent.
        if self.shell.onboarding.go_live && self.on_onboarding_agent() {
            let running = self.find_box(&agent).is_some_and(Sandbox::has_running_runtime);
            if running {
                self.shell.onboarding.go_live = false;
                self.live_selection = Some(agent.clone());
                self.task_rail.focus_terminal = true;
            } else if self.find_box(&agent).is_some_and(|b| b.is_running() || b.is_transitioning())
                && now >= self.shell.onboarding.reread_next
            {
                // The listing we hold says this box is on its way up, or running without saying
                // so: don't trust it, read the box's state again until it is settled.
                self.shell.onboarding.reread_next = now + REREAD_EVERY;
                self.refresh_host(&agent.host);
            }
        }
        // A read whose connection has ended or whose conversation has moved on will never be
        // answered to any use (its reply is dropped): forget it so a new one can start.
        let live = self.host(&agent.host).map(|h| h.generation);
        let attempt_now = self.shell.onboarding.attempt;
        if let Some((target, generation, attempt)) = self.shell.onboarding.proposal_reading.clone()
            && (Some(generation) != live || attempt != attempt_now || target != agent)
        {
            self.shell.onboarding.proposal_reading = None;
        }
        let o = &self.shell.onboarding;
        if o.proposal_reading.is_some() || o.proposal_next > now || o.created.is_some() {
            return;
        }
        let Some(h) = self.host(&agent.host) else { return };
        if !h.find(&agent.id).is_some_and(|b| b.has_running_runtime()) {
            return;
        }
        let Some(project) = h.project_id.clone() else { return };
        let access =
            Access { client: h.client.clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) };
        let generation = h.generation;
        let attempt = self.shell.onboarding.attempt;
        self.shell.onboarding.proposal_reading = Some((agent.clone(), generation, attempt));
        self.shell.onboarding.proposal_next = now + PROPOSAL_EVERY;
        self.jobs.spawn(move || {
            let result = crate::net::transport::runtime().block_on(read_proposal(access));
            Msg::Proposal(Box::new(ProposalReply { target: agent, generation, attempt, result }))
        });
    }
}
