//! Managers and what they leave behind. `tree` derives who works under whom from the inventory;
//! `files` reads a manager's reports and wakes. This module owns the read state of the folders,
//! behind a private map, and works through a `Cx`.
//!
//! Which managers' folders are on screen is for the caller to say (it depends on the shell and
//! Home); this module reads those, again every few seconds.

pub mod files;
mod recognise;
pub mod tree;

pub use files::{ManagerFiles, Reply};
pub use recognise::Candidate;
pub use tree::*;

use crate::app::{BoxRef, Msg};
use crate::cx::{Cx, Effect};
use crate::data::Poll;
use crate::features::files::transfer::Access;
use std::collections::BTreeMap;
use std::sync::Arc;

pub enum ManagersMsg {
    /// A manager's folders were read.
    Files(Reply),
}

impl ManagersMsg {
    /// The connection a read was asked of.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            ManagersMsg::Files(r) => Some((&r.target.host, r.generation)),
        }
    }
}

#[derive(Default)]
pub struct Managers {
    by_box: BTreeMap<(String, String), ManagerFiles>,
    /// The managers the person ticked in *Recognise existing managers?* (none start ticked).
    ticked: std::collections::BTreeSet<(String, String)>,
}

fn key(target: &BoxRef) -> (String, String) {
    (target.host.clone(), target.id.clone())
}

impl Managers {
    pub fn files(&self, target: &BoxRef) -> Option<&ManagerFiles> {
        self.by_box.get(&key(target))
    }

    /// Reads the folders of the managers on screen, and again every few seconds.
    pub fn tick(&mut self, cx: &mut Cx, targets: &[BoxRef], now: f64) {
        for target in targets {
            self.tick_one(cx, target, now);
        }
    }

    fn tick_one(&mut self, cx: &mut Cx, target: &BoxRef, now: f64) {
        let Some(generation) = cx.host(&target.host).map(|h| h.generation()) else { return };
        let fresh = || ManagerFiles { poll: Poll::new(generation, 0.0), ..Default::default() };
        let files = self.by_box.entry(key(target)).or_insert_with(fresh);
        if !files.poll.is_for(generation) {
            *files = fresh();
        }
        if !files.poll.due(now) {
            return;
        }
        self.read(cx, target, now);
    }

    fn read(&mut self, cx: &mut Cx, target: &BoxRef, now: f64) {
        let Some(host) = cx.host(&target.host) else { return };
        let Some(project) = host.project_id().map(str::to_owned) else { return };
        let access = Access {
            client: host.transport().clone(),
            project,
            sandbox: target.id.clone(),
            progress: Arc::new(|_| {}),
        };
        let generation = host.generation();
        let Some(files) = self.by_box.get_mut(&key(target)) else { return };
        files.poll.start();
        files.poll.schedule(now + files::EVERY);
        let want = files.selected.clone();
        let target = target.clone();
        cx.spawn(move || {
            let result = crate::net::transport::runtime().block_on(files::read(access, want));
            Msg::Managers(Box::new(ManagersMsg::Files(Reply { target, generation, result })))
        });
    }

    /// When the shown managers' folders are next due.
    pub fn wake(&self, targets: &[BoxRef]) -> Option<f64> {
        targets
            .iter()
            .filter_map(|target| self.files(target).map_or(Some(0.0), |files| files.poll.wake()))
            .reduce(f64::min)
    }

    /// A report on the Reports page of the manager `target`; `targets` are the folders on screen.
    pub fn select_report(&mut self, cx: &mut Cx, target: &BoxRef, path: &str, targets: &[BoxRef], now: f64) {
        let Some(files) = self.by_box.get_mut(&key(target)) else { return };
        if !files.reports.iter().any(|r| r.path == path) {
            return;
        }
        files.selected = Some(path.to_owned());
        files.revision += 1;
        // Shown at once as loading; the read that follows fills it in.
        files.body = None;
        if !files.poll.reading() {
            files.poll.soon();
        }
        self.tick(cx, targets, now);
    }

    pub fn update(&mut self, cx: &mut Cx, msg: ManagersMsg) {
        match msg {
            ManagersMsg::Files(reply) => self.apply(cx, reply),
        }
    }

    fn apply(&mut self, cx: &mut Cx, reply: Reply) {
        // The cache is cleared when the connection changes; a read for an earlier one is the
        // dispatcher's to drop, and one for an earlier cache is dropped here.
        let Some(files) = self.by_box.get_mut(&key(&reply.target)).filter(|f| f.poll.is_for(reply.generation)) else {
            return;
        };
        files.poll.finish(cx.now, &reply.result);
        if files.poll.refused() {
            files.poll.schedule(files.poll.next() + files::REFUSED_EVERY - files::EVERY);
        }
        files.revision += 1;
        let newest = match &reply.result {
            Ok(read) => Some(read.reports.first().map(|r| {
                let title = files::report_title(read.latest.as_deref().unwrap_or(""), &r.name);
                (r.path.clone(), title)
            })),
            Err(_) => None,
        };
        match reply.result {
            Ok(read) => {
                files.loaded = true;
                files.error = None;
                files.reports = read.reports;
                files.wakes = read.wakes;
                files.latest = read.latest;
                // A choice made while this read ran wins: ask again.
                match (&files.selected, &read.body) {
                    (Some(chosen), Some((path, _))) if chosen != path => files.poll.soon(),
                    _ => files.body = read.body,
                }
                if files.selected.as_ref().is_some_and(|p| !files.reports.iter().any(|r| r.path == *p)) {
                    files.selected = None;
                }
            }
            Err(error) => files.error = Some(error.message),
        }
        if let Some(newest) = newest {
            cx.emit(Effect::NewestReport { target: reply.target, newest });
        }
    }

    /// Both folders read as empty, for tests.
    #[cfg(test)]
    pub fn set_empty_for_test(&mut self, target: &BoxRef, generation: u64) {
        let files = ManagerFiles { poll: Poll::new(generation, f64::INFINITY), loaded: true, ..Default::default() };
        self.by_box.insert(key(target), files);
    }

    /// Its wakes are these, as titles and times, in this order.
    #[cfg(test)]
    pub fn set_wakes_for_test(&mut self, target: &BoxRef, wakes: &[(&str, f64)]) {
        let files = self.by_box.entry(key(target)).or_default();
        files.wakes = wakes.iter().map(|(title, at)| files::Wake::for_test(title, *at)).collect();
        files.revision += 1;
    }

    /// A read of one report, as the job brings it back, and a read marked as in flight (tests).
    #[cfg(test)]
    pub fn reply_for_test(target: &BoxRef, generation: u64, report: &str) -> ManagersMsg {
        Self::reply_at_for_test(target, generation, report, None)
    }

    /// The same, the report written at `modified`.
    #[cfg(test)]
    pub fn reply_at_for_test(target: &BoxRef, generation: u64, report: &str, modified: Option<f64>) -> ManagersMsg {
        let report = files::Report { name: report.into(), path: report.into(), modified };
        let read =
            files::Read { reports: vec![report], wakes: Vec::new(), latest: Some("an old report".into()), body: None };
        ManagersMsg::Files(Reply { target: target.clone(), generation, result: Ok(read) })
    }

    #[cfg(test)]
    pub fn set_reading_for_test(&mut self, target: &BoxRef) {
        if let Some(files) = self.by_box.get_mut(&key(target)) {
            files.poll.start();
        }
    }

    #[cfg(test)]
    pub fn clear_for_test(&mut self) {
        self.by_box.clear();
    }
}
