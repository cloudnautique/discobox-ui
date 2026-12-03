//! The computers the app opens on, built from the CLI's configuration and Settings › Connections.

use crate::app::{Host, State};
use crate::client::{ApiClient, DemoClient};
use crate::net;
use crate::net::endpoint::Endpoint;
use crate::net::iroh::IrohOptions;
use crate::prefs::Prefs;
use std::sync::Arc;

/// A name for an address no one named: the host of a URL, a peer's short ID.
pub fn label(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Http(u) => u.split("://").nth(1).unwrap_or(u).trim_end_matches('/').to_string(),
        Endpoint::Iroh { peer, .. } => peer.short(),
        Endpoint::Named { name, .. } => name.clone(),
        e => e.address(),
    }
}

fn api_host(endpoint: Endpoint, address: Option<&str>, name: String, iroh: IrohOptions) -> Host {
    let local = endpoint.is_local();
    let config = format!("{}|{}|{}", endpoint.address(), iroh.relays.join(","), iroh.direct_only);
    let editor_server = crate::editor::Server::new(&endpoint, address, &iroh);
    let mut h = Host::new(endpoint.key(), name, endpoint.address(), local, Arc::new(ApiClient::new(endpoint, iroh)));
    h.config = config;
    h.editor_server = Some(editor_server);
    h
}

/// The computers the app opens on: the server the CLI would use (this computer by default),
/// the CLI's other registered servers, then the connections saved in Settings. Each address
/// appears once. Problems with any one of them are reported, not fatal.
pub fn configured(prefs: &Prefs) -> (Vec<Host>, Vec<String>) {
    let mut hosts: Vec<Host> = Vec::new();
    let mut problems = Vec::new();
    let add = |hosts: &mut Vec<Host>, endpoint: Endpoint, address: Option<&str>, name: String, iroh: IrohOptions| {
        if !hosts.iter().any(|h| h.id == endpoint.key()) {
            hosts.push(api_host(endpoint, address, name, iroh));
        }
    };
    match net::config::choose_server(crate::flag("server").as_deref()) {
        Ok(net::config::ChosenServer { endpoint, address, name }) => {
            let name = name.unwrap_or_else(|| if endpoint.is_local() { prefs.local_name() } else { label(&endpoint) });
            add(&mut hosts, endpoint, address.as_deref(), name, IrohOptions::default());
        }
        Err(e) => problems.push(format!("Couldn’t choose a server: {e}")),
    }
    match net::config::Servers::load() {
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

/// Settings › Connections changed: re-read the configuration and bring the hosts in line.
pub fn sync(s: &mut State, show_boxes_for: Option<&str>) {
    if s.is_demo() {
        return;
    }
    let (hosts, problems) = configured(&s.prefs);
    s.sync_hosts(hosts, show_boxes_for);
    if !problems.is_empty() {
        s.notice = Some((problems.join(" · "), true));
    }
}
