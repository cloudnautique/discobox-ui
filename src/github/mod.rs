//! GitHub: the Apps and logins Discobox acts as, and how a manager's box is given access.
//!
//! - `app`: the manifest flow that makes the person's own GitHub App, and the device flow.
//! - `accounts`: the logins kept on the computer, and the page's state.
//! - `settings`: the Settings window's page.
//!
//! How a new manager gets its GitHub token (`app/github_access.rs`) is part of `State` and moves
//! with the onboarding feature.

pub mod accounts;
pub mod app;
pub mod settings;
