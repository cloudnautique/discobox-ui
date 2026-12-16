//! Replies to a create the server already performed reach their feature after a reconnect
//! (rule 1: cc2:H4, cx2:t15, cx2:t70).

use super::*;
use crate::client::Client;
use crate::features::new_box::ManagerAccess;
use crate::ledger::Purpose;
use serde_json::json;
use std::sync::Mutex;

/// A server whose boxes wait for their source, and which says what it was asked.
struct Caching {
    demo: DemoClient,
    seen: Mutex<Vec<(Operation, Option<String>)>>,
}

impl Client for Caching {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        self.seen.lock().unwrap().push((request.operation, request.sandbox_id.clone()));
        match request.operation {
            Operation::CreateBox => {
                let mut b: serde_json::Value = serde_json::from_slice(&self.demo.perform(request)?).expect("box");
                b["config"]["source"] =
                    json!({"kind": "git", "slug": "p", "delivery": "cache", "url": "https://example.test/o/p.git"});
                b["runtime"] = json!({"state": "awaiting_source"});
                Ok(serde_json::to_vec(&b).unwrap())
            }
            Operation::DeliverSource => Ok(b"{}".to_vec()),
            _ => self.demo.perform(request),
        }
    }
}

fn lab() -> (State, Arc<Caching>) {
    let server = Arc::new(Caching { demo: DemoClient::new(false), seen: Mutex::new(Vec::new()) });
    let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
    let s = connected(vec![Host::new("lab", "Lab", address, false, server.clone())], Prefs::default());
    (s, server)
}

fn delivered(server: &Caching) -> usize {
    server.seen.lock().unwrap().iter().filter(|(op, _)| *op == Operation::DeliverSource).count()
}

/// The Create is answered over a connection that has since been replaced: the box is recorded,
/// listed, selected and delivered, and the sheet is not left on "Creating…".
#[test]
fn a_new_box_answered_after_a_reconnect_is_recorded_shown_and_delivered() {
    let (mut s, server) = lab();
    s.open_new_box();
    s.tick(0.0);
    let d = s.new_box.as_mut().unwrap();
    d.repository = TextEdit::new("example/project");
    d.manager = ManagerAccess::On;
    s.create_new_box();
    assert!(s.new_box.as_ref().unwrap().creating);
    *s.hosts.find_mut("lab").unwrap().generation_mut() += 1;
    for _ in 0..4 {
        s.tick(0.0);
    }

    assert!(s.new_box.is_none(), "the sheet is done");
    let key = s.host("lab").unwrap().server_key();
    assert!(s.ledger.has(&key, "demo-new-1", Purpose::Manager), "recorded first");
    assert_eq!(s.selected_box().map(|(_, b)| b.id.clone()).as_deref(), Some("demo-new-1"));
    assert_eq!(delivered(&server), 1, "its repository is delivered");
}

/// The sheet was closed while the server worked: the box is still listed and delivered.
#[test]
fn a_new_box_answered_after_its_sheet_closed_is_still_listed_and_delivered() {
    let (mut s, server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    s.new_box = None;
    for _ in 0..4 {
        s.tick(0.0);
    }
    assert!(s.host("lab").unwrap().boxes().iter().any(|b| b.id == "demo-new-1"));
    assert_eq!(delivered(&server), 1);
}

/// A delivery answered on a replaced connection still ends "Delivering".
#[test]
fn a_source_delivery_answered_after_a_reconnect_is_noted() {
    use crate::features::new_box::SourceDelivery;
    let (mut s, _) = lab();
    let target = BoxRef::new("lab", "demo-ui");
    let generation = s.host("lab").unwrap().generation();
    s.source_deliveries.insert(target.clone(), SourceDelivery::Delivering);
    *s.hosts.find_mut("lab").unwrap().generation_mut() += 1;
    let done = |result| Msg::SourceDelivered { target: target.clone(), generation, result };
    assert!(s.apply(done(Ok(())), 0.0));
    assert_eq!(s.source_deliveries.get(&target), Some(&SourceDelivery::Delivered));

    s.source_deliveries.insert(target.clone(), SourceDelivery::Delivering);
    assert!(s.apply(done(Err(crate::client::ClientError::new("no"))), 0.0));
    assert_eq!(s.source_deliveries.get(&target), Some(&SourceDelivery::Failed("no".into())));
    assert_eq!(s.notice, Some(("no".into(), true)), "another page is showing: the notice says it");
}

/// cc3:F1. The connection is replaced and the draft re-synced BEFORE the reply lands (the order
/// the dispatcher really has when the server is slow): Create stays blocked, so a second press
/// can't make a second box.
#[test]
fn a_reconnect_before_the_reply_does_not_enable_a_second_create() {
    let (mut s, server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    *s.hosts.find_mut("lab").unwrap().generation_mut() += 1;
    assert!(!s.sync_new_box_host(), "the unanswered create keeps its draft");
    let d = s.new_box.as_ref().unwrap();
    assert!(d.creating);
    assert!(s.new_box_blocker().is_some(), "Create is not offered again");
    s.create_new_box();
    for _ in 0..4 {
        s.tick(0.0);
    }
    let made = server.seen.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count();
    assert_eq!(made, 1, "one task was asked for");
}

/// cc3:F2, cx3:t16. The Created reply lands while the computer is Connecting: the box is recorded
/// and listed, its delivery waits, and it is sent once that computer and project are connected.
#[test]
fn a_cache_box_made_during_connecting_is_delivered_when_the_computer_is_back() {
    use crate::features::hosts::Connection;
    let (mut s, server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    *s.hosts.find_mut("lab").unwrap().connection_mut() = Connection::Connecting;
    s.tick(0.0);
    assert!(s.host("lab").unwrap().boxes().iter().any(|b| b.id == "demo-new-1"), "listed");
    assert_eq!(delivered(&server), 0, "not sent while connecting");
    assert_eq!(s.pending_deliveries.len(), 1, "waiting");
    *s.hosts.find_mut("lab").unwrap().connection_mut() = Connection::Connected;
    s.refresh();
    for _ in 0..4 {
        s.tick(1.0);
    }
    assert_eq!(delivered(&server), 1, "sent once the computer is connected");
    assert!(s.pending_deliveries.is_empty());
}

/// cx3:t19. A success from a draft that was replaced doesn't move the window to its computer.
#[test]
fn an_old_success_does_not_change_the_scope_of_a_draft_that_is_not_its_own() {
    let (mut s, _server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    s.new_box = None;
    s.prefs.scope = Some("other".into());
    for _ in 0..4 {
        s.tick(0.0);
    }
    assert_eq!(s.prefs.scope.as_deref(), Some("other"), "scope untouched");
    assert!(s.host("lab").unwrap().boxes().iter().any(|b| b.id == "demo-new-1"), "but the task is listed");
}

/// cx3:t18. The same peer key now answers for another project: a creation from the earlier one is
/// not listed or selected there.
#[test]
fn a_creation_from_another_project_is_not_listed_in_this_one() {
    let (mut s, _server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    *s.hosts.find_mut("lab").unwrap().project_id_mut() = Some("another-project".into());
    for _ in 0..4 {
        s.tick(0.0);
    }
    assert!(!s.host("lab").unwrap().boxes().iter().any(|b| b.id == "demo-new-1"), "not listed in B");
    assert!(s.selected_box().is_none_or(|(_, b)| b.id != "demo-new-1"), "not selected");
    assert!(s.notice.as_ref().is_some_and(|(m, _)| m.contains("demo-new-1")), "and the person is told");
}

/// A server that refuses every create, saying so in words the person should see.
struct Refusing(DemoClient);

impl Client for Refusing {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        if request.operation == Operation::CreateBox {
            return Err(crate::client::ClientError::new(
                "The server may have created the task. Refresh the task list before retrying.",
            ));
        }
        self.0.perform(request)
    }
}

/// sec3:t1. A create that FAILS, answered after a reconnect, still shows its error in the sheet
/// that asked, and the sheet can try again.
#[test]
fn a_failed_create_answered_after_a_reconnect_still_shows_its_error() {
    let address = "discobox://d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
    let mut s = connected(
        vec![Host::new("lab", "Lab", address, false, Arc::new(Refusing(DemoClient::new(false))))],
        Prefs::default(),
    );
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    *s.hosts.find_mut("lab").unwrap().generation_mut() += 1;
    for _ in 0..4 {
        s.tick(0.0);
    }
    let d = s.new_box.as_ref().expect("the sheet is still there");
    assert!(!d.creating, "it can be tried again");
    assert!(d.error.as_deref().is_some_and(|e| e.contains("Refresh the task list")), "{:?}", d.error);
}

/// sec4:N4. A cache delivery is sent only to the server that made the box: the same computer name
/// answered by another server (another key) gets nothing.
#[test]
fn a_delivery_for_another_server_is_not_sent_to_this_one() {
    let (mut s, server) = lab();
    let made = {
        let mut b = s.host("lab").unwrap().boxes()[0].clone();
        b.id = "made-elsewhere".into();
        b.project_id = s.host("lab").unwrap().project_id().unwrap().to_owned();
        b
    };
    let mut receipt = crate::features::new_box::Receipt::of("lab", &s.host("lab").unwrap().server_key(), &made);
    receipt.cache = true;
    receipt.server = "discobox://another-server".into();
    s.deliver_source(receipt.clone());
    s.tick(1.0);
    assert_eq!(delivered(&server), 0, "another server's task is not delivered here");
    assert!(s.pending_deliveries.is_empty() && s.notice.is_some(), "and the person is told");
    // The same receipt for this server goes through.
    receipt.server = s.host("lab").unwrap().server_key();
    s.deliver_source(receipt);
    for _ in 0..3 {
        s.tick(2.0);
    }
    assert_eq!(delivered(&server), 1);
}

/// A delivery that waited for a computer which is removed is dropped with it.
#[test]
fn a_delivery_waiting_for_a_removed_computer_is_dropped() {
    use crate::features::hosts::Connection;
    let (mut s, _server) = lab();
    s.open_new_box();
    s.tick(0.0);
    s.new_box.as_mut().unwrap().repository = TextEdit::new("example/project");
    s.create_new_box();
    *s.hosts.find_mut("lab").unwrap().connection_mut() = Connection::Connecting;
    s.tick(0.0);
    assert_eq!(s.pending_deliveries.len(), 1);
    s.hosts.replace(Vec::new());
    s.forget_missing_hosts();
    assert!(s.pending_deliveries.is_empty());
}
