//! Which boxes the sidebar has picked: clicks, ranges, select-all.

use super::Selection;
use crate::app::BoxRef;
use crate::cx::Cx;
use rune::Mods;

impl Selection {
    /// A click on a box row. `rows` are the boxes the sidebar lists, top to bottom (asked for only
    /// when a range is picked).
    pub fn click_row(&mut self, cx: &mut Cx, target: BoxRef, mods: Mods, rows: impl FnOnce() -> Vec<BoxRef>) {
        let add = mods.primary();
        let previous = self.selected.as_ref().filter(|id| id.host == target.host).cloned();
        if mods.shift
            && let Some(previous) = previous.as_ref()
        {
            let anchor = self.anchor.as_ref().filter(|id| id.host == target.host).unwrap_or(previous).clone();
            let rows: Vec<BoxRef> = rows().into_iter().filter(|id| id.host == target.host).collect();
            if let (Some(a), Some(b)) =
                (rows.iter().position(|id| *id == anchor), rows.iter().position(|id| id == &target))
            {
                self.anchor = Some(anchor);
                self.picks = rows[a.min(b)..=a.max(b)].to_vec();
                self.select(cx, target, true);
                return;
            }
        }
        if add {
            self.picks.retain(|id| id.host == target.host);
            if self.picks.is_empty()
                && let Some(previous) = previous
                && previous != target
            {
                self.picks.push(previous);
            }
            if let Some(i) = self.picks.iter().position(|id| id == &target) {
                self.picks.remove(i);
                if let Some(remaining) = self.picks.last().cloned() {
                    self.select(cx, remaining, false);
                    return;
                }
            } else {
                self.picks.push(target.clone());
            }
        } else {
            self.picks = vec![target.clone()];
        }
        self.anchor = Some(target.clone());
        self.select(cx, target, true);
    }

    pub fn context_click_row(&mut self, cx: &mut Cx, target: BoxRef) {
        if !self.picks.contains(&target) {
            self.picks = vec![target.clone()];
            self.anchor = Some(target.clone());
            if self.selected.as_ref() != Some(&target) {
                self.select(cx, target, false);
            }
        }
    }

    /// Pick exactly these boxes (Select All) and show the first, without attaching it.
    pub fn pick_all(&mut self, cx: &mut Cx, targets: Vec<BoxRef>) {
        self.picks = targets;
        if let Some(first) = self.picks.first().cloned() {
            self.anchor = Some(first.clone());
            self.select(cx, first, false);
        }
    }

    /// Pick these boxes without looking at any (a scene).
    pub fn set_picks(&mut self, targets: Vec<BoxRef>) {
        self.picks = targets;
    }
}
