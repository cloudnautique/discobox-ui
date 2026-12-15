//! The one-time *Recognise existing managers* question (L9). Managers this desktop made are
//! recorded as they are made; those that were there before (or made elsewhere) are unrecorded,
//! and approval cards show them without a hue or a "worker of" line until the person says they
//! are theirs.

use super::{Managers, unrecorded};
use crate::cx::{Cx, Effect};
use crate::ledger::Purpose;

impl Managers {
    /// How many managers in scope on connected computers this desktop didn't make, when the
    /// question hasn't been answered yet.
    pub fn to_recognise(&self, v: &crate::cx::View) -> usize {
        if v.prefs.managers_recognised_asked {
            return 0;
        }
        v.scoped_hosts().filter(|h| h.connection().is_connected()).map(|h| unrecorded(v.ledger, h).len()).sum()
    }

    /// The answer: `all` records every manager now in scope as the person's own; either way the
    /// question isn't asked again.
    pub fn recognise(&mut self, cx: &mut Cx, all: bool) {
        if all {
            let v = cx.view();
            let records: Vec<(String, String)> = v
                .scoped_hosts()
                .filter(|h| h.connection().is_connected())
                .flat_map(|h| unrecorded(v.ledger, h).into_iter().map(|m| (h.server_key(), m.id.clone())))
                .collect();
            for (address, id) in records {
                cx.emit(Effect::LedgerRecord { address, id, purpose: Purpose::Manager });
            }
        }
        cx.patch_prefs(|p| p.managers_recognised_asked = true);
    }
}
