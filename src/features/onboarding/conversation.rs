use super::*;

pub struct Reply {
    pub(super) host: String,
    /// The harness it was started with: a retry and a late answer keep the computer and harness
    /// that were confirmed, whatever step 1 shows by then.
    pub(super) harness: String,
    pub(super) generation: u64,
    /// Which server it was asked of (`Host::server_key`), so a box it made is recorded under that
    /// server whatever connection the answer comes back on.
    pub(super) server: String,
    /// The create asked for `discoboxApi`.
    pub(super) with_api: bool,
    /// `picks` when it began: a different count at the answer means the person chose again.
    pub(super) picks: u64,
    /// Which start this answers (`Onboarding::starting`).
    pub(super) start: u64,
    pub(super) result: Result<Sandbox>,
}

impl Onboarding {
    /// The *Getting started* box already made on the computer a new manager runs on, and its name.
    /// The server is the record, not this session: the box this session started if it is still
    /// there and not archived, else the newest box tagged `onboarding` there. So a restart, another
    /// desktop, a refresh or a reconnect all find the same one. A box on another computer is not
    /// this one (`boxes_elsewhere`).
    pub fn found_box(&self, v: &View) -> Option<(BoxRef, String)> {
        // Step 2 is on its box's computer, whichever one that is.
        let computer = match (&self.agent, v.page()) {
            (Some(a), Page::Onboarding(Step::Agent)) => Some(a.host.clone()),
            _ => self.computer(v),
        }?;
        self.box_on(v, &computer)
    }

    /// The Getting started boxes on computers other than the one a new manager runs on:
    /// `(box, name, computer)`.
    pub fn boxes_elsewhere(&self, v: &View) -> Vec<(BoxRef, String, String)> {
        let here = self.computer(v);
        self.computers(v)
            .into_iter()
            .filter(|(id, _)| Some(id) != here.as_ref())
            .filter_map(|(id, name)| self.box_on(v, &id).map(|(b, title)| (b, title, name)))
            .collect()
    }

    /// Whether a box is a Getting started box this desktop has the right to use: the ledger holds
    /// that it made it, or it is the id it recorded for the computer, or the person chose it this
    /// session. A tag proves nothing, whatever its value (any box, on any desktop, can carry this
    /// desktop's id, which is not a secret): it only gets the box offered as a question
    /// (`name_only`), and a tag never puts a box in the ledger.
    fn owns_box(&self, v: &View, h: &Host, b: &Sandbox) -> bool {
        !b.is_archived()
            && (v.ledger.has(&h.server_key(), &b.id, crate::ledger::Purpose::Onboarding)
                || v.prefs.onboarding_box.get(h.id()) == Some(&b.id)
                || self.adopted.as_ref().is_some_and(|a| a.host == h.id() && a.id == b.id))
    }

    fn box_on(&self, v: &View, computer: &str) -> Option<(BoxRef, String)> {
        let found = |h: &Host, b: &Sandbox| (BoxRef::new(h.id(), &b.id), b.title().into_owned());
        // A box this app made is recognised by the ledger or the id it recorded, never by a tag or
        // a name (any box can carry either): a tag or name match is offered to the person
        // (`name_only`), and counts once they have chosen it.
        let is_one = |h: &Host, b: &Sandbox| self.owns_box(v, h, b);
        if let Some(a) = &self.agent
            && a.host == computer
            && let Some(h) = v.host(&a.host).filter(|h| h.connection().is_connected())
            && let Some(b) = h.find(&a.id).filter(|b| is_one(h, b))
        {
            return Some(found(h, b));
        }
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        v.scoped_hosts()
            .filter(|h| h.id() == computer && h.connection().is_connected())
            .flat_map(|h| h.boxes().iter().filter(|b| is_one(h, b)).map(move |b| (h, b)))
            // The recorded one first, then the newest.
            .max_by_key(|(h, b)| (v.prefs.onboarding_box.get(h.id()) == Some(&b.id), made(b)))
            .map(|(h, b)| found(h, b))
    }

    /// An active box only *named* Getting started, or tagged `onboarding` without this desktop's
    /// id, on the computer a new manager runs on: nothing records that this desktop made it, so
    /// it is asked about (*Continue this conversation?*) and never taken.
    pub fn name_only(&self, v: &View) -> Option<(BoxRef, String)> {
        let computer = self.computer(v)?;
        let made = |b: &Sandbox| b.created_at.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        v.scoped_hosts()
            .filter(|h| h.id() == computer && h.connection().is_connected())
            .flat_map(|h| h.boxes().iter().map(move |b| (h, b)))
            .filter(|(h, b)| {
                !b.is_archived() && (b.tag(TAG).is_some() || b.title() == "Getting started") && !self.owns_box(v, h, b)
            })
            .max_by_key(|(_, b)| made(b))
            .map(|(h, b)| (BoxRef::new(h.id(), &b.id), b.title().into_owned()))
    }

    /// *Continue this conversation*: the person says the box named Getting started is the one. It
    /// is used for this session only, and winding down leaves it alone.
    pub fn adopt(&mut self, cx: &mut Cx) {
        let Some((target, _)) = self.name_only(&cx.view()) else { return };
        self.adopted = Some(target);
        self.start(cx);
    }

    /// Keeps onboarding's box, the selection and the page agreeing, from what the server lists. Runs
    /// every tick: the box is adopted on startup and after a reconnect, step 2 re-selects it when a
    /// refresh dropped the selection, and with no onboarding box left (archived, purged) step 2 goes
    /// back to step 1 with a note, never an error.
    pub fn sync(&mut self, cx: &mut Cx) {
        let (found, on_agent_page, nothing_selected, settled) = {
            let v = cx.view();
            crate::diag::log_changed("onboarding.resolve", "onboarding", self.resolution(&v));
            (self.found_box(&v), v.page() == Page::Onboarding(Step::Agent), v.selected.is_none(), inventory_settled(&v))
        };
        match found {
            Some((found, _)) => {
                if self.agent.as_ref() != Some(&found) {
                    self.set_agent(cx, &found);
                    // Found again by a record this desktop holds: only the id is kept for a restart.
                    if self.adopted.as_ref() != Some(&found) {
                        self.remember_id(cx, &found);
                    }
                }
                if on_agent_page && nothing_selected {
                    self.go_live = true;
                    cx.emit(Effect::SelectBox(found));
                }
            }
            None => {
                if on_agent_page && settled {
                    self.agent = None;
                    self.note = Some("The Getting started task is gone, so onboarding starts again here.".into());
                    cx.emit(Effect::OpenOnboarding(Step::Harness));
                }
            }
        }
    }

    /// The onboarding box may call the Discobox API, so its agent creates the manager itself and
    /// Discobox only shows what it drafted. Without it, the confirmation sheet makes the manager.
    pub fn agent_creates(&self, v: &View) -> bool {
        self.agent.as_ref().and_then(|a| v.find_box(a)).is_some_and(|b| b.discobox_api == Some(true))
    }

    /// The manager the onboarding box made and released: a `manager` box it created, not archived.
    pub(crate) fn handed_manager(&self, v: &View) -> Option<BoxRef> {
        let agent = self.agent.as_ref()?;
        let h = v.host(&agent.host)?;
        h.boxes()
            .iter()
            .find(|b| {
                b.created_by_sandbox_id.as_deref() == Some(agent.id.as_str())
                    // Until the agent lets go of it, it is still its child: its files aren't all
                    // there yet, and the person can't open it.
                    && b.parent_sandbox_id.as_deref() != Some(agent.id.as_str())
                    && !b.is_archived()
                    && b.tag(crate::features::managers::MANAGER_TAG).is_some()
            })
            .map(|b| BoxRef::new(h.id(), &b.id))
    }

    /// The manager exists: the conversation it came from is done. For the conversation still on
    /// screen the manager opens; for one that was left meanwhile only its box is archived, and
    /// whatever is on screen now is not touched.
    /// The manager is made: open it, and wind onboarding down by archiving the Getting started box.
    /// Only here, after the create succeeded; a failure keeps the box.
    #[cfg(test)]
    pub(crate) fn wind_down(&mut self, cx: &mut Cx, manager: &BoxRef) {
        if let Some(source) = self.source() {
            self.finish(cx, manager, &source);
        }
    }

    pub(super) fn finish(&mut self, cx: &mut Cx, manager: &BoxRef, source: &Source) {
        // A conversation that was left keeps its Getting started box: what the person edited in it
        // may be the only copy, and nothing on screen is theirs to change now.
        if source.attempt != self.attempt {
            return;
        }
        self.sheet = false;
        cx.emit(Effect::SelectBox(manager.clone()));
        cx.emit(Effect::OpenPage(Page::Box));
        // A box the person only said to continue, which onboarding didn't make, is theirs to keep.
        if source.agent != *manager && !source.adopted {
            if self.staged.is_some() {
                // The edited files are still to be copied in; the box holds the only copy until
                // they are, so it is archived when that has worked, and kept if it hasn't.
                self.pending_archive = Some(source.clone());
            } else {
                cx.emit(Effect::Destroy(crate::features::boxes::Destruction::automatic(
                    vec![source.agent.clone()],
                    crate::features::boxes::Reason::GettingStarted,
                )));
            }
        }
    }

    /// Keeps the Getting started box's id for the computer, so a restart finds it by id.
    fn remember_id(&self, cx: &mut Cx, target: &BoxRef) {
        if cx.prefs().onboarding_box.get(&target.host) != Some(&target.id) {
            cx.patch_prefs(|p| {
                p.onboarding_box.insert(target.host.clone(), target.id.clone());
            });
        }
    }

    /// Makes `target` the conversation's box. Moving to a different box (another computer, or
    /// another Getting started box on the same one) starts a new attempt with nothing carried over:
    /// the proposal, the credential choices, the sheet and the staged files belong to the box they
    /// were read from, and a late answer for the old one is dropped by `apply_proposal`.
    pub(crate) fn set_agent(&mut self, cx: &mut Cx, target: &BoxRef) {
        if self.owner.as_ref() != Some(target) {
            if self.owner.is_some() {
                self.reset_conversation(cx);
            }
            self.owner = Some(target.clone());
            self.attempt += 1;
            cx.emit(Effect::Github(Command::Begin(target.host.clone())));
        }
        self.agent = Some(target.clone());
    }

    /// The conversation as it is now, for work that must finish against it later.
    pub(crate) fn source(&self) -> Option<Source> {
        let agent = self.agent.clone()?;
        Some(Source { adopted: self.adopted.as_ref() == Some(&agent), agent, attempt: self.attempt })
    }

    /// A new Getting started conversation starts clean.
    fn reset_conversation(&mut self, cx: &mut Cx) {
        self.drafts = Drafts::default();
        // An upload in flight belongs to the conversation that began it.
        self.copying = false;
        self.proposal_reading = None;
        self.proposal_next = 0.0;
        self.files_note = None;
        self.seen_request = false;
        self.pending_archive = None;
        // Dropping the files removes their folder, once a copy in flight has finished with it. If a
        // manager was made (or is being made) they are the only copy of what the agent edited, so
        // the folder is kept and the person is told where it is.
        if let Some(staged) = self.staged.take()
            && (self.created.is_some() || self.creating)
        {
            cx.notice(
                format!(
                    "The files the agent edited weren’t copied into the manager before you left its setup. They are saved in {} on this computer.",
                    staged.keep().display()
                ),
                true,
            );
        }
        self.proposal = None;
        self.created = None;
        self.creating = false;
        self.create_error = None;
        self.manager_meta = None;
        self.sheet = false;
        self.sheet_seen = None;
        cx.emit(Effect::Github(Command::Reset));
    }

    /// Opening the Getting started box from the sidebar goes to its step, not to the plain box page.
    pub(crate) fn row_selected(&self, v: &View) -> Option<BoxRef> {
        let sel = v.selected?.clone();
        let b = v.find_box(&sel)?;
        let h = v.host(&sel.host)?;
        (self.owns_box(v, h, b) && v.page() == Page::Box).then_some(sel)
    }

    /// What the proposal on screen would have the manager reach on GitHub.
    pub(crate) fn reach(&self) -> Option<crate::features::github::Reach> {
        self.proposal.as_ref().map(crate::features::github::Reach::of)
    }

    /// *Start onboarding with <Agent>*: creates the onboarding box on the harness, with the
    /// onboarding prompt, and opens the conversation. The harness must have passed its
    /// check. The box is made on the server, named and tagged, and its terminal goes live once it runs. Pressing it again goes back to the box.
    pub fn start(&mut self, cx: &mut Cx) {
        let (existing, harness) = {
            let v = cx.view();
            (self.found_box(&v), self.harness(&v))
        };
        if let Some((agent, _)) = existing {
            self.open_agent(cx, &agent);
            return;
        }
        let Some((host, harness)) = harness else { return };
        let picks = self.picks;
        self.start_on(cx, host, harness, picks);
    }

    /// The same, on the computer and harness that were confirmed.
    fn start_on(&mut self, cx: &mut Cx, host: String, harness: String, picks: u64) {
        let passed = cx
            .view()
            .harness_check(&host, &harness)
            .is_some_and(|c| c.outcome() == crate::features::harness::Outcome::Passed);
        if !passed || self.starting.is_some() {
            return;
        }
        let Some((api, scope)) = cx.api(&host) else { return };
        let generation = scope.generation;
        let server = cx.host(&host).map(|h| h.server_key()).unwrap_or_default();
        let mut new = NewBox { harness: Some(harness.clone()), ..NewBox::default() };
        // The agent creates the manager itself when it may (`discoboxApi`, which only a person
        // sets, and this app acts as the person). When the server won't, the sheet is the way.
        let with_api = !self.api_unavailable;
        new.discobox_api = with_api.then_some(true);
        new.prompt = Some(if with_api { AGENT_PROMPT } else { PROMPT }.into());
        new.name = Some("Getting started".into());
        new.tags = Some(BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]));
        let start = self.starts.begin();
        self.starting = Some(start);
        self.error = None;
        cx.spawn(move || {
            let result = api.boxes().create(new).map_err(crate::client::ClientError::from);
            Msg::from(OnboardingMsg::Started(Box::new(Reply {
                host,
                harness,
                generation,
                server,
                with_api,
                picks,
                start,
                result,
            })))
        });
    }

    pub(super) fn apply_started(&mut self, cx: &mut Cx, reply: Reply) {
        // Only the start that is in flight clears it: a late answer must not let a second one begin.
        let own = self.starting == Some(reply.start);
        if own {
            self.starting = None;
        }
        // The server made the box whatever connection the answer came back on: it is recorded
        // first, as this desktop's, and only then is it decided what to show (rule 1).
        if let Ok(b) = &reply.result {
            cx.record_made(reply.server.clone(), b.id.clone(), crate::ledger::Purpose::Onboarding);
        }
        // The connection may have been replaced meanwhile; the server is what matters. A computer
        // that is gone, or another server at the same name, has nothing of this to show.
        let Some(live) = cx.host(&reply.host).filter(|h| h.server_key() == reply.server).map(|h| h.generation()) else {
            return;
        };
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&reply.host, &b.id);
                let wanted = BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]);
                let named = !meta_missing(&b, "Getting started", &wanted);
                cx.emit(Effect::BoxMade { host: reply.host.clone(), generation: live, sandbox: Box::new(b) });
                self.remember_id(cx, &target);
                // The person picked another computer while this was being made: the box stays
                // (and is named, and found by its tag), but it doesn't take over their choice or
                // the screen.
                let still_wanted = reply.picks == self.picks;
                if !still_wanted {
                    if !named {
                        self.spawn_meta(cx, &target, "Getting started", wanted, None);
                    }
                    cx.emit(Effect::RefreshHost(reply.host.clone()));
                    return;
                }
                self.reset_conversation(cx);
                self.remember_computer(cx, &target.host);
                self.set_agent(cx, &target);
                self.seen_request = false;
                self.go_live = true;
                if !named {
                    self.spawn_meta(cx, &target, "Getting started", wanted, None);
                }
                cx.emit(Effect::RefreshHost(reply.host.clone()));
                self.open_agent(cx, &target);
            }
            // The server won't let this box call the Discobox API: start it again the old way, where
            // the agent proposes and the person confirms.
            Err(e) if own && reply.with_api && refuses_api(&e.message) => {
                self.api_unavailable = true;
                self.start_on(cx, reply.host, reply.harness, reply.picks);
            }
            Err(e) => self.error = Some(format!("Couldn’t start onboarding. {}", e.message)),
        }
    }

    /// Step 2 is showing, on the onboarding box.
    pub fn on_agent(&self, v: &View) -> bool {
        v.page() == Page::Onboarding(Step::Agent) && v.selected.is_some() && v.selected == self.agent.as_ref()
    }

    /// Step 2: the onboarding box's terminal, under the conversation's header.
    pub fn open_agent(&mut self, cx: &mut Cx, target: &BoxRef) {
        // Each time the step opens, its terminal goes live once the box runs, whether the box was
        // just made, or the app restarted, or the step was left and reopened.
        self.go_live = true;
        self.note = None;
        // The box and the selection are set together, so the page can always draw.
        self.set_agent(cx, target);
        cx.emit(Effect::SelectBox(target.clone()));
        cx.emit(Effect::OpenPage(Page::Onboarding(Step::Agent)));
    }

    /// *Start it* on step 2: the Getting started box stopped (it idles out). Its terminal goes live
    /// again once it runs.
    pub fn resume(&mut self, cx: &mut Cx) {
        let Some(agent) = self.agent.clone() else { return };
        self.go_live = true;
        cx.emit(Effect::BoxAction(agent, "start"));
    }

    /// Notes that a request for the onboarding box has been seen, so *Read access* can settle, and
    /// reads the agent's proposal while its conversation shows.
    pub fn tick(&mut self, cx: &mut Cx, github: &crate::features::github::Github) {
        let Some(agent) = self.agent.clone() else { return };
        let now = cx.now;
        if cx.view().approvals_for_box(&agent.host, &agent.id) > 0 {
            self.seen_request = true;
        }
        self.copy_staged_files(cx);
        if self.created.is_none() {
            let v = cx.view();
            if self.agent_creates(&v)
                && let Some(manager) = self.handed_manager(&v)
            {
                // The agent made it and let go of it: it is the person's box now, and what Home lists.
                self.created = Some(manager);
            }
        }
        // The agent marked the proposal ready: ask, over whatever page shows (once for each).
        // What reopens it is the agent's proposal changing, not the person's own credential choice
        // or token edit (cx5:t12): that only changes what Create confirms, which has its own second.
        if let Some(sig) = self.ready_signature(&cx.view())
            && self.sheet_seen.as_ref() != Some(&sig)
        {
            self.sheet_seen = Some(sig);
            self.open_sheet(now);
            self.armed_for = self.confirmation(&cx.view(), github);
        } else if self.sheet
            && let Some(conf) = self.confirmation(&cx.view(), github)
            && self.armed_for.as_deref() != Some(conf.as_str())
        {
            // A local change under the open sheet: no new ask, but the changed Create counts its own second.
            self.arm_for(Some(conf), now);
        } else if self.ready_signature(&cx.view()).is_none() && !self.creating {
            // No longer ready: the sheet closes, and a proposal that is ready again is a new ask
            // that opens it with its guard started over (sec3:t11).
            self.sheet = false;
            self.sheet_seen = None;
        }
        // A box made a moment ago is still starting. Once it runs, its terminal goes live with the
        // keyboard in it, so the person can type to the agent.
        let (live, reread) = {
            let v = cx.view();
            let found = v.find_box(&agent);
            if self.go_live && self.on_agent(&v) {
                (
                    found.is_some_and(Sandbox::has_running_runtime),
                    found.is_some_and(|b| b.is_running() || b.is_transitioning()) && now >= self.reread_next,
                )
            } else {
                (false, false)
            }
        };
        if live {
            self.go_live = false;
            cx.emit(Effect::AttachTerminal(agent.clone()));
        } else if reread {
            // The listing we hold says this box is on its way up, or running without saying
            // so: don't trust it, read the box's state again until it is settled.
            self.reread_next = now + REREAD_EVERY;
            cx.emit(Effect::RefreshHost(agent.host.clone()));
        }
        // A read whose connection has ended or whose conversation has moved on will never be
        // answered to any use (its reply is dropped): forget it so a new one can start.
        let live = cx.host(&agent.host).map(|h| h.generation());
        if let Some((target, generation, attempt)) = self.proposal_reading.clone()
            && (Some(generation) != live || attempt != self.attempt || target != agent)
        {
            self.proposal_reading = None;
        }
        if self.proposal_reading.is_some() || self.proposal_next > now || self.created.is_some() {
            return;
        }
        let Some(h) = cx.host(&agent.host) else { return };
        if !h.find(&agent.id).is_some_and(|b| b.has_running_runtime()) {
            return;
        }
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let access =
            Access { client: h.transport().clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) };
        let generation = h.generation();
        let attempt = self.attempt;
        self.proposal_reading = Some((agent.clone(), generation, attempt));
        self.proposal_next = now + PROPOSAL_EVERY;
        cx.spawn(move || {
            let result = crate::net::transport::runtime().block_on(read_proposal(access));
            Msg::from(OnboardingMsg::Proposal(Box::new(ProposalReply { target: agent, generation, attempt, result })))
        });
    }
}
