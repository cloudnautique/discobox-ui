//! The one place an archive or a purge request is built. It only builds the request: what makes it
//! allowed (a confirmation sheet, or the ledger for an automatic case) is `features/boxes/destroy`,
//! the one module that calls this, and a test fails if anything else builds either request.

use crate::client::{Operation, Request};

/// What can be done to a box that cannot be taken back, or that takes its container away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Remove the container; the workspace data is kept.
    Archive,
    /// Delete the box and its data.
    Purge,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Archive => "archive",
            Kind::Purge => "purge",
        }
    }
}

/// Any other action on a box (`start`, `stop`, `meta`…) with the name chosen at run time. It never
/// builds an archive or a purge: those come only from [`request`], so the guard test can hold every
/// other file to a literal action.
pub fn other(project: &str, id: &str, action: &str) -> Option<Request> {
    (!matches!(action, "archive" | "purge"))
        .then(|| Request::new(Operation::BoxAction).project(project).sandbox(id).action(action))
}

/// The request that archives or purges box `id` of `project`.
pub fn request(project: &str, id: &str, kind: Kind) -> Request {
    Request::new(Operation::BoxAction).project(project).sandbox(id).action(kind.id())
}

/// Sends a request that [`request`] or [`other`] built. The caller has already shown it is allowed.
pub fn send(client: &crate::client::SharedClient, request: &Request) -> crate::client::Result<Vec<u8>> {
    client.perform(request)
}
