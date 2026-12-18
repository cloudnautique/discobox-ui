use super::*;

fn key_of(s: &State, id: &str) -> crate::features::approvals::Key {
    s.approvals.rows().find(|r| r.key.id == id).unwrap().key.clone()
}

#[test]
fn only_repository_scoped_github_requests_answer_inline() {
    let s = inline_state();
    let item = |id: &str| s.approvals.rows().find(|r| r.key.id == id).unwrap();
    assert_eq!(item("demo-scoped").github_repo().as_deref(), Some("example/project"));
    assert_eq!(item("demo-request").github_repo().as_deref(), Some("example/project"));
    for other in s.approvals.rows().filter(|r| r.key.id != "demo-request") {
        assert!(!other.answerable_inline(), "{} opens the sheet", other.key.id);
    }
    assert!(item("demo-request").answerable_inline());
    assert!(!item("demo-scoped").answerable_inline(), "it asks to share access on, so it is Review only");
    // Wider than one repository: another host, a wildcard repository, GraphQL.
    let wide = |routes: serde_json::Value| {
        let mut i = item("demo-scoped").clone();
        i.data["use"] = serde_json::json!({ "routes": routes });
        i.data["delegate"] = serde_json::Value::Null;
        i.github_repo()
    };
    assert_eq!(wide(serde_json::json!(["github.com/acme/web.git/**,/acme/web/**"])).as_deref(), Some("acme/web"));
    assert_eq!(wide(serde_json::json!(["GET api.github.com/repos/acme/*/**"])), None);
    assert_eq!(wide(serde_json::json!(["api.github.com/graphql graphql=query"])), None);
    assert_eq!(wide(serde_json::json!(["GET example.com/repos/acme/web/**"])), None);
    assert_eq!(
        wide(serde_json::json!(["GET api.github.com/repos/acme/web/**", "GET api.github.com/repos/acme/other/**"])),
        None
    );
}

/// The card says one thing ("open a pull request"), so Allow once is only offered when that is
/// the whole of what would be granted: no sharing, and no second kind of action beside it.
#[test]
fn allow_once_is_offered_only_when_the_card_can_say_all_of_it() {
    let s = inline_state();
    let base = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    let with = |use_routes: serde_json::Value, delegate: serde_json::Value| {
        let mut i = base.clone();
        i.data["use"] = serde_json::json!({ "routes": use_routes });
        i.data["delegate"] = delegate;
        i.answerable_inline()
    };
    let pr = "POST api.github.com/repos/acme/web/pulls";
    let push = "github.com/acme/web.git/**,/acme/web/**";
    let read = "GET api.github.com/repos/acme/web/**";
    assert!(with(serde_json::json!([pr]), serde_json::Value::Null), "one action, no sharing");
    assert!(with(serde_json::json!([push]), serde_json::Value::Null));
    assert!(with(serde_json::json!([read]), serde_json::Value::Null));
    // A GET-only route on github.com's web side for the one repository reads it the same way.
    assert!(with(serde_json::json!(["GET github.com/acme/web/**"]), serde_json::Value::Null));
    assert!(with(serde_json::json!(["GET,HEAD github.com/acme/web.git/**,/acme/web/**"]), serde_json::Value::Null));
    assert!(!with(serde_json::json!(["GET github.com/**"]), serde_json::Value::Null), "any repository is Review only");
    assert!(!with(serde_json::json!(["POST github.com/acme/web/**"]), serde_json::Value::Null));
    assert!(
        with(serde_json::json!(["GET github.com/acme/web/**", read]), serde_json::Value::Null),
        "both are reads of it"
    );
    assert!(
        !with(serde_json::json!([pr, push]), serde_json::Value::Null),
        "a pull request with a push beside it is Review only"
    );
    assert!(!with(serde_json::json!([pr, read]), serde_json::Value::Null), "so is a pull request with reads");
    assert!(
        !with(serde_json::json!([pr]), serde_json::json!({ "routes": [pr] })),
        "a request to share it on is Review only"
    );
    // Anything that isn't plainly a read, a push or opening a pull request is Review only,
    // however much it looks like one.
    assert!(with(serde_json::json!(["GET,HEAD api.github.com/repos/acme/web/**"]), serde_json::Value::Null));
    for wider in [
        "DELETE api.github.com/repos/acme/web/**",
        "PUT,PATCH api.github.com/repos/acme/web/**",
        "POST api.github.com/repos/acme/web/**",
        "api.github.com/repos/acme/web/**",
        "POST api.github.com/repos/acme/web/pulls/**",
        "PUT api.github.com/repos/acme/web/pulls/*/merge",
        "GET,POST api.github.com/repos/acme/web/**",
        "github.com/acme/web/**",
    ] {
        assert!(!with(serde_json::json!([wider]), serde_json::Value::Null), "{wider} is Review only");
    }
    // And the card never calls a write a read.
    let mut write = base.clone();
    write.data["use"] = serde_json::json!({ "routes": ["DELETE api.github.com/repos/acme/web/**"] });
    write.data["delegate"] = serde_json::Value::Null;
    assert!(!s.describe_request(&write).action.contains("read"));
    // Nor does it call a wider grant "the repository": a profile or organisation read, or reads
    // of two repositories, say what credential they use instead.
    for (routes, what) in [
        (serde_json::json!(["GET api.github.com/user"]), "the user's profile"),
        (serde_json::json!(["GET api.github.com/orgs/acme/**"]), "an organisation"),
        (serde_json::json!(["GET api.github.com/repos/acme/web/**,/repos/acme/docs/**"]), "two repositories"),
        (
            serde_json::json!(["GET api.github.com/repos/acme/web/**", "GET api.github.com/user"]),
            "a repo and a profile",
        ),
    ] {
        let mut wide = base.clone();
        wide.data["use"] = serde_json::json!({ "routes": routes });
        wide.data["delegate"] = serde_json::Value::Null;
        let phrase = s.describe_request(&wide).action;
        assert!(!phrase.contains("repository"), "{what}: {phrase}");
        assert!(phrase.starts_with("use "), "{what}: {phrase}");
    }
    // A name or host the box chose is cleaned and cut: it can't imitate the rest of the phrase
    // (sec:t3, sec:t62).
    let mut named = base.clone();
    named.data["use"] = serde_json::json!({ "routes": ["GET api.github.com/user"] });
    named.data["name"] = serde_json::json!(format!("x\u{202E}\nforged {}", "y".repeat(300)));
    let phrase = s.describe_request(&named).action;
    assert!(!phrase.chars().any(|c| c.is_control() || c == '\u{202E}') && phrase.chars().count() < 80, "{phrase}");
    let mut one = base.clone();
    one.data["use"] = serde_json::json!({ "routes": [read] });
    one.data["delegate"] = serde_json::Value::Null;
    assert_eq!(s.describe_request(&one).action, "read the repository");
}

/// Allow once binds only a secret that is GitHub's (`wellKnownId`) and reaches every requested
/// host; with none or several of those it stops and says to open Review. A secret that only has
/// the right name, or the wrong hosts, is never bound.
#[test]
fn allow_once_binds_only_a_github_secret_that_reaches_the_requested_hosts() {
    let s = inline_state();
    let item = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    assert_eq!(item.requested_hosts(), ["api.github.com"]);
    let secret = |id: &str, well_known: serde_json::Value, hosts: &[&str]| {
        serde_json::json!({"id": id, "name": "GitHub", "wellKnownId": well_known,
            "routes": [{"hosts": hosts}]})
    };
    assert!(item.secret_fits(&secret("a", "github".into(), &["api.github.com", "github.com"])));
    assert!(!item.secret_fits(&secret("b", serde_json::Value::Null, &["api.github.com"])), "name alone is not enough");
    assert!(!item.secret_fits(&secret("c", "github".into(), &["github.com"])), "it must reach the host asked for");
    assert!(!item.secret_fits(&secret("d", "stripe".into(), &["api.github.com"])));
}

/// A client that answers the approval's context with a request that has changed since the card
/// was drawn (the box asked for another repository), or whose only fitting secret has another name.
struct Changing {
    inner: std::sync::Arc<dyn crate::client::Client>,
    request: bool,
    secret: bool,
}

impl crate::client::Client for Changing {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        use crate::client::Operation;
        let body = self.inner.perform(request)?;
        if !matches!(request.operation, Operation::ApprovalContext | Operation::Approvals) {
            return Ok(body);
        }
        let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        // The card's request asks to use one repository and share nothing, so Home answers it.
        let solo = |r: &mut serde_json::Value| r["delegate"] = serde_json::Value::Null;
        if request.operation == Operation::Approvals {
            for row in v["approvalRequests"].as_array_mut().into_iter().flatten() {
                if row["credential"]["id"] == "demo-scoped" {
                    solo(&mut row["credential"]);
                }
            }
            return Ok(serde_json::to_vec(&v).unwrap());
        }
        solo(&mut v["request"]);
        if self.request {
            v["request"]["use"] = serde_json::json!({"routes": ["GET api.github.com/repos/other/place/**"]});
        }
        if self.secret {
            v["secrets"][0]["name"] = serde_json::json!("another-secret");
        }
        Ok(serde_json::to_vec(&v).unwrap())
    }
}

/// Allow once approves only what the card showed: if the request, read again just before the
/// answer, asks for something else, or the credential it would bind has changed, nothing is
/// approved and the card says to open Review.
#[test]
fn allow_once_approves_only_what_the_card_showed() {
    for (request, secret) in [(true, false), (false, true), (false, false)] {
        let mut s = shell();
        s.jobs.set_inline(true);
        let inner = s.hosts[0].transport().clone();
        *s.hosts[0].client_mut() = std::sync::Arc::new(Changing { inner, request, secret });
        for t in 0..6 {
            s.tick(f64::from(t));
        }
        let key = key_of(&s, "demo-scoped");
        assert!(s.approvals.rows().find(|r| r.key == key).unwrap().answerable_inline(), "Home answers it");
        s.answer_inline(key.clone(), false);
        for t in 6..12 {
            s.tick(f64::from(t));
        }
        if !request && !secret {
            assert!(s.approvals.inline_error().is_none(), "{:?}", s.approvals.inline_error());
            assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Allowed once"), "control");
            continue;
        }
        let (k, message) =
            s.approvals.inline_error().clone().unwrap_or_else(|| panic!("{request} {secret}: it went through"));
        assert_eq!((k, message.as_str()), (key.clone(), "The request changed. Open Review."));
        assert!(s.approvals.rows().any(|r| r.key == key), "{request} {secret}: the request is still waiting");
        assert!(s.approvals.answered().is_none());
    }
}

/// What a box wrote (its name, a repository in a route) reaches a card only as GitHub's own
/// characters or cleaned and cut short; it can't push out, hide or imitate the action phrase.
#[test]
fn a_box_cannot_dress_up_a_request_with_its_own_words() {
    let mut s = inline_state();
    let item = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
    let asking = item.sandbox().to_owned();
    let long_name = format!("\u{202E}evil\u{0007}\n{}", "x".repeat(500));
    s.edit_host_inventory("demo").unwrap().boxes_mut().iter_mut().find(|b| b.id == asking).unwrap().meta =
        Some(crate::model::Metadata { name: Some(long_name), ..Default::default() });
    let title = s.describe_request(&item).title;
    assert!(title.ends_with(" wants to read the repository"), "the action is never cut off: {title}");
    assert!(title.chars().count() < 100, "{}", title.chars().count());
    assert!(!title.chars().any(|c| c.is_control() || c == '\u{202E}'), "{title:?}");
    // A repository must be GitHub's characters.
    let with = |route: &str| {
        let mut i = item.clone();
        i.data["use"] = serde_json::json!({ "routes": [route] });
        i.data["delegate"] = serde_json::Value::Null;
        i.github_repo()
    };
    assert_eq!(with("GET api.github.com/repos/acme/web/**").as_deref(), Some("acme/web"));
    for bad in [
        "GET api.github.com/repos/acme/we b/**",
        "GET api.github.com/repos/ac\u{202E}me/web/**",
        "GET api.github.com/repos/acme/.hidden/**",
        "GET api.github.com/repos/acme/../**",
        "GET api.github.com/repos/./web/**",
        "GET api.github.com/repos/acme/w\u{e9}b/**",
        "GET api.github.com/repos/ac%6De/web/**",
    ] {
        assert_eq!(with(bad), None, "{bad}");
    }
}

/// A policy request is answered inline only when it is exactly one plain `allow` of one known
/// action on one known resource type; anything else is read in Review, and the card never says
/// "read" for what the policy doesn't plainly say.
#[test]
fn a_policy_is_answered_inline_only_when_it_is_exactly_one_plain_statement() {
    let s = inline_state();
    let base = s.approvals.rows().find(|r| r.key.id == "demo-request").unwrap().clone();
    let with = |statements: serde_json::Value| {
        let mut i = base.clone();
        i.data["policy"]["statements"] = statements;
        i
    };
    let plain = serde_json::json!([{"effect":"allow","actions":["read"],"resource":{"type":"issue"}}]);
    let ok = with(plain.clone());
    assert!(ok.answerable_inline());
    assert_eq!(s.describe_request(&ok).action, "read issues");
    for (what, statements) in [
        ("none", serde_json::json!([])),
        (
            "two statements",
            serde_json::json!([plain[0], {"effect":"allow","actions":["read"],"resource":{"type":"pull_request"}}]),
        ),
        ("a deny", serde_json::json!([{"effect":"deny","actions":["read"],"resource":{"type":"issue"}}])),
        ("two actions", serde_json::json!([{"effect":"allow","actions":["read","write"],"resource":{"type":"issue"}}])),
        ("a write", serde_json::json!([{"effect":"allow","actions":["write"],"resource":{"type":"issue"}}])),
        ("an unknown type", serde_json::json!([{"effect":"allow","actions":["read"],"resource":{"type":"secret"}}])),
        (
            "a condition",
            serde_json::json!([{"effect":"allow","actions":["read"],"resource":{"type":"issue"},"when":{"branch":"main"}}]),
        ),
        (
            "a narrowed resource",
            serde_json::json!([{"effect":"allow","actions":["read"],"resource":{"type":"issue","label":"x"}}]),
        ),
    ] {
        let item = with(statements);
        assert!(!item.answerable_inline(), "{what} is Review only");
        assert!(s.describe_request(&item).action.starts_with("use "), "{what}: {}", s.describe_request(&item).action);
    }
}

#[test]
fn allow_once_answers_a_scoped_request_without_opening_a_review_and_the_result_shows_for_two_seconds() {
    let mut s = inline_state();
    let key = key_of(&s, "demo-request");
    s.answer_inline(key.clone(), false);
    for t in 6..12 {
        s.tick(f64::from(t));
    }
    assert!(s.approvals.review().is_none(), "no review opened");
    assert_ne!(s.shell.page(), crate::features::shell::Page::NeedsYou);
    assert!(s.approvals.rows().all(|r| r.key != key), "the request is answered");
    let answered = s.approvals.answered().clone().expect("the result shows in place");
    assert_eq!(answered.result, "Allowed once");
    assert!(s.approvals.inline().is_none());
    let m = home::model(&s, 1200.0, false);
    assert_eq!(m.answered.map(|a| a.result).as_deref(), Some("Allowed once"));
    // After two seconds the card is gone.
    assert!(s.tick_home(answered.until + 0.1));
    assert!(home::model(&s, 1200.0, false).answered.is_none());
}

#[test]
fn deny_answers_inline_and_a_request_that_needs_the_sheet_is_left_alone() {
    let mut s = inline_state();
    let key = key_of(&s, "demo-request");
    s.answer_inline(key.clone(), true);
    for t in 6..12 {
        s.tick(f64::from(t));
    }
    assert!(s.approvals.rows().all(|r| r.key != key));
    assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Denied"));
    // A trust request has no inline answer: asking changes nothing.
    let trust = s.approvals.rows().find(|r| r.key.kind == "trust").unwrap().key.clone();
    s.answer_inline(trust.clone(), false);
    assert!(s.approvals.review().is_none() && s.approvals.inline().is_none());
    assert!(s.approvals.rows().any(|r| r.key == trust));
}

/// L9: a box can tag itself `manager` and copy a hue, so an approval card names the manager and
/// lends its hue only when this desktop made it (or its Getting started box did). Managers that
/// were already there show neutral until the person recognises them, once.
#[test]
fn an_approval_card_trusts_only_managers_this_desktop_made() {
    use crate::ledger::Purpose;
    // The asking box works under a manager the app has no record of making.
    let under_a_manager = || {
        let mut s = inline_state();
        let asking = s.approvals.rows().next().unwrap().sandbox().to_owned();
        let h = &mut s.hosts[0];
        let manager =
            h.boxes().iter().find(|b| crate::features::managers::is_manager(b)).expect("a demo manager").id.clone();
        h.boxes_mut().iter_mut().find(|b| b.id == asking).unwrap().parent_sandbox_id = Some(manager.clone());
        (s, manager)
    };
    let card = |s: &State| home::model(s, 1200.0, false).card.expect("a card");
    let need = |s: &State| home::model(s, 1200.0, false).needs.into_iter().find(|n| n.id == "recognise");

    let (mut s, manager) = under_a_manager();
    let avatar = card(&s).avatar.expect("the asking task");
    assert!(avatar.hue.is_empty() && avatar.kind == "box", "unrecorded: neutral, {avatar:?}");
    assert!(!card(&s).detail.contains("a task for"), "and no manager named: {}", card(&s).detail);
    // The question is on Home, with a way to say no.
    assert!(need(&s).is_some_and(|n| n.later.is_some()));
    // Recording the manager brings its name and hue back.
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &manager, Purpose::Manager);
    let avatar = card(&s).avatar.unwrap();
    assert!(!avatar.hue.is_empty() && avatar.kind != "box", "recorded: its hue, {avatar:?}");
    assert!(card(&s).detail.contains("a task for"), "{}", card(&s).detail);

    // A manager that a Getting started box this desktop made created counts too.
    let (mut s, manager) = under_a_manager();
    s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == manager).unwrap().created_by_sandbox_id =
        Some("onboarding-box".into());
    assert!(card(&s).avatar.unwrap().hue.is_empty(), "made by a task nothing recorded");
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, "onboarding-box", Purpose::Onboarding);
    assert!(!card(&s).avatar.unwrap().hue.is_empty());

    // Recognising records the managers listed and ticked, and the question is not asked again.
    let (mut s, _) = under_a_manager();
    let listed: Vec<_> =
        need(&s).expect("the question").rows.iter().map(|r| (r.key.host.clone(), r.key.id.clone())).collect();
    for (host, id) in &listed {
        s.toggle_recognise_manager(host.clone(), id.clone());
    }
    s.recognise_managers(listed);
    assert!(need(&s).is_none() && s.prefs.managers_recognised_asked);
    assert!(!card(&s).avatar.unwrap().hue.is_empty());
    // "Not now" records nothing, and stops asking.
    let (mut s, _) = under_a_manager();
    s.recognise_managers(Vec::new());
    assert!(need(&s).is_none());
    assert!(card(&s).avatar.unwrap().hue.is_empty());
}

/// The worker's Activity tab asks the same question as Home's card, in the same words: the
/// credential is the one Allow once would bind (never the name the box gave the request), what the
/// box wrote is cleaned and cut short, and a manager this desktop did not make is neither named nor
/// given its hue (M1, M5, L9 on the second surface).
#[test]
fn the_activity_tab_says_what_home_says_for_the_same_request() {
    let mut s = inline_state();
    let asking = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().sandbox().to_owned();
    // The box dresses its request up: a credential name that isn't the one Allow once binds, and a
    // manager it tagged itself under.
    s.approvals.items_mut_for_test(|i| {
        if i.key.id == "demo-scoped" {
            i.data["name"] = serde_json::json!("\u{202E}root-token\u{0007}");
            i.data["justification"] = serde_json::json!(format!("\u{202E}deploy\n{}", "y".repeat(500)));
        }
    });
    let manager = {
        let h = &mut s.hosts[0];
        let manager = h.boxes().iter().find(|b| crate::features::managers::is_manager(b)).unwrap().id.clone();
        h.boxes_mut().iter_mut().find(|b| b.id == asking).unwrap().parent_sandbox_id = Some(manager.clone());
        manager
    };
    let h = s.host("demo").unwrap();
    let b = h.find(&asking).unwrap();
    // Every waiting step says what Home's card says for the same request.
    let m = crate::ui::psycho::activity::model(&s, h, b, false);
    let steps: Vec<_> = m.steps.iter().filter_map(|st| st.request.as_ref()).collect();
    assert!(!steps.is_empty());
    for r in steps {
        let item = s.approvals.rows().find(|i| i.key.id == r.id).unwrap();
        let words = s.describe_request(item).words;
        assert_eq!(r.text, words);
        assert!(
            !words.contains("root-token") && !words.contains('\u{202E}') && words.chars().count() <= 200,
            "{words}"
        );
    }
    // Unrecorded: no manager named, no hue.
    let m = crate::ui::psycho::activity::model(&s, h, b, false);
    assert!(m.asked.is_none(), "an unrecorded manager is not named: {:?}", m.asked.map(|a| a.name));
    // Recorded: named, cleaned.
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &manager, crate::ledger::Purpose::Manager);
    let h = s.host("demo").unwrap();
    let b = h.find(&asking).unwrap();
    let m = crate::ui::psycho::activity::model(&s, h, b, false);
    assert!(m.asked.is_some());
}

/// A reconnect while an inline answer is out must not leave it pending: every later inline answer
/// was refused until a restart. And when the stale reply says the server took it, that is shown.
#[test]
fn a_reconnect_mid_answer_frees_inline_answers_for_allow_once_and_for_deny() {
    for deny in [false, true] {
        let mut s = inline_state();
        let key = key_of(&s, "demo-request");
        s.answer_inline(key.clone(), deny);
        assert!(s.approvals.inline().is_some(), "deny={deny}: the answer is out");
        s.connect("demo");
        for t in 6..14 {
            s.tick(f64::from(t));
        }
        assert!(s.approvals.inline().is_none(), "deny={deny}: not wedged on a reply that will never be applied");
        if deny {
            // The deny had reached the server: its late reply is recorded, not dropped.
            assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Denied"));
            assert!(s.approvals.rows().all(|r| r.key != key), "and the request is gone");
        } else {
            let (k, message) = s.approvals.inline_error().clone().expect("it says what happened");
            assert_eq!(k, key);
            assert!(message.contains("Open Review"), "{message}");
        }
        // A later inline answer is not refused by the old one.
        assert!(s.approvals.review().is_none());
        if !deny {
            s.answer_inline(key.clone(), false);
            for t in 14..20 {
                s.tick(f64::from(t));
            }
            assert_eq!(s.approvals.answered().as_ref().map(|a| a.result.as_str()), Some("Allowed once"));
        }
    }
}

/// A manager that asks for something itself is named as the one asking, not as the manager of a
/// task that asked.
#[test]
fn a_managers_own_request_names_the_manager_as_the_asker() {
    let mut s = inline_state();
    let card = |s: &State| home::model(s, 1200.0, false).card.expect("a card");
    let home::HomeGo::Request { id, .. } = card(&s).go else { panic!("a request card") };
    let (manager, title) = {
        let m = s.hosts[0].boxes().iter().find(|b| crate::features::managers::is_manager(b)).expect("a demo manager");
        (m.id.clone(), crate::features::boxes::names::shown(&m.title()).name)
    };
    s.approvals.items_mut_for_test(|i| {
        if i.key.id == id {
            i.data["sandboxId"] = serde_json::json!(manager);
            i.data["requesterSandboxId"] = serde_json::json!(manager);
        }
    });
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &manager, crate::ledger::Purpose::Manager);
    let detail = card(&s).detail;
    assert!(!detail.contains("a task for"), "{detail}");
    assert!(detail.ends_with(&format!(" by {title}")), "{detail}");
}
