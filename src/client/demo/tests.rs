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
