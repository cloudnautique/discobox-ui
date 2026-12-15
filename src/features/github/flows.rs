//! One flow at a time. Both windows (main and Settings) are in one process and can show the same
//! GitHub accounts page; a device flow or a manifest creation must not run twice, or two
//! sign-ins race to save competing credentials.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

/// What a window says to a person asking to start a flow another window is already running.
pub const BUSY: &str = "Another window is already signing in with this app.";

fn held() -> &'static Mutex<HashSet<(String, String)>> {
    static HELD: OnceLock<Mutex<HashSet<(String, String)>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// The right to run one flow, kept by `(server identity, App client id or manifest name)` until
/// it is dropped: when the flow ends, fails or is cancelled, or the window holding it goes.
#[derive(Debug)]
pub struct FlowLease {
    key: (String, String),
}

impl FlowLease {
    /// Takes the lease for `what` on `server`, unless a flow already holds it.
    pub fn take(server: &str, what: &str) -> Result<FlowLease, &'static str> {
        let key = (server.to_owned(), what.to_owned());
        if held().lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone()) {
            Ok(FlowLease { key })
        } else {
            Err(BUSY)
        }
    }
}

impl Drop for FlowLease {
    fn drop(&mut self) {
        held().lock().unwrap_or_else(|e| e.into_inner()).remove(&self.key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_taker_of_the_same_flow_is_refused_until_the_first_lets_go() {
        let first = FlowLease::take("lease-test-a", "Iv23x").unwrap();
        assert_eq!(FlowLease::take("lease-test-a", "Iv23x").unwrap_err(), BUSY);
        // Another app, or another computer, is another flow.
        assert!(FlowLease::take("lease-test-a", "Iv23y").is_ok());
        assert!(FlowLease::take("lease-test-b", "Iv23x").is_ok());
        drop(first);
        assert!(FlowLease::take("lease-test-a", "Iv23x").is_ok());
    }
}
