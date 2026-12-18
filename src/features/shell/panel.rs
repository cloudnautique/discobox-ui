//! The floating panel: its sections, where it sits and the drag that moves it (§3).

use super::{Page, Shell};
use crate::cx::{Cx, Effect, View};
use crate::prefs::{InspectorSection, PanelCorner, PanelPosition};
use serde::Deserialize;

/// The panel's sections (§3). Workers and Activity are a manager's.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/panel.ts"))]
#[serde(rename_all = "camelCase")]
pub enum PanelTab {
    #[default]
    Overview,
    /// The box's facts and tags (what the separate Details view used to show).
    Details,
    Services,
}

/// The panel's session state: tucked by default and not persisted. Docked and its corner are
/// preferences (`panelDocked`, `panelCorner`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Panel {
    /// Floating and open over the terminal. A docked panel always shows.
    open: bool,
    /// The section it last opened at.
    tab: PanelTab,
    /// The room a floating panel has (the terminal's area), and its own size, as last laid out.
    area: [f32; 2],
    size: [f32; 2],
    /// Where a drag began: the panel's left and top, in points inside the area.
    grab: Option<[f32; 2]>,
}

impl Panel {
    /// Floating and open over the terminal.
    pub fn open(&self) -> bool {
        self.open
    }

    /// The section it last opened at.
    pub fn tab(&self) -> PanelTab {
        self.tab
    }

    /// How tall its sections may be in its area: 520, less where the area is short (over a task
    /// rail in a narrow window).
    pub fn sections_height(&self) -> u32 {
        if self.area[1] <= 0.0 {
            return SECTIONS_HEIGHT as u32;
        }
        (self.area[1] - 2.0 * PANEL_MARGIN - PANEL_CHROME).clamp(80.0, SECTIONS_HEIGHT) as u32
    }

    /// What the panel may move across: the area less its own size and a margin on each side.
    fn room(&self) -> Option<[f32; 2]> {
        let (a, z) = (self.area, self.size);
        (a[0] > 0.0 && z[0] > 0.0)
            .then(|| [(a[0] - z[0] - 2.0 * PANEL_MARGIN).max(0.0), (a[1] - z[1] - 2.0 * PANEL_MARGIN).max(0.0)])
    }
}

/// The gap a floating panel keeps from the window's edges, and how near an edge a drop snaps.
pub const PANEL_MARGIN: f32 = 8.0;
pub const PANEL_SNAP: f32 = 12.0;
/// The tallest its sections get, and what is around them: the grip, name, switcher, tabs and foot.
const SECTIONS_HEIGHT: f32 = 520.0;
const PANEL_CHROME: f32 = 215.0;

impl Shell {
    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    /// The room the panel has, as laid out (the terminal's area).
    pub fn set_panel_area(&mut self, area: [f32; 2]) {
        self.panel.area = area;
    }

    /// The panel's own size, as laid out.
    pub fn set_panel_size(&mut self, size: [f32; 2]) {
        self.panel.size = size;
    }

    /// Tucks a floating panel away.
    pub fn tuck(&mut self) {
        self.panel.open = false;
    }

    /// A workspace the panel can sit on: any open box but a manager, which has the pane beside its
    /// chat instead (`pane.rs`).
    pub fn panel_available(&self, v: &View) -> bool {
        v.selected_box().is_some() && Self::selected_manager(v).is_none()
    }

    /// The panel is on screen, floating over the terminal or docked beside it.
    pub fn panel_showing(&self, v: &View) -> bool {
        self.panel_available(v) && (self.panel.open || v.prefs.panel_docked)
    }

    /// The panel is showing its Details section: the header's *Details* button is lit.
    pub fn details_showing(&self, v: &View) -> bool {
        self.panel_showing(v) && self.panel.tab == PanelTab::Details
    }

    /// Where a pill, the chord or a panel control leaves the keyboard: with the agent, when the
    /// workspace is on its terminal, so typing goes there (and tucks a floating panel).
    fn panel_focus_terminal(&self, cx: &mut Cx) {
        let on_terminal = {
            let v = cx.view();
            !v.files_visible && !self.worker_page(&v)
        };
        if on_terminal {
            cx.emit(Effect::FocusAgent);
        }
    }

    /// The header's *Details*: the panel at its Details section, or tucked again.
    pub fn toggle_details(&mut self, cx: &mut Cx) {
        let (available, showing) = {
            let v = cx.view();
            (self.panel_available(&v), self.details_showing(&v))
        };
        if !available {
            return;
        }
        if showing {
            if cx.prefs().panel_docked {
                self.panel.tab = PanelTab::Overview;
            } else {
                self.panel.open = false;
            }
        } else {
            self.open_panel(cx, PanelTab::Details);
        }
    }

    /// Opens the panel at a section, from a pill. Docked, it stays docked and switches section.
    pub fn open_panel(&mut self, cx: &mut Cx, tab: PanelTab) {
        if !self.panel_available(&cx.view()) {
            return;
        }
        self.panel = Panel { open: true, tab, ..self.panel };
        let section = match tab {
            PanelTab::Services => Some(InspectorSection::Services),
            PanelTab::Details => Some(InspectorSection::Box),
            _ => None,
        };
        if let Some(section) = section.filter(|s| *s != cx.prefs().inspector_section) {
            cx.patch_prefs(|p| p.inspector_section = section);
        }
        self.panel_focus_terminal(cx);
    }

    /// *Toggle Inspector*: expands the panel as a column beside the terminal, at the services or
    /// details it last showed, or collapses that column (to the services rail, when it is kept).
    /// Nothing on a page that draws no panel: onboarding and signing in have a box selected too.
    pub fn toggle_inspector(&mut self, cx: &mut Cx) {
        let covered = matches!(self.page, Page::Harnesses(_) | Page::Onboarding(_) | Page::SignIn);
        if covered || !self.panel_available(&cx.view()) {
            return;
        }
        let expand = !cx.prefs().panel_docked;
        if expand {
            self.panel.tab = match cx.prefs().inspector_section {
                InspectorSection::Services => PanelTab::Services,
                InspectorSection::Box => PanelTab::Details,
            };
        }
        self.panel.open = false;
        cx.patch_prefs(|p| p.panel_docked = expand);
        self.panel_focus_terminal(cx);
    }

    /// The services rail stands where the docked panel would, while that is collapsed and the open
    /// box runs. It doesn't wait for the box's ports, so the terminal isn't resized when they come.
    pub fn rail_showing(&self, v: &View) -> bool {
        v.prefs.inspector_compact_rail
            && !v.prefs.panel_docked
            && self.panel_available(v)
            && v.selected_box().is_some_and(|(_, b)| b.has_running_runtime())
    }

    /// The toggle pill and the chord: opens the panel at its last section, or tucks it. Docked,
    /// it tucks and floats again.
    pub fn toggle_panel(&mut self, cx: &mut Cx) {
        if Self::selected_manager(&cx.view()).is_some() {
            self.toggle_pane_hidden();
            return;
        }
        if !self.panel_available(&cx.view()) {
            return;
        }
        if cx.prefs().panel_docked {
            cx.patch_prefs(|p| p.panel_docked = false);
            self.panel.open = false;
        } else {
            self.panel.open = !self.panel.open;
        }
        self.panel_focus_terminal(cx);
    }

    /// A key typed in the terminal: a floating panel tucks back into the pill bar. A docked one
    /// stays.
    pub fn tuck_panel(&mut self) -> bool {
        let open = self.panel.open;
        self.panel.open = false;
        open
    }

    /// Docks the panel beside the terminal, or floats it over it again (§3).
    pub fn dock_panel(&mut self, cx: &mut Cx, docked: bool) {
        if !self.panel_available(&cx.view()) || cx.prefs().panel_docked == docked {
            return;
        }
        cx.patch_prefs(|p| p.panel_docked = docked);
        self.panel.open = !docked;
        self.panel_focus_terminal(cx);
    }

    /// The floating panel's left and top inside its area: where it was dropped, or its corner.
    /// None until it and its area have been laid out once.
    pub fn panel_offset(&self, v: &View) -> Option<[f32; 2]> {
        let room = self.panel.room()?;
        let at = v.prefs.panel_position.unwrap_or_else(|| {
            let i = PanelCorner::ALL.iter().position(|c| *c == v.prefs.panel_corner).unwrap_or(1);
            PanelPosition { x: if i % 2 == 0 { 0.0 } else { 1.0 }, y: if i < 2 { 0.0 } else { 1.0 } }
        });
        Some([
            PANEL_MARGIN + at.x.clamp(0.0, 1.0) as f32 * room[0],
            PANEL_MARGIN + at.y.clamp(0.0, 1.0) as f32 * room[1],
        ])
    }

    /// Puts the panel's left and top at a point in its area, kept inside it; `snap` pulls it to
    /// an edge it is within `PANEL_SNAP` of. Not yet remembered: a drag saves once, on the drop.
    fn place_panel(&self, cx: &mut Cx, left: f32, top: f32, snap: bool) {
        let Some(room) = self.panel.room() else { return };
        let frac = |v: f32, room: f32| {
            let v = v - PANEL_MARGIN;
            if room <= 0.0 || v <= 0.0 || (snap && v < PANEL_SNAP) {
                0.0
            } else if v >= room || (snap && room - v < PANEL_SNAP) {
                1.0
            } else {
                f64::from(v / room)
            }
        };
        let at = PanelPosition { x: frac(left, room[0]), y: frac(top, room[1]) };
        if cx.prefs().panel_position != Some(at) {
            cx.patch_prefs_unsaved(|p| p.panel_position = Some(at));
        }
    }

    /// A drag of the panel's grip: it follows the pointer, and a drop snaps and is remembered.
    pub fn drag_panel(&mut self, cx: &mut Cx, phase: rune::Phase, dx: f32, dy: f32, cancelled: bool) {
        match phase {
            rune::Phase::Down => self.panel.grab = self.panel_offset(&cx.view()),
            rune::Phase::Move => {
                if let Some([x, y]) = self.panel.grab {
                    self.place_panel(cx, x + dx, y + dy, false);
                }
            }
            rune::Phase::Up => {
                if let Some([x, y]) = self.panel.grab.take() {
                    if cancelled {
                        self.place_panel(cx, x, y, false);
                    } else {
                        self.place_panel(cx, x + dx, y + dy, true);
                    }
                    cx.prefs_changed();
                }
            }
        }
    }

    /// The grip's arrow keys: the panel moves a step and is remembered.
    pub fn nudge_panel(&mut self, cx: &mut Cx, dx: f32, dy: f32) {
        if let Some([x, y]) = self.panel_offset(&cx.view()) {
            self.place_panel(cx, x + dx, y + dy, false);
            cx.prefs_changed();
        }
    }

    #[cfg(test)]
    pub fn set_panel_grab(&mut self, at: Option<[f32; 2]>) {
        self.panel.grab = at;
    }

    #[cfg(test)]
    pub fn set_panel_open(&mut self, open: bool) {
        self.panel.open = open;
    }

    #[cfg(test)]
    pub fn set_panel_tab(&mut self, tab: PanelTab) {
        self.panel.tab = tab;
    }
}
