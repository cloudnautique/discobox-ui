use super::*;
use crate::app::{Connection, Host};
use crate::model::Lifecycle;
use crate::prefs::Grouping;

pub enum SidebarRow<'a> {
    Section(&'static str),
    Group { name: String, kind: Grouping, count: usize, collapsed: bool },
    Box { host: &'a Host, b: &'a Sandbox, depth: usize, has_children: bool },
}

fn state_order(l: Lifecycle) -> u8 {
    match l {
        Lifecycle::Failed => 0,
        Lifecycle::Running => 1,
        Lifecycle::Starting | Lifecycle::Provisioning => 2,
        Lifecycle::Stopping => 3,
        Lifecycle::Paused => 4,
        Lifecycle::Stopped => 5,
        Lifecycle::Unknown => 6,
        Lifecycle::Archived => 7,
    }
}

/// Finder-style ordering: case-insensitive, with runs of digits compared by value.
pub fn natural_cmp(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    while let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (n, rest_a) = a.split_at(a.bytes().take_while(u8::is_ascii_digit).count());
            let (m, rest_b) = b.split_at(b.bytes().take_while(u8::is_ascii_digit).count());
            (a, b) = (rest_a, rest_b);
            n.trim_start_matches('0').len().cmp(&m.trim_start_matches('0').len()).then(n.cmp(m))
        } else {
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.is_empty().cmp(&b.is_empty()).reverse()
}

impl Sidebar {
    /// The boxes the sidebar shows, in its order: filtered, searched, then by name.
    pub fn visible_boxes<'a>(&self, v: &View<'a>) -> Vec<(&'a Host, &'a Sandbox)> {
        let mut cache = self.index.borrow_mut();
        let index = match cache.as_ref() {
            Some(index) if index.revision == v.hosts_revision => index,
            _ => {
                let mut entries = Vec::new();
                for (host, h) in v.hosts.iter().enumerate() {
                    let computer = h.name.to_lowercase();
                    for (sandbox, b) in h.boxes.iter().enumerate() {
                        let mut fields = b.search_fields();
                        fields.push(computer.clone());
                        entries.push(IndexedBox { target: BoxRef::new(&h.id, &b.id), host, sandbox, fields });
                    }
                }
                entries.sort_by(|a, b| {
                    natural_cmp(v.hosts[a.host].boxes[a.sandbox].title(), v.hosts[b.host].boxes[b.sandbox].title())
                });
                cache.insert(SearchIndex { revision: v.hosts_revision, entries })
            }
        };
        let query = self.search.text.to_lowercase();
        index
            .entries
            .iter()
            .filter_map(|entry| {
                // Positions are hints. Resolve by identity if the inventory moved.
                let h = v
                    .hosts
                    .get(entry.host)
                    .filter(|h| h.id == entry.target.host)
                    .or_else(|| v.host(&entry.target.host))?;
                let b = h
                    .boxes
                    .get(entry.sandbox)
                    .filter(|b| b.id == entry.target.id)
                    .or_else(|| h.find(&entry.target.id))?;
                (v.prefs.scope.as_ref().is_none_or(|id| *id == h.id)
                    && self.admits(b)
                    && query.split_whitespace().all(|term| entry.fields.iter().any(|field| field.contains(term))))
                .then_some((h, b))
            })
            .collect()
    }

    fn group_name(&self, v: &View, b: &Sandbox) -> String {
        match v.prefs.box_grouping {
            Grouping::Repository => b.repository().unwrap_or_else(|| "No repository".to_string()),
            Grouping::Harness => {
                b.harness_name().or_else(|| b.config.name.clone()).unwrap_or_else(|| "Unknown harness".to_string())
            }
            Grouping::State => b.lifecycle().title().to_string(),
            Grouping::Tag => {
                let key = v.prefs.box_grouping_tag_key.clone().unwrap_or_default();
                b.tag(&key)
                    .map(|v| if v.is_empty() { key.clone() } else { v.to_string() })
                    .unwrap_or_else(|| format!("No {key}"))
            }
            Grouping::Parent | Grouping::None => String::new(),
        }
    }

    /// The persisted key of a collapsed group: `<computer|all>\n<grouping>\n<tagKey>\n<group>`.
    pub fn group_key(&self, v: &View, group: &str) -> String {
        format!(
            "{}\n{}\n{}\n{}",
            v.prefs.scope.as_deref().unwrap_or("all"),
            v.prefs.box_grouping.key(),
            v.prefs.box_grouping_tag_key.as_deref().unwrap_or(""),
            group
        )
    }

    /// The sidebar's rows: the selected box pinned when the filters hide it, then groups (by
    /// the chosen grouping) of boxes, each with its depth.
    pub fn rows<'a>(&self, v: &View<'a>) -> Vec<SidebarRow<'a>> {
        let boxes = self.visible_boxes(v);
        let mut rows = Vec::new();
        if let Some((h, b)) = v.selected_box()
            && !boxes.iter().any(|(vh, vb)| vh.id == h.id && vb.id == b.id)
        {
            rows.push(SidebarRow::Section("Current box"));
            rows.push(SidebarRow::Box { host: h, b, depth: 0, has_children: false });
            if !boxes.is_empty() {
                rows.push(SidebarRow::Section("Boxes"));
            }
        }
        match v.prefs.box_grouping {
            Grouping::None => rows.extend(boxes.into_iter().map(|(host, b)| SidebarRow::Box {
                host,
                b,
                depth: 0,
                has_children: false,
            })),
            Grouping::Parent => {
                use std::collections::{HashMap, HashSet};
                let ids: HashSet<_> = boxes.iter().map(|(h, b)| (h.id.as_str(), b.id.as_str())).collect();
                let mut children: HashMap<_, Vec<_>> = HashMap::new();
                let mut pending = Vec::new();
                for (h, b) in boxes {
                    if let Some(parent) = b.parent_sandbox_id.as_deref().filter(|p| ids.contains(&(h.id.as_str(), *p)))
                    {
                        children.entry((h.id.as_str(), parent)).or_default().push((h, b));
                    } else {
                        pending.push((h, b, 0));
                    }
                }
                pending.reverse();
                while let Some((host, b, depth)) = pending.pop() {
                    let nested = children.get(&(host.id.as_str(), b.id.as_str()));
                    rows.push(SidebarRow::Box { host, b, depth, has_children: nested.is_some() });
                    if let Some(nested) = nested {
                        pending.extend(nested.iter().rev().map(|&(h, b)| (h, b, depth + 1)));
                    }
                }
            }
            grouping => {
                let mut groups: Vec<(String, Vec<(&Host, &Sandbox)>)> = Vec::new();
                for (h, b) in boxes {
                    let name = self.group_name(v, b);
                    match groups.iter_mut().find(|(g, _)| *g == name) {
                        Some((_, list)) => list.push((h, b)),
                        None => groups.push((name, vec![(h, b)])),
                    }
                }
                if grouping == Grouping::State {
                    groups.sort_by_key(|(_, l)| state_order(l[0].1.lifecycle()));
                } else {
                    // "No …" groups go last.
                    groups.sort_by(|a, b| {
                        a.0.starts_with("No ").cmp(&b.0.starts_with("No ")).then(natural_cmp(&a.0, &b.0))
                    });
                }
                for (name, list) in groups {
                    let collapsed = v.prefs.collapsed_computer_repository_groups.contains(&self.group_key(v, &name));
                    rows.push(SidebarRow::Group { name: name.clone(), kind: grouping, count: list.len(), collapsed });
                    if !collapsed {
                        rows.extend(list.into_iter().map(|(host, b)| SidebarRow::Box {
                            host,
                            b,
                            depth: 0,
                            has_children: false,
                        }));
                    }
                }
            }
        }
        rows
    }

    /// Every tag in scope, as `key` and `key=value` selectors, for the tag filter.
    pub fn tag_selectors(&self, v: &View) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for h in v.scoped_hosts() {
            for b in &h.boxes {
                if let Some(tags) = b.meta.as_ref().and_then(|m| m.tags.as_ref()) {
                    for (k, v) in tags {
                        out.push(k.clone());
                        if !v.is_empty() {
                            out.push(format!("{k}={v}"));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| natural_cmp(a, b));
        out.dedup();
        out
    }

    /// The tag keys in scope, for "Group by tag".
    pub fn tag_keys(&self, v: &View) -> Vec<String> {
        let mut keys: Vec<String> = self.tag_selectors(v).into_iter().filter(|s| !s.contains('=')).collect();
        keys.dedup();
        keys
    }

    /// The boxes in sidebar order, as the arrows and the previous/next commands walk them.
    pub fn box_order(&self, v: &View) -> Vec<BoxRef> {
        let mut ids: Vec<BoxRef> = self
            .rows(v)
            .iter()
            .filter_map(|r| match r {
                SidebarRow::Box { host, b, .. } => Some(BoxRef::new(&host.id, &b.id)),
                _ => None,
            })
            .collect();
        // The pinned box appears once.
        let mut seen = std::collections::HashSet::new();
        ids.retain(|r| seen.insert(r.clone()));
        ids
    }

    /// Boxes, running boxes and boxes needing attention, across the scope.
    pub fn counts(&self, v: &View) -> (usize, usize, usize) {
        let live: Vec<&Sandbox> = v.scoped_hosts().flat_map(|h| h.boxes.iter()).filter(|b| !b.is_archived()).collect();
        let running = live.iter().filter(|b| b.lifecycle() == Lifecycle::Running).count();
        let attention = live.iter().filter(|b| b.needs_attention()).count();
        (live.len(), running, attention)
    }

    /// Hosts in scope that need the recovery banner: recovering or needing action.
    pub fn troubled_hosts<'a>(&self, v: &View<'a>) -> Vec<&'a Host> {
        v.scoped_hosts()
            .filter(|h| matches!(h.connection, Connection::Recovering { .. } | Connection::NeedsAction(_)))
            .collect()
    }
}
