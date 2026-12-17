//! What an answer to a request must prove before it is sent, the same for the real server and the
//! demo. Pure: it reads the request as the server has it now, what the person was shown, and the
//! context they reviewed, and says yes or why not. The real client reads the request again just
//! before answering and asks this; the demo asks it of its fixtures; the approvals feature asks it
//! which proof to carry. Nothing here does I/O.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Said when a request is answered a second time, or no longer exists.
pub const ANSWERED: &str = "This request has already been answered; refresh the inbox.";
/// Said when the request read again is not what the person was shown.
pub const CHANGED: &str = "The request changed. Open Review.";
/// Said when a scoped approval's context (the credential, its bindings) changed since review.
pub const CONTEXT_CHANGED: &str =
    "The credential or its bindings changed; reload and review the effect before applying.";

/// A credential request that asks to `use` a credential or `delegate` it: it is approved against
/// its context, not its shape.
pub fn is_scoped(request: &Value) -> bool {
    !request["use"].is_null() || !request["delegate"].is_null()
}

/// The parts of a pending request that say what an answer grants and to whom, as the server
/// wrote them. The answer is refused when the request read again just before it differs from
/// the one the person was shown (a policy a box changed, another recipient).
pub fn request_shape(request: &Value) -> Value {
    let mut shape = serde_json::Map::new();
    for key in [
        "id",
        "kind",
        "policy",
        "sandboxId",
        "requesterSandboxId",
        "envName",
        "hosts",
        "use",
        "delegate",
        "wellKnownId",
        "reason",
    ] {
        if !request[key].is_null() {
            shape.insert(key.to_owned(), request[key].clone());
        }
    }
    Value::Object(shape)
}

/// What an answer of `kind` with `action` must prove, given the request as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// A token refresh: a replacement value, no review to compare.
    Refresh,
    /// Nothing beyond the request being pending; the answer carries no payload (consent).
    Consent,
    /// Nothing beyond the request being pending; the payload is sent as it is (trust).
    Pending,
    /// The request still has the shape the person was shown (a plain credential, any denial).
    Shown,
    /// The context reviewed is still the context, and the choice conflicts with no binding (a
    /// scoped approval).
    Context,
}

/// Which proof an answer needs. `live` is the request as read just now (for a refresh request,
/// the refresh request). An error is an answer no server accepts.
pub fn proof(kind: &str, action: &str, live: &Value) -> Result<Proof, &'static str> {
    if kind == "refresh" || kind == "credential" && action == "refresh" && live["reason"] == "refresh" {
        return Ok(Proof::Refresh);
    }
    if !matches!(kind, "credential" | "trust" | "adoption" | "apiAccess") {
        return Err("Request needs a compatible client");
    }
    if !matches!(action, "approve" | "deny") {
        return Err("Invalid approval action");
    }
    Ok(match kind {
        "adoption" | "apiAccess" => Proof::Consent,
        "credential" if action == "approve" && is_scoped(live) => Proof::Context,
        "credential" => Proof::Shown,
        _ => Proof::Pending,
    })
}

/// Whether an answer carries what the person was shown: the shown shape is compared at the answer.
pub fn carries_shown(kind: &str, action: &str, request: &Value) -> bool {
    proof(kind, action, request) == Ok(Proof::Shown)
}

/// The request read again is what the person was shown. Nothing shown is refused too.
pub fn check_shown(live: &Value, shown: Option<&Value>) -> Result<(), &'static str> {
    match shown {
        Some(shown) if request_shape(live) == *shown => Ok(()),
        _ => Err(CHANGED),
    }
}

/// A scoped approval's `submitted` answer (`{approval, contextFingerprint}`) against the context
/// read just now (with its `fingerprint`): the approval to post, or why not.
pub fn check_context<'a>(context: &Value, submitted: &'a Value) -> Result<&'a Value, &'static str> {
    let candidate = &submitted["approval"];
    if !candidate.is_object() || submitted["contextFingerprint"] != context["fingerprint"] {
        return Err(CONTEXT_CHANGED);
    }
    match binding_conflict(context, candidate) {
        Some(conflict) => Err(conflict),
        None => Ok(candidate),
    }
}

/// A refresh's replacement token, or why it can't be sent.
pub fn refresh_value(payload: &Value) -> Result<&str, &'static str> {
    payload["value"].as_str().filter(|s| !s.is_empty() && s.len() <= 65536).ok_or("Enter a replacement token.")
}

/// The approval context's hash, over canonical JSON (sorted keys), so the same context read twice
/// hashes the same whatever order the server sent its fields in.
pub fn context_fingerprint(snapshot: &Value) -> String {
    format!("{:x}", Sha256::digest(super::canonical_json(snapshot)))
}

/// The context a scoped request is reviewed and approved against, with its fingerprint.
pub fn context(request: Value, secrets: Value, held: Value, bindings: Value) -> Value {
    let mut snapshot = serde_json::json!({"request":request,"secrets":secrets,"held":held,"bindings":bindings});
    snapshot["fingerprint"] = serde_json::json!(context_fingerprint(&snapshot));
    snapshot
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

/// Why approving `candidate` would clash with a credential the box already holds or was given by
/// another box, from the `context` reviewed.
pub fn binding_conflict(context: &Value, candidate: &Value) -> Option<&'static str> {
    let request = &context["request"];
    let secret = candidate["secretId"].as_str()?;
    let use_approved = candidate["use"]["decision"] == "approve";
    let add = candidate["use"]["as"] == "add";
    let share = candidate["delegate"]["decision"] == "approve";
    for holder in context["held"].as_array().into_iter().flatten() {
        if holder["envVar"] == request["envName"]
            && holder["use"] == true
            && holder["adds"] != true
            && string(holder, "notApplied").is_empty()
            && holder["secretId"] != secret
            && (holder["from"] == "sandbox" && holder["fromId"] == request["sandboxId"] || use_approved && add)
        {
            return Some(
                "This variable already holds another credential. An addition must use that credential; a box-level binding pins the choice.",
            );
        }
    }
    for binding in context["bindings"].as_array().into_iter().flatten() {
        if binding["secretId"] == secret
            && binding["targetId"] == request["sandboxId"]
            && !string(binding, "parentId").is_empty()
        {
            if share && binding["delegate"] == true {
                return Some(
                    "This task’s existing delegation came from another task. Denying sharing leaves it unchanged.",
                );
            }
            if use_approved && !add && binding["use"] == true && binding["envVar"] == request["envName"] {
                return Some(
                    "This task’s existing access was delegated by another task. This approval cannot replace that grant.",
                );
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_proof_follows_kind_action_and_scope() {
        let plain = json!({"id":"r"});
        let scoped = json!({"id":"r","use":{"routes":[]}});
        assert_eq!(proof("credential", "approve", &plain), Ok(Proof::Shown));
        assert_eq!(proof("credential", "deny", &plain), Ok(Proof::Shown));
        assert_eq!(proof("credential", "approve", &scoped), Ok(Proof::Context));
        assert_eq!(proof("credential", "deny", &scoped), Ok(Proof::Shown), "a scoped deny carries its shape");
        assert_eq!(proof("trust", "approve", &plain), Ok(Proof::Pending));
        assert_eq!(proof("apiAccess", "approve", &plain), Ok(Proof::Consent));
        assert_eq!(proof("adoption", "deny", &plain), Ok(Proof::Consent));
        assert_eq!(proof("refresh", "deny", &plain), Ok(Proof::Refresh));
        assert_eq!(proof("credential", "refresh", &json!({"reason":"refresh"})), Ok(Proof::Refresh));
        assert_eq!(proof("credential", "refresh", &plain), Err("Invalid approval action"));
        assert_eq!(proof("other", "approve", &plain), Err("Request needs a compatible client"));
    }

    #[test]
    fn a_shape_is_checked_and_nothing_shown_is_refused() {
        let live = json!({"id":"r","hosts":["a"],"updatedAt":"t"});
        assert_eq!(check_shown(&live, Some(&request_shape(&json!({"id":"r","hosts":["a"]})))), Ok(()));
        assert_eq!(check_shown(&live, Some(&json!({"id":"r","hosts":["b"]}))), Err(CHANGED));
        assert_eq!(check_shown(&live, None), Err(CHANGED));
    }

    #[test]
    fn a_scoped_approval_needs_the_fresh_fingerprint() {
        let context = context(json!({"id":"r","sandboxId":"b","envName":"T"}), json!([]), json!([]), json!([]));
        let fingerprint = context["fingerprint"].clone();
        let approval = json!({"secretId":"s","use":{"decision":"approve"}});
        let good = json!({"approval":approval,"contextFingerprint":fingerprint});
        assert_eq!(check_context(&context, &good), Ok(&approval));
        let stale = json!({"approval":approval,"contextFingerprint":"demo"});
        assert_eq!(check_context(&context, &stale), Err(CONTEXT_CHANGED));
        let missing = json!({"contextFingerprint":fingerprint});
        assert_eq!(check_context(&context, &missing), Err(CONTEXT_CHANGED));
    }

    /// A scoped approval that would replace a credential another task delegated, or put a second
    /// credential in a variable a box-level binding pins, is refused even with a fresh fingerprint.
    #[test]
    fn an_altered_binding_is_refused() {
        let request = json!({"id":"r","sandboxId":"b","envName":"T"});
        let replace = json!({"secretId":"s","use":{"decision":"approve"}});
        let delegated = json!([{"secretId":"s","targetId":"b","parentId":"p","use":true,"envVar":"T"}]);
        let context = context(request.clone(), json!([]), json!([]), delegated);
        let answer = json!({"approval":replace,"contextFingerprint":context["fingerprint"]});
        assert!(check_context(&context, &answer).unwrap_err().contains("delegated by another task"));
        let pinned = json!([{"secretId":"other","envVar":"T","use":true,"from":"sandbox","fromId":"b"}]);
        let context = context_with_held(request, pinned);
        let answer = json!({"approval":replace,"contextFingerprint":context["fingerprint"]});
        assert!(check_context(&context, &answer).unwrap_err().contains("already holds another credential"));
    }

    fn context_with_held(request: Value, held: Value) -> Value {
        context(request, json!([]), held, json!([]))
    }

    #[test]
    fn the_fingerprint_ignores_field_order() {
        let a: Value =
            serde_json::from_str(r#"{"request":{"id":"r","sandboxId":"b"},"secrets":[],"held":[],"bindings":[]}"#)
                .unwrap();
        let b: Value =
            serde_json::from_str(r#"{"bindings":[],"held":[],"secrets":[],"request":{"sandboxId":"b","id":"r"}}"#)
                .unwrap();
        assert_eq!(context_fingerprint(&a), context_fingerprint(&b));
        let c: Value =
            serde_json::from_str(r#"{"request":{"id":"r","sandboxId":"c"},"secrets":[],"held":[],"bindings":[]}"#)
                .unwrap();
        assert_ne!(context_fingerprint(&a), context_fingerprint(&c));
    }
}
