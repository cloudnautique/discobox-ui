//! The Files pane binds each navigation, selection and transfer to a single box.

mod drag;
pub mod preview;
pub(crate) mod transfer;

pub use drag::Status as DragStatus;

use crate::app::{BoxRef, Msg};
use crate::client::Result;
use crate::client::files::{Entry, Listing, Progress};
use crate::cx::Cx;
use crate::jobs::Task;
use crate::model::Exec;
use crate::net::transport::runtime;
use rune::TextEdit;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use transfer::{Access, local_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    target: BoxRef,
    generation: u64,
    session: u64,
}

impl Identity {
    pub fn target(&self) -> &BoxRef {
        &self.target
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

pub struct Conflict {
    pub(crate) directory: String,
    files: Vec<PathBuf>,
    existing: BTreeSet<String>,
}

impl Conflict {
    pub fn demo() -> Self {
        Self {
            directory: "/workspace/discobox".into(),
            files: vec![PathBuf::from("README.md")],
            existing: BTreeSet::from(["README.md".into()]),
        }
    }

    pub fn count(&self) -> usize {
        self.files.iter().filter(|f| local_name(f).is_ok_and(|n| self.existing.contains(n))).count()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Skip,
    Replace,
}

#[derive(Default)]
pub struct Browser {
    pub(in crate::features::files) visible: bool,
    pub(in crate::features::files) identity: Option<Identity>,
    pub(in crate::features::files) directory: String,
    pub(crate) source: String,
    pub(crate) path: TextEdit,
    pub(crate) entries: Vec<Entry>,
    pub(crate) selected: BTreeSet<String>,
    pub(crate) loading: bool,
    pub(crate) loaded: bool,
    pub(crate) error: Option<String>,
    pub(crate) receipt: Option<String>,
    pub(in crate::features::files) conflict: Option<Conflict>,
    pub(crate) transfer: Option<String>,
    pub(crate) progress: u64,
    pub(crate) drag: drag::DragCache,
    pub(crate) preview: Option<preview::Preview>,
    saved_task: Option<(BoxRef, u64)>,
    preview_ticket: u64,
    task: Option<Task>,
    sequence: u64,
    counter: u64,
    listing_revision: u64,
}

impl Browser {
    pub fn conflict(&self) -> &Option<Conflict> {
        &self.conflict
    }

    pub fn directory(&self) -> &String {
        &self.directory
    }

    pub fn identity(&self) -> &Option<Identity> {
        &self.identity
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn set_conflict(&mut self, conflict: Option<Conflict>) {
        self.conflict = conflict;
    }

    pub fn rows_revision(&self) -> (u64, u64) {
        (self.counter, self.listing_revision)
    }

    pub fn can_navigate(&self) -> bool {
        self.identity.is_some() && !self.source.is_empty() && self.transfer.is_none() && self.conflict.is_none()
    }

    pub fn can_transfer(&self) -> bool {
        self.can_navigate() && self.loaded && !self.loading
    }

    /// Something went wrong that the pane should say.
    pub fn fail(&mut self, message: String) {
        self.error = Some(message);
    }

    pub fn is_saved(&self) -> bool {
        self.saved_task.is_some()
    }

    pub fn selected_entries(&self) -> Vec<Entry> {
        self.entries.iter().filter(|e| self.selected.contains(&e.path)).cloned().collect()
    }
}

pub enum FilesUpdate {
    Source(String),
    Listed(Result<Listing>),
    Previewed { ticket: u64, result: Box<Result<preview::Loaded>> },
    Preflight(Result<Conflict>),
    Progress(u64),
    Uploaded(Result<usize>, String),
    Downloaded(Result<usize>, String),
    Drag(u64, drag::Update),
}

/// The box the pane is bound to and the connection it was asked of, while it can be read.
pub type Bound = Option<(BoxRef, u64)>;

impl Browser {
    /// Binds the pane to `current`, forgetting what belonged to another box. `task_files` is the
    /// box a task pane's Files tab shows, whose listing is kept while the pane is hidden;
    /// `execs_of` gives a box's terminals once they are known, which say where its files start.
    pub fn sync<'e>(
        &mut self,
        cx: &mut Cx,
        current: Bound,
        task_files: Option<&BoxRef>,
        execs_of: &dyn Fn(&Identity) -> Option<&'e [Exec]>,
    ) -> bool {
        let bound = self.identity.as_ref().map(|i| (&i.target, i.generation));
        let saved = task_files.and_then(|target| {
            let generation = cx.host(&target.host)?.generation();
            (current.is_none() && self.loaded && bound == Some((target, generation)))
                .then(|| (target.clone(), generation))
        });
        let saved_left = self.saved_task.as_ref().is_some_and(|(target, generation)| {
            task_files != Some(target) || cx.host(&target.host).is_none_or(|host| host.generation() != *generation)
        });
        let changed = current.as_ref().map(|(target, generation)| (target, *generation)) != bound || saved_left;
        if changed {
            let mut drag = std::mem::take(&mut self.drag);
            drag.clear();
            let counter = self.counter.wrapping_add(1);
            let identity =
                current.clone().map(|(target, generation)| Identity { target, generation, session: counter });
            let (directory, entries) = if saved.is_some() {
                (std::mem::take(&mut self.directory), std::mem::take(&mut self.entries))
            } else {
                (String::new(), Vec::new())
            };
            *self = Browser {
                visible: self.visible,
                loading: identity.is_some(),
                identity,
                path: TextEdit::new(&directory),
                directory,
                entries,
                loaded: saved.is_some(),
                saved_task: saved,
                counter,
                drag,
                ..Browser::default()
            };
            if !self.visible
                && let Some(identity) = self.identity.clone()
                && let Some(host) = cx.host(&identity.target.host)
            {
                let client = host.transport().clone();
                let api = crate::api::Api::new(client, host.project_id().map(str::to_owned).unwrap());
                let sequence = self.sequence;
                cx.spawn(move || {
                    let list = api.execs(&identity.target.id);
                    let source = source_directory(list.as_ref().map_or(&[][..], |list| list.execs.as_slice()));
                    Msg::Files { identity, sequence, update: FilesUpdate::Source(source) }
                });
            }
        }

        // Bind immediately to invalidate old replies, then wait for this box's exec result.
        if self.visible
            && self.source.is_empty()
            && let Some(identity) = &self.identity
            && let Some(execs) = execs_of(identity)
        {
            let source = source_directory(execs);
            self.open_source(cx, &current, source);
            return true;
        }
        changed
    }

    fn open_source(&mut self, cx: &mut Cx, bound: &Bound, source: String) {
        self.source.clone_from(&source);
        self.directory.clone_from(&source);
        self.load(cx, bound, source);
    }

    fn access(&self, cx: &Cx, bound: &Bound, identity: &Identity, progress: Progress) -> Option<Access> {
        if bound.as_ref() != Some(&(identity.target.clone(), identity.generation)) {
            return None;
        }
        let host = cx.host(&identity.target.host)?;
        Some(Access {
            client: host.transport().clone(),
            project: host.project_id().map(str::to_owned)?,
            sandbox: identity.target.id.clone(),
            progress,
        })
    }

    pub fn load(&mut self, cx: &mut Cx, bound: &Bound, path: String) {
        if !self.can_navigate() {
            return;
        }
        let Some(identity) = self.identity.clone() else { return };
        let Some(access) = self.access(cx, bound, &identity, Arc::new(|_| {})) else { return };
        if path.trim().is_empty() {
            return;
        }
        self.close_preview();
        self.drag.clear();
        self.path = TextEdit::new(&path);
        self.loading = true;
        self.sequence = self.sequence.wrapping_add(1);
        let sequence = self.sequence;
        cx.spawn(move || Msg::Files {
            identity,
            sequence,
            update: FilesUpdate::Listed(runtime().block_on(access.list(&path))),
        });
    }

    pub fn apply(&mut self, cx: &mut Cx, bound: &Bound, identity: Identity, sequence: u64, update: FilesUpdate) {
        if self.identity.as_ref() != Some(&identity)
            || self.sequence != sequence
            || bound.as_ref() != Some(&(identity.target.clone(), identity.generation))
        {
            return;
        }
        match update {
            FilesUpdate::Source(source) => self.open_source(cx, bound, source),
            FilesUpdate::Previewed { ticket, result } => self.apply_preview(ticket, *result),
            FilesUpdate::Listed(result) => {
                self.loading = false;
                match result {
                    Ok(list) => {
                        if self.directory != list.path {
                            self.selected.clear();
                        }
                        self.directory = list.path;
                        self.path = TextEdit::new(&self.directory);
                        self.entries = list.entries;
                        self.listing_revision = self.listing_revision.wrapping_add(1);
                        self.entries.sort_by(|a, b| {
                            b.directory()
                                .cmp(&a.directory())
                                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                                .then(a.name.cmp(&b.name))
                        });
                        self.selected.retain(|path| self.entries.iter().any(|entry| &entry.path == path));
                        self.loaded = true;
                        self.error = None;
                    }
                    Err(error) => {
                        self.path = TextEdit::new(&self.directory);
                        self.error = Some(error.message);
                    }
                }
            }
            FilesUpdate::Progress(bytes) => self.progress += bytes,
            FilesUpdate::Preflight(result) => {
                self.finish_transfer();
                match result {
                    Ok(conflict) if conflict.count() > 0 => self.conflict = Some(conflict),
                    Ok(conflict) => self.begin_upload(cx, bound, conflict.files, conflict.directory, false),
                    Err(error) => self.error = Some(error.message),
                }
            }
            FilesUpdate::Downloaded(result, folder) => self.transfer_receipt("Saved", &folder, result),
            FilesUpdate::Uploaded(result, directory) => {
                self.transfer_receipt("Copied", &directory, result);
                if self.error.is_none() {
                    self.load(cx, bound, self.directory.clone());
                }
            }
            FilesUpdate::Drag(id, update) => self.drag.apply(id, update),
        }
    }

    fn transfer_receipt(&mut self, verb: &str, destination: &str, result: Result<usize>) {
        self.finish_transfer();
        match result {
            Ok(count) => {
                self.receipt =
                    Some(format!("{verb} {count} {} to {destination}.", if count == 1 { "item" } else { "items" }))
            }
            Err(error) => self.error = Some(error.message),
        }
    }

    pub fn start_transfer<F, Fut>(&mut self, cx: &mut Cx, bound: &Bound, label: &str, work: F)
    where
        F: FnOnce(Access) -> Fut + Send + 'static,
        Fut: Future<Output = FilesUpdate> + Send + 'static,
    {
        let Some(identity) = self.identity.clone() else { return };
        self.drag.clear();
        let publish = Arc::new(cx.publisher());
        self.sequence = self.sequence.wrapping_add(1);
        let sequence = self.sequence;
        let report = {
            let publish = publish.clone();
            let identity = identity.clone();
            let pending = Mutex::new((0, Instant::now()));
            Arc::new(move |bytes| {
                let mut progress = pending.lock().unwrap();
                progress.0 += bytes;
                if progress.1.elapsed() >= Duration::from_millis(100) {
                    publish(Msg::Files {
                        identity: identity.clone(),
                        sequence,
                        update: FilesUpdate::Progress(std::mem::take(&mut progress.0)),
                    });
                    progress.1 = Instant::now();
                }
            })
        };
        let Some(access) = self.access(cx, bound, &identity, report) else { return };
        self.task = cx.spawn_task(async move {
            let update = work(access).await;
            publish(Msg::Files { identity, sequence, update });
        });
        if self.task.is_some() {
            self.transfer = Some(label.into());
            self.progress = 0;
            self.error = None;
            self.receipt = None;
        }
    }

    fn finish_transfer(&mut self) {
        self.task = None;
        self.transfer = None;
    }

    pub fn cancel_transfer(&mut self) {
        self.sequence = self.sequence.wrapping_add(1);
        self.finish_transfer();
        self.receipt = Some("Transfer cancelled.".into());
    }

    pub fn upload(&mut self, cx: &mut Cx, bound: &Bound, files: Vec<PathBuf>, directory: String) {
        if !self.can_transfer() || files.is_empty() {
            return;
        }
        let names: Result<BTreeSet<_>> = files.iter().map(|path| local_name(path)).collect();
        match names {
            Ok(names) if names.len() == files.len() => {}
            Ok(_) => {
                self.error = Some("Some selected files have the same name. Transfer them separately.".into());
                return;
            }
            Err(error) => {
                self.error = Some(error.message);
                return;
            }
        }
        self.start_transfer(cx, bound, "Checking destination…", move |access| async move {
            FilesUpdate::Preflight(access.list(&directory).await.map(|listing| Conflict {
                directory: listing.path,
                files,
                existing: listing.entries.into_iter().map(|entry| entry.name).collect(),
            }))
        });
    }

    pub fn resolve_conflict(&mut self, cx: &mut Cx, bound: &Bound, choice: Choice) {
        let Some(mut conflict) = self.conflict.take() else { return };
        if choice == Choice::Cancel {
            return;
        }
        if choice == Choice::Skip {
            conflict.files.retain(|file| !local_name(file).is_ok_and(|name| conflict.existing.contains(name)));
        }
        if conflict.files.is_empty() {
            self.receipt = Some("No files copied.".into());
            return;
        }
        self.begin_upload(cx, bound, conflict.files, conflict.directory, choice == Choice::Replace);
    }

    fn begin_upload(&mut self, cx: &mut Cx, bound: &Bound, files: Vec<PathBuf>, directory: String, replace: bool) {
        self.start_transfer(cx, bound, "Uploading…", move |access| async move {
            FilesUpdate::Uploaded(access.upload(files, &directory, replace).await, directory)
        });
    }
}

fn source_directory(execs: &[Exec]) -> String {
    execs
        .iter()
        .filter(|exec| exec.primary)
        .filter_map(|exec| exec.workdir.as_ref())
        .find(|path| path.starts_with('/'))
        .cloned()
        .unwrap_or_else(|| "/workspace".into())
}
