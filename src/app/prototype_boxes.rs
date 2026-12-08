//! The prototype's boxes are real demo boxes. A manager the prototype starts, and each worker
//! it runs, is made on the demo computer with `CreateBox`: a manager's box clones its factory
//! repo, a worker's the repo it works on, as a child of its manager's box; Start over archives and purges them again. Demo computers only: nothing here runs
//! against a server.

use super::{BoxRef, Msg, State};
use crate::app::prototype::Owner;
use crate::client::{ClientError, Operation, Request, decode};
use crate::model::Sandbox;
use serde_json::json;

pub enum Update {
    Made { host: String, generation: u64, owner: Owner, result: Result<Box<Sandbox>, ClientError> },
    Removed { host: String },
}

impl State {
    /// Asks the demo computer for the boxes the prototype wants, and to remove the ones Start
    /// over left. Anything else, and a computer that isn't a demo, is dropped.
    pub(super) fn prototype_boxes(&mut self) {
        let Some(p) = &mut self.prototype else { return };
        if p.wanted.is_empty() && p.discard.is_empty() {
            return;
        }
        // A worker waits for its manager's box, to be made under it.
        let (wanted, later): (Vec<_>, Vec<_>) =
            std::mem::take(&mut p.wanted).into_iter().partition(|w| match w.owner {
                Owner::Manager(_) => true,
                Owner::Task(m, _) => p.box_of(Owner::Manager(m)).is_some(),
            });
        p.wanted = later;
        let discard = std::mem::take(&mut p.discard);
        let Some(h) = self.active_host().filter(|h| h.is_demo()) else { return };
        let Some(project) = h.project_id.clone() else { return };
        let (host, generation, client) = (h.id.clone(), h.generation, h.client.clone());
        for want in wanted {
            let parent = match want.owner {
                Owner::Manager(_) => None,
                Owner::Task(m, _) => {
                    self.prototype.as_ref().and_then(|p| p.box_of(Owner::Manager(m))).map(str::to_owned)
                }
            };
            let mut request = Request::new(Operation::CreateBox).project(project.clone());
            request.name = Some(want.title);
            request.prompt = Some(want.prompt);
            request.repository = want.source.as_ref().map(|r| format!("https://github.com/{r}.git"));
            let mut tags = json!({ "manager": "" });
            if let Owner::Task(..) = want.owner {
                tags = json!({ "worker": "" });
            }
            if let Some(repo) = &want.repo {
                tags["repo"] = json!(repo);
                tags["branch"] = json!("main");
            }
            if let Some(factory) = &want.factory {
                tags["factory"] = json!(factory);
            }
            request.payload = Some(json!({ "parentSandboxId": parent, "tags": tags }));
            let (client, host, owner) = (client.clone(), host.clone(), want.owner);
            self.jobs.spawn(move || {
                let result =
                    client.perform(&request).and_then(|body| decode(Operation::CreateBox, &body)).map(Box::new);
                Msg::Proto(Box::new(Update::Made { host, generation, owner, result }))
            });
        }
        if !discard.is_empty() {
            let host = host.clone();
            self.jobs.spawn(move || {
                for id in discard {
                    for action in ["archive", "purge"] {
                        let _ = client.perform(&Request::new(Operation::BoxAction).sandbox(&id).action(action));
                    }
                }
                Msg::Proto(Box::new(Update::Removed { host }))
            });
        }
    }

    pub(super) fn apply_prototype_boxes(&mut self, update: Update) {
        match update {
            Update::Made { host, generation, owner, result } => {
                if !self.host(&host).is_some_and(|h| h.generation == generation) {
                    return;
                }
                let Ok(box_) = result else { return };
                let id = box_.id.clone();
                if let Some(h) = self.edit_host_inventory(&host) {
                    h.boxes.retain(|b| b.id != id);
                    if h.refreshing {
                        h.created_during_refresh.push((*box_).clone());
                    }
                    h.boxes.push(*box_);
                }
                if let Some(p) = &mut self.prototype {
                    p.placed(owner, id);
                }
                self.prototype_focus();
                self.refresh_host(&host);
            }
            Update::Removed { host } => self.refresh_host(&host),
        }
    }

    /// Carries out a box the prototype chose to show: selects it in the classic app, with its
    /// files or its terminal.
    pub fn prototype_focus(&mut self) {
        let Some((id, files)) = self.prototype.as_mut().and_then(|p| p.focus.take()) else { return };
        let Some(host) = self.active_host().map(|h| h.id.clone()) else { return };
        self.select(BoxRef::new(&host, &id));
        if files.is_some_and(|f| f != self.files.visible) {
            self.toggle_files();
        }
        let selected = self.selected.as_ref().map(|b| b.id.clone());
        if let Some(p) = &mut self.prototype {
            // The prototype chose this; it isn't a selection to follow.
            p.seen = Some(selected);
        }
    }
}
