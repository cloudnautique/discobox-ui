//! Whether the chosen pool can take a new box, and the repositories to offer.

use crate::app::Host;
use crate::model::Sandbox;
use crate::resources::{self, Pool};
use std::collections::HashSet;

pub struct Health {
    pub(crate) title: String,
    pub(crate) messages: Vec<String>,
    pub(crate) blocked: bool,
}

pub(super) fn health(pool: Option<&Pool>, failed: bool, at: f64) -> Health {
    let Some(pool) = pool else {
        return Health { title: "Resource availability is unverified".into(), messages: Vec::new(), blocked: false };
    };
    let (level, mut messages) = pool.health(at, failed, None);
    let title = match level {
        resources::Health::Unknown => "Resource availability is unverified".into(),
        resources::Health::Healthy => format!("{} data disk available", resources::bytes(pool.disk_free())),
        resources::Health::Stale => "Resource measurements are out of date".into(),
        resources::Health::Warning => "Pool resources need attention".into(),
        resources::Health::Blocked => "Pool cannot accept a new task".into(),
    };
    if matches!(level, resources::Health::Healthy | resources::Health::Unknown | resources::Health::Stale) {
        messages.clear();
    }
    Health { title, messages, blocked: level == resources::Health::Blocked }
}

pub fn repository_choice(box_: &Sandbox) -> Option<(&str, String)> {
    let source = box_.config.source.as_ref()?["url"].as_str()?.trim();
    if source.is_empty() || source.starts_with(['/', '~']) {
        return None;
    }
    if let Some((scheme, _)) = source.split_once("://") {
        let url = url::Url::parse(source).ok()?;
        if !matches!(scheme, "http" | "https" | "ssh" | "git")
            || url.host().is_none()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || (!url.username().is_empty() && scheme != "ssh")
        {
            return None;
        }
    } else if source.contains(':') && !source.starts_with("git@") {
        return None;
    }
    Some((source, box_.repository()?))
}

pub fn recent_repositories(host: &Host) -> Vec<(&str, String)> {
    let mut boxes: Vec<_> = host.boxes().iter().collect();
    boxes.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    let mut seen = HashSet::new();
    boxes.into_iter().filter_map(repository_choice).filter(|(source, _)| seen.insert(*source)).take(12).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::parse_server_date;
    use crate::resources::GIB;
    use serde_json::json;

    #[test]
    fn fresh_pool_reports_distinguish_healthy_and_low_resources() {
        let report = "2026-12-02T22:00:00Z";
        let at = parse_server_date(report).unwrap();
        let mut pool: Pool = serde_json::from_value(json!({
            "id": "local",
            "name": "Development",
            "resources": {
                "reportedAt": report,
                "storage": { "filesystem": { "totalBytes": 100.0 * GIB, "freeBytes": 55.0 * GIB } },
                "memory": { "availableBytes": 4.0 * GIB, "capacityBytes": 8.0 * GIB },
                "total": { "cpuVcpus": 2.0, "capacityVcpus": 8.0 },
            }
        }))
        .unwrap();
        let healthy = health(Some(&pool), false, at);
        assert_eq!(healthy.title, "55.0 GiB data disk available");
        assert!(!healthy.blocked);
        assert!(healthy.messages.is_empty());

        pool.resources["storage"]["filesystem"]["freeBytes"] = json!(GIB);
        pool.resources["memory"]["availableBytes"] = json!(GIB / 4.0);
        pool.resources["total"]["cpuVcpus"] = json!(7.5);
        let low = health(Some(&pool), false, at);
        assert_eq!(low.title, "Pool resources need attention");
        assert!(!low.blocked);
        assert_eq!(low.messages.len(), 3);
    }
}
