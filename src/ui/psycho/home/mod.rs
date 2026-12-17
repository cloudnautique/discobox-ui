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

/// What a card for `item` carries back (`RequestFacts::shown`).
#[cfg(test)]
pub fn card_fingerprint(
    v: &crate::cx::View,
    home: &crate::features::home::Home,
    item: &crate::features::approvals::Item,
) -> String {
    let known = home.credentials(&item.key.host).map(Vec::as_slice).unwrap_or_default();
    crate::features::approvals::describe(v, known, item).shown
}

#[cfg(test)]
mod tests;
