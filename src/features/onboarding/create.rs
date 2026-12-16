use super::*;

pub struct CreatedReply {
    pub(super) host: String,
    pub(super) generation: u64,
    /// Which server it was asked of (`Host::server_key`).
    pub(super) server: String,
    /// The project it was asked in: a secret or a box made there belongs only there.
    pub(super) project: String,
    /// The conversation the create was made from, and the proposal it approved.
    pub(super) source: Source,
    pub(super) proposal: Proposal,
    pub(super) staged: Option<Staged>,
    /// The GitHub secret made from a pasted token, id and name.
    pub(super) made: Option<(String, String)>,
    /// Why the secret this one replaced could not be deleted, when it couldn't.
    pub(super) left_behind: Vec<(String, String)>,
    /// The tags the box is to have, its hue among them: the create can't carry them (cc:F13).
    pub(super) tags: BTreeMap<String, String>,
    pub(super) result: Result<Sandbox>,
}

/// Naming and tagging a box after the server made it, and whose it is.
pub struct MetaReply {
    host: String,
    generation: u64,
    server: String,
    /// The project the naming was sent in: the answer counts only while the computer is still on it.
    project: String,
    target: BoxRef,
    /// Set for the manager's box: the conversation that made it.
    manager: Option<Source>,
    result: Result<()>,
}

/// The Getting started conversation a create belongs to: its box, whether the box was only
/// adopted by name, and which attempt of the conversation it was. Work that outlives a switch of
/// computer or box finishes against this, never against whatever is current.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub(super) agent: BoxRef,
    pub(super) adopted: bool,
    pub(super) attempt: u64,
}

/// A box the server made that still needs its name and tags.
#[derive(Clone)]
pub struct MetaPending {
    source: Source,
    target: BoxRef,
    name: String,
    tags: BTreeMap<String, String>,
    /// The server and project the box was made on: a retry goes only there (cx5:t1).
    owner: (String, String),
}

/// True when the box the server returned lacks the name or one of the tags we meant it to have.
pub(super) fn meta_missing(b: &Sandbox, name: &str, tags: &BTreeMap<String, String>) -> bool {
    let has_tags =
        tags.iter().all(|(k, v)| b.meta.as_ref().and_then(|m| m.tags.as_ref()).and_then(|t| t.get(k)) == Some(v));
    let has_name = name.is_empty() || b.meta.as_ref().and_then(|m| m.name.as_deref()) == Some(name);
    !(has_tags && has_name)
}

/// The secret a create saved and the earlier ones it couldn't delete, as `(id, name)` and `(id, why)`.
type Kept<'a> = (&'a Option<(String, String)>, &'a [(String, String)]);

impl Onboarding {
    /// *Create it*: the manager, as you, a box of its own (not a child of the onboarding box),
    /// tagged `manager`, `factory` and `repo`, with the Discobox API on. Once: pressing it again changes
    /// nothing, and after a failure it only finishes what failed (no second box). `hue` is the next
    /// in the managers' order; the GitHub choice is read, never changed, here.
    pub fn create(&mut self, cx: &mut Cx, github: &Github, hue: &'static str, shown: Option<&str>) {
        let (Some(proposal), Some(source)) = (self.proposal.clone().filter(Proposal::can_create), self.source()) else {
            return;
        };
        let agent = source.agent.clone();
        // A saved secret being deleted is neither reused nor replaced until that is done.
        if self.creating || self.created.is_some() || github.discarding() {
            return;
        }
        // What was on screen is what is created: a proposal the agent rewrote since is shown again.
        // A press that carries nothing it showed can't say what it agreed to: it is refused.
        if shown.is_none_or(|shown| self.confirmation(&cx.view(), github).as_deref() != Some(shown)) {
            self.create_error =
                Some("The proposal changed while you were looking. Check it again, then create it.".into());
            return;
        }
        // A naming that can't be retried where the computer is now is dropped, not refused again:
        // the box stays as the server made it, and the person is told (F2).
        if self.naming_blocked(&cx.view()) {
            self.manager_meta = None;
            self.create_error = None;
            cx.notice(
                "Dismissed. The manager’s task was made but never named; it is still on its computer. Refresh to find it there.",
                false,
            );
            return;
        }
        // A token to paste that isn't there, or a picked secret that has gone, waits.
        let Some(plan) = github.plan(self.reach().as_ref()) else { return };
        let Some(h) = cx.host(&agent.host).filter(|h| h.connection().is_connected()) else { return };
        // The box exists and only its name and tags failed: finish those, don't make a second box.
        if let Some(pending) = self.manager_meta.clone() {
            self.creating = true;
            self.create_error = None;
            self.spawn_meta_owned(
                cx,
                &pending.target,
                &pending.name,
                pending.tags,
                Some(pending.source),
                Some(pending.owner),
            );
            return;
        }
        let Some(harness) = h.find(&agent.id).and_then(|b| b.config.harness_config_id.clone()) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let (host, generation, server) = (h.id().to_owned(), h.generation(), h.server_key());
        let asked_in = project.clone();
        // The agent's edited files are read now, while its box still runs: it is archived once the
        // manager exists.
        let stage_from = (!proposal.files.is_empty()).then(|| {
            let project = project.clone();
            (
                Access {
                    client: h.transport().clone(),
                    project,
                    sandbox: agent.id.clone(),
                    progress: Arc::new(|_| {}),
                },
                proposal.files.clone(),
            )
        });
        let api = Api::new(h.transport().clone(), project.clone());
        let mut new = NewBox { harness: Some(harness), name: Some(proposal.name.clone()), ..NewBox::default() };
        // The box starts from its own configuration repository, else the one it was seeded from.
        // A new configuration repository isn't there to read yet, and a private one may not be
        // readable by this computer's Git: the public seed it was copied from starts the box.
        (new.repository, new.repository_fallback) = source_choice(&proposal);
        new.discobox_api = Some(true);
        new.prompt = Some(manager_prompt(&proposal));
        // Its hue is the next in order, kept as a server tag so every desktop draws the same one.
        let mut tags = manager_tags(&proposal);
        tags.insert(crate::features::managers::HUE_TAG.to_owned(), hue.to_owned());
        new.tags = Some(tags.clone());
        self.creating = true;
        self.create_error = None;
        let repo = proposal.repo.clone();
        let reach = crate::features::github::Reach::of(&proposal);
        cx.spawn(move || {
            // The files come first, whole: if any can't be read, no manager is made and the Getting
            // started box (which holds them) is left alone.
            let staged = match stage_from {
                Some((access, files)) => crate::net::transport::runtime().block_on(stage_files(access, &files)),
                None => Ok(None),
            };
            let (staged, made, left_behind, result) = match staged {
                Err(e) => (None, None, Vec::new(), Err(e)),
                Ok(staged) => {
                    // The secret (from a pasted token) is made first; the box then carries its binding.
                    let (made, left_behind, created) =
                        crate::features::github::create_with_access(&api, &repo, &reach, new, plan);
                    (staged, made, left_behind, created)
                }
            };
            Msg::from(OnboardingMsg::Created(Box::new(CreatedReply {
                host,
                generation,
                server,
                project: asked_in,
                source,
                proposal,
                staged,
                made,
                left_behind,
                tags,
                result,
            })))
        });
    }

    pub(super) fn apply_created(&mut self, cx: &mut Cx, reply: CreatedReply) {
        // What the create was made from decides where its result lands: only the conversation
        // still on screen takes the secret, the staged files and the page.
        let current = reply.source.attempt == self.attempt && self.owner.as_ref() == Some(&reply.source.agent);
        // Whose answer it is: the server it was asked of, on the project it was asked in. A
        // secret saved or a box made there belongs only there, so nothing of it is applied to
        // another project's state, whatever it was (cx5:t2).
        let live = cx
            .host(&reply.host)
            .filter(|h| h.server_key() == reply.server && h.project_id() == Some(reply.project.as_str()))
            .map(|h| h.generation());
        if current {
            self.creating = false;
            if live.is_some() {
                cx.emit(Effect::Github(Command::Created {
                    made: reply.made.clone(),
                    reach: crate::features::github::Reach::of(&reply.proposal),
                    wanted: self.reach(),
                    left_behind: reply.left_behind.clone(),
                }));
            }
        }
        // This desktop made the manager, whichever conversation is on screen (L9) and whatever
        // connection the answer came back on: the server did it, so it is recorded first (rule 1).
        if let Ok(b) = &reply.result {
            cx.record_made(reply.server.clone(), b.id.clone(), crate::ledger::Purpose::Manager);
        }
        // The connection may have been replaced; the server and project are what matter. If the
        // computer is gone, or another server or project answers to its name, the manager can't
        // be shown, but the edited files are kept and the person is told (it says so about the
        // secret too), and nothing says "Create it" again as if none existed.
        let Some(live) = live else {
            let moved = cx.host(&reply.host).is_some_and(|h| h.server_key() == reply.server);
            self.note_orphaned(
                cx,
                reply.result.is_ok(),
                moved,
                &reply.proposal.name,
                (&reply.made, &reply.left_behind),
                &reply.staged,
            );
            return;
        };
        if current && reply.staged.is_some() && reply.result.is_ok() {
            self.staged = reply.staged.clone();
        }
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&reply.host, &b.id);
                let name = reply.proposal.name.clone();
                let tags = reply.tags.clone();
                let named = !meta_missing(&b, &name, &tags);
                let receipt = crate::features::new_box::Receipt::of(&reply.host, &reply.server, &b);
                let target_project = b.project_id.clone();
                cx.emit(Effect::BoxMade { host: reply.host.clone(), generation: live, sandbox: Box::new(b) });
                // A manager made from a repository waits for the server to take it (cx2:t14).
                cx.emit(Effect::DeliverSource(receipt));
                if !current {
                    self.note_orphaned(
                        cx,
                        true,
                        false,
                        &reply.proposal.name,
                        (&reply.made, &reply.left_behind),
                        &reply.staged,
                    );
                }
                if named {
                    if current {
                        self.created = Some(target.clone());
                        cx.emit(Effect::Github(Command::Bound));
                    }
                    self.finish(cx, &target, &reply.source);
                } else {
                    // The server made the box; now it is named and tagged `manager`.
                    if current {
                        self.creating = true;
                    }
                    let owner = (reply.server.clone(), target_project);
                    self.spawn_meta_owned(cx, &target, &name, tags, Some(reply.source), Some(owner));
                }
                cx.emit(Effect::RefreshHost(reply.host));
            }
            Err(e) if current => self.create_error = Some(format!("Couldn’t create the manager. {}", e.message)),
            Err(_) => self.note_orphaned(
                cx,
                false,
                false,
                &reply.proposal.name,
                (&reply.made, &reply.left_behind),
                &reply.staged,
            ),
        }
    }

    /// The manager's box was made but couldn't be named, and its computer is no longer on the
    /// server and project that made it: a retry would only be refused again, so the card offers
    /// *Dismiss* in its place (F2).
    pub fn naming_blocked(&self, v: &View) -> bool {
        let Some(pending) = self.manager_meta.as_ref().filter(|_| !self.creating) else { return false };
        !v.host(&pending.target.host)
            .is_some_and(|h| h.server_key() == pending.owner.0 && h.project_id() == Some(pending.owner.1.as_str()))
    }

    /// A create that finished after its conversation was left made things nobody is looking at: the
    /// manager's box, the secret saved from a pasted token, and the files the agent edited. The
    /// Getting started box is left alone, so nothing is lost; this says what exists.
    fn note_orphaned(
        &self,
        cx: &mut Cx,
        made_box: bool,
        other_project: bool,
        name: &str,
        (secret, left_behind): Kept<'_>,
        staged: &Option<Staged>,
    ) {
        let mut parts = Vec::new();
        if made_box && other_project {
            parts.push(format!(
                "The manager {name} was made in a project this computer is no longer on, so it isn’t listed here and the Getting started task wasn’t archived."
            ));
        } else if made_box {
            parts.push(format!(
                "The manager {name} was made after you left its setup, so it wasn’t opened and the Getting started task wasn’t archived."
            ));
        }
        if let Some((_, secret)) = secret {
            parts.push(format!("The GitHub secret {secret} saved for it stays in Credentials."));
        }
        // What the create couldn't delete is still on the server, in the project it was made in,
        // whichever project the computer is on now (cx5:F1).
        for (id, why) in left_behind {
            parts.push(format!(
                "The earlier GitHub secret {id} is still on the server in the project it was saved in: {why}"
            ));
        }
        if made_box && let Some(staged) = staged {
            parts.push(format!(
                "Its edited files weren’t copied in: they are saved in {} on this computer.",
                staged.keep().display()
            ));
        }
        if !parts.is_empty() {
            cx.notice(parts.join(" "), true);
        }
    }

    /// Names and tags a box the server made (`PATCH …/meta`). The create request carries neither.
    pub(crate) fn spawn_meta(
        &mut self,
        cx: &mut Cx,
        target: &BoxRef,
        name: &str,
        tags: BTreeMap<String, String>,
        manager: Option<Source>,
    ) {
        self.spawn_meta_owned(cx, target, name, tags, manager, None);
    }

    /// As `spawn_meta`, for a box whose server and project are known (`owner`): the naming is
    /// sent only if the computer is still that server on that project, in this call and on every
    /// retry, never to whatever project is current (cx5:t1).
    fn spawn_meta_owned(
        &mut self,
        cx: &mut Cx,
        target: &BoxRef,
        name: &str,
        tags: BTreeMap<String, String>,
        manager: Option<Source>,
        owner: Option<(String, String)>,
    ) {
        let current = manager.as_ref().is_some_and(|s| s.attempt == self.attempt);
        let h = cx.host(&target.host);
        let project = h.and_then(|h| h.project_id()).map(str::to_owned);
        let owned = match (&owner, h, &project) {
            (Some((server, want)), Some(h), Some(project)) => h.server_key() == *server && project == want,
            (None, Some(_), Some(_)) => true,
            _ => false,
        };
        let (Some(h), Some(project), true) = (h, project, owned) else {
            // Nothing is sent, and nothing is left saying it is under way.
            if current {
                self.creating = false;
                self.create_error = Some(
                    "The manager’s task was made, but its computer or project changed before it could be named. Nothing was sent; refresh to find it."
                        .into(),
                );
            }
            return;
        };
        let (client, generation, host, server) =
            (h.transport().clone(), h.generation(), h.id().to_owned(), h.server_key());
        let (api, naming) = (crate::api::Api::new(client, project.clone()), (name.to_owned(), tags.clone()));
        if let Some(source) = manager.clone().filter(|s| s.attempt == self.attempt) {
            let owner = owner.unwrap_or_else(|| (server.clone(), project.clone()));
            self.manager_meta =
                Some(MetaPending { source, target: target.clone(), name: name.to_owned(), tags, owner });
        }
        let target = target.clone();
        cx.spawn(move || {
            let result = api.set_meta(&target.id, &naming.0, &naming.1).map_err(crate::client::ClientError::from);
            Msg::from(OnboardingMsg::Meta(Box::new(MetaReply {
                host,
                generation,
                server,
                project,
                target,
                manager,
                result,
            })))
        });
    }

    pub(super) fn apply_meta(&mut self, cx: &mut Cx, reply: MetaReply) {
        // A naming that finished on another connection still settles the create it belongs to:
        // only a computer that is gone (or another server) leaves nothing to settle against.
        if cx
            .host(&reply.host)
            .is_none_or(|h| h.server_key() != reply.server || h.project_id().is_some_and(|p| p != reply.project))
        {
            if reply.manager.as_ref().is_some_and(|s| s.attempt == self.attempt) {
                self.creating = false;
                self.manager_meta = None;
            }
            return;
        }
        match (reply.manager, reply.result) {
            (Some(source), Ok(())) => {
                if source.attempt == self.attempt {
                    self.creating = false;
                    self.manager_meta = None;
                    self.created = Some(reply.target.clone());
                    cx.emit(Effect::Github(Command::Bound));
                }
                self.finish(cx, &reply.target, &source);
            }
            (Some(source), Err(e)) => {
                if source.attempt == self.attempt {
                    self.creating = false;
                    self.create_error = Some(format!(
                        "The manager’s task was made, but naming and tagging it failed. {} Try again finishes that; it won’t make a second task.",
                        e.message
                    ));
                }
            }
            (None, Err(e)) => {
                self.error = Some(format!("The onboarding task was made, but naming it failed. {}", e.message))
            }
            (None, Ok(())) => {}
        }
        cx.emit(Effect::RefreshHost(reply.host));
    }

    /// *Open <manager>* on the card.
    pub fn open_manager(&self, cx: &mut Cx) {
        if let Some(target) = self.created.clone() {
            cx.emit(Effect::SelectBox(target));
        }
    }
}
