//! A computer's pools: what runs in them, how their traffic leaves, and the few changes the demo
//! lets a person make there.

use super::{Api, Result};
use crate::client::Operation;
use serde_json::{Value, json};

impl Api {
    /// The pools and what each holds. `pool` narrows it to one; read as the caller's own type.
    pub fn pool_resources<T: serde::de::DeserializeOwned>(&self, pool: Option<&str>) -> Result<T> {
        self.fetch(self.pool_request(Operation::PoolResources, pool))
    }

    /// How one pool's traffic leaves the computer.
    pub fn pool_network<T: serde::de::DeserializeOwned>(&self, pool: &str) -> Result<T> {
        self.fetch(self.pool_request(Operation::PoolConfiguration, Some(pool)))
    }

    /// Changes one pool's proxy, if it is still `expected` (what the person was shown).
    pub fn set_pool_proxy<T: serde::de::DeserializeOwned>(
        &self,
        pool: &str,
        proxy: Value,
        expected: Value,
    ) -> Result<T> {
        let mut request = self.pool_request(Operation::UpdatePoolProxy, Some(pool));
        request.payload = Some(json!({"proxy": proxy, "expectedProxy": expected}));
        self.fetch(request)
    }

    /// Empties one pool's cache. The answer is the ids of the boxes that were stopped for it.
    pub fn clear_pool_cache(&self, pool: &str) -> Result<Vec<String>> {
        #[derive(serde::Deserialize)]
        struct Cleared {
            #[serde(rename = "stoppedSandboxIds")]
            stopped: Option<Vec<String>>,
        }
        let cleared: Cleared = self.fetch(self.pool_request(Operation::ClearPoolCache, Some(pool)))?;
        Ok(cleared.stopped.unwrap_or_default())
    }

    fn pool_request(&self, op: Operation, pool: Option<&str>) -> crate::client::Request {
        let mut request = self.request(op);
        request.pool_id = pool.map(str::to_owned);
        request
    }
}
