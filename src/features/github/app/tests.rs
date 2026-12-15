use super::listener::host_is_ours;
use super::*;

#[test]
fn the_suggested_name_is_discobox_and_a_random_suffix_and_the_manifest_points_at_github() {
    let (a, b) = (suggested_name(), suggested_name());
    for name in [&a, &b] {
        assert!(name.starts_with("discobox-") && name.len() == "discobox-".len() + 6, "{name}");
        assert_eq!(name_problem(name), None);
    }
    assert_ne!(a, b, "the suffix is random");
    assert_eq!(manifest("n", "http://127.0.0.1:1/cb", false, false)["url"], "https://github.com");
}

#[test]
fn an_app_name_github_would_refuse_is_said_so() {
    assert!(name_problem("  ").is_some());
    assert!(name_problem(&"a".repeat(35)).is_some());
    assert!(name_problem("bad_name!").is_some());
    assert_eq!(name_problem("my app-1"), None);
}

/// A stand-in for github.com and api.github.com on one loopback port: it answers by path and
/// records what it was sent.
pub(crate) struct Fake {
    pub endpoints: Endpoints,
    pub seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

pub(crate) async fn fake(routes: Vec<(&'static str, u16, String)>) -> Fake {
    let socket = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut conn, _)) = socket.accept().await else { return };
            let mut buf = vec![0u8; 8192];
            let n = conn.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            log.lock().unwrap().push(head.clone());
            let path = head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("/");
            let (status, body) = routes
                .iter()
                .find(|(p, _, _)| path.starts_with(p))
                .map_or((404, "{}".to_owned()), |(_, s, b)| (*s, b.clone()));
            let reply = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = conn.write_all(reply.as_bytes()).await;
        }
    });
    Fake { endpoints: Endpoints { web: base.clone(), api: base }, seen }
}

/// With a proxy configured, loopback is still reached directly, and other hosts go through it
/// unless `NO_PROXY` names them.
#[tokio::test]
async fn loopback_is_never_proxied_and_no_proxy_is_honoured() {
    let proxy = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://{}", proxy.local_addr().unwrap());
    let env = |no_proxy: &'static str| {
        let url = url.clone();
        move |name: &str| match name {
            "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" => Some(url.clone()),
            "NO_PROXY" => Some(no_proxy.to_owned()),
            _ => None,
        }
    };
    let seen = tokio::spawn(async move { proxy.accept().await.is_ok() });
    let fake = fake(vec![("/ok", 200, "{}".into())]).await;
    let direct = with_proxies(reqwest::Client::builder(), env("")).build().unwrap();
    assert_eq!(direct.get(format!("{}/ok", fake.endpoints.api)).send().await.unwrap().status(), 200);
    assert!(!seen.is_finished(), "the loopback request went through the proxy");
    // A named exception is honoured; anything else is sent to the proxy.
    let skip = with_proxies(reqwest::Client::builder(), env("203.0.113.7")).build().unwrap();
    let _ = skip.get("http://203.0.113.7:81/").timeout(Duration::from_millis(300)).send().await;
    assert!(!seen.is_finished(), "NO_PROXY was ignored");
    let via = with_proxies(reqwest::Client::builder(), env("")).build().unwrap();
    let _ = via.get("http://203.0.113.8:81/").timeout(Duration::from_millis(300)).send().await;
    assert!(seen.await.unwrap(), "other hosts should use the proxy");
}

/// A scheme's own proxy wins over `ALL_PROXY`, whatever order the variables were set in; the
/// catch-all serves what has none.
#[tokio::test]
async fn a_scheme_specific_proxy_beats_the_catch_all() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    async fn proxy() -> (String, tokio::task::JoinHandle<Option<String>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let first_line = tokio::spawn(async move {
            let (conn, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept()).await.ok()?.ok()?;
            let mut line = String::new();
            tokio::io::AsyncBufReadExt::read_line(&mut tokio::io::BufReader::new(conn), &mut line).await.ok()?;
            Some(line)
        });
        (url, first_line)
    }
    for (scheme_var, url) in [("HTTPS_PROXY", "https://example.test/"), ("HTTP_PROXY", "http://example.test/")] {
        let (specific, specific_saw) = proxy().await;
        let (catch_all, catch_all_saw) = proxy().await;
        let env = {
            let (specific, catch_all) = (specific.clone(), catch_all.clone());
            move |name: &str| match name {
                n if n == scheme_var => Some(specific.clone()),
                "ALL_PROXY" => Some(catch_all.clone()),
                _ => None,
            }
        };
        let http = with_proxies(reqwest::Client::builder(), env).build().unwrap();
        let _ = http.get(url).timeout(Duration::from_millis(500)).send().await;
        let line = specific_saw.await.unwrap().unwrap_or_default();
        assert!(line.contains("example.test"), "{scheme_var} should carry {url}: {line:?}");
        catch_all_saw.abort();
        assert!(catch_all_saw.await.is_err(), "ALL_PROXY took a request {scheme_var} should have");
    }
    // With only the catch-all set, it serves both.
    let (catch_all, saw) = proxy().await;
    let env = move |name: &str| (name == "ALL_PROXY").then(|| catch_all.clone());
    let http = with_proxies(reqwest::Client::builder(), env).build().unwrap();
    let _ = http.get("https://example.test/").timeout(Duration::from_millis(500)).send().await;
    assert!(saw.await.unwrap().unwrap_or_default().contains("example.test"));
}

/// A request that names another host (a rebound DNS name) gets nothing, not the page with the
/// state in it, and does not use up the one callback.
#[tokio::test]
async fn the_loopback_listener_answers_only_its_own_address() {
    let fake = fake(vec![]).await;
    let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
    let ask = |host: &'static str, path: String| {
        let port = listener.port;
        async move {
            let mut conn = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
            conn.write_all(request.as_bytes()).await.unwrap();
            let mut out = String::new();
            tokio::io::AsyncReadExt::read_to_string(&mut conn, &mut out).await.unwrap();
            out
        }
    };
    let rebound = ask("evil.example", "/start".into()).await;
    assert!(rebound.starts_with("HTTP/1.1 421"), "{rebound}");
    assert!(!rebound.contains(&listener.state), "the state is never shown to another host");
    let wrong_port = ask("127.0.0.1:1", "/start".into()).await;
    assert!(wrong_port.starts_with("HTTP/1.1 421"), "{wrong_port}");
    // Its own address still gets the page.
    let ours: &'static str = Box::leak(format!("127.0.0.1:{}", listener.port).into_boxed_str());
    // The page needs the key in the URL this app opened; without it nothing is served, and a
    // wrong attempt doesn't use the key up.
    let keyless = ask(ours, "/start".into()).await;
    assert!(keyless.starts_with("HTTP/1.1 403") && !keyless.contains(&listener.state), "{keyless}");
    let wrong = ask(ours, "/start?key=nope".into()).await;
    assert!(wrong.starts_with("HTTP/1.1 403"), "{wrong}");
    let page = ask(ours, format!("/start?key={}", listener.start_key)).await;
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("/settings/apps/new?state="), "{page}");
    let again = ask(ours, format!("/start?key={}", listener.start_key)).await;
    assert!(again.starts_with("HTTP/1.1 403"), "the key is used up by the first page: {again}");
    // A head that arrives in pieces is read whole before its Host is judged.
    let mut conn = tokio::net::TcpStream::connect(("127.0.0.1", listener.port)).await.unwrap();
    conn.write_all(b"GET /nowhere HTTP/1.1\r\n").await.unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    conn.write_all(format!("Host: {ours}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut out = String::new();
    tokio::io::AsyncReadExt::read_to_string(&mut conn, &mut out).await.unwrap();
    assert!(out.starts_with("HTTP/1.1 404"), "judged on its whole head, so not a 421: {out}");
    assert!(host_is_ours("GET / HTTP/1.1\r\nhost: 127.0.0.1:9\r\n\r\n", 9));
    assert!(!host_is_ours("GET / HTTP/1.1\r\n\r\n", 9), "no Host is not ours");
    assert!(!host_is_ours("GET / HTTP/1.1\r\nHost: 127.0.0.1:9\r\nHost: evil.example\r\n\r\n", 9));
}

/// The app asks for administration (creating repositories and forks) only when ticked, never for
/// workflows, and the words on the card name every permission the manifest holds.
#[test]
fn the_manifest_asks_for_administration_only_when_ticked_and_the_card_names_every_permission() {
    let plain = manifest("n", "http://127.0.0.1:1/callback", false, false);
    let perms = plain["default_permissions"].as_object().unwrap();
    assert!(!perms.contains_key("administration") && !perms.contains_key("workflows"), "{perms:?}");
    let wide = manifest("n", "http://127.0.0.1:1/callback", false, true);
    assert_eq!(wide["default_permissions"]["administration"], "write");
    assert!(wide["default_permissions"].get("workflows").is_none());
    for (admin, manifest) in [(false, &plain), (true, &wide)] {
        let words = permission_words(admin).replace(' ', "_").to_lowercase();
        for key in manifest["default_permissions"].as_object().unwrap().keys() {
            // `pull_requests` is said as "pull requests".
            assert!(
                words.contains(key.as_str()) || words.contains(&key.replace('_', "")),
                "{key} is not named: {words}"
            );
        }
    }
}

#[tokio::test]
async fn the_manifest_flow_ends_with_only_the_client_id() {
    let fake = fake(vec![(
        "/app-manifests/0123456789abcdef0123456789abcdef01234567/conversions",
        201,
        r#"{"id":1,"slug":"discobox-me","name":"discobox-me","client_id":"Iv23abc","client_secret":"S","pem":"P","webhook_secret":"W","html_url":"https://github.com/apps/discobox-me"}"#.into(),
    )])
    .await;
    let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
    let http = client().unwrap();
    // The first page posts the manifest, with this app's redirect.
    let start = http.get(listener.start_url()).send().await.unwrap();
    let page = start.text().await.unwrap();
    assert!(page.contains("/settings/apps/new?state="), "{page}");
    assert!(!page.contains("administration") && !page.contains("workflows"), "not asked for unless ticked");
    assert!(page.contains(&format!("127.0.0.1:{}/callback", listener.port)), "{page}");
    assert!(page.contains("pull_requests"));
    // A callback with the wrong state is refused and gives no code.
    let wrong =
        http.get(format!("http://127.0.0.1:{}/callback?code=bad&state=nope", listener.port)).send().await.unwrap();
    assert_eq!(wrong.status().as_u16(), 400);
    // A code that isn't the shape GitHub gives is refused and doesn't end the wait.
    for odd in ["..", "a%2fb", "0123456789abcdef012%2e", "a.b"] {
        let refused = http
            .get(format!("http://127.0.0.1:{}/callback?code={odd}&state={}", listener.port, listener.state))
            .send()
            .await
            .unwrap();
        assert_eq!(refused.status().as_u16(), 400, "{odd}");
    }
    // A connection that says nothing doesn't hold the callback up.
    let _silent = tokio::net::TcpStream::connect(("127.0.0.1", listener.port)).await.unwrap();
    let right = tokio::time::timeout(
        Duration::from_secs(2),
        http.get(format!(
            "http://127.0.0.1:{}/callback?code=0123456789abcdef0123456789abcdef01234567&state={}",
            listener.port, listener.state
        ))
        .send(),
    )
    .await
    .expect("the callback was held up by a silent connection")
    .unwrap();
    assert_eq!(right.status().as_u16(), 200);
    let code = listener.code.await.unwrap();
    assert_eq!(code, "0123456789abcdef0123456789abcdef01234567");
    // An app that isn't the one asked for is not used.
    let other = convert(&fake.endpoints, &code, "some-other-app").await.unwrap_err();
    assert!(other.contains("not “some-other-app”"), "{other}");
    let app = convert(&fake.endpoints, &code, "discobox-me").await.unwrap();
    assert_eq!(
        app,
        App {
            client_id: "Iv23abc".into(),
            slug: "discobox-me".into(),
            name: "discobox-me".into(),
            html_url: "https://github.com/apps/discobox-me".into()
        }
    );
    let rendered = format!("{app:?}");
    assert!(!rendered.contains('P') || !rendered.contains("pem"), "no key is held");
}

#[tokio::test]
async fn the_device_flow_names_a_disabled_app_and_returns_tokens() {
    let off = fake(vec![("/login/device/code", 200, r#"{"error":"device_flow_disabled"}"#.into())]).await;
    let e = device_code(&off.endpoints, "Iv23abc").await.unwrap_err().to_string();
    assert!(e.contains("Enable Device Flow"), "{e}");

    let on = fake(vec![
        ("/login/device/code", 200, r#"{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#.into()),
        ("/login/oauth/access_token", 200, r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y","refresh_token_expires_in":15897600,"token_type":"bearer"}"#.into()),
        ("/user/installations", 200, r#"{"total_count":2,"installations":[{"id":1,"account":{"login":"acme"}},{"id":2,"account":{"login":"you"}}]}"#.into()),
        ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
    ])
    .await;
    let code = device_code(&on.endpoints, "Iv23abc").await.unwrap();
    assert_eq!((code.user_code.as_str(), code.interval), ("WDJB-MJHT", 5));
    let Poll::Signed(tokens) = poll(&on.endpoints, "Iv23abc", &code.device_code).await.unwrap() else {
        panic!("signed");
    };
    assert_eq!(tokens.access.as_str(), "ghu_x");
    assert_eq!(tokens.refresh.as_ref().map(|r| r.as_str()), Some("ghr_y"));
    assert_eq!((tokens.expires_in, tokens.refresh_expires_in), (Some(28800), Some(15897600)));
    assert_eq!(user(&on.endpoints, "ghu_x").await.unwrap(), Login { login: "you".into(), kind: "User".into() });
    assert_eq!(installations(&on.endpoints, "ghu_x").await.unwrap(), vec!["acme", "you"]);
    let sent = on.seen.lock().unwrap().join("\n");
    assert!(
        sent.contains("client_id=Iv23abc")
            && sent.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"),
        "{sent}"
    );
    assert!(sent.to_lowercase().contains("authorization: bearer ghu_x"));
}

/// An App made for an org is created under the org's settings, not the person's.
#[test]
fn an_org_app_is_made_under_the_orgs_settings() {
    let e = Endpoints::default();
    let m = manifest("n", "http://127.0.0.1:1/cb", false, false);
    assert!(manifest_page(&e, &m, "s", "").contains("action=\"https://github.com/settings/apps/new?state=s\""));
    let page = manifest_page(&e, &m, "s", "acme");
    assert!(page.contains("action=\"https://github.com/organizations/acme/settings/apps/new?state=s\""), "{page}");
    assert_eq!(app_settings_url(&e, "acme", "x"), "https://github.com/organizations/acme/settings/apps/x");
    assert_eq!(app_settings_url(&e, "", "x"), "https://github.com/settings/apps/x");
    assert_eq!(owner_problem(""), None);
    assert_eq!(owner_problem("acme-1"), None);
    assert!(owner_problem("acme/evil").is_some() && owner_problem("a b").is_some());
    assert_eq!(m["public"], false, "private by default: only the owner can install it");
    assert_eq!(manifest("n", "http://127.0.0.1:1/cb", true, false)["public"], true, "the checkbox makes it public");
}

/// Cancelling or replacing a setup attempt (its receiver dropped) closes its loopback listener.
#[tokio::test]
async fn the_listener_closes_when_its_attempt_is_dropped() {
    let fake = fake(vec![]).await;
    let listener = listen(fake.endpoints.clone(), "n".into(), String::new(), false, false).await.unwrap();
    let port = listener.port;
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok(), "open while waiting");
    drop(listener);
    let mut closed = false;
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
            closed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(closed, "the listener outlived its attempt");
}

/// GitHub doesn’t document the device-code answer for an unknown client ID, so a 404 or the
/// error names that mean "no such app" are taken as deleted, and nothing else is.
#[tokio::test]
async fn an_app_deleted_on_github_is_told_from_a_temporary_failure() {
    for (status, body) in [
        (404, r#"{"message":"Not Found"}"#),
        (404, "{}"),
        (200, r#"{"error":"incorrect_client_credentials"}"#),
        (200, r#"{"error":"Not Found"}"#),
        (401, r#"{"error":"incorrect_client_credentials","error_description":"x"}"#),
    ] {
        let gone =
            fake(vec![("/login/device/code", status, body.into()), ("/login/oauth/access_token", status, body.into())])
                .await;
        assert_eq!(device_code(&gone.endpoints, "Iv23gone").await.unwrap_err(), Failure::Gone, "{status} {body}");
        assert_eq!(probe(&gone.endpoints, "Iv23gone").await, Err(Failure::Gone));
        assert_eq!(poll(&gone.endpoints, "Iv23gone", "dc").await, Err(Failure::Gone), "{status} {body}");
    }
    for (status, body) in [(500, "{}"), (403, r#"{"error":"access_denied"}"#), (200, r#"{"error":"slow_down"}"#)] {
        let temporary = fake(vec![("/login/device/code", status, body.into())]).await;
        let e = device_code(&temporary.endpoints, "Iv23abc").await.unwrap_err();
        assert!(matches!(e, Failure::Other(_)), "{status} {body}: {e:?}");
    }
    // An app whose Device Flow is off is found, and says so: it is not a refusal to retry blindly.
    let off = fake(vec![("/login/device/code", 200, r#"{"error":"device_flow_disabled"}"#.into())]).await;
    assert_eq!(probe(&off.endpoints, "Iv23abc").await, Err(Failure::DeviceFlowOff));
    // Nothing listening is a network error, not a deleted app.
    let nowhere = Endpoints { web: "http://127.0.0.1:1".into(), api: "http://127.0.0.1:1".into() };
    assert!(matches!(probe(&nowhere, "Iv23abc").await, Err(Failure::Other(_))));
}

#[test]
fn every_answer_the_poll_can_get_is_told_apart() {
    let p = |v: Value| classify_poll(200, v);
    assert_eq!(p(json!({"error":"authorization_pending"})), Ok(Poll::Pending));
    assert_eq!(p(json!({"error":"slow_down","interval":10})), Ok(Poll::SlowDown(10)));
    assert_eq!(p(json!({"error":"expired_token"})), Ok(Poll::Expired));
    assert_eq!(p(json!({"error":"access_denied"})), Ok(Poll::Denied));
    assert!(p(json!({"error":"device_flow_disabled"})).is_err());
    assert!(p(json!({})).is_err());
    let Ok(Poll::Signed(t)) = p(json!({"access_token":"a"})) else { panic!() };
    assert!(t.refresh.is_none(), "an app without expiring tokens has no refresh token");
    assert!(!format!("{t:?}").contains('a') || format!("{t:?}") == "Tokens(..)");
}

/// An App's answer carries a private key and secrets: only the fields this app reads are kept.
#[test]
fn an_answer_is_read_down_to_the_fields_this_app_needs() {
    let answer = br#"{"id":1,"client_id":"Iv1","slug":"s","name":"n","html_url":"u","pem":"-----BEGIN RSA PRIVATE KEY-----","client_secret":"cs","webhook_secret":"ws","owner":{"login":"x"}}"#;
    let kept = read_answer(answer);
    assert_eq!(kept["client_id"], "Iv1");
    assert_eq!(kept["slug"], "s");
    for secret in ["pem", "client_secret", "webhook_secret", "id", "owner"] {
        assert!(kept.get(secret).is_none(), "{secret} was kept");
    }
    assert_eq!(read_answer(b"[1,2]"), Value::Null);
    assert_eq!(read_answer(b"not json"), Value::Null);
}

#[test]
fn a_code_is_the_forty_hex_characters_github_sends_and_nothing_that_could_leave_the_path() {
    use super::listener::is_code;
    assert!(is_code("0123456789abcdef0123456789abcdef01234567"), "GitHub's real length");
    assert!(is_code("Ab_-9"));
    for bad in ["", "a/b", "a b", "..", "a?b=c", "a%2fb", &"a".repeat(101)] {
        assert!(!is_code(bad), "{bad:?}");
    }
}

#[tokio::test]
async fn the_start_key_is_in_a_private_page_and_never_in_what_the_browser_is_launched_with() {
    let fake = fake(vec![]).await;
    let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
    let launcher = listener.launcher().unwrap();
    let argument = launcher.path().to_string_lossy().into_owned();
    assert!(!argument.contains(&listener.start_key), "the argv would show the key: {argument}");
    let page = std::fs::read_to_string(launcher.path()).unwrap();
    assert!(page.contains(&listener.start_url()), "the page goes to /start");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(launcher.path()), 0o600);
        assert_eq!(mode(launcher.path().parent().unwrap()), 0o700);
    }
    let dir = launcher.path().parent().unwrap().to_owned();
    drop(launcher);
    assert!(!dir.exists(), "the page goes away with the attempt");
}

/// cx:t51: a login installed on more than one page of accounts gets all of them.
#[tokio::test]
async fn every_page_of_installations_is_read() {
    let page = |from: usize, n: usize| {
        let items: Vec<String> =
            (from..from + n).map(|i| format!(r#"{{"id":{i},"account":{{"login":"org{i}"}}}}"#)).collect();
        format!(r#"{{"total_count":130,"installations":[{}]}}"#, items.join(","))
    };
    let fake = fake(vec![
        ("/user/installations?per_page=100&page=2", 200, page(100, 30)),
        ("/user/installations?per_page=100&page=1", 200, page(0, 100)),
    ])
    .await;
    let all = installations(&fake.endpoints, "ghu_x").await.unwrap();
    assert_eq!(all.len(), 130);
    assert_eq!(all.last().map(String::as_str), Some("org129"));
}

/// sec:t26: many connections that say nothing, up to the bound, don't hold the callback up.
#[tokio::test]
async fn a_crowd_of_silent_connections_does_not_starve_the_callback() {
    let fake = fake(vec![]).await;
    let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
    let mut silent = Vec::new();
    for _ in 0..20 {
        silent.push(tokio::net::TcpStream::connect(("127.0.0.1", listener.port)).await.unwrap());
    }
    // The module's own client never sends loopback through a system proxy (a runner's may).
    let http = client().unwrap();
    // A bound only for a hang: the callback is answered as soon as it is read, not after a delay.
    let reply = tokio::time::timeout(
        Duration::from_secs(60),
        http.get(format!(
            "http://127.0.0.1:{}/callback?code=0123456789abcdef0123456789abcdef01234567&state={}",
            listener.port, listener.state
        ))
        .send(),
    )
    .await
    .expect("the callback waited behind silent connections")
    .unwrap();
    assert_eq!(reply.status().as_u16(), 200);
    drop(silent);
}
