//! The desktop app's enrolled iroh identity.

use std::sync::atomic::{AtomicBool, Ordering};

use super::diagnosis::Step;

/// Why the desktop key couldn't be had, and which step failed.
#[derive(Debug)]
pub struct Failure {
    pub step: Step,
    pub message: String,
}

static LEGACY_USED: AtomicBool = AtomicBool::new(false);

pub fn legacy_used() -> bool {
    LEGACY_USED.load(Ordering::Relaxed)
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod secure;

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
pub use secure::load;

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
pub fn load() -> Result<ed25519_dalek::SigningKey, Failure> {
    Err(Failure {
        step: Step::KeyRead,
        message: "There is no OS secure store for the Discobox identity on this platform.".into(),
    })
}
