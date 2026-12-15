//! The typed API over a computer's server. Features ask it for things (a secret, a box) and get
//! typed answers or an [`ApiError`]; building a `Request` and decoding its bytes happen here and
//! nowhere a feature can see. [`crate::client::Client`] stays the transport underneath (the HTTP
//! API, or the offline demo).
//!
//! The error says what a feature most needs to know: whether the server *definitely* refused (it
//! answered with a status) or the outcome is *unconfirmed* (no answer, or one that couldn't be
//! read), since after the second a change may or may not have happened.

mod approvals;
mod boxes;
pub mod destroy;
mod secrets;

use crate::client::{ClientError, SharedClient};

pub use approvals::{Approvals, Subject};
pub use boxes::{Boxes, NewBox};
pub use secrets::{Secret, Secrets};

/// One project on one computer, as a feature asks things of it. Cheap to clone; made where a job is
/// started and moved into the job.
#[derive(Clone)]
pub struct Api {
    client: SharedClient,
    project: String,
}

impl Api {
    pub fn new(client: SharedClient, project: impl Into<String>) -> Api {
        Api { client, project: project.into() }
    }

    /// Making boxes.
    pub fn boxes(&self) -> Boxes<'_> {
        Boxes::new(self)
    }

    /// The requests boxes make of a person.
    pub fn approvals(&self) -> Approvals<'_> {
        Approvals::new(self)
    }

    /// The computer's stored credentials.
    pub fn secrets(&self) -> Secrets<'_> {
        Secrets::new(self)
    }

    /// Whether this is the offline demo (nothing it does reaches a real server).
    pub fn is_demo(&self) -> bool {
        self.client.is_demo()
    }

    pub(crate) fn client(&self) -> &SharedClient {
        &self.client
    }

    pub(crate) fn project(&self) -> &str {
        &self.project
    }
}

/// How a call failed.
#[derive(Clone, Debug)]
pub struct ApiError {
    error: ClientError,
    class: Class,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// The server answered with an error status.
    Refused,
    /// No answer (the connection, a timeout): a change may or may not have been made.
    Unconfirmed,
    /// An answer that could not be read.
    Unreadable,
}

impl ApiError {
    fn of(error: ClientError) -> ApiError {
        let class = if error.http_status.is_some() { Class::Refused } else { Class::Unconfirmed };
        ApiError { error, class }
    }

    fn unreadable_error(error: ClientError) -> ApiError {
        ApiError { error, class: Class::Unreadable }
    }

    fn unreadable(message: impl Into<String>) -> ApiError {
        ApiError { error: ClientError::new(message), class: Class::Unreadable }
    }

    /// In words, for the person.
    pub fn message(&self) -> &str {
        &self.error.message
    }

    /// The HTTP status, when the server answered with one.
    pub fn status(&self) -> Option<u16> {
        self.error.http_status
    }

    /// The server answered with an error status, so what was asked was not done.
    pub fn is_refused(&self) -> bool {
        self.class == Class::Refused
    }

    /// There was no answer, so what was asked may or may not have been done.
    pub fn is_unconfirmed(&self) -> bool {
        self.class == Class::Unconfirmed
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.error.message)
    }
}

impl From<ApiError> for ClientError {
    fn from(e: ApiError) -> ClientError {
        e.error
    }
}

pub type Result<T> = std::result::Result<T, ApiError>;
