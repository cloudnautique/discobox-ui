use crate::settings::Settings;
use crate::theme::Palette;
use crate::ui::{
    icons,
    widgets::{button, confirmation, spinner},
};
use rune::{El, ScrollSpec, col, el, row};

pub fn window(w: &Settings, cx: &mut rune::Cx<Settings>) -> El {
    let p = Palette::new(w.prefs.app_appearance.is_dark(cx.system_dark()));
    let mut root = col().key("harness-window").w_full().h_full().fill(p.surface);
    if w.harness_manager.current.is_some() {
        root = root.child(content(w, &p, (cx.window_size().1 - 165.0).max(220.0)));
    }
    crate::ui::widgets::with_popup(root, &w.popup, p.dark, |w: &mut Settings| &mut w.popup)
}

/// The window's frame: its title, subtitle and footer. The body is drawn by
/// `psycho/settings/harness.tsx`.
fn content(w: &Settings, p: &Palette, height: f32) -> El {
    let m = w.harness_manager.current.as_ref().unwrap();
    let blocked = m.busy || !w.harness_current();
    let mut footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            button(
                "harness-close",
                if m.confirm_discard {
                    "Cancel"
                } else if m.preview.is_some() {
                    "Back"
                } else {
                    "Done"
                },
                false,
                p,
            )
            .disabled(m.busy)
            .on_press(Settings::close_harness),
        )
        .child(el().grow(1.0));
    if m.busy {
        footer = footer.child(spinner(14.0, p));
    }
    let source = crate::ui::psycho::harness::source_name(m).unwrap_or("Selected task");
    let title = if m.confirm_discard {
        footer = footer.child(
            button(
                "confirm-harness-discard",
                "Discard changes",
                false,
                &Palette { text: p.danger, border: p.danger.alpha(0.6), ..*p },
            )
            .disabled(blocked)
            .on_press(|w: &mut Settings| w.commit_harness(true)),
        );
        "Discard unsaved changes?"
    } else if m.preview.is_some() {
        if m.can_discard() {
            footer = footer.child(
                button("harness-discard", "Discard unsaved changes…", false, p)
                    .disabled(blocked)
                    .on_press(|w: &mut Settings| w.harness_manager.current.as_mut().unwrap().confirm_discard = true),
            );
        }
        footer = footer.child(
            button("harness-check", "Check again", false, p).disabled(blocked).on_press(Settings::review_harness),
        );
        if m.can_save() {
            footer = footer.child(
                button(
                    "harness-save",
                    if m.changes()["state"] == "saved-handoff-pending" { "Retry task update" } else { "Save changes" },
                    true,
                    p,
                )
                .disabled(blocked || !m.reviewed)
                .on_press(|w: &mut Settings| w.commit_harness(false)),
            );
        }
        "Review changes"
    } else {
        footer = footer.child(
            button("reload-harness", "Refresh saved state", false, p)
                .disabled(blocked)
                .on_press(Settings::load_harness),
        );
        m.name.as_str()
    };
    let subtitle = if m.preview.is_some() {
        format!("Save changes from “{source}”")
    } else {
        "Login and configuration".into()
    };
    let body = match crate::ui::psycho::harness::model(w) {
        Some(model) => w.psycho.render_in::<Settings, _>("harnessBody", &model, p),
        None => el(),
    };
    confirmation(
        title,
        &icons::TERMINAL,
        Some(&subtitle),
        el().w_full().max_h(height).scroll(ScrollSpec::default()).child(body),
        footer,
        p,
    )
}
