//! Which boxes the sidebar has picked: clicks, ranges, select-all.

use super::{BoxRef, State};
use rune::Mods;

impl State {
    pub fn click_box_row(&mut self, target: BoxRef, mods: Mods) {
        let add = mods.primary();
        let previous = self.selected.as_ref().filter(|id| id.host == target.host).cloned();
        if mods.shift
            && let Some(previous) = previous.as_ref()
        {
            let anchor = self.box_selection_anchor.as_ref().filter(|id| id.host == target.host).unwrap_or(previous);
            let rows: Vec<_> = self
                .sidebar_rows()
                .into_iter()
                .filter_map(|row| match row {
                    super::SidebarRow::Box { host, b, .. } if host.id == target.host => {
                        Some(BoxRef::new(&host.id, &b.id))
                    }
                    _ => None,
                })
                .collect();
            if let (Some(a), Some(b)) =
                (rows.iter().position(|id| id == anchor), rows.iter().position(|id| id == &target))
            {
                self.box_selection_anchor = Some(anchor.clone());
                self.box_selection = rows[a.min(b)..=a.max(b)].to_vec();
                self.select(target);
                return;
            }
        }
        if add {
            self.box_selection.retain(|id| id.host == target.host);
            if self.box_selection.is_empty()
                && let Some(previous) = previous
                && previous != target
            {
                self.box_selection.push(previous);
            }
            if let Some(i) = self.box_selection.iter().position(|id| id == &target) {
                self.box_selection.remove(i);
                if let Some(remaining) = self.box_selection.last().cloned() {
                    self.select_preview(remaining);
                    return;
                }
            } else {
                self.box_selection.push(target.clone());
            }
        } else {
            self.box_selection = vec![target.clone()];
        }
        self.box_selection_anchor = Some(target.clone());
        self.select(target);
    }

    pub fn context_click_box_row(&mut self, target: BoxRef) {
        if !self.box_selection.contains(&target) {
            self.box_selection = vec![target.clone()];
            self.box_selection_anchor = Some(target.clone());
            if self.selected.as_ref() != Some(&target) {
                self.select_preview(target);
            }
        }
    }

    pub fn visible_box_selection(&self) -> Vec<BoxRef> {
        let visible = self.visible_boxes();
        self.box_selection
            .iter()
            .filter(|id| visible.iter().any(|(h, b)| h.id == id.host && b.id == id.id))
            .cloned()
            .collect()
    }

    pub fn select_all_boxes(&mut self) {
        let host = self.active_host().map(|h| h.id.clone());
        let mut targets: Vec<_> = self
            .visible_boxes()
            .iter()
            .filter(|(h, _)| Some(&h.id) == host.as_ref())
            .map(|(h, b)| BoxRef::new(&h.id, &b.id))
            .collect();
        if targets.is_empty()
            && let Some((h, _)) = self.visible_boxes().first()
        {
            targets = self
                .visible_boxes()
                .iter()
                .filter(|(other, _)| other.id == h.id)
                .map(|(h, b)| BoxRef::new(&h.id, &b.id))
                .collect();
        }
        self.box_selection = targets;
        if let Some(first) = self.box_selection.first().cloned() {
            self.box_selection_anchor = Some(first.clone());
            self.select_preview(first);
        }
    }
}
