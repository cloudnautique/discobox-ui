use super::{Api, ApiError, Result};
use crate::client::{Operation, Request, decode};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

/// The requests boxes make of a person (credentials, host trust): the inbox, one request's
/// context, the answer, and a credential made from the request's own sheet.
pub struct Approvals<'a> {
    api: &'a Api,
}

/// What the server lists: each row is `{kind, <kind>: {..}}`, kept as the server wrote it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Inbox {
    approval_requests: Vec<Value>,
}

/// Which request a call is about.
#[derive(Clone, Debug)]
pub struct Subject {
    pub id: String,
    pub kind: String,
}

impl<'a> Approvals<'a> {
    pub(super) fn new(api: &'a Api) -> Approvals<'a> {
        Approvals { api }
    }

    fn call(&self, mut request: Request, subject: Option<&Subject>) -> Result<Vec<u8>> {
        request = request.project(self.api.project());
        if let Some(s) = subject {
            request.request_id = Some(s.id.clone());
            request.kind = Some(s.kind.clone());
        }
        self.api.client().perform(&request).map_err(ApiError::of)
    }

    /// An answer that may be empty (then `{}`), read as the server wrote it.
    fn value(&self, operation: Operation, request: Request, subject: &Subject) -> Result<Value> {
        let body = self.call(request, Some(subject))?;
        if body.is_empty() {
            return Ok(json!({}));
        }
        decode(operation, &body).map_err(ApiError::unreadable_error)
    }

    /// Every request the computer lists, pending or not, as the server wrote them.
    pub fn inbox(&self) -> Result<Vec<Value>> {
        let body = self.call(Request::new(Operation::Approvals), None)?;
        decode::<Inbox>(Operation::Approvals, &body).map(|i| i.approval_requests).map_err(ApiError::unreadable_error)
    }

    /// What a request needs to be answered well: the secrets it could use (a plain one) or its
    /// own context (a scoped one).
    pub fn context(&self, scoped: bool, subject: &Subject) -> Result<Value> {
        let operation = if scoped { Operation::ApprovalContext } else { Operation::Secrets };
        self.value(operation, Request::new(operation), subject)
    }

    /// Approves or denies a request: `action` is `deny` or what the answer says, with its payload.
    /// `shown` is the request as the person saw it (`request_shape`); an approval of a plain
    /// request is refused unless it still is that.
    pub fn answer(&self, subject: &Subject, action: &str, payload: Value, shown: Option<Value>) -> Result<Value> {
        let mut request = Request::new(Operation::Answer);
        request.action = Some(action.to_owned());
        request.payload = Some(payload);
        request.shown = shown;
        self.value(Operation::Answer, request, subject)
    }

    /// A credential made from the request's own sheet, from a pasted token.
    pub fn create_secret(&self, subject: &Subject, description: Value, value: Zeroizing<String>) -> Result<Value> {
        let mut request = Request::new(Operation::CreateSecret);
        request.action = Some(String::new());
        request.payload = Some(description);
        request.sensitive_value = Some(value);
        self.value(Operation::CreateSecret, request, subject)
    }
}
