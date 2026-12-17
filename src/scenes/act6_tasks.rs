//! The tasks lane's `--snap` scenes (Act 6, SPEC §8): each one it adds, light and dark, goes here.

use super::*;

/// The Tasks page over the demo with its tasks (`hosts::demo_with_tasks`), the managers' wakes read.
pub(crate) fn tasks_scene(s: &mut State) {
    demo_scene(s);
    s.hosts.replace(vec![hosts::demo_with_tasks()]);
    connect_demo(s, 4);
    s.refresh_approvals();
    s.open_taskboard();
    hold(s, 0.0, 6);
    s.jobs.set_inline(false);
}

fn dark(s: &mut State) {
    s.prefs.app_appearance = theme::Appearance::Dark;
}

fn light(s: &mut State) {
    s.prefs.app_appearance = theme::Appearance::Light;
}

/// Archived, open, with one ticked: a search for it brings it into view.
fn archived(s: &mut State) {
    tasks_scene(s);
    if !s.boxes.archived_open() {
        s.toggle_archived();
    }
    s.pick_archived(app::BoxRef::new("demo", "demo-spike"));
    s.taskboard.search_mut().replace_text("spike");
}

fn no_match(s: &mut State) {
    tasks_scene(s);
    s.taskboard.search_mut().replace_text("nothing like it");
}

pub(super) const SCENES: Scenes<State> = &[
    ("tasks-page", |s| {
        tasks_scene(s);
        light(s);
    }),
    ("tasks-page-dark", |s| {
        tasks_scene(s);
        dark(s);
    }),
    ("tasks-page-archived", |s| {
        archived(s);
        light(s);
    }),
    ("tasks-page-archived-dark", |s| {
        archived(s);
        dark(s);
    }),
    ("tasks-page-no-match", |s| {
        no_match(s);
        light(s);
    }),
    ("tasks-page-no-match-dark", |s| {
        no_match(s);
        dark(s);
    }),
];
