//! Following the selection, and reading terminals and the screen when they are due.

use super::{Around, Details, DetailsMsg, Following};
use crate::app::{BOOT_WINDOW, EXECS_TIMEOUT, Msg};
use crate::client::{Operation, Request, decode};
use crate::cx::{Cx, Effect};
use crate::model::{ExecList, Sandbox, Screen};

impl Following {
    /// Follow the selection, and read terminals and the screen when due.
    pub fn tick(&mut self, cx: &mut Cx, around: Around, now: f64, poll: bool) -> bool {
        let mut changed = false;
        let selection = cx.selected().cloned().and_then(|target| {
            let host = cx.host(&target.host)?;
            let (generation, running) =
                (host.generation, host.find(&target.id).is_some_and(Sandbox::has_running_runtime));
            Some((target, generation, running))
        });
        if self.current.as_ref().map(|d| (&d.target, d.generation))
            != selection.as_ref().map(|(target, generation, _)| (target, *generation))
        {
            self.current = selection.map(|(target, generation, running)| Details::new(target, generation, running));
            changed = true;
        } else if let (Some(d), Some((_, _, running))) = (&mut self.current, &selection)
            && d.running != *running
        {
            let running = *running;
            if !running {
                cx.emit(Effect::EndLiveSelection);
            }
            d.running = running;
            d.booting_until = if running { now + BOOT_WINDOW } else { 0.0 };
            d.exec_revision += 1;
            d.loading_execs = false;
            d.loaded = false;
            d.error = None;
            d.next_screen = now;
            d.previews.clear();
            changed = true;
        }
        if let Some(d) = self.current.as_mut()
            && d.loading_execs
            && !d.loaded
            && d.error.is_none()
            && now - d.reading_since > EXECS_TIMEOUT
        {
            // The read is still out. Say so instead of loading forever; the late answer is dropped.
            crate::diag::log(
                "details",
                format!("{} execs read timed out after {EXECS_TIMEOUT} s: showing an error with Retry", d.target.id),
            );
            d.loading_execs = false;
            d.exec_revision += 1;
            d.error = Some(format!("This box's terminal didn\u{2019}t load within {EXECS_TIMEOUT:.0} seconds."));
            d.error_refused = false;
            d.next_execs = f64::INFINITY;
            changed = true;
        }
        let Some(d) = &self.current else { return changed };
        let target = d.target.clone();
        let Some(h) = cx.host(&target.host).filter(|h| h.connection.is_connected()) else {
            crate::diag::log_changed(
                &format!("details.skip.{}", target.id),
                "details",
                format!("{} not read: host {} is not connected", target.id, target.host),
            );
            return changed;
        };
        let Some(project) = h.project_id.clone() else {
            crate::diag::log_changed(
                &format!("details.skip.{}", target.id),
                "details",
                format!("{} not read: host {} has no project id yet", target.id, target.host),
            );
            return changed;
        };
        let (client, generation) = (h.client.clone(), h.generation);
        // A box can't open itself through the server: say so without asking it.
        if around.own_box == Some(target.id.as_str()) {
            let d = self.current.as_mut().unwrap();
            if d.error.is_none() {
                d.error = Some(crate::client::OWN_BOX.to_owned());
                d.error_refused = true;
                d.loaded = false;
                changed = true;
            }
            return changed;
        }
        // First reads and explicit refreshes are requested. Later reads are scheduled by the clock.
        let first_execs = !d.loaded && d.error.is_none();
        let first_screen = d.screen.is_none() && d.screen_error.is_none();
        let execs_due = !d.loading_execs
            && (first_execs || (Self::interval(cx.prefs(), cx.presence(), false).is_some() && now >= d.next_execs));
        let screen_due = !around.live_terminal
            && !d.loading_screen
            && (first_screen
                || (!around.files_cover
                    && Self::interval(cx.prefs(), cx.presence(), true).is_some()
                    && now >= d.next_screen));
        let screen = d.exec.clone().filter(|_| screen_due);
        if execs_due {
            let (c, t, p) = (client.clone(), target.clone(), project.clone());
            let scheduled = poll && !first_execs;
            let details = self.current.as_mut().unwrap();
            details.loading_execs = true;
            let revision = details.exec_revision;
            details.reading_since = now;
            if scheduled {
                cx.emit(Effect::ReadStarted(target.host.clone()));
            }
            crate::diag::log(
                "details",
                format!("{} execs read started (revision {revision}, scheduled {scheduled})", t.id),
            );
            cx.spawn(move || {
                let began = std::time::Instant::now();
                let result = c
                    .perform(&Request::new(Operation::Execs).project(p).sandbox(&t.id))
                    .and_then(|body| decode::<ExecList>(Operation::Execs, &body));
                crate::diag::log(
                    "details",
                    format!(
                        "{} execs read finished after {} ms: {}",
                        t.id,
                        began.elapsed().as_millis(),
                        match &result {
                            Ok(list) => format!("ok, {} exec(s)", list.execs.len()),
                            Err(e) => format!("error: {}", e.message),
                        }
                    ),
                );
                let host = t.host.clone();
                let message = Msg::from(DetailsMsg::Execs { target: t, generation, revision, result });
                Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
            });
        }
        if let Some(exec) = screen {
            self.current.as_mut().unwrap().loading_screen = true;
            let scheduled = poll && !first_screen;
            if scheduled {
                cx.emit(Effect::ReadStarted(target.host.clone()));
            }
            cx.spawn(move || {
                let result = client
                    .perform(&Request::new(Operation::Screen).project(project).sandbox(&target.id).exec(&exec))
                    .and_then(|body| decode::<Screen>(Operation::Screen, &body));
                let host = target.host.clone();
                let message = Msg::from(DetailsMsg::Screen { target, generation, exec, result });
                Msg::ReadFinished { host, generation, scheduled, message: Box::new(message) }
            });
        }
        changed
    }
}
