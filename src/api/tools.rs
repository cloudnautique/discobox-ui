//! A box's audit history, its recorded requests and bodies, and the tool and agent sessions it can
//! open.

use super::{Api, ApiError, Result};
use crate::client::{AuditPage, AuditRecording, Operation, ToolList};
use crate::model::Exec;
use serde_json::{Value, json};

/// One recorded request's body, as the server keeps it.
#[derive(Clone, Debug)]
pub struct Recording {
    pub box_id: String,
    /// Which part of the request (`request`, `response`…).
    pub part: String,
    pub request_id: String,
    pub pool_id: String,
}

impl Api {
    /// A page of the box's audit history; `payload` says which page.
    pub fn audit(&self, box_id: &str, payload: Value) -> Result<AuditPage> {
        let mut request = self.request(Operation::Audit).sandbox(box_id);
        request.payload = Some(payload);
        self.fetch(request)
    }

    /// A recorded body, to show (`save` false) or to save to a file.
    pub fn audit_recording(&self, recording: &Recording, save: bool) -> Result<AuditRecording> {
        let operation = if save { Operation::SaveAuditBody } else { Operation::AuditBody };
        let mut request = self.request(operation).sandbox(&recording.box_id).action(&recording.part);
        request.request_id = Some(recording.request_id.clone());
        request.pool_id = Some(recording.pool_id.clone());
        self.client().audit_recording(&request).map_err(ApiError::of)
    }

    /// The tools the box offers.
    pub fn tools(&self, box_id: &str) -> Result<ToolList> {
        self.fetch(self.request(Operation::Tools).sandbox(box_id))
    }

    /// Opens a tool's session; `review` is the base and head to review.
    pub fn open_tool(&self, box_id: &str, tool: &str, review: Option<(&str, &str)>) -> Result<Exec> {
        let mut request = self.request(Operation::OpenTool).sandbox(box_id).named(tool);
        review_of(&mut request, review);
        self.fetch(request)
    }

    /// Starts a new agent session; `review` is the base and head to review.
    pub fn new_agent(&self, box_id: &str, review: Option<(&str, &str)>) -> Result<Exec> {
        let mut request = self.request(Operation::NewAgent).sandbox(box_id);
        review_of(&mut request, review);
        self.fetch(request)
    }
}

fn review_of(request: &mut crate::client::Request, review: Option<(&str, &str)>) {
    if let Some((base, head)) = review {
        request.action = Some("review".into());
        request.payload = Some(json!({"base": base, "head": head}));
    }
}
