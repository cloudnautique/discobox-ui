//! The audit history: records, filters, and one record's recorded bodies.

use super::{AUDIT_LIMIT, RECORD_LIMIT, Scope};
use crate::client::{AuditPage, AuditRecord, Result};
use rune::TextEdit;
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Request,
    Response,
    Stream,
}

impl Part {
    pub fn id(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Response => "response",
            Self::Stream => "stream",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Request => "Request body",
            Self::Response => "Response body",
            Self::Stream => "Stream",
        }
    }

    pub fn export_title(self) -> &'static str {
        match self {
            Self::Request => "Request body…",
            Self::Response => "Response body…",
            Self::Stream => "Upgraded stream…",
        }
    }
}

pub struct Audit {
    pub(super) scope: Scope,
    pub(crate) records: Vec<AuditRecord>,
    pub(crate) query: TextEdit,
    pub(super) pending_query: String,
    pub(super) search: String,
    pub(super) search_at: Option<f64>,
    pub(crate) source: String,
    pub(crate) selected: Option<String>,
    pub(crate) follow: bool,
    pub(crate) loading: bool,
    pub(crate) last_read: Option<std::time::SystemTime>,
    pub(super) next_poll: f64,
    pub(super) before: BTreeMap<String, String>,
    pub(super) since: BTreeMap<String, String>,
    pub(super) after: BTreeMap<String, String>,
    pub(crate) missing: Vec<String>,
    pub(crate) limited: Vec<String>,
    pub(crate) retention_limited: bool,
    pub(crate) error: Option<String>,
    pub(crate) body: Option<BodyPreview>,
    pub(crate) export_status: Option<String>,
}

pub struct BodyPreview {
    pub(crate) id: String,
    pub(crate) part: Part,
    pub(crate) value: Option<Result<String>>,
}

impl Audit {
    fn matches(&self, record: &AuditRecord) -> bool {
        (self.source == "All" || record.source == self.source)
            && (self.search.is_empty()
                || record.summary.to_lowercase().contains(&self.search)
                || record.detail.to_lowercase().contains(&self.search))
    }

    pub fn filtered(&self) -> impl Iterator<Item = &AuditRecord> {
        self.records.iter().filter(|record| self.matches(record))
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        self.records.iter().enumerate().filter(|(_, r)| self.matches(r)).map(|(index, _)| index).collect()
    }

    pub fn record(&self) -> Option<&AuditRecord> {
        let selected = self.selected.as_ref()?;
        self.filtered().find(|record| &record.id == selected)
    }

    pub fn can_load_older(&self) -> bool {
        !self.loading && !self.before.is_empty() && !self.retention_limited
    }

    pub(super) fn merge(&mut self, page: AuditPage) {
        let mut merged: BTreeMap<_, _> = self.records.drain(..).map(|r| (r.id.clone(), r)).collect();
        for record in page.records {
            merged.insert(record.id.clone(), record);
        }
        self.records = merged.into_values().collect();
        self.records.sort_by(|a, b| b.order.total_cmp(&a.order).then(a.id.cmp(&b.id)));
        let mut bytes = 0;
        let retain = self
            .records
            .iter()
            .take(RECORD_LIMIT)
            .take_while(|r| {
                bytes += r.id.len() + r.detail.len() + r.summary.len() + 256;
                bytes <= AUDIT_LIMIT
            })
            .count();
        if retain < self.records.len() {
            self.retention_limited = true;
            self.records.truncate(retain);
        }
        for (source, before) in page.before {
            let entry = self.before.entry(source).or_insert_with(|| before.clone());
            if crate::activity::parse_server_date(&before) < crate::activity::parse_server_date(entry) {
                *entry = before;
            }
        }
        for (source, since) in page.since {
            let entry = self.since.entry(source).or_insert_with(|| since.clone());
            if crate::activity::parse_server_date(&since) > crate::activity::parse_server_date(entry) {
                *entry = since;
            }
        }
        let sequence = |id: &str| id.strip_prefix("http_").and_then(|n| n.parse::<u64>().ok());
        for (pool, after) in page.after {
            let entry = self.after.entry(pool).or_insert_with(|| after.clone());
            if sequence(&after) > sequence(entry) {
                *entry = after;
            }
        }
        self.missing = page.missing;
        self.limited = page.limited;
        self.reconcile_selection();
    }

    pub fn reconcile_selection(&mut self) {
        if self.record().is_none() {
            let first = self.filtered().next().map(|r| r.id.clone());
            self.selected = first;
            self.body = None;
        }
    }
}
