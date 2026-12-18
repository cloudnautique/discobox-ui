//! The one-time *Recognise existing managers* question (L9). Managers this desktop made are
//! recorded as they are made; those that were there before (or made elsewhere) are unrecorded,
//! and approval cards show them without a hue or a "worker of" line until the person says they
//! are theirs.

use super::{Managers, unrecorded};
use crate::cx::{Cx, Effect};
use crate::ledger::Purpose;

/// A manager the question lists.
pub struct Candidate {
    pub host: String,
    pub id: String,
    /// Its name and computer, as the box wrote them, without control or direction characters.
    pub name: String,
    pub computer: String,
    pub ticked: bool,
}

/// The last characters of a box id (ids differ at the end more often than at the start), to tell two managers apart.
fn short(id: &str) -> String {
    let id = crate::activity::clean_text(id, 64);
    let skip = id.chars().count().saturating_sub(6);
    id.chars().skip(skip).collect()
}

/// How many managers the question lists. The rest stay as they are: neutral on cards.
const LISTED: usize = 20;

impl Managers {
    /// The managers in scope on connected computers this desktop didn't make, when the question
    /// hasn't been answered yet, as the question lists them (at most `LISTED`).
    pub fn to_recognise(&self, v: &crate::cx::View) -> Vec<Candidate> {
        if v.prefs.managers_recognised_asked {
            return Vec::new();
        }
        let mut listed: Vec<Candidate> = v
            .scoped_hosts()
            .filter(|h| h.connection().is_connected())
            .flat_map(|h| {
                unrecorded(v.ledger, h).into_iter().map(move |m| Candidate {
                    host: h.id().to_owned(),
                    id: m.id.clone(),
                    name: crate::activity::clean_text(&crate::features::boxes::names::shown(&m.title()).name, 60),
                    computer: crate::activity::clean_text(h.name(), 40),
                    ticked: false,
                })
            })
            .map(|c| Candidate { ticked: self.ticked.contains(&(c.host.clone(), c.id.clone())), ..c })
            .take(LISTED)
            .collect();
        // A blank name, or one that two listed managers share, can't tell them apart: the box's
        // short id does (sec3:t9, t10).
        for c in &mut listed {
            if c.name.trim().is_empty() {
                c.name = format!("Unnamed manager ({})", short(&c.id));
            }
        }
        let names: Vec<String> = listed.iter().map(|c| c.name.clone()).collect();
        for (i, c) in listed.iter_mut().enumerate() {
            if names.iter().enumerate().any(|(j, n)| j != i && *n == c.name) {
                c.name = format!("{} ({})", c.name, short(&c.id));
            }
        }
        // Whatever a box wrote, no two rows read alike (name and computer together): a name that
        // spells another row's generated label is told apart by its full id, and last by a number
        // chosen against every row's current label, so what it makes can't be spelled by another
        // row either (cx4:t16, cx5:t11).
        let label = |c: &Candidate| format!("{} · {}", c.name, c.computer);
        let labels: Vec<String> = listed.iter().map(label).collect();
        for (i, c) in listed.iter_mut().enumerate() {
            if labels.iter().enumerate().any(|(j, l)| j != i && *l == labels[i]) {
                c.name = format!(
                    "{} [{}/{}]",
                    c.name,
                    crate::activity::clean_text(&c.host, 20),
                    crate::activity::clean_text(&c.id, 40)
                );
            }
        }
        for i in 0..listed.len() {
            let current: Vec<String> = listed.iter().map(label).collect();
            if !current.iter().enumerate().any(|(j, l)| j != i && *l == current[i]) {
                continue;
            }
            let base = listed[i].name.clone();
            let mut n = i + 1;
            loop {
                listed[i].name = format!("{base} #{n}");
                let mine = label(&listed[i]);
                if !current.iter().enumerate().any(|(j, l)| j != i && *l == mine) {
                    break;
                }
                n += 1;
            }
        }
        listed
    }

    /// How many managers there are to ask about, listed or not.
    pub fn unrecorded_in_scope(&self, v: &crate::cx::View) -> usize {
        if v.prefs.managers_recognised_asked {
            return 0;
        }
        v.scoped_hosts().filter(|h| h.connection().is_connected()).map(|h| unrecorded(v.ledger, h).len()).sum()
    }

    /// A tick on the question's list.
    pub fn toggle_recognise(&mut self, host: String, id: String) {
        if !self.ticked.remove(&(host.clone(), id.clone())) {
            self.ticked.insert((host, id));
        }
    }

    /// The answer. `ids` are the managers the question showed ticked: exactly those still listed
    /// and still ticked are recorded as the person's own, and nothing that appeared after the
    /// list was drawn (a box can tag itself `manager`). Either answer ends the question.
    pub fn recognise(&mut self, cx: &mut Cx, ids: Vec<(String, String)>) {
        let v = cx.view();
        let records: Vec<(String, String)> = self
            .to_recognise(&v)
            .into_iter()
            .filter(|c| c.ticked && ids.iter().any(|(h, i)| *h == c.host && *i == c.id))
            .filter_map(|c| v.host(&c.host).map(|h| (h.server_key(), c.id)))
            .collect();
        for (address, id) in records {
            cx.emit(Effect::LedgerRecord { address, id, purpose: Purpose::Manager });
        }
        self.ticked.clear();
        cx.patch_prefs(|p| p.managers_recognised_asked = true);
    }
}
