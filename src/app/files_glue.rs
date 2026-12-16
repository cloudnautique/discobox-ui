//! `State`'s side of the Files pane (`features/files`): which box it is bound to, and what each
//! entry point lends it.

use super::{BoxRef, State};
use crate::client::files::Entry;
use crate::cx::Cx;
use crate::features::files::{Bound, Browser, Choice, FilesUpdate, Identity};
use crate::features::task_rail::TaskTab;
use rune::{DragItem, DragOutcome, Tx};
use std::path::PathBuf;

impl State {
    /// The box the Files pane (or a task's Files tab) reads, once it can be read.
    fn files_target(&self) -> Bound {
        let selected = self.selection.selected();
        // Set aside by *Maximize agent*, Files stays bound, so its folder and its transfer are kept.
        let aside = selected.is_some() && self.focus.files_aside() == selected;
        let target = if self.files.visible() || aside { selected? } else { self.task_target(TaskTab::Files)? };
        let host = self.host(&target.host)?;
        let b = host.find(&target.id)?;
        (host.connection().is_connected()
            && host.project_id().is_some()
            && b.has_running_runtime()
            && !self.is_pending(target))
        .then(|| (target.clone(), host.generation()))
    }

    fn filing<R>(&mut self, f: impl FnOnce(&mut Browser, &mut Cx, &Bound) -> R) -> R {
        let bound = self.files_target();
        let mut cx = crate::cx!(self);
        let r = f(&mut self.files, &mut cx, &bound);
        self.settle();
        r
    }

    pub fn toggle_files(&mut self) {
        self.files.set_visible(!self.files.visible());
        self.focus.forget_files();
        // Files opens as a split with the terminal; *Maximize* is a second step.
        self.shell.files_toggled();
        self.sync_files();
    }

    pub fn sync_files(&mut self) -> bool {
        let current = self.files_target();
        let task_files: Option<BoxRef> = self.task_target(TaskTab::Files).cloned();
        let details = &self.details;
        let execs_of = |identity: &Identity| {
            details
                .current()
                .filter(|d| {
                    d.target() == identity.target()
                        && d.generation() == identity.generation()
                        && (d.loaded() || d.error().is_some())
                })
                .map(|d| d.execs().as_slice())
        };
        let mut cx = crate::cx!(self);
        let changed = self.files.sync(&mut cx, current, task_files.as_ref(), &execs_of);
        self.settle();
        changed
    }

    pub fn load_files(&mut self, path: String) {
        self.filing(|f, cx, bound| f.load(cx, bound, path));
    }

    pub fn apply_files(&mut self, identity: Identity, sequence: u64, update: FilesUpdate) {
        self.filing(|f, cx, bound| f.apply(cx, bound, identity, sequence, update));
    }

    pub fn cancel_file_transfer(&mut self) {
        self.files.cancel_transfer();
    }

    pub fn upload_files(&mut self, files: Vec<PathBuf>, directory: String) {
        self.filing(|f, cx, bound| f.upload(cx, bound, files, directory));
    }

    pub fn resolve_file_conflict(&mut self, choice: Choice) {
        self.filing(|f, cx, bound| f.resolve_conflict(cx, bound, choice));
    }

    fn download_files(&mut self, entries: Vec<Entry>, folder: PathBuf) {
        self.filing(|f, cx, bound| {
            f.start_transfer(cx, bound, "Downloading…", move |access| async move {
                let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
                FilesUpdate::Downloaded(access.save(entries, &folder).await, name)
            });
        });
    }

    pub fn choose_file_download(&mut self, entries: Vec<Entry>, tx: &mut Tx) {
        if !self.files.can_transfer() || entries.is_empty() || entries.iter().any(|entry| !entry.transferable()) {
            return;
        }
        let identity = self.files.identity().clone();
        let names = if entries.len() == 1 { entries[0].name.as_str() } else { "the selected items" };
        let title = format!("Choose where to save {names}. Existing local files won’t be replaced.");
        tx.open_folder(rune::FileDialogOptions { title, ..Default::default() }, move |s: &mut State, result, _| {
            if *s.files.identity() != identity || !s.files.can_transfer() {
                return;
            }
            match result {
                Ok(Some(folder)) => s.download_files(entries, folder),
                Ok(None) => {}
                Err(error) => s.files.fail(error.to_string()),
            }
        });
    }

    pub fn choose_file_upload(&mut self, folder: bool, tx: &mut Tx) {
        let identity = self.files.identity().clone();
        let dest = self.files.directory().clone();
        if folder {
            tx.open_folder(
                rune::FileDialogOptions { title: "Upload Folder".into(), ..Default::default() },
                move |s: &mut State, result, _| {
                    if *s.files.identity() == identity {
                        match result {
                            Ok(Some(folder)) => s.upload_files(vec![folder], dest),
                            Ok(None) => {}
                            Err(error) => s.files.fail(error.to_string()),
                        }
                    }
                },
            );
        } else {
            tx.open_files(
                rune::FileDialogOptions { title: "Upload".into(), ..Default::default() },
                move |s: &mut State, result, _| {
                    if *s.files.identity() == identity {
                        match result {
                            Ok(Some(files)) => s.upload_files(files, dest),
                            Ok(None) => {}
                            Err(error) => s.files.fail(error.to_string()),
                        }
                    }
                },
            );
        }
    }

    pub fn select_file_row(&mut self, row: &str, extend: bool, drag: bool, now: f64) {
        self.files.select_row(row, extend, drag, now);
    }

    pub fn hover_file_drag(&mut self, row: &str, inside: bool, now: f64) {
        self.files.hover_drag(row, inside, now);
    }

    pub fn file_drag_item(&self, row: &str) -> Option<DragItem> {
        self.files.drag_item(&self.files_target(), row, self.now)
    }

    pub fn finish_file_drag(&mut self, row: &str, outcome: DragOutcome, now: f64) {
        self.files.finish_drag(row, outcome, now);
    }

    pub fn file_drag_wake(&self) -> Option<f64> {
        self.files.drag_wake()
    }

    pub fn tick_file_drag(&mut self, now: f64) -> bool {
        self.filing(|f, cx, bound| f.tick_drag(cx, bound, now))
    }

    pub fn show_file_preview(&mut self, path: &str) {
        self.filing(|f, cx, bound| f.show_preview(cx, bound, path));
    }

    pub fn close_file_preview(&mut self) {
        self.files.close_preview();
    }

    pub fn step_file_preview(&mut self, step: i32) {
        self.filing(|f, cx, bound| f.step_preview(cx, bound, step));
    }

    pub fn preview_first_bytes(&mut self) {
        self.filing(|f, cx, bound| f.preview_first_bytes(cx, bound));
    }
}
