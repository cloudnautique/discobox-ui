//! A new box's repository on its way to the server.

use crate::api::Api;
use crate::app::BoxRef;
use crate::app::Msg;
use crate::client::{ClientError, Result};
use crate::cx::Cx;
use crate::model::Sandbox;
use std::collections::HashMap;

/// A new box's repository on its way to the server: `awaiting_source` until the pool has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceDelivery {
    Delivering,
    /// The server took it; the box is about to move on.
    Delivered,
    Failed(String),
}

/// What the workspace says while a box waits for its source (`ProvisionStatus`, awaiting_source).
pub const WAITING_FOR_SOURCE: &str = "waiting for source delivery";

/// What the server said when it made a box, as far as getting its repository to it goes: which
/// box, on which server and project, and whether the repository waits in the server's cache. It
/// travels with the box (not read back from the inventory, which an event may have filled in
/// sparsely), and it outlives a connection (cc3:F2, cx3:t16, t20).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub target: BoxRef,
    pub server: String,
    pub project: String,
    pub cache: bool,
}

impl Receipt {
    /// The receipt for `made`, answered on `host` by the server `server`.
    pub fn of(host: &str, server: &str, made: &Sandbox) -> Receipt {
        let cache = made.config.source.as_ref().and_then(|s| s["delivery"].as_str()) == Some("cache");
        Receipt {
            target: BoxRef::new(host, &made.id),
            server: server.to_owned(),
            project: made.project_id.clone(),
            cache,
        }
    }
}

/// Where a receipt stands.
#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    /// Asked of the server now.
    Started,
    /// That computer and project aren't connected right now: keep the receipt.
    Later,
    /// Nothing to deliver, or the computer now is not the server or project that made the box.
    Dropped { changed: bool },
}

/// A box created with a repository waits in `awaiting_source`; see it through to the server taking it.
pub fn deliver_source(cx: &mut Cx, deliveries: &mut HashMap<BoxRef, SourceDelivery>, r: &Receipt) -> Delivery {
    if !r.cache {
        return Delivery::Dropped { changed: false };
    }
    let Some(h) = cx.host(&r.target.host) else { return Delivery::Dropped { changed: true } };
    if h.server_key() != r.server {
        return Delivery::Dropped { changed: true };
    }
    if !h.connection().is_connected() {
        return Delivery::Later;
    }
    match h.project_id() {
        Some(p) if p == r.project => {}
        // Resolved to another project: this box is not in it.
        Some(_) => return Delivery::Dropped { changed: true },
        None => return Delivery::Later,
    }
    let (generation, client) = (h.generation(), h.transport().clone());
    let (api, box_id) = (Api::new(client, r.project.clone()), r.target.id.clone());
    deliveries.insert(r.target.clone(), SourceDelivery::Delivering);
    let target = r.target.clone();
    cx.spawn(move || {
        let result = api.deliver_source(&box_id).map_err(ClientError::from).map_err(|mut e| {
            e.message = format!(
                "task {} was created but source delivery failed; do not create again: {}",
                target.id, e.message
            );
            e
        });
        Msg::SourceDelivered { target, generation, result }
    });
    Delivery::Started
}

/// The answer to a delivery: true when the computer's inventory should be read again. The
/// server's answer is noted whichever connection brings it, or "Delivering" would never end.
pub fn delivered(
    cx: &Cx,
    deliveries: &mut HashMap<BoxRef, SourceDelivery>,
    target: BoxRef,
    result: Result<()>,
) -> bool {
    let connected = cx.host(&target.host).is_some_and(|h| h.connection().is_connected());
    match result {
        Ok(()) => {
            deliveries.insert(target, SourceDelivery::Delivered);
            connected
        }
        Err(e) => {
            deliveries.insert(target, SourceDelivery::Failed(e.message));
            false
        }
    }
}

/// A computer's boxes were read: what a delivery came to is dropped once its box is past waiting
/// for its source. After a failure the box got it some other way, and a later start must not say so.
pub fn forget_settled(deliveries: &mut HashMap<BoxRef, SourceDelivery>, host: &str, boxes: &[Sandbox]) {
    deliveries.retain(|target, delivery| {
        target.host != host
            || *delivery == SourceDelivery::Delivering
            || boxes.iter().find(|b| b.id == target.id).is_none_or(Sandbox::is_awaiting_source)
    });
}

/// Why a box that is not running yet is not: delivery trouble first, else what it waits on.
pub fn preparation_status(
    deliveries: &HashMap<BoxRef, SourceDelivery>,
    target: &BoxRef,
    b: &Sandbox,
) -> Option<String> {
    if let Some(SourceDelivery::Failed(message)) = deliveries.get(target)
        && b.is_awaiting_source()
    {
        return Some(message.clone());
    }
    b.preparation_status
        .clone()
        .filter(|p| !p.is_empty())
        .or_else(|| b.is_awaiting_source().then(|| WAITING_FOR_SOURCE.to_string()))
}
