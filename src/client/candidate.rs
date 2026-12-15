//! The check a server does before it saves or discards a harness's proposed change: the request
//! must carry the candidate and the fingerprint of the preview the person reviewed.

use super::{ClientError, Operation, Request};
use crate::harness_management::fingerprint;
use serde_json::Value;

pub(crate) fn candidate(preview: &Value) -> Option<&str> {
    preview["candidateId"].as_str().filter(|id| !id.is_empty())
}

pub(crate) fn saveable(preview: &Value) -> bool {
    candidate(preview).is_some()
        && (preview["state"] == "saved-handoff-pending"
            || preview["state"] == "pending"
                && ["files", "credentials"]
                    .iter()
                    .any(|field| preview[field].as_array().is_some_and(|v| !v.is_empty())))
}

/// What the request does to `preview`, and the candidate it is for, or why it can't.
pub(crate) fn candidate_action<'a>(
    request: &Request,
    preview: &'a Value,
) -> Result<(&'static str, &'a str), ClientError> {
    let input = request.payload.as_ref().unwrap_or(&Value::Null);
    let reviewed = candidate(preview)
        .filter(|id| input["candidateId"].as_str() == Some(*id) && input["fingerprint"] == fingerprint(preview))
        .ok_or_else(|| {
            ClientError::new("The harness candidate changed. Review its current preview before continuing.")
        })?;
    match request.operation {
        Operation::SaveHarnessChanges if saveable(preview) => Ok(("save", reviewed)),
        Operation::DiscardHarnessChanges if preview["state"] == "pending" => Ok(("discard", reviewed)),
        _ => Err(ClientError::new("This candidate is no longer available for that action.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_require_the_same_reviewed_candidate_and_revision() {
        let mut current =
            json!({"candidateId":"candidate","state":"pending","files":[{"path":"config"}],"configRevision":2});
        let mut request = Request::new(Operation::SaveHarnessChanges);
        request.payload = Some(json!({"candidateId":"candidate","fingerprint":fingerprint(&current)}));
        assert_eq!(candidate_action(&request, &current).unwrap(), ("save", "candidate"));
        current["configRevision"] = json!(3);
        assert!(candidate_action(&request, &current).is_err());
    }
}
