use super::*;

pub struct CreatedReply {
    pub(super) host: String,
    pub(super) generation: u64,
    /// The conversation the create was made from, and the proposal it approved.
    pub(super) source: Source,
    pub(super) proposal: Proposal,
    pub(super) staged: Option<Staged>,
    /// The GitHub secret made from a pasted token, id and name.
    pub(super) made: Option<(String, String)>,
    /// Why the secret this one replaced could not be deleted, when it couldn't.
    pub(super) left_behind: Vec<(String, String)>,
    pub(super) result: Result<Sandbox>,
}

/// Naming and tagging a box after the server made it, and whose it is.
pub struct MetaReply {
    host: String,
    generation: u64,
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
}

/// True when the box the server returned lacks the name or one of the tags we meant it to have.
pub(super) fn meta_missing(b: &Sandbox, name: &str, tags: &BTreeMap<String, String>) -> bool {
    let has_tags =
        tags.iter().all(|(k, v)| b.meta.as_ref().and_then(|m| m.tags.as_ref()).and_then(|t| t.get(k)) == Some(v));
    let has_name = name.is_empty() || b.meta.as_ref().and_then(|m| m.name.as_deref()) == Some(name);
    !(has_tags && has_name)
}

impl State {
    /// *Create it*: the manager, as you, a box of its own (not a child of the onboarding box),
    /// tagged `manager`, `factory` and `repo`, with the Discobox API on. Once: pressing it again changes
    /// nothing, and after a failure it only finishes what failed (no second box).
    pub fn create_proposed_manager(&mut self) {
        let o = &self.shell.onboarding;
        let (Some(proposal), Some(source)) =
            (o.proposal.clone().filter(Proposal::can_create), self.onboarding_source())
        else {
            return;
        };
        let agent = source.agent.clone();
        if o.creating || o.created.is_some() {
            return;
        }
        // A token to paste that isn't there, or a picked secret that has gone, waits.
        let Some(plan) = self.github_plan() else { return };
        let Some(h) = self.host(&agent.host).filter(|h| h.connection.is_connected()) else { return };
        // The box exists and only its name and tags failed: finish those, don't make a second box.
        if let Some(pending) = self.shell.onboarding.manager_meta.clone() {
            self.shell.onboarding.creating = true;
            self.shell.onboarding.create_error = None;
            self.spawn_meta(&pending.target, &pending.name, pending.tags, Some(pending.source));
            return;
        }
        let Some(harness) = h.find(&agent.id).and_then(|b| b.config.harness_config_id.clone()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, generation) = (h.id.clone(), h.generation);
        // The agent's edited files are read now, while its box still runs: it is archived once the
        // manager exists.
        let stage_from = (!proposal.files.is_empty()).then(|| {
            let project = project.clone();
            (
                Access { client: h.client.clone(), project, sandbox: agent.id.clone(), progress: Arc::new(|_| {}) },
                proposal.files.clone(),
            )
        });
        let api = Api::new(h.client.clone(), project.clone());
        let mut new = NewBox { harness: Some(harness), name: Some(proposal.name.clone()), ..NewBox::default() };
        // The box starts from its own configuration repository, else the one it was seeded from.
        // A new configuration repository isn't there to read yet, and a private one may not be
        // readable by this computer's Git: the public seed it was copied from starts the box.
        (new.repository, new.repository_fallback) = source_choice(&proposal);
        new.discobox_api = Some(true);
        new.prompt = Some(manager_prompt(&proposal));
        // Its hue is the next in order, kept as a server tag so every desktop draws the same one.
        let mut tags = manager_tags(&proposal);
        tags.insert(crate::app::managers::HUE_TAG.to_owned(), crate::app::managers::next_hue(self).to_owned());
        new.tags = Some(tags);
        self.shell.onboarding.creating = true;
        self.shell.onboarding.create_error = None;
        let repo = proposal.repo.clone();
        let reach = crate::app::github_access::Reach::of(&proposal);
        self.jobs.spawn(move || {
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
                        crate::app::github_access::create_with_access(&api, &repo, &reach, new, plan);
                    (staged, made, left_behind, created)
                }
            };
            Msg::ManagerCreated(Box::new(CreatedReply {
                host,
                generation,
                source,
                proposal,
                staged,
                made,
                left_behind,
                result,
            }))
        });
    }

    pub(in crate::app) fn apply_manager_created(&mut self, reply: CreatedReply) {
        // What the create was made from decides where its result lands: only the conversation
        // still on screen takes the secret, the staged files and the page.
        let current = reply.source.attempt == self.shell.onboarding.attempt
            && self.shell.onboarding.owner.as_ref() == Some(&reply.source.agent);
        if current {
            self.shell.onboarding.creating = false;
            if let Some(made) = reply.made.clone() {
                // The secret exists now: the token has done its work. A retry reuses it only if the
                // proposal on screen still has the reach it was made for; a proposal that changed
                // while the create ran has already retired its secrets, so this one (routed for
                // the old reach) is set aside to be replaced, never bound.
                let reach = crate::app::github_access::Reach::of(&reply.proposal);
                let wanted = self.shell.onboarding.proposal.as_ref().map(crate::app::github_access::Reach::of);
                let g = &mut self.shell.onboarding.github;
                // The secrets it replaced are gone, except those that could not be deleted: they
                // stay on record to be retried, whatever is retired after them.
                g.stale.retain(|(id, _)| reply.left_behind.iter().any(|(left, _)| left == id));
                if wanted.is_none_or(|w| w == reach) {
                    g.made = Some(made);
                    g.made_for = Some(reach);
                } else {
                    g.made = None;
                    g.made_for = None;
                    g.stale.push(made);
                }
                g.token.replace_text("");
            }
            let g = &mut self.shell.onboarding.github;
            let kept: Vec<String> = g
                .stale
                .iter()
                .filter_map(|(id, name)| {
                    reply.left_behind.iter().find(|(l, _)| l == id).map(|(_, why)| format!("{name}. {why}"))
                })
                .collect();
            if let Some(first) = kept.first() {
                g.discard_error =
                    Some(format!("Couldn’t delete the earlier GitHub secret {first} It is still on the server."));
            }
        }
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == reply.host && h.generation == reply.generation) else {
            return;
        };
        if current && reply.staged.is_some() && reply.result.is_ok() {
            self.shell.onboarding.staged = reply.staged.clone();
        }
        match reply.result {
            Ok(b) => {
                let target = BoxRef::new(&h.id, &b.id);
                let name = reply.proposal.name.clone();
                let tags = manager_tags(&reply.proposal);
                let named = !meta_missing(&b, &name, &tags);
                if !h.boxes.iter().any(|x| x.id == b.id) {
                    h.boxes.push(b);
                }
                if !current {
                    self.note_orphaned_manager(true, &reply.proposal.name, &reply.made, &reply.staged);
                }
                if named {
                    if current {
                        self.shell.onboarding.created = Some(target.clone());
                        self.github_bound();
                    }
                    self.finish_onboarding(&target, &reply.source);
                } else {
                    // The server made the box; now it is named and tagged `manager`.
                    if current {
                        self.shell.onboarding.creating = true;
                    }
                    self.spawn_meta(&target, &name, tags, Some(reply.source));
                }
                self.refresh_host(&reply.host);
            }
            Err(e) if current => {
                self.shell.onboarding.create_error = Some(format!("Couldn’t create the manager. {}", e.message))
            }
            Err(_) => self.note_orphaned_manager(false, &reply.proposal.name, &reply.made, &reply.staged),
        }
    }

    /// A create that finished after its conversation was left made things nobody is looking at: the
    /// manager's box, the secret saved from a pasted token, and the files the agent edited. The
    /// Getting started box is left alone, so nothing is lost; this says what exists.
    fn note_orphaned_manager(
        &mut self,
        made_box: bool,
        name: &str,
        secret: &Option<(String, String)>,
        staged: &Option<Staged>,
    ) {
        let mut parts = Vec::new();
        if made_box {
            parts.push(format!(
                "The manager {name} was made after you left its setup, so it wasn’t opened and the Getting started box wasn’t archived."
            ));
        }
        if let Some((_, secret)) = secret {
            parts.push(format!("The GitHub secret {secret} saved for it stays in Credentials."));
        }
        if made_box && let Some(staged) = staged {
            parts.push(format!(
                "Its edited files weren’t copied in: they are saved in {} on this computer.",
                staged.keep().display()
            ));
        }
        if !parts.is_empty() {
            self.notice = Some((parts.join(" "), true));
        }
    }

    /// Names and tags a box the server made (`PATCH …/meta`). The create request carries neither.
    pub(in crate::app) fn spawn_meta(
        &mut self,
        target: &BoxRef,
        name: &str,
        tags: BTreeMap<String, String>,
        manager: Option<Source>,
    ) {
        let Some(h) = self.host(&target.host) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (client, generation, host) = (h.client.clone(), h.generation, h.id.clone());
        let mut request = Request::new(Operation::BoxAction).project(project).sandbox(&target.id).action("meta");
        request.name = Some(name.to_owned());
        request.tags = Some(tags.clone());
        if let Some(source) = manager.clone().filter(|s| s.attempt == self.shell.onboarding.attempt) {
            self.shell.onboarding.manager_meta =
                Some(MetaPending { source, target: target.clone(), name: name.to_owned(), tags });
        }
        let target = target.clone();
        self.jobs.spawn(move || {
            let result = client.perform(&request).map(drop);
            Msg::BoxMeta(Box::new(MetaReply { host, generation, target, manager, result }))
        });
    }

    pub(in crate::app) fn apply_box_meta(&mut self, reply: MetaReply) {
        if self.host(&reply.host).is_none_or(|h| h.generation != reply.generation) {
            return;
        }
        let o = &mut self.shell.onboarding;
        match (reply.manager, reply.result) {
            (Some(source), Ok(())) => {
                let current = source.attempt == o.attempt;
                if current {
                    o.creating = false;
                    o.manager_meta = None;
                    o.created = Some(reply.target.clone());
                    self.github_bound();
                }
                self.finish_onboarding(&reply.target, &source);
            }
            (Some(source), Err(e)) => {
                if source.attempt == o.attempt {
                    o.creating = false;
                    o.create_error = Some(format!(
                        "The manager’s box was made, but naming and tagging it failed. {} Try again finishes that; it won’t make a second box.",
                        e.message
                    ));
                }
            }
            (None, Err(e)) => {
                o.error = Some(format!("The onboarding box was made, but naming it failed. {}", e.message))
            }
            (None, Ok(())) => {}
        }
        self.refresh_host(&reply.host);
    }

    /// *Open <manager>* on the card.
    pub fn open_created_manager(&mut self) {
        if let Some(target) = self.shell.onboarding.created.clone() {
            self.select(target);
        }
    }
}
