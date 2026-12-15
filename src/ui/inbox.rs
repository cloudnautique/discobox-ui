//! The work inbox (`D/OrchestratorInboxView.swift`): leads grouped into state sections, each
//! row carrying the detail the Boxes view has — status light, status, computer, repository,
//! branch, task count — and the same context menu. Drawn by `psycho/boxes/inbox.tsx` from
//! `ui::psycho::work`.

use crate::app::State;
use crate::theme::Palette;
use rune::El;

pub fn list(s: &State, animate_lights: bool, p: &Palette) -> El {
    rune::memo(
        "inbox-rows",
        (
            s.inventory_view_revision(),
            &s.prefs.scope,
            &s.sidebar.search().text,
            s.sidebar.inbox_filter(),
            &s.sidebar.inbox_collapsed(),
            &s.selection.selected(),
            animate_lights,
            p.dark,
            // A hot-reloaded script shows without anything else changing.
            s.psycho.version(),
        ),
        || scripted(s, animate_lights, p),
    )
}

/// The inbox rows, drawn by `psycho/boxes/inbox.tsx`.
fn scripted(s: &State, animate_lights: bool, p: &Palette) -> El {
    s.psycho.render("inbox", &super::psycho::work::model(s, animate_lights), p)
}
