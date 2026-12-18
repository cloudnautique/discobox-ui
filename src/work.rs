//! The work inbox: boxes grouped by orchestrator, then by the issue or pull request they carry
//! (`C/OrchestratorWork.swift`). A root box is an orchestrator; `repo` + `issue` / `pr` tags
//! start a work item, and children without their own reference inherit their parent's.

use crate::activity::{Activity, ActivityState, Power};
use crate::model::{Indicator, Lifecycle, Sandbox};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// A box on a computer, with what the inbox reads about it (`ConnectedBox`).
#[derive(Clone, Debug)]
pub struct Item {
    pub host: Rc<str>,
    pub computer: Rc<str>,
    pub b: Sandbox,
    pub activity: Option<Activity>,
    pub power: Power,
}

impl Item {
    pub fn key(&self) -> (&str, &str) {
        (&self.host, &self.b.id)
    }

    pub fn title(&self) -> std::borrow::Cow<'_, str> {
        self.b.title()
    }

    pub fn indicator(&self) -> Indicator {
        let fallback;
        let activity = match &self.activity {
            Some(activity) => activity,
            None => {
                fallback = Activity::of(&self.b, 0, self.power.current, crate::activity::now());
                &fallback
            }
        };
        Indicator::of(&self.b, activity, self.power.current, &self.power)
    }
}

/// Sections in the order the inbox shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/work.ts"))]
#[serde(rename_all = "camelCase")]
pub enum WorkState {
    NeedsYou,
    Transitioning,
    Working,
    Ready,
    Running,
    Stopped,
    Unknown,
}

impl WorkState {
    pub const ALL: [WorkState; 7] = [
        WorkState::NeedsYou,
        WorkState::Transitioning,
        WorkState::Working,
        WorkState::Ready,
        WorkState::Running,
        WorkState::Stopped,
        WorkState::Unknown,
    ];

    pub fn title(self) -> &'static str {
        match self {
            WorkState::NeedsYou => "Needs you",
            WorkState::Transitioning => "Changing state",
            WorkState::Working => "Working",
            WorkState::Ready => "Ready",
            WorkState::Running => "Running",
            WorkState::Stopped => "Stopped",
            WorkState::Unknown => "Status unknown",
        }
    }
}

fn has_tag(b: &Sandbox, key: &str) -> bool {
    b.tag(key).is_some()
}

pub fn state_of(item: &Item) -> WorkState {
    state_for(&item.b, item.activity.as_ref(), &item.power)
}

pub(crate) fn state_for(b: &Sandbox, activity: Option<&Activity>, power: &Power) -> WorkState {
    if let Some(a) = activity
        && a.approvals > 0
        && a.state == ActivityState::Approval
    {
        return WorkState::NeedsYou;
    }
    if !power.current {
        return WorkState::Unknown;
    }
    if b.needs_attention()
        || activity.is_some_and(Activity::needs_you)
        || has_tag(b, "needs-input")
        || has_tag(b, "blocked")
    {
        return WorkState::NeedsYou;
    }
    if b.is_transitioning() || b.is_awaiting_source() {
        return WorkState::Transitioning;
    }
    if has_tag(b, "ready") {
        return WorkState::Ready;
    }
    if activity.is_some_and(Activity::is_working) {
        return WorkState::Working;
    }
    if power.running {
        return WorkState::Running;
    }
    if b.lifecycle() == Lifecycle::Stopped {
        return WorkState::Stopped;
    }
    WorkState::Unknown
}

pub fn status_label(item: &Item) -> String {
    let b = &item.b;
    if let Some(a) = &item.activity
        && a.approvals > 0
        && a.state == ActivityState::Approval
    {
        return a.label.clone();
    }
    if !item.power.current {
        return item.power.label.clone();
    }
    if let Some(a) = &item.activity
        && a.needs_you()
    {
        return a.label.clone();
    }
    let display = b.runtime.display_state.as_deref().unwrap_or(&b.runtime.state);
    if !b.is_archived() && matches!(display, "failed" | "error") {
        return b.status();
    }
    if b.is_running() && b.runtime.error_message.as_deref().is_some_and(|m| !m.trim().is_empty()) {
        return "Running with a warning".into();
    }
    if has_tag(b, "blocked") {
        return "Blocked".into();
    }
    if has_tag(b, "needs-input") {
        return "Needs input".into();
    }
    if !item.power.running {
        return item.power.label.clone();
    }
    if has_tag(b, "ready") {
        return "Ready".into();
    }
    if let Some(a) = &item.activity
        && a.state != ActivityState::Unavailable
    {
        return a.label.clone();
    }
    "Running · activity unknown".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorkId {
    pub root: (String, String),
    pub repository: String,
    pub issue: Option<u32>,
    pub pull: Option<u32>,
}

/// One issue or pull request under one orchestrator.
#[derive(Clone, Debug)]
pub struct Work {
    pub id: WorkId,
    pub orchestrator: Rc<Item>,
    pub boxes: Vec<Rc<Item>>,
    pub pull_requests: BTreeSet<u32>,
    pub state: WorkState,
}

impl Work {
    pub fn title(&self) -> String {
        match (self.id.issue, self.id.pull) {
            (Some(i), _) => format!("{} #{i}", self.id.repository),
            (None, Some(p)) => format!("{} PR #{p}", self.id.repository),
            _ => self.orchestrator.title().to_string(),
        }
    }

    /// `https://github.com/owner/repo/{issues,pull}/N`, only for a well-formed `owner/repo`.
    pub fn github_url(&self, number: u32, pull: bool) -> Option<String> {
        let repo = &self.id.repository;
        let mut parts = repo.split('/');
        let (owner, name) = (parts.next()?, parts.next()?);
        let owner_ok = !owner.is_empty() && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let name_ok = !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            && name != "."
            && name != "..";
        if parts.next().is_some() || !owner_ok || !name_ok {
            return None;
        }
        Some(format!("https://github.com/{repo}/{}/{number}", if pull { "pull" } else { "issues" }))
    }
}

/// Depth-first parent outline (`BoxParentOutline.visibleRows`): roots in input order, each
/// followed by its children. A parent counts only on the same computer and project; a cycle
/// loses one edge so every box stays reachable.
fn outline(items: &[Rc<Item>]) -> Vec<(&Rc<Item>, usize)> {
    let index: HashMap<(&str, &str), usize> = items.iter().enumerate().map(|(i, it)| (it.key(), i)).collect();
    let mut parent: Vec<Option<usize>> = items
        .iter()
        .map(|it| {
            let p = it.b.parent_sandbox_id.as_deref()?;
            let &pi = index.get(&(it.host.as_ref(), p))?;
            (items[pi].b.project_id == it.b.project_id && pi != index[&it.key()]).then_some(pi)
        })
        .collect();
    let mut checked = HashSet::new();
    for start in 0..items.len() {
        let mut path = HashSet::new();
        let mut next = Some(start);
        while let Some(i) = next {
            if checked.contains(&i) {
                break;
            }
            if !path.insert(i) {
                parent[i] = None;
                break;
            }
            next = parent[i];
        }
        checked.extend(path);
    }
    let mut children: HashMap<Option<usize>, Vec<usize>> = HashMap::new();
    for (i, p) in parent.iter().enumerate() {
        children.entry(*p).or_default().push(i);
    }
    let mut rows = Vec::with_capacity(items.len());
    let mut pending: Vec<(usize, usize)> =
        children.get(&None).map(|r| r.iter().rev().map(|&i| (i, 0)).collect()).unwrap_or_default();
    while let Some((i, depth)) = pending.pop() {
        rows.push((&items[i], depth));
        if let Some(c) = children.get(&Some(i)) {
            pending.extend(c.iter().rev().map(|&c| (c, depth + 1)));
        }
    }
    rows
}

pub fn groups(items: &[Rc<Item>]) -> Vec<Work> {
    let live: Vec<_> = items.iter().filter(|i| !i.b.is_archived()).cloned().collect();
    let rows = outline(&live);

    let mut order: Vec<WorkId> = Vec::new();
    let mut map: HashMap<WorkId, Work> = HashMap::new();
    let mut path: Vec<WorkId> = Vec::new();
    let mut root: Option<&Rc<Item>> = None;
    for (item, depth) in rows {
        if depth == 0 {
            root = Some(item);
        }
        let Some(r) = root else { continue };
        path.truncate(depth);
        let b = &item.b;
        let repository = b.tag("repo").unwrap_or("").to_string();
        let number = |k: &str| b.tag(k).and_then(|v| v.parse::<u32>().ok()).filter(|n| *n > 0);
        let (issue, pull) = (number("issue"), number("pr"));
        let root_key = (r.host.to_string(), r.b.id.clone());
        let has_reference = !repository.is_empty() && (issue.is_some() || pull.is_some());
        let id = if has_reference {
            WorkId { root: root_key, repository, issue, pull: if issue.is_none() { pull } else { None } }
        } else {
            path.last().cloned().unwrap_or(WorkId {
                root: root_key,
                repository: String::new(),
                issue: None,
                pull: None,
            })
        };
        path.push(id.clone());
        let work = map.entry(id.clone()).or_insert_with(|| {
            order.push(id.clone());
            Work {
                id: id.clone(),
                orchestrator: r.clone(),
                boxes: Vec::new(),
                pull_requests: BTreeSet::new(),
                state: WorkState::Unknown,
            }
        });
        if work.boxes.is_empty() {
            work.state = state_of(item);
        }
        work.boxes.push(item.clone());
        if has_reference && let Some(p) = pull {
            work.pull_requests.insert(p);
        }
        work.state = work.state.min(state_of(item));
    }
    let mut out: Vec<_> = order.into_iter().filter_map(|id| map.remove(&id)).map(|work| (work.title(), work)).collect();
    out.sort_by(|(a_title, a), (b_title, b)| {
        a.state
            .cmp(&b.state)
            .then_with(|| crate::app::natural_cmp(a_title, b_title))
            .then_with(|| a.id.root.cmp(&b.id.root))
    });
    out.into_iter().map(|(_, work)| work).collect()
}

/// A lead box and every work item under it (`OrchestratorFamily`).
#[derive(Clone, Debug)]
pub struct Family {
    pub lead: Rc<Item>,
    pub work: Vec<Work>,
}

impl Family {
    pub fn state(&self) -> WorkState {
        self.work[0].state
    }

    /// The box whose state put the family in its section: the lead, or a child that's working
    /// or needs you while the lead is idle.
    pub fn status_source(&self) -> &Item {
        let state = self.state();
        if state_of(&self.lead) == state {
            return &self.lead;
        }
        self.work[0].boxes.iter().find(|b| state_of(b) == state).unwrap_or(&self.lead)
    }

    /// Boxes other than the lead.
    pub fn task_count(&self) -> usize {
        self.work.iter().map(|w| w.boxes.len()).sum::<usize>().saturating_sub(1)
    }

    pub fn contains(&self, host: &str, id: &str) -> bool {
        self.work.iter().any(|w| w.boxes.iter().any(|b| b.host.as_ref() == host && b.b.id == id))
    }

    pub fn has_tasks(&self) -> bool {
        self.task_count() > 0 || self.work.iter().any(|w| w.id.issue.is_some() || !w.pull_requests.is_empty())
    }
}

pub fn families(items: &[Rc<Item>]) -> Vec<Family> {
    let mut order: Vec<(String, String)> = Vec::new();
    let mut by_root: HashMap<(String, String), Vec<Work>> = HashMap::new();
    for w in groups(items) {
        let k = w.id.root.clone();
        if !by_root.contains_key(&k) {
            order.push(k.clone());
        }
        by_root.entry(k).or_default().push(w);
    }
    let mut out: Vec<Family> = order
        .into_iter()
        .filter_map(|k| by_root.remove(&k))
        .map(|work| Family { lead: work[0].orchestrator.clone(), work })
        .collect();
    out.sort_by(|a, b| {
        a.state()
            .cmp(&b.state())
            .then_with(|| crate::app::natural_cmp(&a.lead.title(), &b.lead.title()))
            .then_with(|| a.lead.key().cmp(&b.lead.key()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sandbox(id: &str, parent: Option<&str>, tags: serde_json::Value, archived: bool) -> Sandbox {
        serde_json::from_value(json!({
            "id": id, "displayName": id, "projectId": "p", "parentSandboxId": parent,
            "runtime": {"state": if archived { "archived" } else { "ready" }},
            "meta": {"tags": tags},
        }))
        .unwrap()
    }

    fn item(host: &str, b: &Sandbox) -> Rc<Item> {
        Rc::new(Item {
            host: host.into(),
            computer: host.into(),
            b: b.clone(),
            activity: None,
            power: Power::of(b, true, 0.0),
        })
    }

    #[test]
    fn the_inbox_uses_factory_refs_and_real_parentage() {
        let t = json!({"repo": "sample/app", "issue": "12"});
        let mut delivery_tags = t.clone();
        delivery_tags["pr"] = json!("18");
        delivery_tags["ready"] = json!("");
        let boxes = [
            ("laptop", sandbox("triage", Some("lead"), t.clone(), false)),
            ("local", sandbox("verify", Some("delivery"), json!({"needs-input": ""}), false)),
            ("local", sandbox("lead", None, json!({}), false)),
            ("local", sandbox("delivery", Some("lead"), delivery_tags, false)),
            ("local", sandbox("review", None, json!({"repo": "sample/notes", "pr": "18", "ready": ""}), false)),
            ("local", sandbox("triage", Some("lead"), t.clone(), false)),
            ("local", sandbox("unsafe", None, json!({"repo": "../escape", "pr": "10"}), false)),
            ("local", sandbox("retired", Some("lead"), t, true)),
        ];
        let items: Vec<_> = boxes.iter().map(|(h, b)| item(h, b)).collect();
        let groups = groups(&items);
        let families = families(&items);

        let lead = &families[0];
        assert_eq!(lead.lead.b.id, "lead");
        assert_eq!(lead.task_count(), 3);
        assert!(lead.contains("local", "verify") && !lead.contains("laptop", "triage"));
        assert_eq!((lead.work.len(), lead.state()), (2, WorkState::NeedsYou));
        assert_eq!(lead.status_source().b.id, "verify");

        assert_eq!(groups.len(), 5);
        let work = &groups[0];
        assert_eq!((work.state, work.orchestrator.b.id.as_str()), (WorkState::NeedsYou, "lead"));
        let ids: HashSet<&str> = work.boxes.iter().map(|b| b.b.id.as_str()).collect();
        assert_eq!(ids, HashSet::from(["triage", "delivery", "verify"]));
        assert_eq!(work.title(), "sample/app #12");
        assert_eq!(work.pull_requests, BTreeSet::from([18]));
        assert_eq!(work.github_url(18, true).as_deref(), Some("https://github.com/sample/app/pull/18"));
        assert_eq!(groups.iter().find(|g| g.orchestrator.host.as_ref() == "laptop").unwrap().boxes.len(), 1);
        assert_eq!(groups.iter().find(|g| g.orchestrator.b.id == "review").unwrap().state, WorkState::Ready);
        assert_eq!(groups.iter().find(|g| g.orchestrator.b.id == "unsafe").unwrap().github_url(10, true), None);
    }

    #[test]
    fn the_inbox_distinguishes_power_activity_and_stale_reports() {
        let make = |display: &str, program: Option<&str>| -> Sandbox {
            let mut runtime = json!({"state": "ready", "displayState": display});
            if let Some(p) = program {
                runtime["agentStatus"] = json!({"sessions": [{"primary": true, "programStatus": {"state": p}}]});
            }
            serde_json::from_value(json!({"id": "box", "projectId": "p", "displayName": "Box", "runtime": runtime}))
                .unwrap()
        };
        let check = |b: &Sandbox, current: bool, approvals| {
            let it = Item {
                host: "local".into(),
                computer: "Local".into(),
                b: b.clone(),
                activity: Some(Activity::of(b, approvals, true, 0.0)),
                power: Power::of(b, current, 0.0),
            };
            (state_of(&it), status_label(&it))
        };
        assert_eq!(check(&make("running", Some("working")), true, 0).0, WorkState::Working);
        assert_eq!(check(&make("running", Some("idle")), true, 0), (WorkState::Running, "Idle".to_string()));
        assert_eq!(check(&make("running", Some("working")), false, 0).0, WorkState::Unknown);
        assert_eq!(check(&make("stopped", None), true, 0).0, WorkState::Stopped);
        assert_eq!(check(&make("restarting", None), true, 0).0, WorkState::Transitioning);
        assert_eq!(check(&make("failed", None), true, 0).0, WorkState::NeedsYou);
        assert_eq!(check(&make("stopped", None), true, 2), (WorkState::NeedsYou, "Needs approval".into()));
    }
}
