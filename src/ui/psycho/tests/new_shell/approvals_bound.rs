//! P1: an answer acts on what the card showed. It carries the card's fingerprint, the request,
//! its recipient and the credential, and fails closed on any difference.

use super::*;
use crate::client::{Client, Operation, Request};
use std::sync::Arc;

fn key_of(s: &State, id: &str) -> crate::features::approvals::Key {
    s.approvals.rows().find(|r| r.key.id == id).unwrap().key.clone()
}

type Edit = Box<dyn Fn(Operation, &mut serde_json::Value) + Send + Sync>;

/// A computer whose answers to some reads are rewritten.
struct Skewed {
    inner: Arc<dyn Client>,
    edit: Edit,
}

impl Client for Skewed {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        let body = self.inner.perform(request)?;
        if !matches!(request.operation, Operation::Approvals | Operation::Secrets | Operation::ApprovalContext) {
            return Ok(body);
        }
        let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        (self.edit)(request.operation, &mut v);
        Ok(serde_json::to_vec(&v).unwrap())
    }
}

fn skewed(edit: impl Fn(Operation, &mut serde_json::Value) + Send + Sync + 'static) -> State {
    let mut s = shell();
    s.jobs.set_inline(true);
    let inner = s.hosts[0].transport().clone();
    *s.hosts[0].client_mut() = Arc::new(Skewed { inner, edit: Box::new(edit) });
    for t in 0..6 {
        s.tick(f64::from(t));
    }
    s
}

/// A computer where `demo-ui`'s GH_TOKEN was delegated by another task (the review's clash).
pub(super) fn delegated_by_another_task() -> State {
    skewed(|op, v| {
        if op == Operation::ApprovalContext {
            v["bindings"] = serde_json::json!([{"secretId":"demo-token","targetId":"demo-ui","parentId":"demo-manager",
                "use":true,"envVar":"GH_TOKEN"}]);
        }
    })
}

/// A computer whose request contexts are read with a fingerprint the server no longer has.
pub(super) fn read_in_an_older_context() -> State {
    skewed(|op, v| {
        if op == Operation::ApprovalContext {
            v["fingerprint"] = "an older context".into();
        }
    })
}

fn settle(s: &mut State) {
    for t in 6..14 {
        s.tick(f64::from(t));
    }
}

fn inline_error(s: &State, key: &crate::features::approvals::Key) -> Option<String> {
    s.approvals.inline_error().clone().filter(|(k, _)| k == key).map(|(_, m)| m)
}

/// The card carries what it showed. An answer whose fingerprint is not what the request would be
/// drawn as now (a stale card, another request's, none at all) answers nothing.
#[test]
fn an_answer_carrying_another_card_answers_nothing() {
    use crate::features::approvals::ApprovalsAction;
    for shown in ["", "another card", "demo-request|stale"] {
        let mut s = inline_state();
        let key = key_of(&s, "demo-request");
        s.act_approvals(ApprovalsAction::AnswerInline {
            host: key.host.clone(),
            kind: key.kind.clone(),
            id: key.id.clone(),
            deny: false,
            shown: shown.into(),
        });
        settle(&mut s);
        assert!(s.approvals.inline().is_none() && s.approvals.answered().is_none(), "{shown:?}: nothing sent");
        assert!(s.approvals.rows().any(|r| r.key == key), "{shown:?}: still waiting");
        assert_eq!(inline_error(&s, &key).as_deref(), Some("The request changed. Open Review."));
    }
}

/// Home's card and the Activity step both carry the fingerprint of the item they draw.
#[test]
fn the_card_and_the_activity_step_carry_what_they_show() {
    let s = inline_state();
    let card = home::model(&s, 1200.0, false).card.expect("the newest request is a card");
    let home::HomeGo::Request { id, .. } = &card.go else { panic!("a request card") };
    let item = s.approvals.rows().find(|r| &r.key.id == id).unwrap();
    let want = home::card_fingerprint(&s.view(), &s.home, item);
    assert_eq!(card.shown.is_empty(), !card.inline, "a card that answers inline carries what it shows");
    if card.inline {
        assert_eq!(card.shown, want);
    }
    let item = s.approvals.rows().find(|r| r.key.id == "demo-request").unwrap();
    let want = home::card_fingerprint(&s.view(), &s.home, item);
    let h = s.host("demo").unwrap();
    let b = h.find(item.sandbox()).unwrap();
    let m = crate::ui::psycho::activity::model(&s, h, b, false);
    let step = m.steps.iter().filter_map(|st| st.request.as_ref()).find(|r| r.id == "demo-request");
    assert_eq!(step.map(|r| r.shown.as_str()), Some(want.as_str()), "the same fingerprint on the Activity tab");
}

/// cx2:t97 and sec2:t19: the recipient is part of what was shown, and a request filed by one box
/// for another is never answered from the card.
#[test]
fn the_recipient_is_bound_and_another_requester_is_review_only() {
    let s = inline_state();
    let item = s.approvals.rows().find(|r| r.key.id == "demo-request").unwrap().clone();
    assert!(item.answerable_inline());
    let mut other = item.clone();
    other.data["requesterSandboxId"] = "demo-api".into();
    assert!(!other.answerable_inline(), "requester demo-api, target demo-ui");
    let mut same = item.clone();
    same.data["requesterSandboxId"] = same.data["sandboxId"].clone();
    assert!(same.answerable_inline(), "the requester is the target");
    let mut moved = item.clone();
    moved.data["sandboxId"] = "demo-api".into();
    assert_ne!(item.as_shown(), moved.as_shown());
    let mut env = item.clone();
    env.data["envName"] = "OTHER".into();
    assert_ne!(item.as_shown(), env.as_shown());
}

/// cx2:t41: a credential replaced by one of the same name but another id is not the one shown.
#[test]
fn a_replacement_credential_with_the_same_name_is_not_approved() {
    let mut s = skewed(|op, v| {
        // Home named the credential before this computer's answers changed; the review's read is replaced.
        if op == Operation::Secrets {
            for secret in v["secrets"].as_array_mut().into_iter().flatten() {
                secret["id"] = "replacement-id".into();
            }
        }
    });
    let key = key_of(&s, "demo-request");
    assert!(s.approvals.rows().find(|r| r.key == key).unwrap().answerable_inline());
    s.answer_inline(key.clone(), false);
    settle(&mut s);
    assert_eq!(inline_error(&s, &key).as_deref(), Some("The request changed. Open Review."));
    assert!(s.approvals.answered().is_none());
    assert!(s.approvals.rows().any(|r| r.key == key));
}

/// sec2:t20: a plain (policy) request is read again before the answer, and refused if it differs
/// from what the card showed.
#[test]
fn a_policy_that_changed_since_the_card_was_drawn_is_not_approved() {
    let mut s = skewed(|op, v| {
        if op == Operation::Approvals {
            for row in v["approvalRequests"].as_array_mut().into_iter().flatten() {
                if row["credential"]["id"] == "demo-request" {
                    // What the card shows is not what the server holds.
                    row["credential"]["policy"]["resolved"]["primary.repo"] = "other/place".into();
                }
            }
        }
    });
    let key = key_of(&s, "demo-request");
    assert!(s.approvals.rows().find(|r| r.key == key).unwrap().answerable_inline());
    s.answer_inline(key.clone(), false);
    settle(&mut s);
    assert_eq!(inline_error(&s, &key).as_deref(), Some("The request changed. Open Review."));
    assert!(s.approvals.answered().is_none());
    assert!(s.approvals.rows().any(|r| r.key == key), "nothing was approved");
}

/// The control for the two above: nothing skewed, the answer goes through.
#[test]
fn the_unchanged_request_is_approved() {
    let mut s = inline_state();
    let key = key_of(&s, "demo-request");
    s.answer_inline(key.clone(), false);
    settle(&mut s);
    assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Allowed once"));
}

#[test]
fn a_plain_approval_without_what_was_shown_is_refused() {
    use crate::features::approvals::request_shape;
    let live = serde_json::json!({"id": "r", "policy": {"statements": []}, "sandboxId": "b"});
    assert_eq!(request_shape(&live), request_shape(&live.clone()));
    let mut moved = live.clone();
    moved["sandboxId"] = "c".into();
    assert_ne!(request_shape(&live), request_shape(&moved));
    let mut noise = live.clone();
    noise["updatedAt"] = "later".into();
    assert_eq!(request_shape(&live), request_shape(&noise), "fields that grant nothing don't count");
}

/// cx2:t82: a worker's Activity tab drawn before the computer's credentials were read says
/// *GitHub*; once they arrive the same warm runtime redraws it with the credential's name.
#[test]
fn the_activity_tab_redraws_when_the_credential_it_names_arrives() {
    use crate::app::{HostMsg, Msg};
    use crate::features::home::Credential;
    use crate::jobs::Scope;
    let mut s = open_box("demo-worker-triage");
    s.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-request" {
            i.data["sandboxId"] = "demo-worker-triage".into();
        }
    });
    s.approvals.bump_revision();
    s.home.credentials_mut().clear();
    let generation = s.hosts[0].generation();
    let mut rt = runtime(s);
    rt.frame(0.25);
    never_says(&rt.a11y_json(), &["github-acme"]);

    let known = vec![Credential {
        id: "id-acme".into(),
        name: "github-acme".into(),
        well_known: "github".into(),
        hosts: vec!["api.github.com".into()],
    }];
    let applied = rt.state.apply(Msg::Host(Scope::new("demo", generation), HostMsg::HomeSecrets(known)), 1.0);
    assert!(applied, "the dispatcher applied it");
    rt.invalidate();
    rt.frame(0.5);
    says(&rt.a11y_json(), &["github-acme"]);
}

/// cc2:M10: what a box wrote into a request never reaches the sidebar, the panel or the sheet's
/// title with control or direction characters, or without a cap.
#[test]
fn a_box_written_name_is_plain_and_short_in_every_short_form() {
    let s = inline_state();
    let mut item = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    item.data["name"] = format!("Approve \u{202E}root\n{}", "x".repeat(300)).into();
    for text in [crate::ui::psycho::shell::approval_short(&item), item.title()] {
        assert!(!text.chars().any(|c| c.is_control() || c == '\u{202E}'), "{text:?}");
        assert!(text.chars().count() < 140, "{}", text.chars().count());
    }
    let mut trust = s.approvals.rows().find(|r| r.key.kind == "trust").unwrap().clone();
    trust.data["host"] = "evil\u{202E}.example\n".into();
    assert!(!trust.title().chars().any(|c| c.is_control() || c == '\u{202E}'), "{:?}", trust.title());
}

/// cx2:t79: the Activity step's controls are keyed by the request they were drawn for, so a press
/// begun on one request can never land on another that takes their place.
#[test]
fn the_activity_steps_controls_are_keyed_by_their_request() {
    let mut s = open_box("demo-worker-triage");
    s.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-request" {
            i.data["sandboxId"] = "demo-worker-triage".into();
        }
    });
    s.approvals.bump_revision();
    let key = key_of(&s, "demo-request");
    let rid = format!("{}-{}-{}", key.host, key.kind, key.id);
    let mut rt = runtime(s);
    for control in ["allow", "deny", "review"] {
        assert!(rt.find(&format!("step-{control}")).is_none(), "no key shared by every request: {control}");
        assert!(key_starting(&rt, &format!("step-{control}-{rid}~")).is_some(), "step-{control}-{rid}");
    }
    // Another request taking the same place has controls of its own.
    rt.state.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-request" {
            i.key.id = "demo-request-2".into();
            i.data["id"] = "demo-request-2".into();
        }
    });
    rt.state.approvals.bump_revision();
    rt.invalidate();
    rt.frame(1.0);
    assert!(key_starting(&rt, &format!("step-allow-{rid}~")).is_none(), "the old request's control is gone");
    assert!(key_starting(&rt, &format!("step-allow-{}~", rid.replace("demo-request", "demo-request-2"))).is_some());
}

/// P3 (cx3:t1, t2, t9, t10): a confirm control's key includes what it was drawn for, so a redraw
/// with another fingerprint changes the key and a press begun on the old one is dropped.
#[test]
fn the_home_cards_controls_change_key_when_the_request_changes() {
    let mut rt = runtime(shell());
    rt.frame(0.25);
    let keys = |rt: &Runtime<State>| ["allow", "deny", "review"].map(|c| key_starting(rt, &format!("home-card-{c}-")));
    let review = keys(&rt)[2].clone().expect("the card's Review is drawn");
    let mut newest = rt
        .state
        .approvals
        .rows()
        .find(|r| review.starts_with(&format!("home-card-review-{}-{}-{}~", r.key.host, r.key.kind, r.key.id)))
        .expect("the request the card is for")
        .key
        .clone();
    // The newest request here asks for more than one repository; make it one the card can answer,
    // as the demo's plain request is, so Allow once and Deny are drawn on both frames.
    let plain = rt.state.approvals.rows().find(|r| r.key.id == "demo-request").unwrap().data.clone();
    rt.state.approvals.items_mut_for_test(|i| {
        if i.key == newest {
            let mut data = plain.clone();
            data["id"] = i.data["id"].clone();
            i.data = data;
            i.key.kind = "credential".into();
        }
    });
    newest.kind = "credential".into();
    rt.state.approvals.bump_revision();
    rt.invalidate();
    rt.frame(0.3);
    let before = keys(&rt);
    rt.state.approvals.items_mut_for_test(|i| {
        if i.key == newest {
            // Still a request the card can answer: only what it says changes.
            i.data["envName"] = "SOMETHING_ELSE".into();
            i.data["title"] = "another request entirely".into();
        }
    });
    rt.state.approvals.bump_revision();
    rt.invalidate();
    rt.frame(0.5);
    let after = keys(&rt);
    // All three controls are there on both frames, and none keeps its key.
    for (i, control) in ["allow", "deny", "review"].iter().enumerate() {
        let (b, a) = (before[i].as_ref(), after[i].as_ref());
        let (b, a) = (b.unwrap_or_else(|| panic!("{control} before")), a.unwrap_or_else(|| panic!("{control} after")));
        assert_ne!(b, a, "{control} keeps its key across a changed request");
    }
}

#[test]
fn the_activity_steps_controls_change_key_when_the_request_changes() {
    let mut s = open_box("demo-worker-triage");
    s.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-request" {
            i.data["sandboxId"] = "demo-worker-triage".into();
        }
    });
    s.approvals.bump_revision();
    let mut rt = runtime(s);
    let keys = |rt: &Runtime<State>| {
        ["allow", "deny", "review"]
            .map(|c| key_starting(rt, &format!("step-{c}-")).unwrap_or_else(|| panic!("step-{c}")))
    };
    let before = keys(&rt);
    rt.state.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-request" {
            i.data["envName"] = "SOMETHING_ELSE".into();
        }
    });
    rt.state.approvals.bump_revision();
    rt.invalidate();
    rt.frame(1.0);
    let after = keys(&rt);
    for (b, a) in before.iter().zip(&after) {
        assert_ne!(b, a, "the step's control keeps its key across a changed request");
    }
}

/// cx3:t3, t4: Deny binds what was shown too, so a request that changed under the card is not
/// denied as if it were the one the person read.
#[test]
fn a_deny_for_a_request_that_changed_is_refused_and_an_unchanged_one_goes_through() {
    let mut s = skewed(|op, v| {
        if op == Operation::Approvals {
            for row in v["approvalRequests"].as_array_mut().into_iter().flatten() {
                if row["credential"]["id"] == "demo-request" {
                    row["credential"]["policy"]["resolved"]["primary.repo"] = "other/place".into();
                }
            }
        }
    });
    let key = key_of(&s, "demo-request");
    s.answer_inline(key.clone(), true);
    settle(&mut s);
    assert_eq!(inline_error(&s, &key).as_deref(), Some("The request changed. Open Review."));
    assert!(s.approvals.answered().is_none());
    assert!(s.approvals.rows().any(|r| r.key == key), "nothing was denied");

    let mut s = inline_state();
    let key = key_of(&s, "demo-request");
    s.answer_inline(key, true);
    settle(&mut s);
    assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Denied"));
}

/// A computer whose answers go to the REAL client, over loopback, and whose reads are served as
/// `body` (the request as the server has it).
struct Wire {
    inner: Arc<dyn Client>,
    real: crate::client::ApiClient,
}

impl Client for Wire {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        if request.operation == Operation::Answer { self.real.perform(request) } else { self.inner.perform(request) }
    }
}

/// cx4:t1, t14. Review on a delegating request, then Deny: through the flow and the real client,
/// an unchanged request is denied (a POST), and one changed since it was read is not.
#[test]
fn a_scoped_deny_from_review_reaches_the_real_client_and_is_posted_only_when_unchanged() {
    let scoped = |s: &State| s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    for changed in [false, true] {
        let mut s = inline_state();
        let item = scoped(&s);
        let mut live = item.data.clone();
        live["status"] = "pending".into();
        if changed {
            live["delegate"] = serde_json::json!({"to": "somebody-else"});
        }
        let (endpoint, seen) = crate::client::loopback::serve(live);
        let inner = s.hosts[0].transport().clone();
        *s.hosts[0].client_mut() =
            Arc::new(Wire { inner, real: crate::client::ApiClient::new(endpoint, Default::default()) });
        s.review_approval_row(item.key.clone());
        settle(&mut s);
        s.answer_approval(true);
        settle(&mut s);
        let posted = seen.lock().unwrap().iter().filter(|l| l.starts_with("POST")).count();
        assert_eq!(posted, usize::from(!changed), "changed {changed}: {:?}", seen.lock().unwrap());
    }
}

/// sec4:N2. The review's Deny and approve keys follow the request, its context and what an
/// answer would send, so a press begun on one lands on nothing once any of them changes.
#[test]
fn the_reviews_buttons_change_key_with_what_they_would_send() {
    use crate::features::approvals::ReviewEdit;
    let mut s = inline_state();
    s.open_approvals();
    let key = key_of(&s, "demo-request");
    s.select_need(key);
    settle(&mut s);
    let mut rt = runtime(s);
    rt.frame(20.0);
    let keys = |rt: &Runtime<State>| {
        ["review-deny", "review-approve"]
            .map(|k| key_starting(rt, &format!("{k}~")).unwrap_or_else(|| panic!("{k} is drawn")))
    };
    let before = keys(&rt);
    rt.state.approvals.edit(ReviewEdit::Duration("3600".into()));
    rt.invalidate();
    rt.frame(21.0);
    let after = keys(&rt);
    for (b, a) in before.iter().zip(&after) {
        assert_ne!(b, a, "an option the answer carries changed");
    }
}

/// cx5:t5. *Create credential* follows the name and the token typed (as a keyed mark): hold it,
/// change either, release, and the press lands on nothing.
#[test]
fn create_credential_changes_key_with_the_draft_and_never_holds_the_token() {
    use crate::features::approvals::{Field, ReviewEdit};
    let mut s = inline_state();
    s.open_approvals();
    let key = key_of(&s, "demo-request");
    s.select_need(key);
    settle(&mut s);
    s.approvals.edit(ReviewEdit::PickSecret("+".into()));
    s.approvals.field(Field::Name).unwrap().replace_text("github-new");
    s.approvals.field(Field::Token).unwrap().replace_text("ghp_first_secret_value");
    let mut rt = runtime(s);
    rt.frame(20.0);
    let before = key_starting(&rt, "review-create-secret~").expect("Create credential is drawn");
    assert!(!before.contains("ghp_"), "{before}");
    let (x, y) = rt.find(&before).unwrap();
    rt.pointer_down(x, y);
    rt.state.approvals.field(Field::Token).unwrap().replace_text("ghp_second_secret_value");
    rt.invalidate();
    rt.frame(21.0);
    rt.pointer_up(x, y);
    rt.frame(22.0);
    assert!(!rt.state.approvals.review().as_ref().is_some_and(|r| r.busy()), "the held press created nothing");
    let after = key_starting(&rt, "review-create-secret~").expect("drawn again");
    assert_ne!(before, after);
    rt.state.approvals.field(Field::Name).unwrap().replace_text("another-name");
    rt.invalidate();
    rt.frame(23.0);
    assert_ne!(after, key_starting(&rt, "review-create-secret~").unwrap(), "the name is part of it too");
}
