use super::errors::calm_refusal_in;
use super::*;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

fn create_request(repository: &str, fallback: Option<&str>) -> Request {
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.repository = Some(repository.into());
    request.repository_fallback = fallback.map(str::to_owned);
    request
}

/// A new or private configuration repository can't be read by this computer's Git: the public
/// seed starts the box instead of the whole create failing before it is sent.
#[test]
fn an_unreadable_source_falls_back_to_the_public_seed() {
    let reads = |r: &str| match r {
        "acme/seed" => Ok(json!({ "url": "seed" })),
        other => Err(format!("{other} doesn’t exist")),
    };
    let pick = |request: &Request| resolve_source(request, &reads);
    let got = pick(&create_request("acme/manager-new", Some("acme/seed"))).unwrap();
    assert_eq!(got, Some(json!({ "url": "seed" })), "the seed starts the task");
    // Without a seed, or when the seed doesn't read either, the named repository's own error.
    let e = pick(&create_request("acme/manager-new", None)).unwrap_err();
    assert_eq!(e.message, "acme/manager-new doesn’t exist");
    let e = pick(&create_request("acme/manager-new", Some("acme/other"))).unwrap_err();
    assert_eq!(e.message, "acme/manager-new doesn’t exist");
    // A source that reads is used as it is, whatever the seed.
    assert_eq!(pick(&create_request("acme/seed", Some("acme/other"))).unwrap(), Some(json!({ "url": "seed" })));
    assert_eq!(pick(&Request::new(Operation::CreateBox)).unwrap(), None);
}

struct Exchange {
    method: &'static str,
    path: String,
    status: u16,
    response: &'static str,
}

fn get_reply(path: impl Into<String>, status: u16, response: &'static str) -> Exchange {
    Exchange { method: "GET", path: path.into(), status, response }
}

fn with_http_script(script: Vec<Exchange>, test: impl FnOnce(ApiClient)) {
    let rt = runtime();
    let listener = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let endpoint = Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
    let server = rt.spawn(async move {
        for Exchange { method, path, status, response } in script {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line, format!("{method} {path} HTTP/1.1\r\n"));
            let mut length = 0;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            if method == "POST" {
                let mut body = vec![0; length];
                socket.read_exact(&mut body).await.unwrap();
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"candidateId":"candidate"}));
            }
            let reply = format!(
                "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
        }
    });
    test(ApiClient::new(endpoint, IrohOptions::default()));
    rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), server).await.unwrap().unwrap() });
}

#[test]
fn harness_changes_use_canonical_reads_and_fall_back_for_legacy_writes() {
    const BOX: &str = "/projects/p/sandboxes/b";
    const OWNER: &str =
        r#"{"id":"b","config":{"harnessConfigId":"h"},"runtime":{"state":"ready","runtimeState":"running"}}"#;
    const PREVIEW: &str =
        r#"{"candidateId":"candidate","harnessConfigId":"h","state":"pending","files":[{"path":"config"}]}"#;
    let path = format!("{BOX}/harness-config-changes");
    let mut request = Request::new(Operation::SaveHarnessChanges).project("p").sandbox("b");
    request.harness_id = Some("h".into());
    let preview: Value = serde_json::from_str(PREVIEW).unwrap();
    request.payload = Some(json!({
        "candidateId":"candidate",
        "fingerprint":crate::harness_management::fingerprint(&preview)
    }));
    for legacy in [false, true] {
        let mut script = vec![get_reply(BOX, 200, OWNER)];
        let action = format!("{path}/save");
        if legacy {
            script.extend([
                get_reply(&path, 404, ""),
                get_reply(format!("/api{path}"), 200, PREVIEW),
                Exchange { method: "POST", path: action.clone(), status: 404, response: "" },
                Exchange { method: "POST", path: format!("/api{action}"), status: 200, response: "{}" },
            ]);
        } else {
            script.extend([
                get_reply(&path, 200, PREVIEW),
                Exchange { method: "POST", path: action, status: 200, response: "{}" },
            ]);
        }
        with_http_script(script, |client| assert_eq!(client.perform(&request).unwrap(), b"{}"));
    }

    request.operation = Operation::HarnessChanges;
    with_http_script(
        vec![get_reply(BOX, 200, OWNER), get_reply(&path, 404, ""), get_reply(format!("/api{path}"), 404, "")],
        |client| {
            let body = client.perform(&request).unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["changes"]["state"], "unsupported");
        },
    );
}

fn audit_request() -> Request {
    let mut request = Request::new(Operation::AuditBody).project("p").sandbox("b").action("response");
    request.pool_id = Some("pool".into());
    request
}

#[test]
fn audit_recording_tries_legacy_only_after_a_canonical_404() {
    let mut request = audit_request();
    request.request_id = Some("http_1".into());
    let path = "/projects/p/pools/pool/audit/http/http_1/response-body?sandboxId=b";
    with_http_script(vec![get_reply(path, 200, "canonical")], |client| {
        assert_eq!(client.audit_recording(&request).unwrap().bytes, b"canonical");
    });
    with_http_script(vec![get_reply(path, 404, ""), get_reply(format!("/api{path}"), 200, "legacy")], |client| {
        assert_eq!(client.audit_recording(&request).unwrap().bytes, b"legacy");
    });
    with_http_script(vec![get_reply(path, 403, "")], |client| {
        assert_eq!(client.audit_recording(&request).err().unwrap().http_status, Some(403));
    });
}

#[test]
fn quota_recording_tries_legacy_only_after_a_canonical_404() {
    let mut request = audit_request().named("codex");
    request.record_id = Some("http_1".into());
    request.kind = Some("quota".into());
    let base = "/projects/p/pools/pool/audit/http/http_1";
    let path = format!("{base}/response-body?sandboxId=b");
    let detail =
        || get_reply(format!("{base}?sandboxId=b"), 200, r#"{"url":"https://chatgpt.com/backend-api/wham/usage"}"#);
    for (replies, expected) in [
        (vec![get_reply(&path, 200, "canonical")], json!("canonical")),
        (vec![get_reply(&path, 404, ""), get_reply(format!("/api{path}"), 200, "legacy")], json!("legacy")),
        (vec![get_reply(&path, 403, "")], Value::Null),
    ] {
        let mut script = vec![detail()];
        script.extend(replies);
        with_http_script(script, |client| {
            let body = client.perform(&request).unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["text"], expected);
        });
    }
}

#[test]
fn shell_routes_use_agent_and_support_a_legacy_alias() {
    let new = route(&Request::new(Operation::NewShell).project("p").sandbox("b")).unwrap();
    assert_eq!((new.method, new.path.as_str()), ("POST", "/projects/p/sandboxes/b/agent/execs?wait=ready"));
    assert_eq!(new.legacy.as_deref(), Some("/api/projects/p/sandboxes/b/execs?wait=ready"));
    let body: serde_json::Value = serde_json::from_slice(&new.body.unwrap()).unwrap();
    assert_eq!(body["shell"], true);
    assert_eq!(body["tty"], true);

    let request = Request::new(Operation::CloseShell).project("p").sandbox("b");
    let close = route(&request.clone().exec("shell-1")).unwrap();
    assert_eq!((close.method, close.path.as_str()), ("DELETE", "/projects/p/sandboxes/b/agent/execs/shell-1"));
    assert_eq!(close.legacy.as_deref(), Some("/api/projects/p/sandboxes/b/execs/shell-1"));
    assert!(route(&request.clone().exec("primary")).is_err());
    assert!(route(&request.exec("..")).is_err());
}

#[test]
fn create_box_posts_without_a_local_source_or_a_legacy_retry() {
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.harness_id = Some("h".into());
    let empty = route(&request).unwrap();
    assert_eq!((empty.method, empty.path.as_str()), ("POST", "/projects/p/sandboxes"));
    assert!(empty.legacy.is_none());
    let body: Value = serde_json::from_slice(&empty.body.unwrap()).unwrap();
    let name = body["config"]["name"].as_str().unwrap();
    assert!(name.starts_with("box-"));
    assert_eq!(body, json!({"config": {"name": name, "harnessConfigId": "h"}}));

    let secrets = json!([{"env": "TOKEN", "host": "mcp.example.com", "value": "fixture-token"}]);
    request.repository = Some(" ".into());
    request.prompt = Some("Set up a workspace.".into());
    request.pool_id = Some("pool".into());
    request.discobox_api = Some(true);
    request.payload = Some(json!({"secrets": secrets}));
    let body: Value = serde_json::from_slice(&route(&request).unwrap().body.unwrap()).unwrap();
    assert_eq!(
        body,
        json!({
            "poolId": "pool",
            "discoboxApi": true,
            "config": {
                "name": body["config"]["name"],
                "harnessConfigId": "h",
                "prompt": ["Set up a workspace."],
                "secrets": secrets
            }
        })
    );
    // A repository is pinned first (`create_box`), so `route` alone refuses to guess it.
    request.repository = Some("example/project".into());
    assert!(route(&request).is_err());
}

/// The onboarding box's create: the harness and the prompt. Its name and tags go with
/// `PATCH …/meta`, not in this body.
#[test]
fn creating_the_onboarding_box_sends_the_harness_and_prompt_and_leaves_name_and_tags_to_meta() {
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.harness_id = Some("claude".into());
    request.prompt = Some("Ask which repository.".into());
    request.name = Some("Getting started".into());
    request.tags = Some([("onboarding".to_owned(), String::new())].into());
    let call = route(&request).expect("tags no longer refuse a create");
    assert_eq!((call.method, call.path.as_str()), ("POST", "/projects/p/sandboxes"));
    let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
    let name = body["config"]["name"].as_str().unwrap().to_owned();
    assert!(name.starts_with("box-"), "a handle, not the display name");
    assert_eq!(
        body,
        json!({"config": {"name": name, "harnessConfigId": "claude", "prompt": ["Ask which repository."]}})
    );
}

/// Create it: a manager is a box with the Discobox API, which is what lets it start workers.
/// The `manager` tag alone would not.
#[test]
fn a_managers_create_body_turns_the_discobox_api_on_and_carries_its_source_and_job() {
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.harness_id = Some("claude".into());
    request.prompt = Some("You are m. Your standing job: triage.".into());
    request.discobox_api = Some(true);
    request.tags = Some([("manager".to_owned(), String::new())].into());
    let source = json!({"url": "https://github.com/acme/factory.git"});
    let call = create_box_call(&request, "/projects/p", Some(source.clone())).unwrap();
    let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
    assert_eq!(
        body,
        json!({
            "discoboxApi": true,
            "config": {
                "name": body["config"]["name"],
                "harnessConfigId": "claude",
                "source": source,
                "prompt": ["You are m. Your standing job: triage."]
            }
        })
    );
    assert!(body.get("delegate").is_none() && body["config"].get("secrets").is_none(), "no secret is shared");
}

/// `PATCH …/meta` takes UpdateSandboxMetaBody: name, description, setTags, removeTags and
/// nothing else (`additionalProperties: false`), so a stray key is a refusal.
#[test]
fn naming_and_tagging_a_box_patches_its_meta_with_the_keys_the_server_accepts() {
    let mut request = Request::new(Operation::BoxAction).project("p").sandbox("s").action("meta");
    request.name = Some(" terraform-manager ".into());
    request.tags = Some([("manager".to_owned(), String::new()), ("repo".to_owned(), "acme/x".to_owned())].into());
    let call = route(&request).unwrap();
    assert_eq!((call.method, call.path.as_str()), ("PATCH", "/projects/p/sandboxes/s/meta"));
    let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
    assert_eq!(body, json!({"name": "terraform-manager", "setTags": {"manager": "", "repo": "acme/x"}}));
    let mut keys: Vec<_> = body.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["name", "setTags"]);
    let mut empty = request.clone();
    empty.name = None;
    empty.tags = None;
    assert!(route(&empty).is_err(), "nothing to patch is refused, not sent");
}

#[test]
fn create_box_with_a_repository_files_the_source_the_cli_files() {
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.harness_id = Some("h".into());
    request.repository = Some("example/project@main".into());
    let repository = super::super::source::parse("example/project@main").unwrap();
    let pinned = super::super::source::Pinned {
        commit: "a".repeat(40),
        name: Some("main".into()),
        kind: "branch",
        default_branch: Some("main".into()),
    };
    let source = super::super::source::source_json(&repository, &pinned);
    let call = create_box_call(&request, "/projects/p", Some(source.clone())).unwrap();
    assert_eq!((call.method, call.path.as_str()), ("POST", "/projects/p/sandboxes"));
    let body: Value = serde_json::from_slice(&call.body.unwrap()).unwrap();
    let name = body["config"]["name"].clone();
    assert_eq!(body, json!({"config": {"name": name, "harnessConfigId": "h", "source": source}}));
    assert_eq!(body["config"]["source"]["url"], "https://github.com/example/project.git");
    assert_eq!(body["config"]["source"]["checkout"]["commit"], "a".repeat(40));
}

#[test]
fn routes_match_the_companion() {
    let r = route(&Request::new(Operation::Sandboxes).project("default")).unwrap();
    assert_eq!((r.method, r.path.as_str()), ("GET", "/projects/default/sandboxes"));
    let r = route(&Request::new(Operation::BoxAction).project("p").sandbox("s").action("archive")).unwrap();
    assert_eq!((r.method, r.path.as_str()), ("DELETE", "/projects/p/sandboxes/s"));
    let r = route(&Request::new(Operation::BoxAction).project("p").sandbox("s").action("start")).unwrap();
    assert_eq!(
        (r.method, r.path.as_str(), r.body.as_deref()),
        ("POST", "/projects/p/sandboxes/s/start", Some(&b"{}"[..]))
    );
    let r = route(&Request::new(Operation::Screen).project("p").sandbox("s").exec("ex_1")).unwrap();
    assert_eq!(r.path, "/projects/p/sandboxes/s/agent/execs/ex_1/screen?scrollback=250");
    assert_eq!(r.legacy.as_deref(), Some("/api/projects/p/sandboxes/s/execs/ex_1/screen?scrollback=250"));
    assert!(route(&Request::new(Operation::Sandboxes).project("../x")).is_err());
    assert!(route(&Request::new(Operation::Screen).project("p").sandbox("s").exec("primary")).is_err());
}

#[test]
fn unwraps_server_errors() {
    assert_eq!(server_error_message(br#"{"error":" box not found "}"#), "box not found");
    assert_eq!(server_error_message(b"plain text\n"), "plain text");
    // The two refusals a sign-in that doesn't lead a box gets, with their CLI hints.
    let not_led = br#"{"error":"direct parent permission required: discobox sbx_x is not currently led by the caller, and creating it does not retain authority after release; to lead it, run `discobox adopt sbx_x --reason '<why>'` from the calling discobox and have a person approve the request in the console's inbox"}"#;
    assert_eq!(
        server_error_message(not_led),
        "This sign-in doesn\u{2019}t lead this task, so Discobox can\u{2019}t open it from here."
    );
    let role = br#"{"error":"sandbox role permission required for GET /projects/default/harness-configs"}"#;
    assert_eq!(server_error_message(role), "This sign-in isn\u{2019}t allowed to read that here.");
}

#[test]
fn a_box_asking_for_itself_is_told_it_cant_open_itself() {
    let not_led = "direct parent permission required: discobox sbx_me is not currently led by the caller; run `discobox adopt sbx_me`";
    assert_eq!(calm_refusal_in(not_led.into(), Some("sbx_me")), OWN_BOX);
    assert!(calm_refusal_in(not_led.into(), Some("sbx_other")).contains("doesn\u{2019}t lead this task"));
    assert!(calm_refusal_in(not_led.into(), None).contains("doesn\u{2019}t lead this task"));
}
