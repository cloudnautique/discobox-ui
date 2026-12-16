//! Home of the new shell (docs/design/new-shell/SPEC.md §5), drawn by `psycho/shell/home.tsx`:
//! what needs you, each manager with its next job, latest report and workers, what changed since
//! you were here, and your computers; or, before the first manager, the way in.
//!
//! Its buttons are mostly the sidebar's (`ShellReview`, `SelectBox`, `HarnessesTab`,
//! `ShellNewManager`); `HomeReview` is its own.

mod build;
mod cards;
mod feed;
mod types;
mod words;
pub use build::*;
pub use types::*;
pub use words::*;

#[cfg(test)]
mod tests;
