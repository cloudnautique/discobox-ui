//! Pins to the server's OpenAPI (`api/openapi/server.yaml`, copied from main). Each fixture is a
//! document the spec's schema allows, and each allowed-key list is the schema's `properties`, so a
//! field the spec doesn't have (the server refuses unknown ones: `additionalProperties: false`)
//! fails here.

use super::access::{binding_input, routes, secret_name, secret_payload};
use super::*;
use crate::client::{Operation, Request};
use crate::features::harness::{Login, login_of};
use serde_json::Value;
use serde_json::json;

const CREATE_SECRET_BODY: &[&str] = &[
    "$schema",
    "allowRaw",
    "format",
    "maxBindingTTLSeconds",
    "refreshCommand",
    "ttlSeconds",
    "routes",
    "valueExpiresAt",
    "name",
    "type",
    "value",
];
const SECRET_ROUTE_INPUT: &[&str] = &["blocked", "body", "graphql", "hosts", "mcp", "methods", "paths", "websocket"];
const SECRET_ROUTE_GRAPHQL: &[&str] = &["fields", "operations"];
const SANDBOX_BINDING_INPUT: &[&str] = &["delegate", "envVar", "raw", "routes", "secret", "ttlSeconds", "use"];
const CREATE_SANDBOX_BODY: &[&str] =
    &["$schema", "discoboxApi", "harnessName", "config", "origin", "poolId", "bindings"];
#[allow(dead_code)]
const CREATE_SECRET_BINDING_BODY: &[&str] = &[
    "$schema",
    "delegate",
    "envVar",
    "raw",
    "routes",
    "replaces",
    "secret",
    "target",
    "targetKind",
    "ttlSeconds",
    "use",
];

fn only(object: &Value, allowed: &[&str], what: &str) {
    for key in object.as_object().unwrap().keys() {
        assert!(allowed.contains(&key.as_str()), "{what} has `{key}`, which the spec doesn't");
    }
}

/// CreateSecretBody (required: name, type, value; type enum token|oauth; value is SecretValue,
/// whose `token` is "the credential itself (type=token)"; routes are SecretRouteInput, whose
/// `hosts` has minItems 1; maxBindingTTLSeconds 0 "lets bindings never lapse").
#[test]
fn create_secret_for_a_token_matches_create_secret_body() {
    let reach = Reach { write: vec!["acme/web".into()], ..Reach::default() };
    let mut body = secret_payload(&reach, &secret_name("acme/web"));
    body["value"] = json!({"token": "x"});
    only(&body, CREATE_SECRET_BODY, "CreateSecretBody");
    for required in ["name", "type", "value"] {
        assert!(body.get(required).is_some(), "{required} is required");
    }
    assert_eq!(body["type"], "token");
    assert_eq!(body["maxBindingTTLSeconds"], 0);
    assert!(body["name"].as_str().unwrap().len() <= 200);
    only(&body["value"], &["token"], "SecretValue");
    let routes = body["routes"].as_array().unwrap();
    assert_eq!(routes.len(), 3);
    for route in routes {
        only(route, SECRET_ROUTE_INPUT, "SecretRouteInput");
        assert!(!route["hosts"].as_array().unwrap().is_empty(), "hosts has minItems 1");
        if let Some(graphql) = route.get("graphql") {
            only(graphql, SECRET_ROUTE_GRAPHQL, "SecretRouteGraphQL");
            for op in graphql["operations"].as_array().unwrap() {
                assert!(["query", "mutation", "subscription"].contains(&op.as_str().unwrap()));
            }
        }
    }
    // Paths are whole-path patterns, `**` last: the repo's git and web paths, its REST API, GraphQL.
    assert_eq!(routes[0]["paths"], json!(["/acme/web.git/**", "/acme/web/**"]));
    assert_eq!(routes[1]["paths"], json!(["/repos/acme/web/**"]));
}

/// Read on what a manager watches, a push on its fork and its own config repo, a pull request
/// opened upstream: no more than the work needs.
#[test]
fn a_fork_gets_pushes_and_the_upstream_only_reads_and_opens_pull_requests() {
    let reach = Reach {
        read: vec!["acme/web".into(), "acme/api".into()],
        write: vec!["me/web".into(), "me/cfg".into()],
        pull_requests: vec!["acme/web".into()],
    };
    let routes = routes(&reach);
    let find = |host: &str, path: &str| -> Vec<&Value> {
        routes
            .iter()
            .filter(|r| r["hosts"][0] == host && r["paths"].as_array().is_some_and(|p| p.iter().any(|x| x == path)))
            .collect()
    };
    // Reading the upstream: no method but GET/HEAD on its pages and API, and `git fetch`.
    let up = find("api.github.com", "/repos/acme/api/**");
    assert_eq!(up.len(), 1);
    assert_eq!(up[0]["methods"], json!(["GET", "HEAD"]));
    assert_eq!(find("github.com", "/acme/api.git/git-upload-pack")[0]["methods"], json!(["POST"]));
    assert!(find("github.com", "/acme/api.git/git-receive-pack").is_empty(), "no push upstream");
    // Writing the fork and the config repo: any method.
    for repo in ["me/web", "me/cfg"] {
        let w = find("api.github.com", &format!("/repos/{repo}/**"));
        assert_eq!(w.len(), 1, "{repo}");
        assert!(w[0].get("methods").is_none(), "{repo} may be written");
        assert_eq!(find("github.com", &format!("/{repo}.git/**")).len(), 1);
    }
    // A pull request is opened upstream, and only that.
    assert_eq!(find("api.github.com", "/repos/acme/web/pulls")[0]["methods"], json!(["POST"]));
    assert!(find("api.github.com", "/repos/acme/api/pulls").is_empty());
    // One GraphQL route, queries only.
    let graphql: Vec<_> = routes.iter().filter(|r| r.get("graphql").is_some()).collect();
    assert_eq!(graphql.len(), 1);
}

#[test]
fn what_the_proposal_asks_of_github_follows_its_fork() {
    use crate::features::onboarding::Proposal;
    let forked = Proposal::parse(
        r#"{"name":"m","repo":"acme/web","watch":["acme/web","acme/api"],"fork":"me/web","self":"me/cfg"}"#,
    )
    .unwrap();
    let r = Reach::of(&forked);
    assert_eq!(r.read, ["acme/web", "acme/api"]);
    assert_eq!(r.write, ["me/web", "me/cfg"]);
    assert_eq!(r.pull_requests, ["acme/web", "acme/api"]);
    // No fork: the manager works on the repos themselves.
    let direct = Proposal::parse(r#"{"name":"m","repo":"acme/web","self":"me/cfg"}"#).unwrap();
    let r = Reach::of(&direct);
    assert!(r.read.is_empty(), "{:?}", r.read);
    assert_eq!(r.write, ["acme/web", "me/cfg"]);
    assert!(r.pull_requests.is_empty());
}

/// CreateSandboxBody.bindings, each a SandboxBindingInput (required: secret; envVar pattern
/// ^[A-Za-z_][A-Za-z0-9_]*$ and required with use; `delegate` lets the new discobox hand it on;
/// omitted ttlSeconds takes the secret's limit). Made in the transaction that creates the box.
#[test]
fn the_manager_create_binds_its_secret_as_a_sandbox_binding_input() {
    let binding = binding_input("github-acme-web");
    only(&binding, SANDBOX_BINDING_INPUT, "SandboxBindingInput");
    assert!(binding.get("secret").is_some());
    let env = binding["envVar"].as_str().unwrap();
    assert!(env.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_'));
    assert!(env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    assert_eq!((binding["use"].as_bool(), binding["delegate"].as_bool()), (Some(true), Some(true)));
    assert!(binding.get("ttlSeconds").is_none() && binding.get("raw").is_none());
    // On the wire it is `bindings` beside `config`, which is what the request builds.
    let mut request = Request::new(Operation::CreateBox).project("p");
    request.harness_id = Some("h".into());
    request.payload = Some(json!({"bindings": [binding]}));
    let call = crate::client::wire_for_test::create_box_body_for_test(&request);
    only(&call, CREATE_SANDBOX_BODY, "CreateSandboxBody");
    assert_eq!(call["bindings"][0]["secret"], "github-acme-web");
    assert!(call["config"].is_object(), "config is required");
}

/// ListSecretsBody / Secret / SecretOAuth (accessTokenExpiresAt is int64 unix milliseconds),
/// ListBoundSecretsBody / BoundSecret and ListSecretRejectionsBody / SecretRejection, each with
/// its required fields, read the way the harness details are assembled.
#[test]
fn spec_shaped_secrets_bindings_and_rejections_decide_the_sign_in() {
    let secrets = json!({"secrets": [{
        "id": "sec_1", "projectId": "default", "name": "claude-login", "type": "oauth",
        "maxBindingTTLSeconds": 0, "createdAt": "2026-12-01T10:00:00Z", "updatedAt": "2026-12-10T10:00:00Z",
        "routes": [{"hosts": ["api.anthropic.com"]}],
        "oauth": {"accessTokenExpiresAt": 1_800_003_600_000_i64, "refreshable": true,
                  "clientId": "c", "tokenUrl": "https://example.com/token", "scopes": ["user:inference"]}
    }]});
    let bound = json!({"boundSecrets": [{
        "secretId": "sec_1", "bindingId": "bnd_1", "from": "harnessConfig", "fromId": "harness_1",
        "use": true, "delegate": false, "routes": [[{"hosts": ["api.anthropic.com"]}]],
        "envName": "ignored", "envVar": "CLAUDE_CODE_OAUTH_TOKEN"
    }]});
    let rejections = json!({"secretRejections": [{
        "projectId": "default", "secretId": "sec_1", "host": "api.anthropic.com", "reason": "refresh-failed",
        "count": 3, "firstSeenAt": "2026-12-10T09:00:00Z", "lastSeenAt": "2026-12-10T10:00:00Z",
        "secretName": "claude-login", "secretType": "oauth", "harnessConfigId": "harness_1"
    }]});
    let details = |rej: &Value| {
        json!({
            "bindings": bound["boundSecrets"], "secrets": secrets["secrets"],
            "rejections": crate::client::wire_for_test::rejection_records(rej),
        })
    };
    let now = 1_800_000_000.0;
    assert_eq!(login_of(&details(&json!({"secretRejections": []})), now), Login::Saved);
    assert_eq!(login_of(&details(&rejections), now), Login::Refused);
    // The same secret, an hour later than its access token: refreshable, so unknown, not expired.
    assert_eq!(login_of(&details(&json!({"secretRejections": []})), now + 7200.0), Login::Unknown);
}
/// Only a secret sent to GitHub's own hosts can be bound as the manager's GitHub token.
#[test]
fn a_lookalike_secret_is_not_offered_as_github_access() {
    let secret = |name: &str, host: Option<&str>| {
        let routes = host.map(|h| json!([{"hosts": [h]}])).unwrap_or_else(|| json!([]));
        json!({"id": "s1", "name": name, "routes": routes})
    };
    assert!(is_github(&secret("anything", Some("api.github.com"))));
    assert!(is_github(&secret("github-acme-web", None)));
    assert!(!is_github(&secret("my-github-token", Some("evilgithub.com"))));
    assert!(!is_github(&secret("github-acme-web", Some("evil.example"))));
    assert!(!is_github(&secret("my-github-token", None)));
    assert!(!is_github(&secret("t", Some("github.com.evil.net"))));
}
