//! The tab a manager or a worker is on, and what Files does to them.

use super::{ManagerTab, Shell, WorkerTab};
use crate::cx::{Cx, Effect, View};
use crate::features::shell::Page;

impl Shell {
    /// The selected box, when it is a manager.
    pub fn selected_manager<'a>(v: &View<'a>) -> Option<(&'a crate::app::Host, &'a crate::model::Sandbox)> {
        v.selected_box().filter(|(_, b)| crate::features::managers::is_manager(b))
    }

    /// The tab the selected manager shows. Files is the box's own Files pane. A manager opens on
    /// its chat when its agent's conversation can be read, else on its terminal.
    pub fn manager_tab(&self, v: &View) -> ManagerTab {
        match &self.manager_tab {
            Some((target, tab)) if v.selected == Some(target) && *tab != ManagerTab::Terminal => *tab,
            _ if v.files_visible => ManagerTab::Files,
            // Chosen: the terminal, not the chat it would open on.
            Some((target, _)) if v.selected == Some(target) => ManagerTab::Terminal,
            _ if Self::selected_manager(v).is_some_and(|(_, b)| crate::features::chat::readable(b)) => ManagerTab::Chat,
            _ => ManagerTab::Terminal,
        }
    }

    /// Shows one of the selected manager's tabs.
    pub fn set_manager_tab(&mut self, cx: &mut Cx, tab: ManagerTab) {
        let (target, files_visible) = {
            let v = cx.view();
            (v.selected.cloned().filter(|_| Self::selected_manager(&v).is_some()), v.files_visible)
        };
        let Some(target) = target else { return };
        if tab.is_page() {
            self.manager_tab = Some((target, tab));
            return;
        }
        self.manager_tab = (tab == ManagerTab::Terminal).then_some((target, tab));
        if (tab == ManagerTab::Files) != files_visible {
            cx.emit(Effect::ToggleFiles);
        }
    }

    /// The selected box is a worker: it has a manager and is not one itself.
    pub fn selected_worker(&self, v: &View) -> bool {
        v.selected_box().is_some_and(|(h, b)| crate::features::managers::owner_of_task(h, b).is_some())
    }

    /// The tab the selected worker shows; `None` for any other box. Activity is the page; a pane
    /// follows the Files pane being open.
    pub fn worker_tab(&self, v: &View) -> Option<WorkerTab> {
        if !self.selected_worker(v) {
            return None;
        }
        let explicit = self.worker_tab.as_ref().filter(|(t, _)| v.selected == Some(t)).map(|(_, t)| *t);
        Some(match explicit {
            Some(WorkerTab::Activity) | None => WorkerTab::Activity,
            _ if v.files_visible => WorkerTab::Files,
            _ => WorkerTab::Terminal,
        })
    }

    /// The selected worker is on its Activity page.
    pub fn worker_page(&self, v: &View) -> bool {
        self.worker_tab(v) == Some(WorkerTab::Activity)
    }

    /// Shows one of the selected worker's tabs.
    pub fn set_worker_tab(&mut self, cx: &mut Cx, tab: WorkerTab) {
        let (target, files_visible) = {
            let v = cx.view();
            (v.selected.cloned().filter(|_| self.selected_worker(&v)), v.files_visible)
        };
        let Some(target) = target else { return };
        self.worker_tab = Some((target, tab));
        if tab != WorkerTab::Activity && (tab == WorkerTab::Files) != files_visible {
            cx.emit(Effect::ToggleFiles);
        }
        if tab == WorkerTab::Terminal {
            cx.emit(Effect::FocusAgent);
        }
    }

    /// The leader's `f`: the selected box's Files tab, whichever tab it was on.
    pub fn show_files_tab(&mut self, cx: &mut Cx) {
        let (worker, manager, any, files_visible) = {
            let v = cx.view();
            (
                self.selected_worker(&v),
                Self::selected_manager(&v).is_some(),
                v.selected_box().is_some(),
                v.files_visible,
            )
        };
        if worker {
            self.set_worker_tab(cx, WorkerTab::Files);
        } else if manager {
            self.set_manager_tab(cx, ManagerTab::Files);
        } else if !files_visible && any {
            cx.emit(Effect::ToggleFiles);
        }
    }

    /// Files hides the terminal only when maximized. Otherwise the workspace is split and the
    /// terminal stays live.
    pub fn files_cover_terminal(&self, v: &View) -> bool {
        v.files_visible && self.files_max
    }

    /// The selected box's terminals are drawn: it is not on a page, and Files doesn't cover them.
    pub fn terminals_showing(&self, v: &View) -> bool {
        v.selected.is_some() && !self.worker_page(v) && !self.manager_tab(v).is_page() && !self.files_cover_terminal(v)
    }

    /// Brings the selected box's terminals on screen: the Terminal tab instead of a page, and the
    /// split instead of maximized Files. The keyboard stays where it is, for what asked for this.
    pub fn show_terminals(&mut self, cx: &mut Cx) {
        let (worker, page, files_visible, selected) = {
            let v = cx.view();
            let worker = v.selected.cloned().filter(|_| self.worker_page(&v));
            let page = worker.is_some() || self.manager_tab(&v).is_page();
            (worker, page, v.files_visible, v.selected.cloned())
        };
        self.files_max = false;
        if !page {
            return;
        }
        match worker {
            Some(target) => self.worker_tab = Some((target, WorkerTab::Terminal)),
            None => self.manager_tab = selected.map(|t| (t, ManagerTab::Terminal)),
        }
        if files_visible {
            cx.emit(Effect::ToggleFiles);
        }
    }

    /// *Maximize* / *Restore* on the Files split.
    pub fn toggle_files_max(&mut self, cx: &mut Cx) {
        let on = {
            let v = cx.view();
            v.files_visible
        };
        if on {
            self.files_max = !self.files_max;
            if !self.files_max {
                cx.emit(Effect::FocusAgent);
            }
        }
    }

    /// *Close*, or Esc outside the terminal: back to the terminal alone, with the keyboard in it.
    pub fn close_files(&mut self, cx: &mut Cx) {
        if cx.view().files_visible {
            cx.emit(Effect::ToggleFiles);
            self.files_max = false;
            cx.emit(Effect::FocusAgent);
        }
    }

    /// Setup's Harnesses icon, and the panel's Usage link: the page in place of any box.
    pub fn open_harnesses(&mut self, cx: &mut Cx, tab: super::HarnessTab) {
        self.page = Page::Harnesses(tab);
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
    }

    /// Home, shown instead of a box's workspace.
    pub fn open_home(&mut self, cx: &mut Cx) {
        self.page = Page::Home;
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
    }

    /// The Tasks page, shown instead of a box's workspace.
    pub fn open_taskboard(&mut self, cx: &mut Cx) {
        self.page = Page::Taskboard;
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
    }

    /// The Needs you page, shown instead of a box's workspace.
    pub fn open_needs_you(&mut self, cx: &mut Cx) {
        self.page = Page::NeedsYou;
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
    }

    /// The work inbox, shown instead of a box's workspace.
    pub fn open_work(&mut self, cx: &mut Cx) {
        self.page = Page::Work;
        cx.emit(Effect::Deselect);
        cx.emit(Effect::ClearBoxSelection);
    }
}
