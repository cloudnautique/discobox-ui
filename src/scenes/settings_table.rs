use super::*;
use crate::settings::Settings;

pub(super) const SETTINGS: Scenes<Settings> = &[
    ("appearance", |w| w.tab = settings::Tab::Appearance),
    ("appearance-dark", |w| {
        w.tab = settings::Tab::Appearance;
        w.prefs.app_appearance = theme::Appearance::Dark;
    }),
    ("notifications", |w| w.tab = settings::Tab::Notifications),
    ("connections", |w| {
        w.load(lab_snapshot(4.0));
        w.tab = settings::Tab::Connections;
    }),
    ("editor", |w| {
        w.load(lab_snapshot(4.0));
        w.tab = settings::Tab::Connections;
        w.edit(None);
        if let Some(e) = &mut w.editor {
            e.enrollment = true;
            e.advanced = true;
            e.peer_id = Some("d1-abcdefg-hijkmnp-qrstvwx-yz01234-56789ab-cdefghj-kmnpqrs-tvwxyz0".into());
        }
    }),
    ("diagnostics", |w| {
        w.load(lab_snapshot(4.0));
        w.tab = settings::Tab::Diagnostics;
    }),
    ("harnesses", |w| settings_catalog_scene(w, settings::Tab::Harnesses)),
    ("credentials", |w| settings_catalog_scene(w, settings::Tab::Credentials)),
    ("github-add-app", |w| github_scene(w, GithubScene::Add)),
    ("github-app-step-two", |w| github_scene(w, GithubScene::StepTwo)),
    ("github-app-unfinished", |w| github_scene(w, GithubScene::Unfinished)),
    ("github-rows", |w| github_scene(w, GithubScene::Rows)),
    ("github-choose-app", |w| github_scene(w, GithubScene::Choose)),
    ("github-existing-app", |w| github_scene(w, GithubScene::Existing)),
    ("github-existing-app-added", |w| github_scene(w, GithubScene::ExistingAdded)),
    ("credential-details", |w| credential_scene(w, credentials::Mode::Details, false)),
    ("credential-routes", |w| credential_scene(w, credentials::Mode::Details, true)),
    ("credential-rotate", |w| credential_scene(w, credentials::Mode::Rotate, false)),
    ("keybindings", |w| {
        w.tab = settings::Tab::Keybindings;
        w.shortcut_drafts[0].1 = rune::TextEdit::new("shift+q");
    }),
];

pub(super) const HARNESS: Scenes<Settings> = &[
    ("harness-management", |w| harness_management_scene(w, false)),
    ("harness-review", |w| harness_management_scene(w, true)),
];
