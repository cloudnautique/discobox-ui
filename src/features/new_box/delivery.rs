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
    Failed(String),
}

/// What the workspace says while a box waits for its source (`ProvisionStatus`, awaiting_source).
pub const WAITING_FOR_SOURCE: &str = "waiting for source delivery";

/// A box created with a repository waits in `awaiting_source`; see it through to the server taking it.
pub fn deliver_source(cx: &mut Cx, deliveries: &mut HashMap<BoxRef, SourceDelivery>, target: &BoxRef) {
    let Some(h) = cx.host(&target.host) else { return };
    let Some(b) = h.boxes().iter().find(|b| b.id == target.id) else { return };
    let source = b.config.source.as_ref();
    if source.and_then(|s| s["delivery"].as_str()) != Some("cache") {
        return;
    }
    let (generation, client) = (h.generation(), h.transport().clone());
    let (api, box_id) = (Api::new(client, b.project_id.clone()), b.id.clone());
    deliveries.insert(target.clone(), SourceDelivery::Delivering);
    let target = target.clone();
    cx.spawn(move || {
        let result = api.deliver_source(&box_id).map_err(ClientError::from).map_err(|mut e| {
            e.message =
                format!("box {} was created but source delivery failed; do not create again: {}", target.id, e.message);
            e
        });
        Msg::SourceDelivered { target, generation, result }
    });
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
            deliveries.remove(&target);
            connected
        }
        Err(e) => {
            deliveries.insert(target, SourceDelivery::Failed(e.message));
            false
        }
    }
}

/// Why a box that is not running yet is not: delivery trouble first, else what it waits on.
pub fn preparation_status(
    deliveries: &HashMap<BoxRef, SourceDelivery>,
    target: &BoxRef,
    b: &Sandbox,
) -> Option<String> {
    if let Some(SourceDelivery::Failed(message)) = deliveries.get(target) {
        return Some(message.clone());
    }
    b.preparation_status
        .clone()
        .filter(|p| !p.is_empty())
        .or_else(|| b.is_awaiting_source().then(|| WAITING_FOR_SOURCE.to_string()))
}
