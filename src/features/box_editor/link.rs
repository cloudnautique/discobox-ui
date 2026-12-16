//! Box links received from the OS: what they name, and where they lead.

use super::{EditorState, Update};
use crate::app::{BoxRef, Connection, Msg};
use crate::client::SharedClient;
use crate::cx::Cx;
use crate::editor;
use crate::model::{Sandbox, SandboxList};
use crate::net::{endpoint::Endpoint, peerid::PeerId};

#[derive(Clone)]
pub(super) struct Link {
    pub(super) box_id: String,
    pub(super) server: Option<Endpoint>,
}

pub(super) struct LinkRequest {
    pub(super) number: u64,
    pub(super) link: Link,
    pub(super) source: Option<BoxRef>,
    pub(super) reader: Option<String>,
    pub(super) reading: bool,
}

struct Candidate {
    pub(super) host: String,
    pub(super) address: String,
    pub(super) name: String,
    pub(super) generation: u64,
    pub(super) project: String,
    pub(super) client: SharedClient,
    pub(super) ids: Vec<String>,
}

pub struct Destination {
    pub(super) host: String,
    pub(super) generation: u64,
    pub(super) id: String,
    pub(super) found: Option<Box<Sandbox>>,
}

impl EditorState {
    pub fn receive_link(&mut self, cx: &mut Cx, raw: &str) {
        self.link = None;
        self.link_error = None;
        let Ok(link) = parse_link(raw) else {
            self.link_error = Some("This is not a supported Discobox task link.".into());
            return;
        };
        self.link_ticket += 1;
        self.link = Some(LinkRequest {
            number: self.link_ticket,
            link,
            source: cx.selected().cloned(),
            reader: cx.view().active_host().map(|h| h.id().to_owned()),
            reading: false,
        });
        self.tick_link(cx);
    }

    pub fn tick_link(&mut self, cx: &mut Cx) -> bool {
        let Some(pending) = self.link.as_ref().filter(|p| !p.reading) else { return false };
        let connected: Vec<_> = cx
            .hosts()
            .iter()
            .filter(|h| h.connection().is_connected() && h.loaded())
            .filter_map(|h| {
                Some(Candidate {
                    host: h.id().to_owned(),
                    address: h.address().to_owned(),
                    name: h.name().to_owned(),
                    generation: h.generation(),
                    project: h.project_id().map(str::to_owned)?,
                    client: h.transport().clone(),
                    ids: h.boxes().iter().filter(|b| b.status() != "Deleted").map(|b| b.id.clone()).collect(),
                })
            })
            .collect();
        let loading = cx
            .hosts()
            .iter()
            .any(|h| matches!(h.connection(), Connection::Connecting) || h.connection().is_connected() && !h.loaded());
        if loading && (connected.is_empty() || pending.link.server.is_some()) {
            return false;
        }
        let reader = pending.reader.as_ref().or_else(|| connected.first().map(|h| &h.host));
        if loading && pending.link.server.is_none() && !connected.iter().any(|h| Some(&h.host) == reader) {
            return false;
        }
        let chosen = reader.cloned();
        let number = pending.number;
        let link = pending.link.clone();
        let source = pending.source.clone();
        self.link.as_mut().unwrap().reading = true;
        cx.spawn(move || {
            let result = resolve_link(&link, chosen.as_deref(), connected);
            Msg::Editor(Box::new(Update::Link { number, source, result }))
        });
        true
    }

    /// A link was resolved. The box it names, for the window to show, unless the answer is stale.
    pub fn resolved(
        &mut self,
        cx: &Cx,
        number: u64,
        source: Option<BoxRef>,
        result: Result<Destination, String>,
    ) -> Option<Destination> {
        if self.link.as_ref().is_none_or(|p| p.number != number) {
            return None;
        }
        self.link = None;
        if source.is_some() && source != cx.selected().cloned() {
            return None;
        }
        match result {
            Err(e) => {
                self.link_error = Some(e);
                None
            }
            Ok(destination) => Some(destination),
        }
    }
}

impl Destination {
    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The box as the server listed it, for a computer whose inventory has not caught up.
    pub fn found(self) -> Option<Box<Sandbox>> {
        self.found
    }
}

/// Asks the OS to open `discobox://` links with this app.
pub fn register_links(cx: &mut Cx) {
    if cx.hosts().iter().any(crate::app::Host::is_demo) {
        cx.notice("Task link registration is available outside Demo.", false);
        return;
    }
    #[cfg(target_os = "linux")]
    cx.spawn(|| Msg::Editor(Box::new(Update::Registered(editor::register_linux()))));
    #[cfg(not(target_os = "linux"))]
    if let Some(handle) = editor::handle() {
        cx.spawn(move || {
            let result = crate::net::transport::runtime().block_on(async {
                for scheme in editor::SCHEMES {
                    handle.register_url_scheme(scheme).await.map_err(|e| e.to_string())?;
                }
                Ok(())
            });
            Msg::Editor(Box::new(Update::Registered(result)))
        });
    }
}

pub(super) fn parse_link(raw: &str) -> Result<Link, ()> {
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        return Err(());
    }
    let mut url = url::Url::parse(raw).map_err(|_| ())?;
    if !editor::SCHEMES.contains(&url.scheme())
        || url.fragment().is_some()
        || url.password().is_some()
        || !url.username().is_empty()
    {
        return Err(());
    }
    let path = url.path().strip_prefix('/').ok_or(())?;
    if path.is_empty() || path.len() > 256 || !path.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err(());
    }
    let box_id = path.to_string();
    let server = if url.host_str().is_none() {
        if url.scheme() != "discobox" || url.query().is_some() {
            return Err(());
        }
        None
    } else {
        url.set_path("");
        Some(Endpoint::parse(url.as_str()).map_err(|_| ())?)
    };
    Ok(Link { box_id, server })
}

pub(super) fn address_key(endpoint: Endpoint) -> String {
    match endpoint {
        Endpoint::Named { name, .. } => format!("https://{name}"),
        Endpoint::Http(raw) => url::Url::parse(&raw)
            .ok()
            .filter(|url| {
                url.password().is_none()
                    && url.username().is_empty()
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .map_or_else(String::new, |url| url.as_str().trim_end_matches('/').to_string()),
        other => other.key(),
    }
}

fn resolve_link(link: &Link, reader: Option<&str>, candidates: Vec<Candidate>) -> Result<Destination, String> {
    let matches: Vec<_> = if let Some(server) = &link.server {
        let key = address_key(server.clone());
        let mut matches: Vec<_> = candidates
            .iter()
            .filter(|host| {
                !key.is_empty()
                    && Endpoint::parse(&host.address).ok().is_some_and(|candidate| address_key(candidate) == key)
            })
            .collect();
        if matches.is_empty()
            && let Endpoint::Iroh { peer, .. } = server
        {
            matches = std::thread::scope(|scope| {
                let checks: Vec<_> = candidates
                    .iter()
                    .map(|h| {
                        (
                            h,
                            scope.spawn(move || {
                                crate::api::Server::new(h.client.clone())
                                    .peer_id()
                                    .and_then(|id| PeerId::parse(&id).ok())
                                    .is_some_and(|id| id.key() == peer.key())
                            }),
                        )
                    })
                    .collect();
                checks.into_iter().filter_map(|(host, check)| check.join().unwrap_or(false).then_some(host)).collect()
            });
        }
        matches
    } else {
        candidates.iter().filter(|h| Some(h.host.as_str()) == reader).collect()
    };
    let [host] = matches.as_slice() else {
        return Err(if matches.is_empty() {
            "This task link names a computer that is not connected. Add or connect to it in Settings → Connections, then open the link again."
        } else {
            "More than one connected computer matches this link. Disconnect the duplicate connection and try again."
        }.into());
    };
    let destination =
        |id: String, found| Destination { host: host.host.clone(), generation: host.generation, id, found };
    let prefix_error = || "This task ID prefix matches several tasks. Use the complete task link.".to_string();
    if let Some(id) = host.ids.iter().find(|id| *id == &link.box_id) {
        return Ok(destination(id.clone(), None));
    }
    let known: Vec<_> = host.ids.iter().filter(|id| id.starts_with(&link.box_id)).collect();
    match known.as_slice() {
        [id] => return Ok(destination((*id).clone(), None)),
        [] => {}
        _ => return Err(prefix_error()),
    }
    let unavailable = || {
        format!(
            "This task is not available in the current project on {}. It may have been purged, or its list could not be refreshed.",
            host.name
        )
    };
    let boxes: SandboxList =
        crate::api::Api::new(host.client.clone(), host.project.clone()).sandboxes().map_err(|_| unavailable())?;
    let mut boxes: Vec<_> =
        boxes.sandboxes.into_iter().filter(|b| b.status() != "Deleted" && b.id.starts_with(&link.box_id)).collect();
    if let Some(exact) = boxes.iter().position(|b| b.id == link.box_id) {
        let b = boxes.swap_remove(exact);
        return Ok(destination(b.id.clone(), Some(Box::new(b))));
    }
    if boxes.len() > 1 {
        return Err(prefix_error());
    }
    let b = boxes.pop().ok_or_else(unavailable)?;
    Ok(destination(b.id.clone(), Some(Box::new(b))))
}
