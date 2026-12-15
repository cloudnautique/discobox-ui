//! Making boxes.

use super::{Api, ApiError, Result};
use crate::client::{Operation, Request};
use crate::model::Sandbox;
use serde_json::Value;
use std::collections::BTreeMap;

/// What a new box is made from. Everything is optional: the server's defaults fill the rest.
#[derive(Clone, Debug, Default)]
pub struct NewBox {
    pub harness: Option<String>,
    /// A name and tags for the box. Only the offline demo applies them at create: a connected
    /// computer makes the box under a handle and takes them in `set_meta` (`PATCH …/meta`), so a
    /// caller that needs them sends both and checks the box it gets back (cc:F13, cc:t43).
    pub name: Option<String>,
    pub tags: Option<BTreeMap<String, String>>,
    /// The repository to start from.
    pub repository: Option<String>,
    /// A public repository to start from when `repository` can't be read from here. Never sent
    /// to the server.
    pub repository_fallback: Option<String>,
    pub pool: Option<String>,
    pub prompt: Option<String>,
    /// The box may call the Discobox API (so it can lead other boxes).
    pub discobox_api: Option<bool>,
    /// What the create carries besides: the bindings made in the same transaction.
    pub payload: Option<Value>,
}

pub struct Boxes<'a> {
    api: &'a Api,
}

impl<'a> Boxes<'a> {
    pub(super) fn new(api: &'a Api) -> Boxes<'a> {
        Boxes { api }
    }

    /// Makes a box and returns it as the server described it.
    pub fn create(&self, new: NewBox) -> Result<Sandbox> {
        let mut request = Request::new(Operation::CreateBox).project(self.api.project());
        request.harness_id = new.harness;
        request.name = new.name;
        request.tags = new.tags;
        request.repository = new.repository;
        request.repository_fallback = new.repository_fallback;
        request.pool_id = new.pool;
        request.prompt = new.prompt;
        request.discobox_api = new.discobox_api;
        request.payload = new.payload;
        let body = self.api.client().perform(&request).map_err(ApiError::of)?;
        crate::client::decode::<Sandbox>(Operation::CreateBox, &body).map_err(|e| ApiError::unreadable(e.message))
    }
}
