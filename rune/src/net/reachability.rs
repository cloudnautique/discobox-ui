//! The OS network monitor only wakes the UI. Host recovery remains in State.

use n0_watcher::Watcher;
use netwatch::netmon::{Monitor, State};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Reachability {
    pending: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Reachability {
    pub fn start(waker: rune::Waker) -> Self {
        let pending = Arc::new(AtomicBool::new(false));
        let notify = pending.clone();
        let task = super::transport::runtime().spawn(async move {
            let monitor = match Monitor::new().await {
                Ok(monitor) => monitor,
                Err(error) => {
                    eprintln!("Couldn’t watch for network changes: {error}");
                    return;
                }
            };
            let mut watch = monitor.interface_state();
            let mut previous = watch.get();
            while let Ok(next) = watch.updated().await {
                if should_probe(&previous, &next) {
                    notify.store(true, Ordering::Release);
                    waker();
                }
                previous = next;
            }
        });
        Self { pending, task }
    }

    pub fn take_hint(&self) -> bool {
        self.pending.swap(false, Ordering::AcqRel)
    }
}

impl Drop for Reachability {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn should_probe(previous: &State, next: &State) -> bool {
    (next.have_v4 || next.have_v6) && (next.is_major_change(previous) || next.last_unsuspend != previous.last_unsuspend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_when_network_returns_or_an_available_route_changes() {
        let online = State::fake();
        let offline = State { have_v4: false, have_v6: false, default_route_interface: None, ..online.clone() };
        let rerouted = State { default_route_interface: Some("wifi".into()), ..online.clone() };
        assert!(!should_probe(&online, &offline));
        assert!(!should_probe(&online, &online));
        assert!(should_probe(&offline, &online));
        assert!(should_probe(&online, &rerouted));
    }
}
