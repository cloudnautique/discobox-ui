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

/// How many managers the question lists. The rest stay as they are: neutral on cards.
const LISTED: usize = 20;

impl Managers {
    /// The managers in scope on connected computers this desktop didn't make, when the question
    /// hasn't been answered yet, as the question lists them (at most `LISTED`).
    pub fn to_recognise(&self, v: &crate::cx::View) -> Vec<Candidate> {
        if v.prefs.managers_recognised_asked {
            return Vec::new();
        }
        v.scoped_hosts()
            .filter(|h| h.connection().is_connected())
            .flat_map(|h| {
                unrecorded(v.ledger, h).into_iter().map(move |m| Candidate {
                    host: h.id().to_owned(),
                    id: m.id.clone(),
                    name: crate::activity::clean_text(m.title(), 60),
                    computer: crate::activity::clean_text(h.name(), 40),
                    ticked: true,
                })
            })
            .map(|c| Candidate { ticked: !self.unticked.contains(&(c.host.clone(), c.id.clone())), ..c })
            .take(LISTED)
            .collect()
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
        if !self.unticked.remove(&(host.clone(), id.clone())) {
            self.unticked.insert((host, id));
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
        self.unticked.clear();
        cx.patch_prefs(|p| p.managers_recognised_asked = true);
    }
}
