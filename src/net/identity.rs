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

static FILE_USED: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// The identity file this session used because the OS secure store was unavailable, if it did.
pub fn file_used() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    return TEST_FILE.with(|f| f.borrow().clone());
    #[cfg(not(test))]
    FILE_USED.lock().ok().and_then(|p| p.clone())
}

#[cfg(test)]
thread_local! {
    /// What `file_used` answers in a test, so tests of the screens never see another test's launch.
    pub static TEST_FILE: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Where the app keeps its own identity file when the OS secure store can't hold one: in the app's
/// state directory, beside the diagnostics log.
pub fn file_path() -> std::path::PathBuf {
    dirs::state_dir().or_else(dirs::data_local_dir).unwrap_or_default().join("discobox").join("desktop-identity.pem")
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
