use super::*;

/// A harness the computers in scope offer.
pub struct Offered<'a> {
    pub(crate) host: &'a str,
    pub(crate) config: &'a HarnessConfig,
    /// The harness new managers run.
    is_default: bool,
}

/// Every connected computer in scope has been read, so "no onboarding box" is an answer and not
/// a reconnect in progress.
pub(super) fn inventory_settled(v: &View) -> bool {
    let mut connected = v.scoped_hosts().filter(|h| h.connection().is_connected()).peekable();
    connected.peek().is_some() && connected.all(|h| h.loaded())
}

impl Onboarding {
    /// Every harness the connected computers in scope offer, set up or not.
    pub fn offered_harnesses<'a>(&self, v: &View<'a>) -> Vec<Offered<'a>> {
        let mut out = Vec::new();
        for h in v.scoped_hosts().filter(|h| h.connection().is_connected()) {
            let Some(state) = v.configs(h.id()) else { continue };
            for config in state.configs().iter().flatten() {
                out.push(Offered { host: h.id(), config, is_default: state.default().as_deref() == Some(&config.id) });
            }
        }
        out
    }

    /// The computer a new manager runs on: the one in scope, else the one whose harness is picked
    /// on step 1 (the last one used, until another is picked), else the first with a harness.
    pub fn computer(&self, v: &View) -> Option<String> {
        self.harness(v).map(|(host, _)| host)
    }

    /// The computers in scope that are connected, in order: what step 1 offers to run a manager on.
    pub fn computers(&self, v: &View) -> Vec<(String, String)> {
        v.scoped_hosts()
            .filter(|h| h.connection().is_connected())
            .map(|h| (h.id().to_owned(), h.name().to_owned()))
            .collect()
    }

    /// The harness step shows this one: the one picked, else the last computer used (its default,
    /// else its first set-up harness), else the default, else the first that is set up, else the
    /// first offered.
    pub fn harness(&self, v: &View) -> Option<(String, String)> {
        let offered = self.offered_harnesses(v);
        let set_up = |o: &&Offered| o.config.configured != Some(false);
        let picked =
            self.chosen.as_ref().and_then(|(host, id)| offered.iter().find(|o| o.host == host && o.config.id == *id));
        let remembered = v.prefs.shell_onboarding_computer.as_deref();
        let there = |o: &&Offered| remembered == Some(o.host);
        // A computer the person picked that is connected but offers nothing yet (its harnesses are
        // still loading, or it has none) is the answer: nothing to start, not another computer's.
        if picked.is_none()
            && remembered.is_some_and(|r| {
                self.computers(v).iter().any(|(id, _)| id == r) && !offered.iter().any(|o| o.host == r)
            })
        {
            return None;
        }
        picked
            .or_else(|| offered.iter().find(|o| there(o) && o.is_default && set_up(o)))
            .or_else(|| offered.iter().find(|o| there(o) && set_up(o)))
            .or_else(|| offered.iter().find(|o| there(o)))
            .or_else(|| offered.iter().find(|o| o.is_default && set_up(o)))
            .or_else(|| offered.iter().find(set_up))
            .or_else(|| offered.first())
            .map(|o| (o.host.to_owned(), o.config.id.clone()))
    }

    /// Step 1's computer picker: a new manager runs on this one. Its default harness comes with it.
    pub fn choose_computer(&mut self, cx: &mut Cx, host: &str) {
        if !self.computers(&cx.view()).iter().any(|(id, _)| id == host) {
            return;
        }
        self.remember_computer(cx, host);
        self.picks += 1;
        self.chosen = None;
        self.note = None;
    }

    pub(super) fn remember_computer(&self, cx: &mut Cx, host: &str) {
        if cx.prefs().shell_onboarding_computer.as_deref() != Some(host) {
            cx.patch_prefs(|p| p.shell_onboarding_computer = Some(host.to_owned()));
        }
    }

    /// *Continue it on <computer>*: the Getting started box there is the one to go on with.
    pub fn continue_on(&mut self, cx: &mut Cx, host: &str) {
        self.choose_computer(cx, host);
        let v = cx.view();
        let go = self.computer(&v).as_deref() == Some(host) && self.found_box(&v).is_some();
        if go {
            self.start(cx);
        }
    }

    /// One line for the diagnostics log: every box that could be the onboarding box, which rule
    /// matched it (recorded id, tag or name) or why it didn't count, and what was decided.
    pub(super) fn resolution(&self, v: &View) -> String {
        let mut parts = Vec::new();
        let mut others = 0;
        let connected: Vec<&Host> = v.scoped_hosts().filter(|h| h.connection().is_connected()).collect();
        for h in &connected {
            let recorded = v.prefs.onboarding_box.get(h.id());
            for b in h.boxes() {
                let by_pref = recorded == Some(&b.id);
                let by_tag = b.tag(TAG) == Some(crate::ledger::desktop_id());
                let by_name = b.title() == "Getting started";
                if !(by_pref || by_tag || by_name) && !b.title().to_lowercase().contains("getting started") {
                    others += 1;
                    continue;
                }
                let tags: Vec<String> = b
                    .meta
                    .as_ref()
                    .and_then(|m| m.tags.as_ref())
                    .map(|t| t.keys().cloned().collect())
                    .unwrap_or_default();
                let rules: Vec<&str> = [(by_pref, "pref id"), (by_tag, "tag"), (by_name, "name")]
                    .into_iter()
                    .filter_map(|(on, n)| on.then_some(n))
                    .collect();
                let verdict = if b.is_archived() {
                    "not counted: archived".to_owned()
                } else if rules.is_empty() {
                    "not counted: no rule matched (name differs, no tag, not the recorded id)".to_owned()
                } else {
                    format!("matched by {}", rules.join("+"))
                };
                parts.push(format!(
                    "[{} {} name={:?} tags={:?} state={} display={} archived={}: {verdict}]",
                    h.id(),
                    b.id,
                    b.title(),
                    tags,
                    b.runtime.state,
                    b.runtime.display_state.as_deref().unwrap_or("-"),
                    b.is_archived()
                ));
            }
        }
        let decision = match self.found_box(v) {
            Some((b, name)) => format!("chose {} ({name:?})", b.id),
            None if connected.is_empty() => "none: no computer is connected".to_owned(),
            None if !inventory_settled(v) => "none: the inventory isn't read yet".to_owned(),
            None if parts.is_empty() => "none: no task is named, tagged or recorded as onboarding".to_owned(),
            None => "none: every candidate was refused (see above)".to_owned(),
        };
        let agent = self.agent.as_ref().map_or("-", |a| a.id.as_str());
        format!(
            "resolve session_agent={agent} recorded={:?} candidates={} others={others} -> {decision}",
            v.prefs.onboarding_box,
            if parts.is_empty() { "none".to_owned() } else { parts.join(" ") }
        )
    }

    /// Picks the harness on step 1. Not while its check is running.
    pub fn choose_harness(&mut self, cx: &mut Cx, host: &str, id: &str) {
        let v = cx.view();
        let known = self.offered_harnesses(&v).iter().any(|o| o.host == host && o.config.id == id);
        let running = self.chosen.as_ref().or(self.harness(&v).as_ref()).is_some_and(|(h, i)| {
            v.harness_check(h, i).is_some_and(|c| c.outcome() == crate::features::harness::Outcome::Running)
        });
        if known && !running {
            self.chosen = Some((host.to_owned(), id.to_owned()));
            self.picks += 1;
            self.remember_computer(cx, host);
        }
    }
}
