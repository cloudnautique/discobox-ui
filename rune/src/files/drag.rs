//! Prefetch a single drag selection and keep handed-off paths alive for the native drop.

use super::{FilesUpdate, Identity, Msg, State};
use crate::client::files::{DownloadLimit, Entry};
use crate::client::{ClientError, Result};
use crate::net::transport::runtime;
use rune::{DragItem, DragOutcome};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const HOVER_DELAY: f64 = 0.16;
const PRESS_DELAY: f64 = 0.02;
const DROP_GRACE: f64 = 60.0;
// Rune delivers drag end to a live source row. Allow time for the system to
// finish the drop even when the row has disappeared (for example on disconnect).
const ORPHAN_GRACE: f64 = 10.0 * 60.0;
const CACHE_BYTES: u64 = 50 << 20;
const MAX_ENTRIES: usize = 4096;

pub struct Budget {
    total: Arc<Mutex<u64>>,
    reserved: u64,
    visited: usize,
    cancelled: CancellationToken,
}

impl Budget {
    pub(super) fn cancellation(&self) -> &CancellationToken {
        &self.cancelled
    }

    pub(super) fn visit(&mut self) -> Result<()> {
        self.visited += 1;
        if self.visited > MAX_ENTRIES {
            return Err(ClientError::new("Too many files to drag. Choose Download… to save them."));
        }
        Ok(())
    }

    pub(super) fn reserve(&mut self, bytes: u64) -> Result<DownloadLimit> {
        let limit = DownloadLimit { bytes, cancelled: self.cancelled.clone() };
        limit.check(0)?;
        let mut total = self.total.lock().unwrap();
        let available = CACHE_BYTES - *total;
        if bytes > available {
            return Err(ClientError::new("Drag cache limit (50 MiB) reached. Choose Download… to save these files."));
        }
        *total += bytes;
        self.reserved += bytes;
        Ok(limit)
    }
}

impl Drop for Budget {
    fn drop(&mut self) {
        *self.total.lock().unwrap() -= self.reserved;
    }
}

pub struct Export {
    // Fields drop in this order: delete the paths before making the bytes available.
    _folder: TempDir,
    paths: Vec<PathBuf>,
    _budget: Budget,
}

impl Export {
    pub(super) fn new(folder: TempDir, paths: Vec<PathBuf>, budget: Budget) -> Self {
        Self { _folder: folder, paths, _budget: budget }
    }
}

pub enum Update {
    Progress(u64),
    Finished(Result<Export>),
}

pub enum Status<'a> {
    Downloading(u64),
    Ready,
    Failed(&'a str),
}

enum Phase {
    Queued(f64),
    Downloading(u64),
    Ready(Arc<Export>),
    Failed(String),
}

struct Candidate {
    id: u64,
    entries: Vec<Entry>,
    hover: Option<String>,
    cancelled: CancellationToken,
    phase: Phase,
}

impl Candidate {
    fn contains(&self, row: &str) -> bool {
        self.entries.iter().any(|entry| entry.path == row)
    }
}

impl Drop for Candidate {
    fn drop(&mut self) {
        self.cancelled.cancel();
    }
}

struct ActiveDrag {
    source: String,
    identity: Identity,
    export: Arc<Export>,
    orphan_deadline: Option<f64>,
}

#[derive(Default)]
struct NativePaths {
    active: Option<ActiveDrag>,
    retired: Vec<(f64, Arc<Export>)>,
}

impl NativePaths {
    fn retire_active(&mut self, now: f64, keep: bool) {
        let Some(ActiveDrag { export, .. }) = self.active.take() else { return };
        if keep {
            // The file manager may still be copying after the drag session finishes.
            self.retired.retain(|(_, past)| !Arc::ptr_eq(past, &export));
            self.retired.push((now + DROP_GRACE, export));
        }
    }
}

#[derive(Default)]
pub struct DragCache {
    candidate: Option<Candidate>,
    total: Arc<Mutex<u64>>,
    counter: u64,
    // Rune queries the drag payload with &State. Pin its files at that point, before
    // native drag start, so navigation cannot delete them while the OS uses them.
    paths: RefCell<NativePaths>,
    // Own the parent in the session as well so shutdown can remove partial downloads.
    folder: Option<TempDir>,
}

impl DragCache {
    pub fn status(&self, row: &str) -> Option<Status<'_>> {
        let c = self.candidate.as_ref().filter(|c| c.contains(row))?;
        match &c.phase {
            Phase::Queued(_) => Some(Status::Downloading(0)),
            Phase::Downloading(bytes) => Some(Status::Downloading(*bytes)),
            Phase::Ready(_) => Some(Status::Ready),
            Phase::Failed(error) => Some(Status::Failed(error)),
        }
    }

    pub(super) fn clear(&mut self) {
        self.candidate = None;
    }

    fn queue(&mut self, entries: Vec<Entry>, hover: Option<String>, now: f64) {
        if entries.is_empty() || entries.iter().any(|entry| !entry.transferable()) {
            self.clear();
            return;
        }
        let due = now + if hover.is_some() { HOVER_DELAY } else { PRESS_DELAY };
        if let Some(c) = &mut self.candidate
            && c.entries.iter().map(|e| &e.path).eq(entries.iter().map(|e| &e.path))
            && !(hover.is_none() && matches!(c.phase, Phase::Failed(_)))
        {
            if hover.is_none() {
                c.hover = None;
                if let Phase::Queued(at) = &mut c.phase {
                    *at = at.min(due);
                }
            } else if c.hover.is_some() {
                c.hover = hover;
            }
            return;
        }
        self.counter = self.counter.wrapping_add(1);
        self.candidate = Some(Candidate {
            id: self.counter,
            entries,
            hover,
            cancelled: CancellationToken::new(),
            phase: Phase::Queued(due),
        });
    }

    pub(super) fn apply(&mut self, id: u64, update: Update) {
        let Some(c) = self.candidate.as_mut().filter(|c| c.id == id) else { return };
        match update {
            Update::Progress(delta) => {
                if let Phase::Downloading(bytes) = &mut c.phase {
                    *bytes += delta;
                }
            }
            Update::Finished(result) => {
                c.phase = match result {
                    Ok(export) => Phase::Ready(Arc::new(export)),
                    Err(error) => Phase::Failed(error.message),
                }
            }
        }
    }
}

impl State {
    pub fn select_file_row(&mut self, row: &str, extend: bool, drag: bool, now: f64) {
        if extend {
            if !self.files.selected.remove(row) {
                self.files.selected.insert(row.into());
            }
        } else if !drag || !self.files.selected.contains(row) {
            self.files.selected.clear();
            self.files.selected.insert(row.into());
        }
        if drag && self.files.can_transfer() {
            self.files.drag.queue(self.files.selected_entries(), None, now);
        } else {
            self.files.drag.clear();
        }
    }

    pub fn hover_file_drag(&mut self, row: &str, inside: bool, now: f64) {
        if inside && self.files.can_transfer() {
            let entries = if self.files.selected.contains(row) {
                self.files.selected_entries()
            } else {
                self.files.entries.iter().filter(|entry| entry.path == row).cloned().collect()
            };
            self.files.drag.queue(entries, Some(row.into()), now);
        } else if self.files.drag.candidate.as_ref().and_then(|c| c.hover.as_deref()) == Some(row) {
            self.files.drag.clear();
        }
    }

    pub fn file_drag_item(&self, row: &str) -> Option<DragItem> {
        let identity = self.files.identity.as_ref()?;
        let (target, generation) = self.files_target()?;
        if !self.files.can_transfer() || identity.target != target || identity.generation != generation {
            return None;
        }
        let c = self.files.drag.candidate.as_ref().filter(|c| c.contains(row))?;
        let Phase::Ready(export) = &c.phase else { return None };
        let mut paths = self.files.drag.paths.borrow_mut();
        // A source row may have been removed before Rune could send its end callback.
        paths.retire_active(self.now, true);
        paths.active = Some(ActiveDrag {
            source: row.into(),
            identity: identity.clone(),
            export: export.clone(),
            orphan_deadline: None,
        });
        Some(export.paths.iter().fold(DragItem::new(), |item, path| item.file(path.clone())))
    }

    pub fn finish_file_drag(&mut self, row: &str, outcome: DragOutcome, now: f64) {
        let paths = self.files.drag.paths.get_mut();
        if paths.active.as_ref().is_some_and(|active| active.source == row) {
            paths.retire_active(now, outcome != DragOutcome::Cancelled);
        }
    }

    pub fn file_drag_wake(&self) -> Option<f64> {
        let due = self.files.drag.candidate.as_ref().and_then(|c| match c.phase {
            Phase::Queued(at) => Some(at),
            _ => None,
        });
        let paths = self.files.drag.paths.borrow();
        due.into_iter()
            .chain(paths.active.as_ref().and_then(|active| active.orphan_deadline))
            .chain(paths.retired.iter().map(|(at, _)| *at))
            .reduce(f64::min)
    }

    pub fn tick_file_drag(&mut self, now: f64) -> bool {
        let cache = &mut self.files.drag;
        let paths = cache.paths.get_mut();
        paths.retired.retain(|(at, _)| now < *at);
        if let Some(active) = &mut paths.active {
            let mounted = self.files.identity.as_ref() == Some(&active.identity)
                && self.files.entries.iter().any(|entry| entry.path == active.source);
            if mounted {
                active.orphan_deadline = None;
            } else if now >= *active.orphan_deadline.get_or_insert(now + ORPHAN_GRACE) {
                paths.active = None;
            }
        }
        let Some(c) = cache.candidate.as_mut() else { return false };
        if !matches!(c.phase, Phase::Queued(at) if now >= at) {
            return false;
        }
        let Some(identity) = self.files.identity.clone() else { return false };
        if cache.folder.is_none() {
            match tempfile::Builder::new().prefix("discobox-drag-").tempdir() {
                Ok(folder) => cache.folder = Some(folder),
                Err(error) => {
                    c.phase = Phase::Failed(error.to_string());
                    return true;
                }
            }
        }
        let folder = cache.folder.as_ref().unwrap().path().to_path_buf();
        let id = c.id;
        let entries = c.entries.clone();
        let budget = Budget { total: cache.total.clone(), reserved: 0, visited: 0, cancelled: c.cancelled.clone() };
        let sequence = self.files.sequence;
        let publish = self.jobs.publisher();
        let report = {
            let identity = identity.clone();
            let pending = Mutex::new((0, Instant::now()));
            Arc::new(move |bytes| {
                let mut progress = pending.lock().unwrap();
                progress.0 += bytes;
                if progress.1.elapsed() >= Duration::from_millis(100) {
                    publish(Msg::Files {
                        identity: identity.clone(),
                        sequence,
                        update: FilesUpdate::Drag(id, Update::Progress(std::mem::take(&mut progress.0))),
                    });
                    progress.1 = Instant::now();
                }
            })
        };
        let Some(access) = self.files_access(&identity, report) else {
            self.files.drag.clear();
            return true;
        };
        self.files.drag.candidate.as_mut().unwrap().phase = Phase::Downloading(0);
        self.jobs.spawn(move || Msg::Files {
            identity,
            sequence,
            update: FilesUpdate::Drag(id, Update::Finished(runtime().block_on(access.stage(entries, &folder, budget)))),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_budget_counts_all_exports_until_their_files_are_removed() {
        let total = Arc::default();
        let new_budget =
            || Budget { total: Arc::clone(&total), reserved: 0, visited: 0, cancelled: CancellationToken::new() };
        let mut first = new_budget();
        let limit = first.reserve(CACHE_BYTES - 1).unwrap();
        assert!(limit.check(CACHE_BYTES).is_err(), "reject growing content before writing it");
        let mut second = new_budget();
        assert!(second.reserve(2).is_err());
        assert!(second.reserve(1).is_ok());
        drop(first);
        assert!(second.reserve(CACHE_BYTES - 1).is_ok());
    }
}
