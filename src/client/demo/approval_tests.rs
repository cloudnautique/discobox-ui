//! The demo answers requests under the same contract as a real server (`approval_contract`): each
//! case below goes through the real client against a loopback server that serves the same
//! request, and through the demo, and both must agree.

use super::*;
use crate::client::approval_contract::{self as contract, request_shape};
use crate::client::loopback::serve;
use crate::client::{ApiClient, Client};

fn fixture(id: &str) -> (String, Value) {
    let demo = DemoClient::new(true);
    let inner = demo.inner.lock().unwrap();
    let row = approval_fixtures(&inner).into_iter().find(|row| row[row["kind"].as_str().unwrap()]["id"] == id).unwrap();
    let kind = row["kind"].as_str().unwrap().to_owned();
    (kind.clone(), row[&kind].clone())
}

fn answer(kind: &str, id: &str, action: &str, payload: Value, shown: Option<Value>) -> Request {
    let mut request = Request::new(Operation::Answer).project("demo");
    request.request_id = Some(id.into());
    request.kind = Some(kind.into());
    request.action = Some(action.into());
    request.payload = Some(payload);
    request.shown = shown;
    request
}

/// The answer through the real client, against a server whose request is `live`, and whether
/// it was posted.
fn real(live: &Value, request: &Request) -> (bool, usize) {
    let (endpoint, seen) = serve(live.clone());
    let accepted = ApiClient::new(endpoint, Default::default()).perform(request).is_ok();
    let posts = seen.lock().unwrap().iter().filter(|l| l.starts_with("POST")).count();
    (accepted, posts)
}

fn demo(request: &Request) -> bool {
    DemoClient::new(true).perform(request).is_ok()
}

/// Each case: the request id, the action, the payload, what was shown, and whether a server takes it.
#[test]
fn the_demo_refuses_what_the_real_server_refuses() {
    let (plain_kind, plain) = fixture("demo-request");
    let (scoped_kind, scoped) = fixture("demo-scoped");
    let mut moved = plain.clone();
    moved["hosts"] = json!(["api.github.com", "evil.example"]);
    let cases = [
        ("plain approve, as shown", &plain_kind, &plain, "approve", Some(request_shape(&plain)), true),
        ("plain deny, as shown", &plain_kind, &plain, "deny", Some(request_shape(&plain)), true),
        ("plain approve, nothing shown", &plain_kind, &plain, "approve", None, false),
        ("plain deny, nothing shown", &plain_kind, &plain, "deny", None, false),
        ("plain approve, another shape shown", &plain_kind, &plain, "approve", Some(request_shape(&moved)), false),
        ("scoped deny, as shown", &scoped_kind, &scoped, "deny", Some(request_shape(&scoped)), true),
        ("scoped deny, nothing shown", &scoped_kind, &scoped, "deny", None, false),
        ("scoped deny, another shape shown", &scoped_kind, &scoped, "deny", Some(request_shape(&plain)), false),
    ];
    for (name, kind, live, action, shown, taken) in cases {
        let id = live["id"].as_str().unwrap();
        let request = answer(kind, id, action, json!({}), shown);
        assert_eq!(real(live, &request), (taken, usize::from(taken)), "real: {name}");
        assert_eq!(demo(&request), taken, "demo: {name}");
    }
}

/// A scoped approval is held to the context fingerprint, which the demo now derives from its
/// fixtures as the real client does from the server's answers: the old constant is refused, and
/// so is a fingerprint from before the credential changed.
#[test]
fn a_scoped_approval_needs_the_fresh_context() {
    let (kind, scoped) = fixture("demo-scoped");
    let approval = json!({"secretId":"demo-token","use":{"decision":"approve","as":"replace"}});
    let stale = json!({"approval":approval,"contextFingerprint":"demo"});
    let request = answer(&kind, "demo-scoped", "approve", stale.clone(), None);
    assert_eq!(real(&scoped, &request), (false, 0), "real: the constant fingerprint");
    assert!(!demo(&request), "demo: the constant fingerprint");

    let client = DemoClient::new(true);
    let mut read = Request::new(Operation::ApprovalContext).project("demo");
    read.request_id = Some("demo-scoped".into());
    let context: Value = serde_json::from_slice(&client.perform(&read).unwrap()).unwrap();
    let fingerprint = context["fingerprint"].clone();
    assert_ne!(fingerprint, "demo");
    assert_eq!(
        fingerprint,
        json!(contract::context_fingerprint(&{
            let mut c = context.clone();
            c.as_object_mut().unwrap().remove("fingerprint");
            c
        }))
    );

    // The credential changes after the review read its context: the answer is refused.
    client.perform(&Request::new(Operation::DeleteSecret).project("demo")).unwrap();
    let fresh = json!({"approval":approval,"contextFingerprint":fingerprint});
    assert!(client.perform(&answer(&kind, "demo-scoped", "approve", fresh.clone(), None)).is_err(), "altered");

    // Read again and answered with that: taken, once.
    let client = DemoClient::new(true);
    let context: Value = serde_json::from_slice(&client.perform(&read).unwrap()).unwrap();
    let fresh = json!({"approval":approval,"contextFingerprint":context["fingerprint"]});
    assert!(client.perform(&answer(&kind, "demo-scoped", "approve", fresh.clone(), None)).is_ok());
    let again = client.perform(&answer(&kind, "demo-scoped", "approve", fresh, None)).unwrap_err();
    assert_eq!(again.message, contract::ANSWERED, "a second answer");
    assert!(client.perform(&read).is_err(), "an answered request has no context to review");
}

/// A request is answered once, whichever way; a request of another kind with that id is not it.
#[test]
fn a_request_is_answered_once_and_only_as_its_kind() {
    let client = DemoClient::new(true);
    let (kind, plain) = fixture("demo-request");
    let deny = answer(&kind, "demo-request", "deny", json!({}), Some(request_shape(&plain)));
    let wrong_kind = answer("trust", "demo-request", "deny", json!({}), None);
    assert_eq!(client.perform(&wrong_kind).unwrap_err().message, contract::ANSWERED);
    assert!(client.perform(&deny).is_ok());
    assert_eq!(client.perform(&deny).unwrap_err().message, contract::ANSWERED);
    let consent = answer("apiAccess", "demo-consent", "approve", json!({}), None);
    assert!(client.perform(&consent).is_ok());
    assert!(client.perform(&consent).is_err());
    let invalid = answer("trust", "demo-trust", "maybe", json!({}), None);
    assert_eq!(client.perform(&invalid).unwrap_err().message, "Invalid approval action");
}
