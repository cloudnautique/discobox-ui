//! The box chooser (⌘K, UX-SPEC §2.4): find a box on any connected computer and open it.
//!
//! `Chooser` owns the open chooser's query, scope and highlight behind private fields. It reads
//! the computers through a `View`; opening the chosen box is an `Effect`.

use crate::app::{BoxRef, Host, natural_cmp};
use crate::cx::{Cx, Effect, View};
use crate::model::{Lifecycle, Sandbox};
use rune::TextEdit;

/// The open chooser.
struct Open {
    query: TextEdit,
    /// One computer's boxes, or every connected computer's.
    scope: Option<String>,
    highlight: Option<BoxRef>,
}

/// One row of the chooser, in its group.
pub struct ChooserRow<'a> {
    pub(crate) group: String,
    pub(crate) rank: u8,
    pub(crate) host: &'a Host,
    pub(crate) b: &'a Sandbox,
}

#[derive(Default)]
pub struct Chooser {
    open: Option<Open>,
}

/// discobox-ui's `BoxBrowser.switcherGroup`: needs attention, running, other states, stopped.
fn switcher_group(h: &Host, b: &Sandbox) -> (u8, String) {
    if !h.connection().is_connected() {
        return (2, "Status unknown".into());
    }
    if b.needs_attention() {
        return (0, "Needs attention".into());
    }
    if b.is_running() {
        return (1, "Running".into());
    }
    if b.lifecycle() == Lifecycle::Stopped {
        return (3, "Stopped".into());
    }
    (2, b.lifecycle().title().into())
}

fn ref_of(r: &ChooserRow) -> BoxRef {
    BoxRef { host: r.host.id().to_owned(), id: r.b.id.clone() }
}

impl Chooser {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn query(&self) -> Option<&TextEdit> {
        self.open.as_ref().map(|c| &c.query)
    }

    /// The search field being edited. Only asked for while the chooser is open.
    pub fn query_mut(&mut self) -> &mut TextEdit {
        &mut self.open.as_mut().expect("chooser open").query
    }

    pub fn scope(&self) -> Option<&str> {
        self.open.as_ref()?.scope.as_deref()
    }

    pub fn highlight(&self) -> Option<&BoxRef> {
        self.open.as_ref()?.highlight.as_ref()
    }

    pub fn set_scope(&mut self, scope: Option<String>) {
        if let Some(c) = &mut self.open {
            c.scope = scope;
        }
    }

    pub fn open(&mut self, v: &View) {
        self.open = Some(Open { query: TextEdit::default(), scope: None, highlight: v.selected.cloned() });
        self.sync(v);
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// The chooser's boxes: every connected computer's unarchived boxes (or one computer's),
    /// matching the query, ranked by group, then name, then computer.
    pub fn rows<'a>(&self, v: &View<'a>) -> Vec<ChooserRow<'a>> {
        let Some(c) = &self.open else { return Vec::new() };
        let query = c.query.text.clone();
        let mut rows: Vec<ChooserRow> = v
            .hosts
            .iter()
            .filter(|h| h.connection().is_connected() && c.scope.as_ref().is_none_or(|s| *s == h.id()))
            .flat_map(|h| h.boxes().iter().map(move |b| (h, b)))
            .filter(|(h, b)| {
                !b.is_archived() && {
                    let computer = h.name().to_lowercase();
                    query.split_whitespace().all(|t| computer.contains(&t.to_lowercase()) || b.matches_search(t))
                }
            })
            .map(|(h, b)| {
                let (rank, group) = switcher_group(h, b);
                ChooserRow { group, rank, host: h, b }
            })
            .collect();
        rows.sort_by(|x, y| {
            (x.rank, &x.group)
                .cmp(&(y.rank, &y.group))
                .then_with(|| natural_cmp(&x.b.display_name, &y.b.display_name))
                .then_with(|| natural_cmp(x.host.name(), y.host.name()))
        });
        rows
    }

    /// Keep the highlight on a row that is still shown; else the first.
    pub fn sync(&mut self, v: &View) {
        let ids: Vec<BoxRef> = self.rows(v).iter().map(ref_of).collect();
        if let Some(c) = &mut self.open
            && c.highlight.as_ref().is_none_or(|s| !ids.contains(s))
        {
            c.highlight = ids.first().cloned();
        }
    }

    pub fn move_by(&mut self, v: &View, delta: i32) {
        self.sync(v);
        let ids: Vec<BoxRef> = self.rows(v).iter().map(ref_of).collect();
        let Some(c) = &mut self.open else { return };
        if ids.is_empty() {
            return;
        }
        let at = c.highlight.as_ref().and_then(|s| ids.iter().position(|i| i == s)).unwrap_or(0) as i32;
        c.highlight = Some(ids[(at + delta).clamp(0, ids.len() as i32 - 1) as usize].clone());
    }

    /// ↵: open the highlighted box (the first, if the highlight hasn't caught up with typing).
    pub fn choose(&mut self, cx: &mut Cx) {
        let v = cx.view();
        let ids: Vec<BoxRef> = self.rows(&v).iter().map(ref_of).collect();
        let Some(c) = &mut self.open else { return };
        if c.highlight.as_ref().is_none_or(|s| !ids.contains(s)) {
            c.highlight = ids.first().cloned();
        }
        if let Some(target) = c.highlight.clone() {
            self.open = None;
            cx.emit(Effect::OpenChosen(target));
        }
    }

    pub fn pick(&mut self, cx: &mut Cx, target: BoxRef) {
        if let Some(c) = &mut self.open {
            c.highlight = Some(target);
        }
        self.choose(cx);
    }

    #[cfg(test)]
    pub(crate) fn clear_highlight(&mut self) {
        self.open.as_mut().unwrap().highlight = None;
    }

    #[cfg(test)]
    pub(crate) fn set_query(&mut self, text: &str) {
        self.open.as_mut().unwrap().query = TextEdit::new(text);
    }
}
