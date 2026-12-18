//! The computers the app opens on, built from the CLI's configuration and Settings › Connections.

use crate::app::{Host, State};
use crate::client::{ApiClient, DemoClient};
use crate::net;
use crate::net::endpoint::Endpoint;
use crate::net::iroh::IrohOptions;
use crate::prefs::Prefs;
use std::sync::Arc;

/// The id of the box this app runs in, from `/etc/discobox/sandbox.json`, which only a box has.
pub fn own_box_id() -> Option<&'static str> {
    static OWN: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let text = std::fs::read_to_string("/etc/discobox/sandbox.json").ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        json["sandboxId"].as_str().filter(|id| !id.is_empty()).map(str::to_owned)
    })
    .as_deref()
}

/// What to call a computer whose only name is an address inside a box, such as
/// `api.discobox.internal`, which means nothing to a person.
pub const INTERNAL_NAME: &str = "This computer";

/// The box's own API address, the one name that means "the computer this app is running on".
/// Any other `.internal` host is some other machine and keeps its own name.
const OWN_API: &str = "api.discobox.internal";

/// `host` is the box's own API address.
fn is_internal(host: &str) -> bool {
    let host = host.trim().trim_end_matches('/');
    let host = host.split("://").last().unwrap_or(host);
    let host = host.split(['/', ':']).next().unwrap_or(host);
    host.eq_ignore_ascii_case(OWN_API)
}

/// A name for an address no one named: the host of a URL, a peer's short ID.
pub fn label(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Http(u) if is_internal(u) => INTERNAL_NAME.into(),
        Endpoint::Http(u) => u.split("://").nth(1).unwrap_or(u).trim_end_matches('/').to_string(),
        Endpoint::Iroh { peer, .. } => peer.short(),
        Endpoint::Named { name, .. } => name.clone(),
        e => e.address(),
    }
}

fn api_host(endpoint: Endpoint, address: Option<&str>, name: String, iroh: IrohOptions) -> Host {
    let name = if is_internal(&name) { INTERNAL_NAME.to_owned() } else { name };
    let local = endpoint.is_local();
    let config = format!("{}|{}|{}", endpoint.address(), iroh.relays.join(","), iroh.direct_only);
    let editor_server = crate::editor::Server::new(&endpoint, address, &iroh);
    Host::new(endpoint.key(), name, endpoint.address(), local, Arc::new(ApiClient::new(endpoint, iroh)))
        .configured(config, editor_server)
}

/// The computers the app opens on: the server the CLI would use (this computer by default),
/// the CLI's other registered servers, then the connections saved in Settings. Each address
/// appears once. Problems with any one of them are reported, not fatal.
pub fn configured(prefs: &Prefs) -> (Vec<Host>, Vec<String>) {
    let (chosen, servers) = sources();
    configured_from(prefs, chosen, servers)
}

type Chosen = Result<net::config::ChosenServer, String>;
type Listed = Result<net::config::Servers, String>;

/// The server the CLI would use and the ones it has registered.
#[cfg(not(test))]
fn sources() -> (Chosen, Listed) {
    (net::config::choose_server(crate::flag("server").as_deref()), net::config::Servers::load())
}

/// Under test the configuration is injected (`inject_for_test`): nothing here reads
/// `$DISCOBOX_SERVER`, `servers.json` or any file of the person's (sec3:t5).
#[cfg(test)]
fn sources() -> (Chosen, Listed) {
    INJECTED.with(|i| i.borrow().clone()).expect(
        "a test reached the real server configuration; call hosts::inject_for_test first (no real server in tests)",
    )
}

#[cfg(test)]
thread_local! {
    static INJECTED: std::cell::RefCell<Option<(Chosen, Listed)>> = const { std::cell::RefCell::new(None) };
}

/// Tests say which servers `configured` sees: none (the usual) or the ones they build.
#[cfg(test)]
pub(crate) fn inject_for_test(chosen: Chosen, servers: Listed) {
    INJECTED.with(|i| *i.borrow_mut() = Some((chosen, servers)));
}

/// No server is chosen and none is registered.
#[cfg(test)]
pub(crate) fn inject_no_servers_for_test() {
    inject_for_test(Err("no server in tests".into()), Ok(net::config::Servers::default()));
}

fn configured_from(prefs: &Prefs, chosen: Chosen, servers: Listed) -> (Vec<Host>, Vec<String>) {
    let mut hosts: Vec<Host> = Vec::new();
    let mut problems = Vec::new();
    let add = |hosts: &mut Vec<Host>, endpoint: Endpoint, address: Option<&str>, name: String, iroh: IrohOptions| {
        if !hosts.iter().any(|h| h.id() == endpoint.key()) {
            hosts.push(api_host(endpoint, address, name, iroh));
        }
    };
    match chosen {
        Ok(net::config::ChosenServer { endpoint, address, name }) => {
            let name = name.unwrap_or_else(|| if endpoint.is_local() { prefs.local_name() } else { label(&endpoint) });
            add(&mut hosts, endpoint, address.as_deref(), name, IrohOptions::default());
        }
        Err(e) => problems.push(format!("Couldn’t choose a server: {e}")),
    }
    match servers {
        Ok(servers) => {
            for s in servers.servers.into_iter().filter(|server| !server.is_dns_pin()) {
                match Endpoint::parse(&s.address) {
                    Ok(e) => add(&mut hosts, e, Some(&s.address), s.name, IrohOptions::default()),
                    Err(e) => problems.push(format!("{}: {e}", s.name)),
                }
            }
        }
        Err(e) => problems.push(e),
    }
    for c in &prefs.saved_connections {
        match Endpoint::parse(c.endpoint.trim()) {
            Ok(e) => add(
                &mut hosts,
                e,
                Some(&c.endpoint),
                c.name.clone(),
                IrohOptions { relays: c.relays(), direct_only: c.direct_only, identity: None },
            ),
            Err(e) => problems.push(format!("{}: {e}", c.name)),
        }
    }
    (hosts, problems)
}

pub fn demo() -> Host {
    Host::new("demo", "Demo computer", "demo://", true, Arc::new(DemoClient::new(true)))
}

/// The demo a `--demo` launch shows: with the Tasks page's managers and tasks too.
pub fn demo_with_tasks() -> Host {
    Host::new("demo", "Demo computer", "demo://", true, Arc::new(DemoClient::new(true).with_tasks()))
}

/// The demo at scale (`--demo --demo-boxes N`): the demo computer, and a second computer, *Lab*,
/// that lists `n` boxes. Every call to the demo computer waits `near` and every call to Lab waits
/// `far`, as a network would (a near computer ~5 ms, a far one ~50 ms), and each is recorded in
/// `log`. Lab says it is a computer, so the app polls it as it would a server; it
/// still answers from the in-process fixture and reaches nothing.
pub fn demo_at_scale(
    n: usize,
    (near, far): (std::time::Duration, std::time::Duration),
    log: &crate::client::timed::CallLog,
) -> Vec<Host> {
    use crate::client::timed::Timed;
    let studio = Timed::new(Arc::new(DemoClient::new(true).with_tasks()), "demo", near, log.clone());
    let lab = Timed::new(Arc::new(DemoClient::scale(n).posing_as_computer()), "lab", far, log.clone());
    vec![
        Host::new("demo", "Demo computer", "demo://", true, Arc::new(studio)),
        Host::new("lab", "Lab", "demo://lab", false, Arc::new(lab)),
    ]
}

/// The demo as a first run (`--demo --first-run`): no manager yet, so Home starts with the way in.
pub fn demo_first_run() -> Host {
    Host::new("demo", "Demo computer", "demo://", true, Arc::new(DemoClient::new(true).without_managers()))
}

/// The demo as a sign-in that leads nothing (`--demo --refused`): its harnesses, requests and
/// files are refused the way a real server refuses a box's own identity.
pub fn demo_refused() -> Host {
    Host::new("demo", "Demo computer", "demo://", true, Arc::new(DemoClient::new(false).refused()))
}

/// Settings › Connections changed: re-read the configuration and bring the hosts in line.
pub fn sync(s: &mut State, show_boxes_for: Option<&str>) {
    if s.is_demo() && !s.leave_fallback_demo() {
        return;
    }
    let (hosts, problems) = configured(&s.prefs);
    s.sync_hosts(hosts, show_boxes_for);
    if !problems.is_empty() {
        s.notice = Some((problems.join(" · "), true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_internal_address_is_never_a_computers_name() {
        let internal = Endpoint::parse("https://api.discobox.internal").unwrap();
        assert_eq!(label(&internal), "This computer");
        let host = api_host(internal, None, "api.discobox.internal".into(), IrohOptions::default());
        assert_eq!(host.name(), "This computer");
        let named = api_host(
            Endpoint::parse("https://api.discobox.internal").unwrap(),
            None,
            "Studio".into(),
            IrohOptions::default(),
        );
        assert_eq!(named.name(), "Studio", "a saved or CLI name wins");
        for other in ["https://db.corp.internal", "https://build.internal:8443/"] {
            let endpoint = Endpoint::parse(other).unwrap();
            let name = label(&endpoint);
            assert_ne!(name, "This computer", "{other} is another machine");
            assert!(name.contains(".internal"), "{name}");
            assert_ne!(api_host(endpoint, None, name.clone(), IrohOptions::default()).name(), "This computer");
        }
        let lab = Endpoint::parse("https://lab.example.com:8443/").unwrap();
        assert_eq!(label(&lab), "lab.example.com:8443");
    }
}
