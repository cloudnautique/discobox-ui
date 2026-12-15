use super::*;
use crate::model::SandboxList;

#[test]
fn the_fixture_lists_its_boxes_and_archive_changes_one() {
    let demo = DemoClient::new(false);
    let list: SandboxList =
        serde_json::from_slice(&demo.perform(&Request::new(Operation::Sandboxes)).unwrap()).unwrap();
    assert_eq!(list.sandboxes.len(), 6, "three boxes, and a manager with two workers");
    demo.perform(&Request::new(Operation::BoxAction).sandbox("demo-ui").action("archive")).unwrap();
    let list: SandboxList =
        serde_json::from_slice(&demo.perform(&Request::new(Operation::Sandboxes)).unwrap()).unwrap();
    assert!(list.sandboxes.iter().find(|b| b.id == "demo-ui").unwrap().is_archived());
}

/// cx:t90: a credential's details are that credential's, not always the GitHub token's.
#[test]
fn a_credential_s_details_are_its_own() {
    let demo = DemoClient::new(false);
    let details = |id: &str| {
        let mut request = Request::new(Operation::CredentialDetails).project("demo");
        request.secret_id = Some(id.into());
        demo.perform(&request).map(|b| serde_json::from_slice::<Value>(&b).unwrap())
    };
    assert_eq!(details("demo-token").unwrap()["name"], "GitHub token");
    assert_eq!(details("demo-registry").unwrap()["name"], "Registry token");
    assert!(details("nowhere").is_err());
}
