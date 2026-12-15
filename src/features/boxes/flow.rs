use super::destroy;
use super::sheet::Run;
use super::*;

impl Boxes {
    pub fn can_act(&self, v: &View, target: &BoxRef, action: Action) -> bool {
        self.can_dispatch(v, target, action)
            && self.run.as_ref().is_none_or(|run| !run.targets.iter().any(|t| &t.id == target))
    }

    fn can_dispatch(&self, v: &View, target: &BoxRef, action: Action) -> bool {
        !self.is_pending(target)
            && v.host(&target.host).is_some_and(|h| {
                h.connection().is_connected()
                    && h.project_id().is_some()
                    && h.find(&target.id).is_some_and(|b| action.available(b))
            })
    }

    /// Run an explicit box action from the workspace or start prompt. An archive or a purge opens
    /// its sheet: nothing destroys a box on this path without the person pressing its button.
    pub fn act(&mut self, cx: &mut Cx, target: &BoxRef, action: &str, name: Option<String>) {
        let Some(action) = Action::parse(action).filter(|a| self.can_act(&cx.view(), target, *a)) else { return };
        if matches!(action, Action::Archive | Action::Purge) {
            self.open_sheet(&cx.view(), action, vec![target.clone()]);
            return;
        }
        self.dispatch(cx, target, action, name, None, None);
    }

    /// Archives boxes for one of the sanctioned automatic reasons (`destroy::Reason`).
    pub fn destroy(&mut self, cx: &mut Cx, destruction: Destruction) {
        for target in &destruction.targets {
            // The ledger decides, here, whether this box may be removed unasked.
            let Some(authorised) = destroy::authorise(cx, &target.host, &target.id, destruction.reason) else {
                continue;
            };
            if self.can_act(&cx.view(), target, Action::Archive) {
                self.dispatch(cx, target, Action::Archive, None, None, Some(authorised.into_confirmed()));
            }
        }
    }

    fn dispatch(
        &mut self,
        cx: &mut Cx,
        target: &BoxRef,
        action: Action,
        name: Option<String>,
        sheet: Option<u64>,
        confirmed: Option<Confirmed>,
    ) {
        let Some(h) = cx.host(&target.host) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let (client, generation) = (h.transport().clone(), h.generation());
        // Archiving and purging are asked for in one place, and only with a confirmation.
        let Some(req) = destroy::request(&project, target, action, confirmed.as_ref()) else { return };
        let action = action.id();
        self.pending.push((target.clone(), action.to_string()));
        if sheet.is_none() {
            let title = cx.view().box_title(target);
            cx.notice(format!("{} {title}…", present_participle(action)), false);
        }
        let (target, action) = (target.clone(), action.to_string());
        cx.spawn(move || {
            let mut req = req;
            if let Some(n) = name {
                req = req.named(n);
            }
            let result = crate::api::destroy::send(&client, &req).map(|_| ());
            BoxesMsg::Done { target, generation, action, sheet, result }.into()
        });
    }

    pub fn open_sheet(&mut self, v: &View, action: Action, ids: Vec<BoxRef>) {
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<_> = ids.into_iter().filter(|id| seen.insert(id.clone())).collect();
        let Some(first) = ids.first() else { return };
        if self.sheet.is_some()
            || ids.iter().any(|id| id.host != first.host || !self.can_act(v, id, action))
            || (ids.len() > 1 && !Action::BULK.contains(&action) && action != Action::Purge)
        {
            return;
        }
        let Some(host) = v.host(&first.host) else { return };
        let targets: Vec<_> = ids
            .into_iter()
            .filter_map(|id| {
                let b = host.find(&id.id)?;
                Some(Target { id, title: b.title().into(), pool: b.pool_id.clone() })
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let generation = host.generation();
        let computer = host.name().to_owned();
        let input = TextEdit::new(if action == Action::Rename { targets[0].title.as_str() } else { "" });
        self.sheet_id += 1;
        self.sheet = Some(ActionSheet {
            id: self.sheet_id,
            action,
            targets,
            computer,
            generation,
            input,
            started: None,
            progress: 0,
            summary: None,
            failure: None,
        });
    }

    pub fn submit(&mut self, cx: &mut Cx) {
        if !self.can_submit(&cx.view()) {
            return;
        }
        let Some(sheet) = self.sheet.as_mut() else { return };
        let name = (sheet.action == Action::Rename).then(|| sheet.input.text.trim().to_string());
        self.run = Some(Run {
            sheet: sheet.id,
            action: sheet.action,
            targets: sheet.targets.clone(),
            generation: sheet.generation,
            next: 0,
            accepted: 0,
            failures: Vec::new(),
        });
        sheet.started = Some(cx.now);
        sheet.failure = None;
        self.advance(cx, name);
    }

    fn advance(&mut self, cx: &mut Cx, name: Option<String>) {
        let Some(mut run) = self.run.take() else { return };
        while let Some(target) = run.targets.get(run.next) {
            let current = cx.host(&target.id.host).is_some_and(|h| h.generation() == run.generation);
            run.next += 1;
            if current && self.can_dispatch(&cx.view(), &target.id, run.action) {
                let id = target.id.clone();
                let (action, sheet) = (run.action, run.sheet);
                self.run = Some(run);
                self.dispatch(cx, &id, action, name, Some(sheet), Some(Confirmed::sheet()));
                return;
            }
            run.failures.push((target.title.clone(), "The box or connection changed. No request was sent.".into()));
        }
        self.finish(cx, run);
    }

    fn progress(&mut self, cx: &mut Cx, sheet: u64, target: &BoxRef, result: Result<(), ClientError>) {
        let Some(run) = self.run.as_mut().filter(|r| r.sheet == sheet) else { return };
        if let Err(error) = result {
            let title = run.targets[run.next - 1].title.clone();
            run.failures.push((title, error.message));
        } else {
            run.accepted += 1;
            cx.emit(Effect::Unpick(target.clone()));
        }
        if let Some(d) = self.sheet.as_mut().filter(|d| d.id == sheet) {
            d.progress = run.next;
        }
        self.advance(cx, None);
    }

    fn finish(&mut self, cx: &mut Cx, run: Run) {
        let count = run.targets.len();
        let summary = Summary { accepted: run.accepted, failures: run.failures };
        let failure_message = |title: &str, error: &str| {
            format!("{} “{title}”: {error} Check the box’s current state before trying again.", run.action.title())
        };
        if let Some(sheet) = self.sheet.as_mut().filter(|d| d.id == run.sheet) {
            if count > 1 && (run.action != Action::Purge || !summary.failures.is_empty()) {
                sheet.summary = Some(summary);
            } else if let Some((title, error)) = summary.failures.first() {
                sheet.failure = Some(failure_message(title, error));
            } else {
                self.sheet = None;
            }
        } else if let Some((title, error)) = summary.failures.first() {
            cx.notice(failure_message(title, error), true);
        }
        let host = &run.targets[0].id.host;
        if cx.host(host).is_some_and(|h| h.connection().is_connected() && h.generation() == run.generation) {
            cx.emit(Effect::RefreshHost(host.clone()));
        }
    }

    /// A computer's connection is being replaced: what was asked of it will never be answered.
    pub fn invalidate(&mut self, cx: &mut Cx, host: &str) {
        self.pending.retain(|(b, _)| b.host != host);
        if self.run.as_ref().is_some_and(|run| run.targets[0].id.host == host)
            && let Some(mut run) = self.run.take()
        {
            for target in &run.targets[run.next.saturating_sub(1)..] {
                run.failures
                    .push((target.title.clone(), "The connection changed. Check the box’s current state.".into()));
            }
            self.finish(cx, run);
        }
    }

    pub(super) fn done(
        &mut self,
        cx: &mut Cx,
        target: BoxRef,
        generation: u64,
        action: String,
        sheet: Option<u64>,
        result: Result<(), ClientError>,
    ) {
        if cx.host(&target.host).is_none_or(|h| h.generation() != generation) {
            if let Some(sheet) = sheet {
                self.progress(
                    cx,
                    sheet,
                    &target,
                    Err(ClientError::new("The connection changed. Check the box’s current state.")),
                );
            }
            return;
        }
        self.pending.retain(|(b, a)| !(b == &target && a == &action));
        if result.is_ok() && action == "start" {
            cx.emit(Effect::GoLiveIfSelected(target.clone()));
        }
        if result.is_ok() && action == "archive" {
            self.archived(&cx.view(), &target);
        }
        if let Some(sheet) = sheet {
            if result.is_ok() && action == "purge" {
                self.picks.retain(|t| t != &target);
                cx.emit(Effect::Purged(target.clone()));
            }
            self.progress(cx, sheet, &target, result);
            return;
        }
        match result {
            Ok(()) => {
                let title = cx.view().box_title(&target);
                cx.notice(format!("{} {title}.", past_tense(&action)), false);
                cx.emit(Effect::RefreshHost(target.host.clone()));
            }
            Err(e) => cx.notice(e.message, true),
        }
    }
}
