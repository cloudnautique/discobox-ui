use super::*;

#[test]
fn files_switch_to_the_selected_boxes_workdir_after_details_arrive() {
    let mut s = demo();
    let second = r("demo-api");
    s.box_action(&second, "start", None);
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    assert!(s.find_box(&second).unwrap().is_running());
    s.toggle_files();
    s.tick(0.0);
    assert!(s.files.loaded);
    assert_eq!(s.files.directory(), "/workspace/discobox");

    s.load_files("/workspace/discobox/src".into());
    let stale_listing = s.jobs.drain().into_iter().find(|msg| matches!(msg, Msg::Files { .. })).unwrap();

    s.select(second);
    s.tick(1.0);
    assert!(!s.details.current().unwrap().loaded());
    assert!(s.files.loading);
    assert!(s.files.entries.is_empty());
    assert!(s.files.error.is_none());
    let waiting_for_workdir = s.files.directory().is_empty();

    s.tick(1.0);
    s.tick(1.0);
    assert!(s.files.loaded, "new box's listing failed: {:?}", s.files.error);
    assert_eq!(s.files.directory(), "/workspace/pagination");
    assert!(waiting_for_workdir, "the pane should wait for the new box's workdir");

    // Match the old listing's sequence so the box identity must reject it.
    s.load_files(s.files.directory().clone());
    s.tick(1.0);
    s.apply(stale_listing, 1.0);
    assert_eq!(s.files.directory(), "/workspace/pagination");
    assert!(!s.files.entries.is_empty());
    assert!(s.files.entries.iter().all(|entry| entry.path.starts_with("/workspace/pagination/")));

    s.select(r("demo-ui"));
    for _ in 0..3 {
        s.tick(2.0);
    }
    assert!(s.files.loaded);
    assert_eq!(s.files.directory(), "/workspace/discobox");
}

#[test]
fn files_open_workspace_when_exec_details_have_no_primary_workdir_or_fail() {
    let shell = Exec { workdir: Some("/workspace/discobox".into()), ..Exec::default() };
    let relative = Exec { primary: true, workdir: Some("src".into()), ..Exec::default() };
    for (case, result) in [
        ("no primary exec", Ok(ExecList { execs: vec![shell], observed_at: None })),
        ("relative primary workdir", Ok(ExecList { execs: vec![relative], observed_at: None })),
        ("failed exec listing", Err(ClientError::new("Execs unavailable"))),
    ] {
        let mut s = demo();
        let target = r("demo-ui");
        s.select(target.clone());
        s.details.clear();
        s.tick(0.0);
        s.jobs.drain(); // Replace the demo exec listing with this case's reply.
        s.toggle_files();
        assert!(s.files.loading);

        let details = s.details.current().unwrap();
        s.apply(
            Msg::from(DetailsMsg::Execs {
                target,
                generation: details.generation(),
                revision: details.exec_revision(),
                result,
            }),
            0.0,
        );
        s.tick(0.0);
        s.tick(0.0);
        assert!(!s.files.loading && s.files.loaded, "{case} should fall back to a workspace listing");
        assert_eq!(s.files.directory(), "/workspace");
        assert!(s.files.error.is_none());
        assert!(s.files.can_navigate());

        s.load_files("/workspace/discobox/src".into());
        s.tick(0.0);
        assert_eq!(s.files.directory(), "/workspace/discobox/src");
    }
}

#[test]
fn file_drag_debounces_hover_and_ignores_a_completion_after_leaving_the_row() {
    use crate::features::files::DragStatus;
    let mut s = files_demo();
    let row = "/workspace/discobox/README.md";
    s.hover_file_drag(row, true, 1.0);
    let due = s.file_drag_wake().unwrap();
    assert!(due > 1.0);
    assert!(!s.tick_file_drag(1.0));
    assert!(matches!(s.files.drag.status(row), Some(DragStatus::Downloading(0))));
    assert!(s.file_drag_item(row).is_none());

    s.hover_file_drag(row, false, 1.05);
    assert!(s.file_drag_wake().is_none());
    assert!(!s.tick_file_drag(due));

    s.hover_file_drag(row, true, 2.0);
    s.tick(3.0); // Queues the inline worker's result for the next tick.
    s.hover_file_drag(row, false, 3.0);
    s.hover_file_drag(row, true, 3.0);
    s.tick(3.0);
    assert!(matches!(s.files.drag.status(row), Some(DragStatus::Downloading(0))));
    assert!(s.file_drag_item(row).is_none(), "the previous hover's result is stale");

    s.tick(4.0);
    s.tick(4.0);
    assert!(matches!(s.files.drag.status(row), Some(DragStatus::Ready)));
    let item = s.file_drag_item(row).unwrap();
    let path = &item.paths()[0];
    let cache = path.parent().unwrap().parent().unwrap();
    assert!(std::fs::read_to_string(path).unwrap().starts_with("# Discobox"));
    s.finish_file_drag(row, rune::DragOutcome::Cancelled, 4.0);
    s.hover_file_drag(row, false, 4.0);
    assert!(!path.exists(), "leaving removes a path with no native consumers");
    drop(s);
    assert!(!cache.exists(), "the session removes the parent cache on shutdown");
}

#[test]
fn a_plain_press_drags_the_selection_and_native_paths_survive_navigation() {
    use crate::features::files::DragStatus;
    let mut s = files_demo();
    let folder = "/workspace/discobox/src";
    let file = "/workspace/discobox/README.md";
    s.select_file_row(folder, false, true, 1.0);
    s.select_file_row(file, true, true, 1.0);
    s.select_file_row(file, false, true, 1.0);
    assert_eq!(s.files.selected.len(), 2);
    assert!(s.file_drag_item(file).is_none(), "a cold press waits for the download");

    s.tick(2.0);
    s.tick(2.0);
    assert!(matches!(s.files.drag.status(folder), Some(DragStatus::Ready)));
    let item = s.file_drag_item(file).unwrap();
    assert_eq!(item.paths().len(), 2);
    assert!(item.paths()[0].join("main.rs").is_file());
    assert!(item.paths()[1].is_file());

    s.load_files("/workspace".into());
    assert!(s.file_drag_item(file).is_none());
    assert!(item.paths().iter().all(|p| p.exists()));
    s.finish_file_drag(file, rune::DragOutcome::Copied, 2.0);
    let cleanup = s.file_drag_wake().unwrap();
    s.tick(cleanup - 1.0);
    assert!(item.paths().iter().all(|p| p.exists()), "the receiver has time to copy");
    s.tick(cleanup);
    assert!(item.paths().iter().all(|p| !p.exists()));
}

#[test]
fn file_preview_follows_keyboard_selection_and_limits_large_reads() {
    use crate::features::files::preview::{Body, FIRST_KB};
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_files();
    s.tick(0.0);
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(crate::on_key);
    rt.frame(0.0);

    let (x, y) = rt.find("file-/workspace/discobox/Preview.md").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    let press = |rt: &mut Runtime<State>, key| {
        rt.key(KeyEvent { key, mods: Mods::default() });
        rt.frame(0.01);
        rt.state.tick(0.0);
        rt.frame(0.01);
    };

    press(&mut rt, Key::Text(" ".into()));
    let preview = rt.state.files.preview.as_ref().unwrap();
    assert!(preview.document().unwrap().markdown);

    press(&mut rt, Key::Right);
    let preview = rt.state.files.preview.as_ref().unwrap();
    assert_eq!(preview.entry.name, "preview.rs");
    assert_eq!(preview.document().unwrap().language.as_deref(), Some("rs"));
    press(&mut rt, Key::Command('f'));
    rt.state.files.preview.as_mut().unwrap().find.as_mut().unwrap().replace_text("println");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.files.preview.as_ref().unwrap().matches.len(), 1);
    press(&mut rt, Key::Escape);
    assert!(rt.state.files.preview.is_none());

    let s = &mut rt.state;
    s.show_file_preview("/workspace/discobox/Discobox.png");
    s.show_file_preview("/workspace/discobox/preview.bin");
    s.tick(0.0);
    let preview = s.files.preview.as_ref().unwrap();
    assert!(matches!(
        preview.loaded.as_ref().unwrap().as_ref().unwrap().body,
        Body::Unavailable { kind: "Binary file", can_read_first: false }
    ));
    s.show_file_preview("/workspace/discobox/large.log");
    s.tick(0.0);
    let preview = s.files.preview.as_ref().unwrap();
    assert!(matches!(
        preview.loaded.as_ref().unwrap().as_ref().unwrap().body,
        Body::Unavailable { can_read_first: true, .. }
    ));
    s.preview_first_bytes();
    s.tick(0.0);
    let doc = s.files.preview.as_ref().unwrap().document().unwrap();
    assert!(doc.partial);
    assert_eq!(doc.text.len(), FIRST_KB * 1000);

    for (name, kind) in [
        ("Discobox.gif", "GIF image"),
        ("Discobox.jpg", "JPEG image"),
        ("Discobox.png", "PNG image"),
        ("Discobox.webp", "WebP image"),
        ("Preview.svg", "SVG image"),
    ] {
        s.show_file_preview(&format!("/workspace/discobox/{name}"));
        s.tick(0.0);
        let preview = s.files.preview.as_ref().unwrap();
        let Body::Image { image, kind: actual } = &preview.loaded.as_ref().unwrap().as_ref().unwrap().body else {
            panic!("{name} should decode as an image");
        };
        assert_eq!(*actual, kind);
        assert!(image.intrinsic_size().is_some());
    }
    s.toggle_files();
    assert!(s.files.preview.is_none());
}

#[test]
fn task_files_open_preview_and_stage_worker_files() {
    use crate::features::task_rail::Tab;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    let mut s = demo();
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(Tab::Files);
    settle_terminal(&mut s);
    assert!(!s.find_box(&child).unwrap().has_running_runtime());
    assert!(s.files.identity().is_none());

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    assert_eq!(s.files.directory(), "/workspace/pagination");
    assert!(s.terminal().is_some());
    assert!(s.terminal_in(crate::features::terminals::Slot::Task).is_none());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(crate::on_key);
    rt.frame(1.0);
    let (x, y) = rt.find("file-/workspace/pagination/src").unwrap();
    rt.pointer_move(x, y);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    rt.frame(1.1);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.files.directory(), "/workspace/pagination/src");
    rt.invalidate();
    rt.frame(1.2);
    let path = "/workspace/pagination/src/main.rs";
    let (x, y) = rt.find(&format!("file-{path}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.21);
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    rt.frame(1.22);
    settle_terminal(&mut rt.state);
    assert!(rt.state.files.preview.as_ref().unwrap().document().is_some());
    rt.state.close_file_preview();

    rt.state.hover_file_drag(path, true, 1.3);
    let due = rt.state.file_drag_wake().unwrap();
    rt.state.tick(due);
    rt.state.tick(due);
    let staged = rt.state.file_drag_item(path).unwrap();
    assert!(std::fs::read_to_string(&staged.paths()[0]).unwrap().contains("Hello from a box"));
    rt.state.box_action(&r("demo-api"), "stop", None);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.files.directory(), "/workspace/pagination/src");
    assert_eq!(rt.state.files.entries[0].path, path);
    assert!(rt.state.files.is_saved());
    assert!(!rt.state.files.can_transfer());
    rt.state.close_task_pane();
    settle_terminal(&mut rt.state);
    assert!(rt.state.files.identity().is_none());
    assert!(rt.state.files.entries.is_empty());
    assert_eq!(rt.state.selection.selected(), Some(&lead));
}

#[test]
fn files_materialize_only_the_visible_rows_and_keep_path_handlers() {
    use rune::{Env, Runtime};

    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_files();
    s.tick(0.0);
    s.files.entries = (0..2000)
        .map(|i| crate::client::files::Entry {
            name: format!("file-{i:04}.txt"),
            path: format!("/workspace/discobox/file-{i:04}.txt"),
            kind: "file".into(),
            size: 1,
            version: String::new(),
            modified: None,
        })
        .collect();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let count = rt.elements().iter().filter(|e| e.role == "row").count();
    assert!((1..100).contains(&count), "{count} file rows built for a 2000-entry directory");
    let (x, y) = rt.find("file-/workspace/discobox/file-0001.txt").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert!(rt.state.files.selected.contains("/workspace/discobox/file-0001.txt"));
    assert!(rt.find("file-/workspace/discobox/file-1999.txt").is_none());
}
