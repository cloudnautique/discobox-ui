use super::*;

impl Harness {
    pub fn signin(&self) -> Option<&SignIn> {
        self.signin.current.as_ref()
    }

    /// The box the sign-in is using, once it has one.
    pub(in crate::features::harness) fn signin_box_id(&self) -> Option<&str> {
        self.signin.current.as_ref().and_then(|f| f.box_id.as_deref())
    }

    /// The sign-in page is showing, on its box.
    pub fn on_signin(&self, v: &View) -> bool {
        v.page() == Page::SignIn && self.signin.current.is_some()
    }

    /// A sign-in for this harness is under way.
    pub fn signing_in(&self, host: &str, harness: &str) -> bool {
        self.signin().is_some_and(|s| s.host == host && s.harness == harness)
    }

    /// *Sign X in*: makes a box on the harness and opens its terminal. Pressed again while one is
    /// under way, it goes back to that one.
    pub fn start_signin(&mut self, cx: &mut Cx, host: &str, harness: &str) {
        if self.signing_in(host, harness) {
            self.show_signin(cx);
            return;
        }
        if self.signin().is_some() {
            return;
        }
        let (name, generation, from, now, earlier) = {
            let v = cx.view();
            let Some(h) = v.host(host).filter(|h| h.connection.is_connected()) else { return };
            let Some(config) =
                self.configs(host).and_then(|c| c.configs().as_ref()).and_then(|c| c.iter().find(|c| c.id == harness))
            else {
                return;
            };
            if h.project_id.is_none() {
                return;
            }
            let earlier = v.ledger.ids(&h.server_key(), crate::ledger::Purpose::Signin);
            (config.name.clone(), h.generation, v.page(), v.now, earlier)
        };
        self.signin.runs += 1;
        let run = self.signin.runs;
        self.signin.current = Some(SignIn {
            host: host.to_owned(),
            harness: harness.to_owned(),
            name,
            phase: Phase::Starting,
            box_id: None,
            error: None,
            preview: None,
            unsupported: false,
            go_live: true,
            generation,
            run,
            reading: false,
            op: 0,
            next: 0.0,
            started: now,
            ending: None,
            from: if from == Page::SignIn { Page::Home } else { from },
            earlier,
        });
        cx.emit(Effect::Deselect);
        cx.emit(Effect::OpenPage(Page::SignIn));
        self.spawn_signin_create(cx);
    }

    fn show_signin(&self, cx: &mut Cx) {
        if let Some(target) = self.signin().and_then(SignIn::target) {
            cx.emit(Effect::SelectBox(target));
        }
        cx.emit(Effect::OpenPage(Page::SignIn));
    }

    fn spawn_signin_create(&mut self, cx: &mut Cx) {
        let Some(flow) = self.signin.current.as_mut() else { return };
        flow.phase = Phase::Starting;
        flow.error = None;
        let (host, harness, name, run) = (flow.host.clone(), flow.harness.clone(), flow.name.clone(), flow.run);
        let Some(h) = cx.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (api, generation, server) = (crate::api::Api::new(h.client.clone(), project), h.generation, h.server_key());
        let new = crate::api::NewBox {
            harness: Some(harness),
            name: Some(format!("Sign in to {name}")),
            tags: Some(BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())])),
            ..Default::default()
        };
        cx.spawn(move || {
            let result = api.boxes().create(new).map(Box::new).map_err(crate::client::ClientError::from);
            Msg::from(super::super::HarnessMsg::SignIn(Box::new(Update::Created {
                host,
                generation,
                server,
                run,
                result,
            })))
        });
    }

    pub(in crate::features::harness) fn apply_signin(&mut self, cx: &mut Cx, update: Update) {
        let (host, mut generation, run) = match &update {
            Update::Created { host, generation, run, .. }
            | Update::Changes { host, generation, run, .. }
            | Update::Saved { host, generation, run, .. }
            | Update::Removed { host, generation, run, .. } => (host.clone(), *generation, *run),
        };
        // The server made the box whatever connection the answer came back on: it is recorded
        // first, as this desktop's, and only then is it decided what to show (rule 1). If the same
        // server is still there, the answer is read as if it had come over the current connection.
        if let Update::Created { server, result, .. } = &update {
            if let Ok(b) = result {
                cx.record_made(server.clone(), b.id.clone(), crate::ledger::Purpose::Signin);
            }
            if let Some(h) = cx.host(&host).filter(|h| h.server_key() == *server) {
                generation = h.generation;
            }
        }
        if cx.host(&host).is_none_or(|h| h.generation != generation) {
            // The connection changed, so the answer is dropped and what it was about is unknown.
            // The box we made, if we know it, still exists: it is kept, so nothing is left behind
            // and no second one is made, and the read it was waiting on is asked again.
            if let Some(flow) = self.signin.current.as_mut().filter(|f| f.run == run) {
                // Only the operation under way (the latest read or save) says anything about where
                // the flow stands; an older answer from the old connection is just dropped.
                let latest = match &update {
                    Update::Changes { op, .. } | Update::Saved { op, .. } => *op == flow.op,
                    _ => true,
                };
                if !latest {
                    return;
                }
                flow.reading = false;
                flow.next = 0.0;
                let changed = "The connection changed.";
                match (flow.phase, flow.box_id.is_some()) {
                    (Phase::Saving, _) if !matches!(update, Update::Saved { .. }) => {}
                    (Phase::Saving, _) => {
                        flow.phase = Phase::Ready;
                        flow.error = Some((
                            Retry::Save,
                            format!("{changed} It isn’t known whether the sign-in was saved. Try saving it again."),
                        ));
                    }
                    (Phase::Removing, _) => {
                        flow.error = Some((
                            Retry::Remove,
                            format!(
                                "{changed} The sign-in box may still be in your boxes as “Sign in to {}”.",
                                flow.name
                            ),
                        ));
                    }
                    // The box is known: keep it and read it again.
                    (Phase::Signing | Phase::Ready, true) => {}
                    (_, true) => flow.error = Some((Retry::Start, format!("{changed} Reading the sign-in again."))),
                    // Not known whether the box was made: try again looks for it before making one.
                    (_, false) => {
                        flow.phase = Phase::Starting;
                        flow.error = Some((Retry::Start, format!("{changed} Try again.")));
                    }
                }
            }
            return;
        }
        let Some(flow) = self.signin.current.as_mut().filter(|f| f.run == run) else {
            // A cancelled or replaced sign-in: a box it made still has to go, and once it has, it
            // leaves the ledger.
            match update {
                Update::Created { result: Ok(b), .. } => self.remove_orphan(cx, &host, &b.id),
                Update::Removed { orphan: Some(id), result: Ok(()), .. } => {
                    if let Some(h) = cx.host(&host) {
                        cx.emit(Effect::LedgerForget { address: h.server_key(), id });
                    }
                }
                _ => {}
            }
            return;
        };
        match update {
            Update::Created { result, .. } => match result {
                Ok(b) => {
                    let target = BoxRef::new(&host, &b.id);
                    let name = format!("Sign in to {}", flow.name);
                    let tags = BTreeMap::from([(TAG.to_owned(), crate::ledger::desktop_id().to_owned())]);
                    let named = b.title() == name && b.tag(TAG).is_some();
                    flow.box_id = Some(b.id.clone());
                    flow.phase = Phase::Signing;
                    flow.started = cx.now;
                    flow.go_live = true;
                    cx.emit(Effect::BoxMade { host: host.clone(), generation, sandbox: b });
                    if !named {
                        cx.emit(Effect::NameBox { target, name, tags });
                    }
                    cx.emit(Effect::RefreshHost(host));
                    self.show_signin(cx);
                }
                Err(e) => {
                    flow.error = Some((Retry::Start, format!("Couldn’t start the sign-in. {}", e.message)));
                }
            },
            // An answer to a read or save that is no longer the latest is dropped, whatever phase
            // the flow is in now: a save that failed and was tried again must not be undone by the
            // first one's late answer, nor a save under way reopened by an older read.
            Update::Changes { op, .. } | Update::Saved { op, .. } if op != flow.op => {}
            Update::Changes { result, .. } => {
                flow.reading = false;
                if flow.phase != Phase::Signing && flow.phase != Phase::Ready {
                    return;
                }
                match result {
                    Ok((fingerprint, changes)) => {
                        if matches!(flow.error, Some((Retry::Start, _))) {
                            flow.error = None;
                        }
                        flow.unsupported = changes["state"] == "unsupported" && candidate(&changes).is_none();
                        if saveable(&changes) {
                            flow.preview = Some((fingerprint, changes));
                            flow.phase = Phase::Ready;
                            flow.error = None;
                        } else if flow.phase == Phase::Ready {
                            // What was pending is gone: back to waiting for the sign-in.
                            flow.preview = None;
                            flow.phase = Phase::Signing;
                        }
                    }
                    // A read that failed isn't the end of the sign-in: say so and read again.
                    Err(e) => {
                        flow.error = Some((Retry::Start, format!("Couldn’t check for the sign-in. {}", e.message)))
                    }
                }
            }
            Update::Saved { result, .. } => match result {
                Ok(()) => {
                    flow.ending = Some(Ending::Saved);
                    self.spawn_signin_removal(cx);
                }
                Err(e) => {
                    flow.phase = Phase::Ready;
                    flow.error = Some((Retry::Save, format!("Couldn’t save the sign-in. {}", e.message)));
                }
            },
            Update::Removed { result, .. } => match result {
                Ok(()) => {
                    if let (Some(id), Some(h)) = (flow.box_id.clone(), cx.host(&host)) {
                        let address = h.server_key();
                        cx.emit(Effect::LedgerForget { address, id });
                    }
                    self.finish_signin(cx)
                }
                Err(e) => {
                    flow.phase = Phase::Removing;
                    flow.error = Some((
                        Retry::Remove,
                        format!(
                            "The sign-in box couldn’t be removed. {} It’s in your boxes as “Sign in to {}”.",
                            e.message, flow.name
                        ),
                    ));
                }
            },
        }
    }

    /// *Save this sign-in*: saves the change the person was shown, then removes the box.
    pub fn save_signin(&mut self, cx: &mut Cx) {
        let Some(flow) = self.signin.current.as_mut() else { return };
        if flow.phase != Phase::Ready && !matches!(flow.error, Some((Retry::Save, _))) {
            return;
        }
        let (Some((fingerprint, changes)), Some(box_id)) = (flow.preview.clone(), flow.box_id.clone()) else { return };
        let Some(candidate) = candidate(&changes).map(str::to_owned) else { return };
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        // Only once the computer can be asked does the save begin; else the flow would wait in
        // Saving for an answer that can't come, and Cancel is refused there.
        let reached = cx.host(&host).filter(|h| h.connection.is_connected()).and_then(|h| {
            let project = h.project_id.clone()?;
            Some((project, h.client.clone(), h.generation))
        });
        let Some(flow) = self.signin.current.as_mut() else { return };
        let Some((project, client, generation)) = reached else {
            flow.error =
                Some((Retry::Save, "Couldn’t save the sign-in: the computer isn’t connected. Try again.".into()));
            return;
        };
        flow.phase = Phase::Saving;
        flow.error = None;
        // Any read still in flight is now stale.
        flow.op += 1;
        flow.reading = false;
        let op = flow.op;
        let mut request = Request::new(Operation::SaveHarnessChanges).project(project).sandbox(&box_id);
        request.harness_id = Some(harness);
        request.payload = Some(json!({"candidateId": candidate, "fingerprint": fingerprint}));
        cx.spawn(move || {
            let result = client.perform(&request).map(drop);
            Msg::from(super::super::HarnessMsg::SignIn(Box::new(Update::Saved { host, generation, run, op, result })))
        });
    }

    /// *Cancel*: discards what was pending and removes the box. Nothing is saved.
    pub fn cancel_signin(&mut self, cx: &mut Cx) {
        let Some(flow) = self.signin.current.as_mut() else { return };
        if flow.box_id.is_none() {
            // Nothing made yet, or it failed to start: just leave. A box still being made is
            // removed when it arrives.
            self.finish_signin_as(cx, Ending::Cancelled);
            return;
        }
        match flow.phase {
            Phase::Signing | Phase::Ready => {}
            // The box couldn't be removed: leave it, as the message said where to find it.
            Phase::Removing if flow.error.is_some() => {
                self.finish_signin(cx);
                return;
            }
            _ => return,
        }
        flow.ending = Some(Ending::Cancelled);
        self.spawn_signin_removal(cx);
    }

    /// *Try again*, after a failure.
    pub fn retry_signin(&mut self, cx: &mut Cx) {
        let Some((retry, _)) = self.signin.current.as_ref().and_then(|f| f.error.clone()) else { return };
        match retry {
            Retry::Start => {
                let Some(flow) = self.signin.current.as_mut() else { return };
                if flow.box_id.is_some() {
                    // Only a failed read: the box is there; read again now.
                    flow.error = None;
                    flow.next = 0.0;
                } else if let Some(found) = self.find_signin_box(&cx.view()) {
                    // A box the lost answer was about: use it instead of making a second.
                    let target = BoxRef::new(&found.0, &found.1);
                    let now = cx.now;
                    if let Some(flow) = self.signin.current.as_mut() {
                        flow.box_id = Some(found.1);
                        flow.phase = Phase::Signing;
                        flow.error = None;
                        flow.started = now;
                        flow.go_live = true;
                    }
                    cx.emit(Effect::SelectBox(target));
                } else {
                    self.spawn_signin_create(cx);
                }
            }
            Retry::Save => self.save_signin(cx),
            Retry::Remove => {
                if let Some(flow) = self.signin.current.as_mut() {
                    flow.error = None;
                }
                self.spawn_signin_removal(cx);
            }
        }
    }

    /// A live sign-in box for this flow's harness on its computer that the flow doesn't know yet,
    /// for when the answer to making it was lost.
    fn find_signin_box(&self, v: &View) -> Option<(String, String)> {
        let flow = self.signin()?;
        let name = format!("Sign in to {}", flow.name);
        let h = v.host(&flow.host)?;
        h.boxes
            .iter()
            .find(|b| {
                // Only a box this desktop recorded making: another desktop's live sign-in is not ours.
                v.ledger.has(&h.server_key(), &b.id, crate::ledger::Purpose::Signin)
                    // And one an earlier flow left is that flow's, not this one's (cx:t5).
                    && !flow.earlier.contains(&b.id)
                    && b.tag(TAG).is_some()
                    && b.title() == name
                    && b.config.harness_config_id.as_deref() == Some(flow.harness.as_str())
                    && !b.is_archived()
                    && !b.is_deleted()
            })
            .map(|b| (h.id.clone(), b.id.clone()))
    }

    /// Discards a candidate that is still pending (best effort), then archives and purges the box.
    fn spawn_signin_removal(&mut self, cx: &mut Cx) {
        let Some((flow_host, box_id)) =
            self.signin.current.as_ref().and_then(|f| Some((f.host.clone(), f.box_id.clone()?)))
        else {
            return;
        };
        // Never remove a box this desktop didn't make (it may be another desktop's live sign-in).
        let ours = {
            let v = cx.view();
            v.host(&flow_host).is_some_and(|h| v.ledger.has(&h.server_key(), &box_id, crate::ledger::Purpose::Signin))
        };
        let Some(flow) = self.signin.current.as_mut() else { return };
        if !ours {
            flow.error = None;
            self.finish_signin(cx);
            cx.notice("The sign-in box was left alone: this desktop didn’t make it, so it won’t remove it.", false);
            return;
        }
        flow.phase = Phase::Removing;
        flow.error = None;
        let discard = (flow.ending == Some(Ending::Cancelled)).then(|| flow.preview.clone()).flatten().and_then(
            |(fingerprint, changes)| {
                (changes["state"] == "pending")
                    .then(|| candidate(&changes).map(|c| json!({"candidateId": c, "fingerprint": fingerprint})))
                    .flatten()
            },
        );
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        let Some(h) = cx.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let removal =
            crate::features::boxes::destroy::authorise(cx, &host, &box_id, crate::features::boxes::Reason::SignIn);
        cx.spawn(move || {
            if let Some(payload) = discard {
                let mut request = Request::new(Operation::DiscardHarnessChanges).project(&project).sandbox(&box_id);
                request.harness_id = Some(harness);
                request.payload = Some(payload);
                // The box is going either way; a change that can't be discarded goes with it.
                let _ = client.perform(&request);
            }
            let result = super::super::check::remove(&client, &project, removal.as_ref());
            Msg::from(super::super::HarnessMsg::SignIn(Box::new(Update::Removed {
                host,
                generation,
                run,
                orphan: None,
                result,
            })))
        });
    }

    /// A box a sign-in made after the person had already left it.
    fn remove_orphan(&self, cx: &mut Cx, host: &str, box_id: &str) {
        let Some(h) = cx.host(host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation, host, box_id) = (h.client.clone(), h.generation, host.to_owned(), box_id.to_owned());
        let removal =
            crate::features::boxes::destroy::authorise(cx, &host, &box_id, crate::features::boxes::Reason::SignIn);
        cx.spawn(move || {
            // Run 0 is no sign-in's: the answer is dropped, and the box is gone either way.
            let result = super::super::check::remove(&client, &project, removal.as_ref());
            Msg::from(super::super::HarnessMsg::SignIn(Box::new(Update::Removed {
                host,
                generation,
                run: 0,
                orphan: Some(box_id),
                result,
            })))
        });
    }

    fn finish_signin(&mut self, cx: &mut Cx) {
        let ending = self.signin.current.as_ref().and_then(|f| f.ending).unwrap_or(Ending::Cancelled);
        self.finish_signin_as(cx, ending);
    }

    fn finish_signin_as(&mut self, cx: &mut Cx, ending: Ending) {
        let Some(flow) = self.signin.current.take() else { return };
        if let Some(id) = &flow.box_id {
            cx.emit(Effect::BoxRemoved { host: flow.host.clone(), id: id.clone() });
        }
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
        cx.emit(Effect::OpenPage(if matches!(flow.from, Page::Box | Page::SignIn) { Page::Home } else { flow.from }));
        if ending == Ending::Saved {
            // Reads the harness's configs and login again, so it shows *Signed in* without waiting.
            cx.emit(Effect::RereadHarness { host: flow.host.clone(), harness: flow.harness.clone() });
            cx.notice(format!("{} is signed in. Every box that runs it has the sign-in.", flow.name), false);
        } else {
            cx.notice(format!("Sign-in to {} cancelled. Nothing was saved.", flow.name), false);
        }
        cx.emit(Effect::RefreshHost(flow.host.clone()));
    }

    /// Watches the sign-in box: its terminal goes live once it runs, and its pending change is
    /// read while the person signs in.
    pub(in crate::features::harness) fn tick_signin(&mut self, cx: &mut Cx) {
        let Some(flow) = self.signin.current.as_ref() else { return };
        let Some(target) = flow.target() else { return };
        let now = cx.now;
        let (running, on_signin) = {
            let v = cx.view();
            (v.find_box(&target).is_some_and(Sandbox::has_running_runtime), self.on_signin(&v))
        };
        if flow.go_live && running && on_signin {
            if let Some(flow) = self.signin.current.as_mut() {
                flow.go_live = false;
            }
            // The terminal attaches a moment later: it asks for the keyboard once it is shown.
            cx.emit(Effect::AttachTerminal(target.clone()));
        }
        let Some(flow) = self.signin.current.as_mut() else { return };
        if !running || flow.reading || flow.next > now || !matches!(flow.phase, Phase::Signing | Phase::Ready) {
            return;
        }
        flow.reading = true;
        flow.op += 1;
        let op = flow.op;
        flow.next = now + POLL_SECONDS;
        let (host, harness, run) = (flow.host.clone(), flow.harness.clone(), flow.run);
        let Some(h) = cx.host(&host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation) = (h.client.clone(), h.generation);
        let mut request = Request::new(Operation::HarnessChanges).project(project).sandbox(&target.id);
        request.harness_id = Some(harness);
        cx.spawn(move || {
            let result = client
                .perform(&request)
                .and_then(|body| decode::<Value>(Operation::HarnessChanges, &body))
                .map(|reply| (reply["fingerprint"].as_str().unwrap_or_default().to_owned(), reply["changes"].clone()));
            Msg::from(super::super::HarnessMsg::SignIn(Box::new(Update::Changes { host, generation, run, op, result })))
        });
    }

    pub fn signin_wake(&self) -> Option<f64> {
        let flow = self.signin()?;
        matches!(flow.phase, Phase::Signing | Phase::Ready).then_some(flow.next)
    }

    /// `unsupported` for long enough that the person should be told.
    pub fn signin_cannot_watch(&self, v: &View) -> bool {
        self.signin().is_some_and(|f| f.unsupported && v.now - f.started >= UNSUPPORTED_SECONDS)
    }
}
