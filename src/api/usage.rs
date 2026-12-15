//! Recorded quota usage: the pages of records a pool has made, and the recording behind one.

use super::{Api, Result};
use crate::client::Operation;
use serde_json::{Value, json};

impl Api {
    /// A page of a pool's usage records for one host, after the cursor `after`, at most `limit`.
    pub fn usage_page<T: serde::de::DeserializeOwned>(
        &self,
        pool: &str,
        host: &str,
        after: &str,
        limit: usize,
    ) -> Result<T> {
        let mut request = self.request(Operation::Usage);
        request.pool_id = Some(pool.to_owned());
        request.payload = Some(json!({"host": host, "after": after, "limit": limit}));
        self.fetch(request)
    }

    /// The quota recording behind a usage record: the headers it carried, or the body it saved.
    pub fn quota_recording(
        &self,
        box_id: &str,
        provider: &str,
        pool: &str,
        record: &str,
        headers: bool,
    ) -> Result<Value> {
        let op = if headers { Operation::UsageHeaders } else { Operation::AuditBody };
        let mut request = self.request(op).sandbox(box_id).named(provider);
        request.kind = Some("quota".into());
        request.pool_id = Some(pool.to_owned());
        request.record_id = Some(record.to_owned());
        self.fetch(request)
    }
}
