//! The Files pane binds each navigation, selection and transfer to a single box.

pub mod preview;
mod transfer;

use crate::app::{BoxRef, Msg, State};
use crate::client::Result;
use crate::client::files::{Entry, Listing, Progress};
use crate::jobs::Task;
use crate::net::transport::runtime;
use rune::{TextEdit, Tx};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use transfer::{Access, local_name};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    target: BoxRef,
    generation: u64,
    session: u64,
}

pub struct Conflict {
    pub directory: String,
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

pub struct Export {
    _folder: TempDir,
    pub paths: Vec<PathBuf>,
    pub remote: Vec<String>,
}

#[derive(Default)]
pub struct Browser {
    pub visible: bool,
    pub identity: Option<Identity>,
    pub directory: String,
    pub source: String,
    pub path: TextEdit,
    pub entries: Vec<Entry>,
    pub selected: BTreeSet<String>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    pub receipt: Option<String>,
    pub conflict: Option<Conflict>,
    pub transfer: Option<String>,
    pub progress: u64,
    pub export: Option<Export>,
    pub preview: Option<preview::Preview>,
    preview_ticket: u64,
    // Keep staged files alive until the user closes the workspace app, even if the file
    // manager takes the drag's paths and copies them after signalling drop completion.
    former_exports: Vec<Export>,
    task: Option<Task>,
    sequence: u64,
    counter: u64,
}

impl Browser {
    pub fn can_navigate(&self) -> bool {
        self.identity.is_some() && self.transfer.is_none() && self.conflict.is_none()
    }

    pub fn can_transfer(&self) -> bool {
        self.can_navigate() && self.loaded && !self.loading
    }

    pub fn selected_entries(&self) -> Vec<Entry> {
        self.entries.iter().filter(|e| self.selected.contains(&e.path)).cloned().collect()
    }
}

pub enum FilesUpdate {
    Listed(Result<Listing>),
    Previewed { ticket: u64, result: Box<Result<preview::Loaded>> },
    Preflight(Result<Conflict>),
    Progress(u64),
    Uploaded(Result<usize>, String),
    Downloaded(Result<usize>, String),
    Exported(Result<Export>),
}

impl State {
    fn files_target(&self) -> Option<(BoxRef, u64)> {
        let (host, b) = self.selected_box()?;
        let target = BoxRef::new(&host.id, &b.id);
        (host.connection.is_connected() && host.project_id.is_some() && b.is_running() && !self.is_pending(&target))
            .then_some((target, host.generation))
    }

    pub fn toggle_files(&mut self) {
        self.files.visible = !self.files.visible;
        self.sync_files();
    }

    pub fn sync_files(&mut self) -> bool {
        let current = self.files.visible.then(|| self.files_target()).flatten();
        let bound = self.files.identity.as_ref().map(|i| (&i.target, i.generation));
        if current.as_ref().map(|(target, generation)| (target, *generation)) == bound {
            return false;
        }
        let mut former_exports = std::mem::take(&mut self.files.former_exports);
        former_exports.extend(self.files.export.take());
        let counter = self.files.counter.wrapping_add(1);
        self.files = Browser { visible: self.files.visible, counter, former_exports, ..Browser::default() };
        if let Some((target, generation)) = current {
            let source = self
                .details
                .as_ref()
                .filter(|d| d.target == target)
                .and_then(|d| {
                    d.execs
                        .iter()
                        .filter(|e| e.primary)
                        .filter_map(|e| e.workdir.as_ref())
                        .find(|path| path.starts_with('/'))
                })
                .cloned()
                .unwrap_or_else(|| "/workspace/source".into());
            self.files.identity = Some(Identity { target, generation, session: counter });
            self.files.source.clone_from(&source);
            self.files.directory.clone_from(&source);
            self.load_files(source);
        }
        true
    }

    fn files_access(&self, identity: &Identity, progress: Progress) -> Option<Access> {
        if self.files_target().as_ref() != Some(&(identity.target.clone(), identity.generation)) {
            return None;
        }
        let host = self.host(&identity.target.host)?;
        Some(Access {
            client: host.client.clone(),
            project: host.project_id.clone()?,
            sandbox: identity.target.id.clone(),
            progress,
        })
    }

    pub fn load_files(&mut self, path: String) {
        if !self.files.can_navigate() {
            return;
        }
        let Some(identity) = self.files.identity.clone() else { return };
        let Some(access) = self.files_access(&identity, Arc::new(|_| {})) else { return };
        if path.trim().is_empty() {
            return;
        }
        self.close_file_preview();
        self.files.path = TextEdit::new(&path);
        self.files.loading = true;
        self.files.sequence = self.files.sequence.wrapping_add(1);
        let sequence = self.files.sequence;
        self.jobs.spawn(move || Msg::Files {
            identity,
            sequence,
            update: FilesUpdate::Listed(runtime().block_on(access.list(&path))),
        });
    }

    pub fn apply_files(&mut self, identity: Identity, sequence: u64, update: FilesUpdate) {
        if self.files.identity.as_ref() != Some(&identity)
            || self.files.sequence != sequence
            || self.files_target() != Some((identity.target, identity.generation))
        {
            return;
        }
        match update {
            FilesUpdate::Previewed { ticket, result } => self.apply_file_preview(ticket, *result),
            FilesUpdate::Listed(result) => {
                self.files.loading = false;
                match result {
                    Ok(list) => {
                        if self.files.directory != list.path {
                            self.files.selected.clear();
                        }
                        self.files.directory = list.path;
                        self.files.path = TextEdit::new(&self.files.directory);
                        self.files.entries = list.entries;
                        self.files.entries.sort_by(|a, b| {
                            b.directory()
                                .cmp(&a.directory())
                                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                                .then(a.name.cmp(&b.name))
                        });
                        self.files.selected.retain(|path| self.files.entries.iter().any(|entry| &entry.path == path));
                        self.files.loaded = true;
                        self.files.error = None;
                    }
                    Err(error) => {
                        self.files.path = TextEdit::new(&self.files.directory);
                        self.files.error = Some(error.message);
                    }
                }
            }
            FilesUpdate::Progress(bytes) => self.files.progress += bytes,
            FilesUpdate::Preflight(result) => {
                self.finish_transfer();
                match result {
                    Ok(conflict) if conflict.count() > 0 => self.files.conflict = Some(conflict),
                    Ok(conflict) => self.begin_upload(conflict.files, conflict.directory, false),
                    Err(error) => self.files.error = Some(error.message),
                }
            }
            FilesUpdate::Downloaded(result, folder) => self.transfer_receipt("Saved", &folder, result),
            FilesUpdate::Uploaded(result, directory) => {
                self.transfer_receipt("Copied", &directory, result);
                if self.files.error.is_none() {
                    self.load_files(self.files.directory.clone());
                }
            }
            FilesUpdate::Exported(result) => {
                self.finish_transfer();
                match result {
                    Ok(export) => {
                        self.files.former_exports.extend(self.files.export.replace(export));
                        self.files.receipt = Some("Files ready. Drag again to save.".into());
                    }
                    Err(error) => self.files.error = Some(error.message),
                }
            }
        }
    }

    fn transfer_receipt(&mut self, verb: &str, destination: &str, result: Result<usize>) {
        self.finish_transfer();
        match result {
            Ok(count) => {
                self.files.receipt =
                    Some(format!("{verb} {count} {} to {destination}.", if count == 1 { "item" } else { "items" }))
            }
            Err(error) => self.files.error = Some(error.message),
        }
    }

    fn start_transfer<F, Fut>(&mut self, label: &str, work: F)
    where
        F: FnOnce(Access) -> Fut + Send + 'static,
        Fut: Future<Output = FilesUpdate> + Send + 'static,
    {
        let Some(identity) = self.files.identity.clone() else { return };
        let publish = Arc::new(self.jobs.publisher());
        self.files.sequence = self.files.sequence.wrapping_add(1);
        let sequence = self.files.sequence;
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
        let Some(access) = self.files_access(&identity, report) else { return };
        self.files.task = self.jobs.spawn_task(async move {
            let update = work(access).await;
            publish(Msg::Files { identity, sequence, update });
        });
        if self.files.task.is_some() {
            self.files.transfer = Some(label.into());
            self.files.progress = 0;
            self.files.error = None;
            self.files.receipt = None;
        }
    }

    fn finish_transfer(&mut self) {
        self.files.task = None;
        self.files.transfer = None;
    }

    pub fn cancel_file_transfer(&mut self) {
        self.files.sequence = self.files.sequence.wrapping_add(1);
        self.finish_transfer();
        self.files.receipt = Some("Transfer cancelled.".into());
    }

    pub fn upload_files(&mut self, files: Vec<PathBuf>, directory: String) {
        if !self.files.can_transfer() || files.is_empty() {
            return;
        }
        let names: Result<BTreeSet<_>> = files.iter().map(|path| local_name(path)).collect();
        match names {
            Ok(names) if names.len() == files.len() => {}
            Ok(_) => {
                self.files.error = Some("Some selected files have the same name. Transfer them separately.".into());
                return;
            }
            Err(error) => {
                self.files.error = Some(error.message);
                return;
            }
        }
        self.start_transfer("Checking destination…", move |access| async move {
            FilesUpdate::Preflight(access.list(&directory).await.map(|listing| Conflict {
                directory: listing.path,
                files,
                existing: listing.entries.into_iter().map(|entry| entry.name).collect(),
            }))
        });
    }

    pub fn resolve_file_conflict(&mut self, choice: Choice) {
        let Some(mut conflict) = self.files.conflict.take() else { return };
        if choice == Choice::Cancel {
            return;
        }
        if choice == Choice::Skip {
            conflict.files.retain(|file| !local_name(file).is_ok_and(|name| conflict.existing.contains(name)));
        }
        if conflict.files.is_empty() {
            self.files.receipt = Some("No files copied.".into());
            return;
        }
        self.begin_upload(conflict.files, conflict.directory, choice == Choice::Replace);
    }

    fn begin_upload(&mut self, files: Vec<PathBuf>, directory: String, replace: bool) {
        self.start_transfer("Uploading…", move |access| async move {
            FilesUpdate::Uploaded(access.upload(files, &directory, replace).await, directory)
        });
    }

    pub fn choose_file_download(&mut self, entries: Vec<Entry>, tx: &mut Tx) {
        if !self.files.can_transfer() || entries.is_empty() || entries.iter().any(|entry| !entry.transferable()) {
            return;
        }
        let identity = self.files.identity.clone();
        let names = if entries.len() == 1 { entries[0].name.as_str() } else { "the selected items" };
        let title = format!("Choose where to save {names}. Existing local files won’t be replaced.");
        tx.open_folder(rune::FileDialogOptions { title, ..Default::default() }, move |s: &mut State, result, _| {
            if s.files.identity != identity || !s.files.can_transfer() {
                return;
            }
            match result {
                Ok(Some(folder)) => s.start_transfer("Downloading…", move |access| async move {
                    let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
                    FilesUpdate::Downloaded(access.save(entries, &folder).await, name)
                }),
                Ok(None) => {}
                Err(error) => s.files.error = Some(error.to_string()),
            }
        });
    }

    pub fn prepare_file_drag(&mut self, entries: Vec<Entry>) {
        if !self.files.can_transfer() || entries.is_empty() || entries.iter().any(|entry| !entry.transferable()) {
            return;
        }
        let remote = entries.iter().map(|entry| entry.path.clone()).collect();
        self.start_transfer("Preparing to drag…", move |access| async move {
            FilesUpdate::Exported(access.stage(entries).await.map(|(_folder, paths)| Export { _folder, paths, remote }))
        });
    }

    pub fn choose_file_upload(&mut self, folder: bool, tx: &mut Tx) {
        let identity = self.files.identity.clone();
        let dest = self.files.directory.clone();
        if folder {
            tx.open_folder(
                rune::FileDialogOptions { title: "Upload Folder".into(), ..Default::default() },
                move |s: &mut State, result, _| {
                    if s.files.identity == identity {
                        match result {
                            Ok(Some(folder)) => s.upload_files(vec![folder], dest),
                            Ok(None) => {}
                            Err(error) => s.files.error = Some(error.to_string()),
                        }
                    }
                },
            );
        } else {
            tx.open_files(
                rune::FileDialogOptions { title: "Upload".into(), ..Default::default() },
                move |s: &mut State, result, _| {
                    if s.files.identity == identity {
                        match result {
                            Ok(Some(files)) => s.upload_files(files, dest),
                            Ok(None) => {}
                            Err(error) => s.files.error = Some(error.to_string()),
                        }
                    }
                },
            );
        }
    }
}
