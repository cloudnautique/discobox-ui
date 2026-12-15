use super::inspector::{self, Section};
use super::*;
use crate::app::BoxRef;
use crate::prefs::Prefs;
use rune::{Env, Runtime};

/// The demo with `box_id` selected, the inspector open on `section`, and services read.
fn demo(box_id: &str, section: &str) -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.select(BoxRef::new("demo", box_id));
    s.prefs.inspector_open = true;
    s.prefs.inspector_section = section.into();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

/// The demo's answers from a client that says it isn't the demo, so Open buttons are enabled
/// (`canOpen`). Forwards were already bound by the demo (no listeners), and every request still
/// goes to the in-process fixture, never a server.
struct LabClient(crate::client::DemoClient);

impl crate::client::Client for LabClient {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        self.0.perform(request)
    }
}

fn lab(box_id: &str, section: &str) -> State {
    let mut s = demo(box_id, section);
    s.hosts[0].client = std::sync::Arc::new(LabClient(crate::client::DemoClient::new(true)));
    assert!(!s.is_demo() && s.services.is_available());
    s
}

/// Presses a probe the script draws in place of the inspector, which dispatches `action` (JSON),
/// and returns the runtime after the press.
fn press_probe_runtime(s: State, action: &str) -> Runtime<State> {
    press_probe_view(s, "inspector", action)
}

/// [`press_probe_runtime`] with the probe standing in for the view `view`.
fn press_probe_view(s: State, view: &str, action: &str) -> Runtime<State> {
    let source = format!(
        "import {{ dispatch }} from \"@app\";\n\
         export function {view}() {{ return <col><box key=\"probe\" w={{40}} h={{40}} onPress={{() => dispatch({action})}} /></col>; }}"
    );
    s.psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let Some((x, y)) = rt.find("probe") else {
        panic!("no probe: {:?}", rt.state.psycho.script.error());
    };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    rt
}

/// [`press_probe_runtime`], returning the links the app asked to open.
fn press_probe(s: State, action: &str) -> Vec<String> {
    press_probe_runtime(s, action).take_url_requests()
}

fn json(text: &str) -> Data {
    Data::from_json(&serde_json::from_str(text).unwrap())
}

#[test]
fn actions_are_a_fixed_list() {
    assert_eq!(
        Action::decode(&json(r#"{"type":"setSection","section":"tags"}"#)),
        Ok(Action::SetSection { section: Section::Tags })
    );
    assert_eq!(
        Action::decode(&json(r#"{"type":"openPort","port":8080,"udp":false}"#)),
        Ok(Action::OpenPort { port: 8080, udp: false })
    );
    for refused in [
        r#"{"type":"setSection","section":"settings"}"#,
        r#"{"type":"archiveBox"}"#,
        r#"{"type":"openPort","port":8080,"udp":false,"scheme":"https"}"#,
        r#"{"type":"copyAddress","port":70000,"udp":false}"#,
        r#"{"type":"copyAddress","port":80}"#,
        // A unit variant would accept this; the empty-struct variants refuse it.
        r#"{"type":"closeInspector","box":"demo-ui"}"#,
        r#""closeInspector""#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
}

#[test]
fn built_in_scripts_start_with_every_view() {
    let psycho = PsychoUi::start();
    assert!(psycho.script.error().is_none(), "{:?}", psycho.script.error());
    for (name, f) in VIEWS.iter().zip(psycho.views.borrow().iter()) {
        assert!(f.is_some(), "psycho/init.tsx exports no {name}");
    }
}

/// `build.rs` embeds exactly the scripts in `psycho/`, so what a release build runs is what the
/// tree (and `tsc`) has.
#[test]
fn embedded_scripts_are_the_tree() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("psycho");
    for (path, text) in EMBEDDED {
        // The export_bindings_* tests rewrite model.ts while this runs; CI's `git diff` guards it.
        if *path == "model.ts" {
            continue;
        }
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), *text, "{path} is stale");
    }
    let paths: Vec<_> = EMBEDDED.iter().map(|(p, _)| *p).collect();
    for path in
        ["init.tsx", "widgets.tsx", "model.ts", "inspector/view.tsx", "inspector/services.tsx", "usage/shelf.tsx"]
    {
        assert!(paths.contains(&path), "{path} isn't built in: {paths:?}");
    }
    assert!(!paths.iter().any(|p| p.ends_with(".d.ts")), "declaration files are for tsc only");
}

#[test]
fn a_broken_save_keeps_the_running_views() {
    let psycho = PsychoUi::start();
    let broken = embedded().with("inspector/services.tsx", "export function Services(m) { this is not ts");
    assert!(psycho.script.reload(broken).is_err());
    assert!(psycho.script.error().is_none(), "the old VM keeps running");
    assert!(psycho.views.borrow()[0].is_some());
}

#[test]
fn a_reload_without_a_view_says_so_in_its_place() {
    let s = demo("demo-ui", "services");
    let without = embedded().with("init.tsx", "export const nothing = 1;");
    s.psycho.script.reload(without).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("reconnect-ports").is_none());
    assert!(rt.a11y_json().contains("The inspector view isn’t running"), "no error in the inspector's place");
}

#[test]
fn the_scripted_inspector_renders_and_dispatches() {
    let s = demo("demo-ui", "services");
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let log: Vec<_> = rt.state.psycho.script.log().into_iter().map(|l| l.message).collect();
    assert!(
        rt.find("reconnect-ports").is_some(),
        "no Services section; {:?}; log: {log:?}",
        rt.state.psycho.script.error()
    );

    let (x, y) = rt.find("inspector-section-1").expect("Box segment");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.inspector_section, "box");
    rt.frame(0.02);
    assert!(rt.find("inspector-body").is_some(), "Box facts after the switch");

    let (x, y) = rt.find("close-inspector").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.03);
    assert!(!rt.state.prefs.inspector_open);
}

/// `apply` re-checks what the view disables: a script can't reconnect a stopped box's ports or
/// open a port in the demo, whatever its buttons say.
#[test]
fn apply_refuses_what_the_view_disables() {
    let mut s = demo("demo-api", "services");
    let before = s.services.revision;
    apply(&mut s, Action::ReconnectPorts {}, None);
    apply(&mut s, Action::RefreshServices {}, None);
    assert_eq!(s.services.revision, before, "a stopped box's services were touched");
    assert!(!inspector::model(&s, s.selected_box().unwrap().0, s.selected_box().unwrap().1).services.can_open);
}

/// The scheme comes from the forward: an HTTP port opens as `http://`, and a TCP port, the
/// desktop's port and a port the box doesn't report open nothing, whatever the script sends.
#[test]
fn open_port_derives_the_scheme_from_the_forward() {
    assert!(
        inspector::model(
            &lab("demo-ui", "services"),
            &lab("demo-ui", "services").hosts[0],
            lab("demo-ui", "services").selected_box().unwrap().1
        )
        .services
        .can_open
    );
    let opened = press_probe(lab("demo-ui", "services"), r#"{ type: "openPort", port: 5173, udp: false }"#);
    assert_eq!(opened, ["http://127.0.0.1:5173"]);
    for refused in [5432, 6900, 9999] {
        let action = format!("{{ type: \"openPort\", port: {refused}, udp: false }}");
        assert_eq!(press_probe(lab("demo-ui", "services"), &action), Vec::<String>::new(), "port {refused} opened");
    }
    // The demo never opens a port.
    assert!(press_probe(demo("demo-ui", "services"), r#"{ type: "openPort", port: 5173, udp: false }"#).is_empty());
}

/// The TCP port's Open menu, pressed in the scripted inspector, is the Rust popup, and its
/// HTTPS item opens the forward as `https://`.
#[test]
fn the_scripted_tcp_port_menu_opens_the_rust_popup() {
    let mut rt = Runtime::new(lab("demo-ui", "services"), crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let (x, y) = rt.find("port-5432-false/open").expect("the TCP port's Open menu");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    let menu = rt.popup_menu().expect("the port menu opened");
    for id in ["http", "https", "copy"] {
        assert!(menu.find(id).is_some_and(|item| item.is_enabled()), "{id} missing or disabled");
    }
    rt.resolve_popup(Some("https")).unwrap();
    rt.frame(0.02);
    assert_eq!(rt.take_url_requests(), ["https://127.0.0.1:5432"]);
}

/// `portMenu` is refused for anything but a TCP port the box reports, and in the demo.
#[test]
fn port_menu_is_refused_for_other_ports() {
    let menu = r#"{ type: "portMenu", port: 5432, udp: false }"#;
    assert!(press_probe_runtime(lab("demo-ui", "services"), menu).popup_menu().is_some(), "the probe can open it");
    for refused in [5173, 6900, 9999] {
        let action = format!("{{ type: \"portMenu\", port: {refused}, udp: false }}");
        let rt = press_probe_runtime(lab("demo-ui", "services"), &action);
        assert!(rt.popup_menu().is_none(), "port {refused} opened a menu");
    }
    assert!(press_probe_runtime(demo("demo-ui", "services"), menu).popup_menu().is_none(), "the demo opened a menu");
}

/// Open Desktop needs a desktop forward on the selected box.
#[test]
fn open_desktop_needs_a_desktop_forward() {
    let mut s = demo("demo-ui", "services");
    s.services.clear_ports_for_test();
    apply(&mut s, Action::OpenDesktop {}, None);
    assert!(!s.desktops.is_opening(), "opened a desktop the box doesn't report");
}

#[test]
fn the_model_follows_the_box() {
    let s = demo("demo-ui", "services");
    let (h, b) = s.selected_box().unwrap();
    let m = inspector::model(&s, h, b);
    assert_eq!(m.section, Section::Services);
    assert_eq!(m.facts.len(), crate::ui::workspace::box_fact_list(b).len());
    assert!(m.services.running && m.services.current);
    assert!(!m.services.can_open, "ports never open in the demo");
    let s = demo("demo-api", "tags");
    let (h, b) = s.selected_box().unwrap();
    let m = inspector::model(&s, h, b);
    assert_eq!(m.section, Section::Tags);
    assert!(!m.services.running);
    assert_eq!(m.tags.len(), 4);
}

/// Every name `IconName` declares is an icon the `icon` host node draws, and the twelve Act 4
/// icons are among them.
#[test]
fn every_declared_icon_name_is_drawn() {
    let dts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/psycho/rune.d.ts")).unwrap();
    let start = dts.find("export type IconName =").expect("IconName");
    let end = start + dts[start..].find(';').unwrap();
    let names: Vec<&str> = dts[start..end].split('"').skip(1).step_by(2).collect();
    assert!(names.len() >= 41, "{names:?}");
    for name in [
        "home", "inbox", "sparkles", "gear", "search", "file", "services", "issue", "doc", "clock", "computer", "panel",
    ] {
        assert!(names.contains(&name), "{name} is declared");
    }
    for name in names {
        assert!(super::icon(name).is_some(), "the icon host node has no {name:?}");
    }
}

/// `psycho/rune.d.ts` is hand-written (Rune ships no declarations), so check it against the
/// engine: every prop it gives `@rune/ui` nodes must be one the engine reads, and each host node
/// must declare exactly the props `options` accepts for it.
#[test]
fn rune_types_match_the_engine() {
    let dts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/psycho/rune.d.ts")).unwrap();
    let engine: std::collections::HashSet<&str> = rune_psychoscript::prop_names().collect();
    let declared = |interface: &str| -> Vec<String> {
        let start = dts.find(&format!("interface {interface} ")).unwrap_or_else(|| panic!("no {interface}"));
        let body = &dts[start..];
        let open = body.find('{').unwrap() + 1;
        // A one-line interface closes on its own line; a longer one at `\n  }`.
        let close = match (body.find('}'), body.find('\n')) {
            (Some(c), Some(n)) if c < n => c,
            _ => body.find("\n  }").expect("interface end"),
        };
        let body = &body[open..close];
        body.split([';', '\n'])
            .filter_map(|field| field.trim().split_once(['?', ':']).map(|(name, _)| name.trim().to_owned()))
            .filter(|name| {
                !name.is_empty() && !name.starts_with("//") && !name.starts_with('/') && !name.starts_with('*')
            })
            .collect()
    };
    for interface in ["Props", "TextProps"] {
        let props = declared(interface);
        assert!(props.len() >= 8, "{interface}: parsed only {props:?}");
        let unknown: Vec<_> = props.iter().filter(|p| p.as_str() != "key" && !engine.contains(p.as_str())).collect();
        assert!(unknown.is_empty(), "rune.d.ts {interface} declares props the engine doesn't read: {unknown:?}");
    }
    for (interface, node) in [
        ("IconProps", "icon"),
        ("SpinnerProps", "spinner"),
        ("WrapAnywhereProps", "wrapAnywhere"),
        ("SegmentedProps", "segmented"),
        ("UsageResizeProps", "usageResize"),
        ("StatusLightProps", "statusLight"),
        ("SemanticsProps", "semantics"),
        ("ContextMenuProps", "contextMenu"),
    ] {
        // Each declared prop renders without an unknown-prop error (strict in debug builds) ...
        let props: Vec<_> = declared(interface).into_iter().filter(|p| p != "key").collect();
        let sample = |p: &str| match p {
            "size" => "12",
            "color" => "\"text\"",
            "font" => "\"caption\"",
            "name" => "\"pick\"",
            "options" => "[\"One\", \"Two\"]",
            "selected" => "0",
            "grow" => "1",
            "onPick" => "() => {}",
            "light" => "\"on\"",
            "role" => "\"option\"",
            "menu" => "\"box\"",
            "host" | "box" => "\"demo\"",
            _ => "true",
        };
        let attrs: String = props.iter().map(|p| format!(" {p}={{{}}}", sample(p))).collect();
        let child = if node == "icon" {
            "x"
        } else if node == "semantics" || node == "contextMenu" {
            "<box />"
        } else if node == "spinner" || node == "statusLight" {
            ""
        } else {
            "words"
        };
        let source = format!("export function inspector() {{ return <{node}{attrs}>{child}</{node}>; }}");
        let psycho = PsychoUi::start();
        psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
        let f = psycho.views.borrow()[0].clone().unwrap();
        let result = psycho.script.try_render_fn::<State>(true, &f, &[]);
        assert!(result.is_ok(), "<{node}> with {props:?}: {:?}", result.err());
        // ... and an undeclared one is refused, so the node's prop list isn't wider than the types.
        let source = format!("export function inspector() {{ return <{node} bogus={{1}}>{child}</{node}>; }}");
        psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
        let f = psycho.views.borrow()[0].clone().unwrap();
        assert!(psycho.script.try_render_fn::<State>(true, &f, &[]).is_err(), "<{node} bogus> rendered");
    }
}

// Scenes: the window's accessibility tree for a state, as names and roles, with no GPU. The
// pixel parity these scenes gated (`ui::parity`) passed before the Rust views were removed; what
// stays checked is what the views say and offer, so a restyle needs no test change.

/// Draws `s` and returns the whole window's accessibility tree, failing on a script error.
fn scene(s: State) -> String {
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script.error() {
        panic!("script error: {error}");
    }
    rt.a11y_json()
}

#[track_caller]
fn says(a11y: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(a11y.contains(w), "{w:?} missing from {a11y}");
    }
}

#[track_caller]
fn never_says(a11y: &str, unwanted: &[&str]) {
    for w in unwanted {
        assert!(!a11y.contains(w), "{w:?} shouldn’t show in {a11y}");
    }
}

#[test]
fn scene_inspector_sections() {
    says(&scene(demo("demo-ui", "services")), &["Services", "Box 5173", "Close inspector"]);
    says(&scene(demo("demo-ui", "box")), &["Details"]);
    says(&scene(demo("demo-ui", "tags")), &["Tags"]);
}

#[test]
fn scene_inspector_stopped_and_failed_boxes() {
    says(&scene(demo("demo-api", "services")), &["Services"]);
    says(&scene(demo("demo-api", "box")), &["Details"]);
    says(&scene(demo("demo-tests", "box")), &["Details"]);
}

#[test]
fn scene_inspector_finding_with_errors() {
    let mut s = demo("demo-ui", "services");
    s.services.finding = true;
    s.services.read_error = Some("Couldn’t read services: unix:///run/discobox/agent-socket-0123 refused".into());
    says(&scene(s), &["Couldn’t read services: unix:///run/discobox/agent-socket-0123 refused"]);
}

#[test]
fn scene_inspector_open_buttons() {
    let demo_a11y = scene(demo("demo-ui", "services"));
    let lab_a11y = scene(lab("demo-ui", "services"));
    says(&lab_a11y, &["Box 5173"]);
    assert_ne!(demo_a11y, lab_a11y, "Open is enabled only outside the demo");
}

#[test]
fn scene_inspector_desktop_opening() {
    let mut s = demo("demo-ui", "services");
    s.desktops.start_opening_for_test(BoxRef::new("demo", "demo-ui"));
    assert_ne!(scene(s), scene(demo("demo-ui", "services")), "opening shows progress");
}

#[test]
fn scene_inspector_without_ports_or_services() {
    let mut s = demo("demo-ui", "services");
    s.services.clear_ports_for_test();
    let a11y = scene(s);
    says(&a11y, &["not forwarded"]);
    never_says(&a11y, &["Box 5173"]);
    let mut s = demo("demo-ui", "services");
    s.services.clear_ports_for_test();
    s.services.rows.clear();
    never_says(&scene(s), &["not forwarded", "Box 5173"]);
}

#[test]
fn scene_inspector_service_problem() {
    let mut s = demo("demo-ui", "services");
    let row = s.services.rows.first_mut().expect("the demo box has services");
    row.problem = Some("The development server exited with status 1 after 3 restarts.".into());
    says(&scene(s), &["The development server exited with status 1 after 3 restarts."]);
}

#[test]
fn scene_usage_shelf() {
    let expanded = scene(demo("demo-ui", "services"));
    let mut s = demo("demo-ui", "services");
    s.prefs.harness_usage_expanded = false;
    let collapsed = scene(s);
    says(&expanded, &["Harness usage"]);
    says(&collapsed, &["Harness usage"]);
    assert!(expanded.len() > collapsed.len(), "collapsing hides the readings");
}

#[test]
fn scene_usage_shelf_states() {
    let mut s = demo("demo-ui", "services");
    for computer in s.usage.computers.values_mut() {
        computer.reading = true;
        computer.error = Some("The usage records couldn’t be read.".into());
    }
    says(&scene(s), &["Refresh delayed"]);
    let mut s = demo("demo-ui", "services");
    for computer in s.usage.computers.values_mut() {
        computer.snapshot.readings.clear();
    }
    scene(s);
    let mut s = demo("demo-ui", "services");
    s.usage.computers.clear();
    scene(s);
}

#[test]
fn the_scripted_usage_shelf_toggles_and_opens_details() {
    let s = demo("demo-ui", "services");
    assert!(s.prefs.harness_usage_expanded, "the demo starts expanded");
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("usage-resize").is_some(), "no resize handle while expanded");
    let (x, y) = rt.find("toggle-harness-usage").expect("shelf heading");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert!(!rt.state.prefs.harness_usage_expanded);
    rt.frame(0.02);
    assert!(rt.find("usage-resize").is_none(), "the handle stays while collapsed");
    let (x, y) = rt.find("usage-details").expect("Details…");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.03);
    assert!(rt.state.usage.show_details);
}

#[test]
fn the_usage_resize_handle_still_drags() {
    let s = demo("demo-ui", "services");
    let start = s.prefs.harness_usage_shelf_height;
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let (x, y) = rt.find("usage-resize").expect("resize handle");
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 40.0);
    rt.pointer_up(x, y - 40.0);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.harness_usage_shelf_height, (start + 40.0).clamp(120.0, 320.0));
}

// Measurements: cargo test --release psycho_bench -- --ignored --nocapture

fn stats(mut us: Vec<f64>) -> String {
    us.sort_by(f64::total_cmp);
    let n = us.len();
    let mean = us.iter().sum::<f64>() / n as f64;
    format!("mean {mean:8.1} µs  p50 {:8.1}  p99 {:8.1}", us[n / 2], us[(n - 1) * 99 / 100])
}

#[test]
#[ignore]
fn psycho_bench() {
    use std::time::Instant;
    let n = 2000;
    let s = demo("demo-ui", "services");
    let (h, b) = s.selected_box().unwrap();
    let p = Palette::new(true);
    let mut rt = Runtime::new(
        demo("demo-ui", "services"),
        |s: &State, _: &mut rune::Cx<State>| {
            let (h, b) = s.selected_box().unwrap();
            s.psycho.render("inspector", &inspector::model(s, h, b), &Palette::new(true))
        },
        (420.0, 900.0),
        Env::new(true, 1.0),
    );
    let mut frames = Vec::new();
    for i in 0..n {
        let start = Instant::now();
        rt.frame(i as f64 / 120.0);
        frames.push(start.elapsed().as_secs_f64() * 1e6);
    }
    println!("inspector frame, memo hit   {}", stats(frames));
    let mut builds = Vec::new();
    for _ in 0..n {
        let start = Instant::now();
        std::hint::black_box(rune_psychoscript::Script::try_render_fn::<State>(
            &s.psycho.script,
            true,
            &s.psycho.views.borrow()[0].clone().unwrap(),
            &[Data::from_json(&serde_json::to_value(inspector::model(&s, h, b)).unwrap())],
        ))
        .ok();
        builds.push(start.elapsed().as_secs_f64() * 1e6);
    }
    println!("inspector build, uncached   {}", stats(builds));
    let mut snaps = Vec::new();
    for _ in 0..n {
        let start = Instant::now();
        std::hint::black_box(inspector::model(&s, h, b));
        snaps.push(start.elapsed().as_secs_f64() * 1e6);
    }
    println!("model snapshot              {}", stats(snaps));
    let _ = p;
}

/// Discobox Dev compares the scripts folder's `model.ts` with the one built in.
#[test]
fn a_dev_build_says_when_the_scripts_model_differs() {
    let built = EMBEDDED.iter().find(|(path, _)| *path == "model.ts").expect("model.ts is embedded").1;
    assert_eq!(model_mismatch(built, Some(built)), None);
    let newer = format!("{built}export type Extra = {{ field: string }};\n");
    let notice = model_mismatch(built, Some(&newer)).expect("a different model.ts is reported");
    assert!(notice.starts_with("This build doesn’t match your scripts: psycho/model.ts is "), "{notice}");
    assert!(notice.matches(|c: char| c.is_ascii_hexdigit()).count() >= 16, "{notice}");
    assert!(model_mismatch(built, None).is_some(), "a folder without model.ts is reported");
}

// The box list (`psycho/boxes/list.tsx`).

fn boxes_mode(box_id: &str) -> State {
    let mut s = demo(box_id, "services");
    s.sidebar_mode = crate::app::SidebarMode::Boxes;
    s
}

fn press(rt: &mut Runtime<State>, key: &str) {
    rt.frame(rt.state.now + 0.01);
    let Some((x, y)) = rt.find(key) else { panic!("no {key}: {:?}", rt.state.psycho.script.error()) };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(rt.state.now + 0.02);
}

fn runtime(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn scene_box_list() {
    let a11y = scene(boxes_mode("demo-ui"));
    says(&a11y, &["Native macOS workspace, Running", "Review API pagination, Stopped"]);
    says(&a11y, &["acme/discobox-ui, 1 boxes", "Investigate integration tests, Needs attention"]);
    let mut s = boxes_mode("demo-ui");
    s.pending_actions.push((BoxRef::new("demo", "demo-api"), "start".into()));
    let pending = boxes::model(&s).rows.into_iter().find_map(|r| match r {
        boxes::BoxRow::Box { item, .. } if item.key.id == "demo-api" => item.pending,
        _ => None,
    });
    assert_eq!(pending.as_deref(), Some("start"));
    scene(s);
    let mut s = boxes_mode("demo-ui");
    s.hosts[0].loaded = false;
    says(&scene(s), &["Loading boxes…"]);
}

#[test]
fn scene_box_list_groupings() {
    for g in [crate::prefs::Grouping::None, crate::prefs::Grouping::Harness, crate::prefs::Grouping::State] {
        let mut s = boxes_mode("demo-ui");
        s.prefs.box_grouping = g;
        says(&scene(s), &["Native macOS workspace, Running"]);
    }
}

#[test]
fn an_empty_box_list_offers_to_clear_filters() {
    // With nothing selected: a selected box stays listed as the current box.
    let mut s = boxes_mode("demo-ui");
    s.selected = None;
    s.search.text = "zzzz-no-such-box".into();
    let a11y = scene(s);
    says(&a11y, &["No matching boxes"]);
    never_says(&a11y, &["Clear filters"]);
    let mut s = boxes_mode("demo-ui");
    s.selected = None;
    s.search.text = "zzzz-no-such-box".into();
    s.filter = crate::app::ActivityFilter::Running;
    s.tag_filters.push("team".into());
    let mut rt = runtime(s);
    press(&mut rt, "clear-filters");
    assert_eq!(rt.state.filter, crate::app::ActivityFilter::All);
    assert!(rt.state.tag_filters.is_empty());
}

#[test]
fn box_rows_select_extend_and_toggle() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    press(&mut rt, "box-demo-demo-api");
    assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-api")));
    let mut s = boxes_mode("demo-ui");
    apply(
        &mut s,
        json_action(r#"{"type":"selectBox","key":{"host":"demo","box":"demo-api"},"shift":false,"add":true}"#),
        None,
    );
    assert_eq!(s.box_selection.len(), 2, "add keeps the previous box: {:?}", s.box_selection);
    // A key that doesn't resolve changes nothing.
    apply(
        &mut s,
        json_action(r#"{"type":"selectBox","key":{"host":"demo","box":"gone"},"shift":false,"add":false}"#),
        None,
    );
    assert_eq!(s.selected, Some(BoxRef::new("demo", "demo-api")));
}

#[test]
fn group_headers_collapse() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    press(&mut rt, "group-acme/discobox-ui");
    rt.frame(1.0);
    assert!(rt.find("box-demo-demo-ui").is_none(), "the group's box is hidden");
    press(&mut rt, "group-acme/discobox-ui");
    rt.frame(2.0);
    assert!(rt.find("box-demo-demo-ui").is_some());
}

#[test]
fn a_box_action_from_a_script_only_opens_its_confirmation() {
    let mut s = boxes_mode("demo-ui");
    apply(
        &mut s,
        json_action(r#"{"type":"confirmBox","key":{"host":"demo","box":"demo-api"},"action":"start"}"#),
        None,
    );
    let sheet = s.action_sheet.as_ref().expect("the confirmation sheet");
    assert_eq!(sheet.targets.len(), 1);
    assert!(sheet.started.is_none() && s.pending_actions.is_empty(), "nothing runs until confirmed");
    // Unavailable actions, unknown ids and missing boxes are refused.
    for bad in [
        r#"{"type":"confirmBox","key":{"host":"demo","box":"demo-ui"},"action":"start"}"#,
        r#"{"type":"confirmBox","key":{"host":"demo","box":"demo-api"},"action":"explode"}"#,
        r#"{"type":"confirmBox","key":{"host":"nope","box":"demo-api"},"action":"start"}"#,
    ] {
        let mut s = boxes_mode("demo-ui");
        apply(&mut s, json_action(bad), None);
        assert!(s.action_sheet.is_none(), "{bad} opened a sheet");
    }
}

#[test]
fn a_right_click_on_a_box_row_opens_the_box_menu() {
    let mut rt = runtime(boxes_mode("demo-ui"));
    rt.frame(0.01);
    let (x, y) = rt.find("box-demo-demo-api").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.02);
    let menu = rt.popup_menu().expect("the box menu");
    assert!(menu.find("copy-id").is_some());
}

#[test]
fn set_scope_needs_a_known_computer() {
    let mut s = boxes_mode("demo-ui");
    apply(&mut s, json_action(r#"{"type":"setScope","computer":"nope"}"#), None);
    assert_eq!(s.prefs.scope, None);
    apply(&mut s, json_action(r#"{"type":"setScope","computer":"demo"}"#), None);
    assert_eq!(s.prefs.scope.as_deref(), Some("demo"));
    apply(&mut s, json_action(r#"{"type":"setScope"}"#), None);
    assert_eq!(s.prefs.scope, None);
}

fn json_action(text: &str) -> Action {
    Action::decode(&json(text)).unwrap()
}

// The work inbox (`psycho/boxes/inbox.tsx`).

#[test]
fn scene_inbox() {
    let a11y = scene(demo("demo-ui", "services"));
    says(&a11y, &["Needs you, 2", "Investigate integration tests, Failed", "Native macOS workspace, Needs approval"]);
    assert_eq!(
        work::model(&demo("demo-ui", "services"), false).sections[0].leads.iter().map(|l| l.tasks).sum::<u32>(),
        1
    );
    let mut s = demo("demo-ui", "services");
    s.hosts[0].loaded = false;
    says(&scene(s), &["Loading work…"]);
    let mut s = demo("demo-ui", "services");
    s.search.text = "zzzz-no-such-work".into();
    let a11y = scene(s);
    says(&a11y, &["No matching work"]);
    never_says(&a11y, &["Show all work"]);
}

#[test]
fn inbox_sections_collapse_and_filters_clear() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "work-section-needsYou");
    assert!(rt.state.inbox_collapsed.contains(&crate::work::WorkState::NeedsYou));
    rt.frame(1.0);
    assert!(rt.find("lead-demo-demo-ui").is_none(), "a collapsed section hides its leads");
    let mut s = demo("demo-ui", "services");
    s.inbox_filter = crate::app::InboxFilter::Stopped;
    let mut rt = runtime(s);
    press(&mut rt, "clear-inbox-filter");
    assert_eq!(rt.state.inbox_filter, crate::app::InboxFilter::All);
}

#[test]
fn a_lead_row_opens_its_work_and_its_menu() {
    let mut s = demo("demo-ui", "services");
    s.selected = None;
    let mut rt = runtime(s);
    press(&mut rt, "lead-demo-demo-tests");
    assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-tests")));
    rt.frame(1.0);
    let (x, y) = rt.find("lead-demo-demo-ui").expect("row");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.1);
    assert!(rt.popup_menu().expect("the box menu").find("copy-id").is_some());
    assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-ui")), "the right click previews the box");
    // A lead that doesn't resolve opens nothing.
    let mut s = demo("demo-ui", "services");
    apply(&mut s, json_action(r#"{"type":"openLead","key":{"host":"demo","box":"gone"}}"#), None);
    assert_eq!(s.selected, Some(BoxRef::new("demo", "demo-ui")));
}

// The workspace header and stopped bar (`psycho/workspace/header.tsx`).

#[test]
fn scene_workspace_header() {
    let a11y = scene(demo("demo-ui", "services"));
    says(&a11y, &["Native macOS workspace", "Files", "Desktop", "Stop", "Box actions", "Workspace tools"]);
    never_says(&a11y, &["Box stopped"]);
    let a11y = scene(demo("demo-api", "services"));
    says(&a11y, &["Start", "Box stopped", "Start Box", "Saved terminal output is read-only."]);
    let mut s = demo("demo-api", "services");
    s.pending_actions.push((BoxRef::new("demo", "demo-api"), "start".into()));
    says(&scene(s), &["Starting box…", "Waiting for Discobox to finish preparing this box."]);
    let mut s = demo("demo-ui", "services");
    s.files.visible = true;
    says(&scene(s), &["Terminal"]);
    let mut s = demo("demo-ui", "services");
    s.editor.installed = crate::editor::Editor::ALL[..1].to_vec();
    says(&scene(s), &[crate::editor::Editor::ALL[0].name()]);
}

#[test]
fn header_buttons_act_on_the_selected_box() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "workspace-files");
    assert!(rt.state.files.visible);
    press(&mut rt, "stop");
    let sheet = rt.state.action_sheet.as_ref().expect("Stop asks first");
    assert!(sheet.action == crate::app::actions::Action::Stop);
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "box-more");
    assert!(rt.popup_menu().expect("the box menu").find("copy-id").is_some());
}

#[test]
fn header_menus_open_rust_popups() {
    let mut rt = runtime(demo("demo-ui", "services"));
    press(&mut rt, "workspace-tools-menu");
    assert!(rt.popup_menu().expect("the tools menu").find("audit").is_some());
}

#[test]
fn start_box_needs_the_selected_box() {
    let mut s = demo("demo-api", "services");
    apply(&mut s, json_action(r#"{"type":"startBox","key":{"host":"demo","box":"demo-ui"}}"#), None);
    assert!(s.pending_actions.is_empty(), "not the box the header shows");
    let mut rt = runtime(demo("demo-api", "services"));
    press(&mut rt, "start-selected");
    assert!(
        rt.state.pending_actions.iter().any(|(b, a)| b.id == "demo-api" && a == "start")
            || rt.state.selected_box().is_some_and(|(_, b)| b.has_running_runtime()),
        "the stopped bar starts the box"
    );
}

// The Settings window's scripted pages (`settings.rs`, `psycho/settings/pages.tsx`).
/// Typed text has ink in the light theme: a text input that sets no color draws Rune's default,
/// white, which a light canvas hides.
#[test]
fn typed_text_shows_in_the_light_theme() {
    use crate::ui::parity;
    let Some(gpu) = parity::gpu() else { return };
    let mut s = demo("demo-ui", "services");
    s.search = rune::TextEdit::new("demo");
    let frame = parity::render(&gpu, s, parity::SIZE, false);
    parity::keep("light-typed-search", &frame);
    let darkest = parity::darkest_in(&frame, "Find a box").expect("the sidebar search");
    assert!(darkest < 128, "the sidebar search's typed text is invisible in light (darkest {darkest})");
}

mod settings_window {
    use super::super::settings::{self as area, Pref, Theme};
    use super::*;
    use crate::settings::{Settings, Tab};

    const SIZE: (u32, u32) = (640, 680);

    /// What the main window's demo sends Settings: the demo computer and a disconnected Lab.
    fn window(tab: Tab) -> Settings {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..4 {
            s.tick(0.0);
        }
        let mut w = Settings::new(Prefs::default());
        w.load(s.settings_snapshot());
        w.hosts[0].reads = crate::read_counts::ReadCounts { in_flight: 1, finished: 12, cancelled: 2 };
        w.legacy_identity_used = false;
        w.tab = tab;
        w
    }

    fn runtime(w: Settings, dark: bool) -> Runtime<Settings> {
        let mut rt = Runtime::new(w, crate::ui::settings::view, (SIZE.0 as f32, SIZE.1 as f32), Env::new(dark, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        if let Some(error) = rt.state.psycho.script().error() {
            panic!("script error: {error}");
        }
        rt
    }

    fn scene(w: Settings) -> String {
        runtime(w, true).a11y_json()
    }

    /// The mouse wheel scrolls a settings page that is taller than the window.
    #[test]
    fn the_wheel_scrolls_the_diagnostics_page() {
        let mut rt = runtime(window(Tab::Diagnostics), true);
        let y_of = |rt: &Runtime<Settings>| {
            rt.elements().into_iter().find(|e| e.text.as_deref() == Some("Terminal recovery")).expect("a section").rect
                [1]
        };
        let before = y_of(&rt);
        rt.wheel(320.0, 400.0, -600.0);
        for i in 0..30 {
            rt.frame(1.0 + f64::from(i) * 0.02);
        }
        assert!(y_of(&rt) < before - 20.0, "the page scrolled: {before} -> {}", y_of(&rt));
    }

    fn press(rt: &mut Runtime<Settings>, key: &str) {
        let Some((x, y)) = rt.find(key) else { panic!("no {key} in {}", rt.a11y_json()) };
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.5);
    }

    /// The demo and a saved, disconnected Lab (the `--snap` connections scene).
    fn two_computers() -> Settings {
        use crate::app::Host;
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        let client = std::sync::Arc::new(crate::client::DemoClient::new(false));
        s.hosts.push(Host::new("lab", "Lab", "discobox://d1-lab", false, client));
        s.prefs.saved_connections = vec![crate::prefs::ConnectionProfile {
            name: "Lab".into(),
            endpoint: "discobox://d1-lab".into(),
            ..Default::default()
        }];
        s.jobs.set_inline(true);
        s.connect_all();
        s.disconnect("lab");
        for _ in 0..4 {
            s.tick(0.0);
        }
        let mut w = Settings::new(s.prefs.clone());
        w.load(s.settings_snapshot());
        w.tab = Tab::Connections;
        w
    }

    #[test]
    fn connections_select_and_refuse_what_the_page_disables() {
        let mut rt = runtime(two_computers(), true);
        press(&mut rt, "connection-1");
        assert_eq!(rt.state.selected.as_deref(), Some("lab"));
        let page = area::model(&rt.state).and_then(|m| m.connections).unwrap();
        assert!(page.rows[1].selected && !page.rows[0].selected);
        // A secondary press selects the row and opens its Rust menu.
        let Some((x, y)) = rt.find("connection-0") else { panic!("no connection-0") };
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        rt.frame(1.0);
        assert_eq!(rt.state.selected.as_deref(), Some("demo"));

        let mut w = two_computers();
        area::apply(&mut w, Action::SelectConnection { id: "nowhere".into() }, None);
        assert_ne!(w.selected.as_deref(), Some("nowhere"), "selected an unknown computer");
        w.selected = Some("lab".into());
        let saved = w.selected_row().and_then(|h| h.saved);
        area::apply(&mut w, Action::RemoveConnection {}, None);
        assert_eq!(w.removing, saved, "Remove… opens the confirmation only for a saved computer");
        area::apply(&mut w, Action::EditConnection {}, None);
        assert_eq!(w.editor.is_some(), saved.is_some());
        w.editor = None;
        area::apply(&mut w, Action::AddConnection {}, None);
        assert!(w.editor.is_some());
    }

    /// The `--snap` catalog scenes: the demo's catalog read inline.
    fn catalog_window(tab: Tab) -> Settings {
        let mut w = two_computers();
        w.jobs.set_inline(true);
        w.set_tab(tab);
        w.tick();
        w
    }

    #[test]
    fn scene_catalog_pages() {
        says(
            &scene(catalog_window(Tab::Harnesses)),
            &["Demo computer", "Shared logins, settings and launch defaults", "Manage…"],
        );
        let a11y = scene(catalog_window(Tab::Credentials));
        says(
            &a11y,
            &["Stored credentials on the selected computer.", "Search credentials", "Rotate token…", "Delete…"],
        );
        let mut w = catalog_window(Tab::Credentials);
        w.catalog.search = rune::TextEdit::new("zzzz");
        says(&scene(w), &["No matching credentials"]);
        let mut w = catalog_window(Tab::Harnesses);
        w.catalog_host = Some("lab".into());
        says(&scene(w), &["Connect to Discobox", "Choose a server in Connection settings."]);
    }

    /// GitHub logins and pasted tokens live in Settings ▸ Credentials: the list shows them, the
    /// app is set up in three steps, a login is connected, ends and is reconnected, and a token is
    /// added, all against the offline demo computer (only its GitHub steps are stand-ins).
    #[test]
    fn github_accounts_live_in_settings_credentials() {
        let mut w = catalog_window(Tab::Credentials);
        let page = |w: &Settings| area::model(w).and_then(|m| m.catalog).unwrap();
        let g = page(&w).github.expect("the GitHub section");
        // The demo starts with two Apps: yours, ready, and an org's that GitHub no longer has.
        assert_eq!((g.app.as_str(), g.apps.len(), g.ready), ("closed", 2, true));
        let (mine, acme) = (&g.apps[0], &g.apps[1]);
        assert_eq!((mine.owner.as_str(), mine.status.as_str(), mine.missing), ("Your account", "Ready", false));
        assert_eq!((acme.owner.as_str(), acme.status.as_str(), acme.missing), ("acme", "Not found on GitHub", true));
        let login =
            |g: &super::super::github::GithubModel, l: &str| g.accounts.iter().find(|a| a.login == l).cloned().unwrap();
        assert_eq!((login(&g, "you").app.as_str(), login(&g, "you").needs_app), ("discobox-demo", false));
        let bot = login(&g, "acme-bot");
        assert_eq!((bot.app.as_str(), bot.needs_app, bot.status.as_str()), ("acme-discobox", true, "Needs a new app"));
        let by =
            |g: &super::super::github::GithubModel, login: &str| g.accounts.iter().find(|a| a.login == login).cloned();
        assert_eq!(by(&g, "you").map(|a| a.kind), Some("user login".into()));
        assert_eq!(by(&g, "acme-bot").map(|a| a.kind), Some("bot login".into()));
        assert_eq!(by(&g, "GitHub token").map(|a| a.kind), Some("pasted token".into()));
        let others: Vec<_> = page(&w).credentials.iter().map(|c| c.name.clone()).collect();
        assert_eq!(others, ["Registry token"], "GitHub secrets are listed once, in the GitHub section");

        let says_app = |w: &Settings, app: &str| assert_eq!(page(w).github.unwrap().app, app);
        // Add another App: three steps, "Start over" at any of them, and it joins the list.
        area::apply(&mut w, Action::IdentityAddApp {}, None);
        says_app(&w, "start");
        for stage in ["device", "install"] {
            area::apply(&mut w, Action::IdentityAppStep {}, None);
            says_app(&w, stage);
        }
        area::apply(&mut w, Action::IdentityAppReset {}, None);
        says_app(&w, "start");
        assert_eq!(page(&w).github.unwrap().apps.len(), 2, "started over: the App was forgotten");
        // Private unless "Let other accounts install it" is ticked.
        let card = page(&w).github.unwrap();
        assert!(!card.card_public && card.card_install.starts_with("Only "), "{}", card.card_install);
        assert!(card.card_warn, "your own private app can't be installed on the org your logins reach");
        w.github_app_owner = rune::TextEdit::new("acme");
        let card = page(&w).github.unwrap();
        assert_eq!(card.card_install, "Only acme can install it.");
        assert!(!card.card_warn, "an org-owned app is installed on the org");
        area::apply(&mut w, Action::IdentityTogglePublic {}, None);
        assert_eq!(page(&w).github.unwrap().card_install, "Any account can install it.");
        area::apply(&mut w, Action::IdentityTogglePublic {}, None);
        for stage in ["device", "install", "closed"] {
            area::apply(&mut w, Action::IdentityAppStep {}, None);
            says_app(&w, stage);
        }
        let g = page(&w).github.unwrap();
        assert_eq!(g.apps.len(), 3);
        assert_eq!(g.apps[2].owner, "acme");
        assert!(!g.apps[2].public, "the app was made private");
        assert!(w.prefs.github_apps.is_empty(), "the demo's made-up Apps never reach the preferences");
        // Remove the deleted one, which GitHub no longer has.
        let gone = g.apps[1].client_id.clone();
        area::apply(&mut w, Action::IdentityRemoveApp { client_id: gone }, None);
        assert_eq!(page(&w).github.unwrap().apps.len(), 2);

        // A bot login: the code, then the approval, then it is kept on the computer.
        // Two Apps can sign in now, so Connect asks which.
        area::apply(&mut w, Action::IdentityConnect { bot: true }, None);
        let choose = page(&w).github.unwrap().flow.expect("the choice");
        assert_eq!((choose.stage.as_str(), choose.apps.len()), ("choose", 2));
        let with = choose.apps[0].client_id.clone();
        area::apply(&mut w, Action::IdentityConnectWith { client_id: with, bot: true, again: None }, None);
        let flow = page(&w).github.unwrap().flow.expect("the code");
        assert_eq!((flow.stage.as_str(), flow.bot, flow.code.is_empty()), ("code", true, false));
        area::apply(&mut w, Action::IdentityApprove {}, None);
        w.tick();
        w.tick(); // the read that follows a save
        let g = page(&w).github.unwrap();
        assert_eq!(g.flow.as_ref().map(|f| f.stage.as_str()), Some("connected"), "{:?}", g.error);
        assert_eq!(g.accounts.iter().filter(|a| a.kind == "bot login").count(), 2, "the new bot login is listed");

        // A login that GitHub no longer accepts says so, and Reconnect replaces it.
        area::apply(&mut w, Action::IdentityCancel {}, None);
        area::apply(&mut w, Action::IdentityBreak {}, None);
        let ended = page(&w).github.unwrap().ended.expect("the banner");
        assert_eq!(ended.login, "you");
        area::apply(&mut w, Action::IdentityReconnect { id: ended.id.clone() }, None);
        area::apply(&mut w, Action::IdentityApprove {}, None);
        w.tick();
        w.tick(); // the read that follows a save
        let g = page(&w).github.unwrap();
        assert!(g.ended.is_none(), "reconnected");
        assert!(g.accounts.iter().any(|a| a.id == ended.id), "the same secret, renewed in place");

        // Add a token: it is held to where it may be used, and the pasted text is cleared.
        area::apply(&mut w, Action::IdentityCancel {}, None);
        area::apply(&mut w, Action::IdentityAddToken {}, None);
        assert!(page(&w).github.unwrap().token_form);
        w.github_token = rune::TextEdit::new("ghp_secret");
        w.github_scope = rune::TextEdit::new("not a scope!");
        area::apply(&mut w, Action::IdentitySaveToken {}, None);
        assert!(w.github.error.as_deref().is_some_and(|e| e.contains("acme/web")), "a scope is needed");
        assert!(w.github_token.text.is_empty(), "the pasted token is not kept in the field");
        w.github_token = rune::TextEdit::new("ghp_secret");
        w.github_scope = rune::TextEdit::new("acme/web");
        area::apply(&mut w, Action::IdentitySaveToken {}, None);
        w.tick();
        w.tick(); // the read that follows a save
        let g = page(&w).github.unwrap();
        assert_eq!(
            by(&g, "github-acme-web").map(|a| (a.kind, a.orgs)),
            Some(("pasted token".into(), vec!["acme".into()]))
        );
        assert!(w.github_token.text.is_empty() && !g.token_form);
    }

    #[test]
    fn catalog_buttons_open_sheets_and_refuse_when_busy() {
        use super::super::settings::CredentialMode;
        let mut rt = runtime(catalog_window(Tab::Credentials), true);
        // The GitHub section above the list pushes the first Details… below the window's fold, so
        // the list's own button is pressed by its key.
        let list_button = rt.a11y_json().contains("\"Details…\"");
        assert!(list_button, "the list has a Details… button");
        let id = area::model(&rt.state).and_then(|m| m.catalog).unwrap().credentials[0].id.clone();
        area::apply(&mut rt.state, Action::OpenCredential { id, mode: CredentialMode::Details }, None);
        let e = rt.state.credentials.editor.as_ref().expect("the credential sheet");
        assert!(e.mode == crate::credentials::Mode::Details);

        let mut w = catalog_window(Tab::Credentials);
        let id = area::model(&w).and_then(|m| m.catalog).unwrap().credentials[0].id.clone();
        area::apply(&mut w, Action::OpenCredential { id: "nowhere".into(), mode: CredentialMode::Delete }, None);
        assert!(w.credentials.editor.is_none(), "opened an unknown credential");
        w.catalog.busy = true;
        area::apply(&mut w, Action::OpenCredential { id: id.clone(), mode: CredentialMode::Delete }, None);
        assert!(w.credentials.editor.is_none(), "opened while busy");
        w.catalog.busy = false;
        area::apply(&mut w, Action::OpenCredential { id, mode: CredentialMode::Delete }, None);
        assert!(w.credentials.editor.as_ref().is_some_and(|e| e.mode == crate::credentials::Mode::Delete));

        let mut w = catalog_window(Tab::Harnesses);
        let page = area::model(&w).and_then(|m| m.catalog).unwrap();
        assert!(page.harnesses.iter().filter(|h| h.is_default).count() <= 1);
        w.catalog.busy = true;
        area::apply(&mut w, Action::RefreshCatalog {}, None);
        assert!(w.catalog.busy && w.catalog.error.is_none());
    }

    /// Credentials, with the demo token's sheet open on its loaded details.
    fn credential_window() -> Settings {
        use super::super::settings::CredentialMode;
        let mut w = catalog_window(Tab::Credentials);
        let id = area::model(&w).and_then(|m| m.catalog).unwrap().credentials[0].id.clone();
        area::apply(&mut w, Action::OpenCredential { id, mode: CredentialMode::Details }, None);
        w.tick();
        assert!(w.credentials.editor.as_ref().is_some_and(|e| !e.original.is_null()), "the details loaded");
        w
    }

    fn credential(f: impl Fn(&mut crate::credentials::Editor)) -> impl Fn() -> Settings {
        move || {
            let mut w = credential_window();
            let e = w.credentials.editor.as_mut().unwrap();
            // The default expiry is a day from now; pin it so both renders agree.
            e.expiry = rune::TextEdit::new("2030-01-01T00:00:00Z");
            f(e);
            w
        }
    }

    const PEER: &str = "d1-abcdefg-hijkmnp-qrstvwx-yz01234-56789ab-cdefghj-kmnpqrs-tvwxyz0";

    #[test]
    fn scene_connection_editor() {
        let mut w = two_computers();
        w.edit(None);
        let e = w.editor.as_mut().unwrap();
        e.enrollment = true;
        e.peer_id = Some(PEER.into());
        e.tested = Some("Lab".into());
        let a11y = scene(w);
        says(&a11y, &["Add connection", "Remote computer", "Authorize this computer", PEER, "Copy Enrollment Command"]);
        says(&a11y, &["Connection to Lab verified", "Save now and finish setup later.", "connection-save"]);
    }

    /// In a short window the editor's body scrolls with the wheel and the buttons stay put.
    #[test]
    fn the_connection_editor_body_scrolls_and_its_buttons_stay_pinned() {
        let mut w = two_computers();
        w.edit(None);
        w.editor.as_mut().unwrap().enrollment = true;
        let mut rt = Runtime::new(w, crate::ui::settings::view, (640.0, 400.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let at = |rt: &Runtime<Settings>, key: &str| rt.find(key).unwrap_or_else(|| panic!("no {key}")).1;
        let (address, save) = (at(&rt, "connection-address"), at(&rt, "connection-save"));
        let (x, y) = rt.find("connection-address").unwrap();
        rt.wheel(x, y, -300.0);
        for i in 0..30 {
            rt.frame(1.0 + f64::from(i) * 0.02);
        }
        assert!(at(&rt, "connection-address") < address - 20.0, "the body scrolled");
        assert_eq!(at(&rt, "connection-save"), save, "Save stays where it was");
    }

    #[test]
    fn the_editor_toggles_and_types_through_the_script() {
        let mut w = two_computers();
        w.edit(None);
        let mut rt = runtime(w, true);
        press(&mut rt, "enrollment");
        assert!(rt.state.editor.as_ref().unwrap().enrollment);
        press(&mut rt, "advanced");
        assert!(rt.state.editor.as_ref().unwrap().advanced);
        press(&mut rt, "direct-only");
        assert!(rt.state.editor.as_ref().unwrap().direct_only);
        press(&mut rt, "connection-name");
        rt.paste("Studio");
        rt.frame(1.0);
        assert_eq!(rt.state.editor.as_ref().unwrap().name.text, "Studio");
        says(&rt.a11y_json(), &["Show My Peer ID"]);

        // Refusals: no editor, or an identity already loading.
        let mut w = two_computers();
        area::apply(&mut w, Action::ToggleAdvanced {}, None);
        assert!(w.editor.is_none());
        w.edit(None);
        w.editor.as_mut().unwrap().loading_identity = true;
        area::apply(&mut w, Action::ShowPeerId {}, None);
        assert!(w.editor.as_ref().unwrap().peer_id.is_none());
    }

    #[test]
    fn scene_credential_sheet() {
        says(
            &scene(credential_window()),
            &["Credential details", "GitHub token", "Shared project credential · token", "Edit routes…"],
        );
        says(&scene(credential_window()), &["GET api.github.com/repos/example/project/**", "credential-save"]);
        let w = credential(|e| e.mode = crate::credentials::Mode::Delete)();
        says(&scene(w), &["Delete credential?", "Delete GitHub token from this server?", "credential-delete"]);
    }

    #[test]
    fn the_credential_sheet_presses_and_types_through_the_script() {
        use crate::credentials::Mode;
        let mut rt = runtime(credential_window(), true);
        press(&mut rt, "credential-limit");
        rt.paste("1");
        rt.frame(1.0);
        assert_eq!(rt.state.credentials.editor.as_ref().unwrap().limit.text, "288001");
        press(&mut rt, "credential-edit-routes");
        assert!(rt.state.credentials.editor.as_ref().unwrap().mode == Mode::EditRoutes);
        says(&rt.a11y_json(), &["Edit routes", "Enter one Discobox route per line.", "Use these routes"]);

        let mut rt = runtime(credential(|e| e.mode = Mode::Rotate)(), true);
        press(&mut rt, "credential-expiry-toggle");
        assert!(rt.state.credentials.editor.as_ref().unwrap().expires);
        says(&rt.a11y_json(), &["Expires", "credential-expiry"]);

        // Refusals: routes on another step, routes it can't edit, and the expiry while busy.
        let mut w = credential(|e| e.mode = Mode::Rotate)();
        area::apply(&mut w, Action::EditCredentialRoutes {}, None);
        assert!(w.credentials.editor.as_ref().unwrap().mode == Mode::Rotate);
        let mut w = credential(|e| e.routes_valid = false)();
        area::apply(&mut w, Action::EditCredentialRoutes {}, None);
        assert!(w.credentials.editor.as_ref().unwrap().mode == Mode::Details);
        let mut w = credential(|e| {
            e.mode = Mode::Rotate;
            e.busy = true;
        })();
        area::apply(&mut w, Action::ToggleCredentialExpiry {}, None);
        assert!(!w.credentials.editor.as_ref().unwrap().expires);
        let mut w = credential_window();
        area::apply(&mut w, Action::ToggleCredentialExpiry {}, None);
        assert!(!w.credentials.editor.as_ref().unwrap().expires, "toggled the expiry outside Rotate");
    }

    #[test]
    fn the_credential_model_never_carries_the_token() {
        let w = credential(|e| {
            e.mode = crate::credentials::Mode::Rotate;
            e.token = rune::TextEdit::new("ghp_secret_value");
        })();
        let model = area::credential_sheet(w.credentials.editor.as_ref().unwrap());
        let json = serde_json::to_string(&model).unwrap();
        assert!(!json.contains("ghp_secret_value"), "{json}");
    }

    #[test]
    fn scene_remove_dialog() {
        let mut w = two_computers();
        w.removing = Some(0);
        says(&scene(w), &["Remove saved computer?", "Remove Lab? This removes the saved address.", "remove-confirm"]);
    }

    #[test]
    fn a_tab_press_switches_the_page() {
        let mut rt = runtime(window(Tab::Appearance), true);
        press(&mut rt, "tab-diagnostics");
        assert_eq!(rt.state.tab, Tab::Diagnostics);
        says(&rt.a11y_json(), &["Automatic refresh"]);
        let tabs = area::tabs_model(&rt.state).tabs;
        assert_eq!(tabs.iter().filter(|t| t.selected).count(), 1);
    }

    #[test]
    fn typing_in_a_keybinding_field_edits_its_draft_and_shows() {
        let mut w = window(Tab::Keybindings);
        let id = w.shortcut_drafts[0].0.id();
        w.shortcut_drafts[0].1 = rune::TextEdit::new("");
        let mut rt = runtime(w, true);
        press(&mut rt, &format!("shortcut-{id}"));
        rt.paste("mod+shift+y");
        rt.frame(1.0);
        assert_eq!(rt.state.shortcut_drafts[0].1.text, "mod+shift+y");
        // The script drew again with the new text: the slot isn't stale. (A focused field is
        // left out of the accessibility tree, so look once focus moves on.)
        rt.pointer_down(8.0, 300.0);
        rt.pointer_up(8.0, 300.0);
        rt.frame(1.5);
        says(&rt.a11y_json(), &["\"v\":\"mod+shift+y\""]);
        let k = area::model(&rt.state).and_then(|m| m.keybindings).unwrap();
        assert_eq!(k.can_save, rt.state.keybindings_valid() && rt.state.keybindings_changed());
    }

    #[test]
    fn keybindings_save_only_valid_changed_drafts() {
        let mut w = window(Tab::Keybindings);
        let saved = w.prefs.app_shortcuts.clone();
        area::apply(&mut w, Action::SaveKeybindings {}, None);
        assert_eq!(w.prefs.app_shortcuts, saved, "saved unchanged drafts");
        w.shortcut_drafts[0].1 = rune::TextEdit::new("shift+q");
        assert!(!w.keybindings_valid());
        area::apply(&mut w, Action::SaveKeybindings {}, None);
        assert_eq!(w.prefs.app_shortcuts, saved, "saved invalid drafts");
        let k = area::model(&w).and_then(|m| m.keybindings).unwrap();
        assert!(!k.can_save && k.shortcuts[0].error.is_some());
        area::apply(&mut w, Action::RestoreKeybindings {}, None);
        assert!(w.keybindings_valid());
        assert_eq!(w.shortcut_drafts[0].1.text, w.shortcut_drafts[0].0.default_chord());
    }

    #[test]
    fn settings_apply_rechecks_what_the_page_disables() {
        let mut w = window(Tab::Diagnostics);
        area::apply(&mut w, Action::SetPref { pref: Pref::ConfirmShellClose, on: false }, None);
        assert!(!w.prefs.confirm_shell_close);
        area::apply(&mut w, Action::SetTheme { theme: Theme::Light }, None);
        assert_eq!(w.prefs.app_appearance, crate::theme::Appearance::Light);
        // Manual refresh fixes the finer pauses on.
        area::apply(&mut w, Action::SetPref { pref: Pref::ManualRefresh, on: true }, None);
        area::apply(&mut w, Action::SetPref { pref: Pref::PauseUsage, on: true }, None);
        assert!(!w.prefs.discobox_refresh_policy.pause_usage, "a disabled switch changed");
        area::apply(&mut w, Action::SetPref { pref: Pref::ManualRefresh, on: false }, None);
        area::apply(&mut w, Action::SetPref { pref: Pref::PauseUsage, on: true }, None);
        assert!(w.prefs.discobox_refresh_policy.pause_usage);
        // The launch override is only ever cleared, and only while this launch has it.
        area::apply(&mut w, Action::SetPref { pref: Pref::GuestReadsOverride, on: true }, None);
        assert!(!w.prefs.disable_automatic_guest_reads);
        w.prefs.disable_automatic_guest_reads = true;
        area::apply(&mut w, Action::SetPref { pref: Pref::GuestReadsOverride, on: false }, None);
        assert!(w.prefs.disable_automatic_guest_reads, "cleared without a launch override");
        w.launch_guest_reads_disabled = true;
        area::apply(&mut w, Action::SetPref { pref: Pref::GuestReadsOverride, on: false }, None);
        assert!(!w.prefs.disable_automatic_guest_reads);
        // Actions for the main window do nothing here.
        area::apply(&mut w, Action::ToggleUsage {}, None);
        assert!(area::model(&w).is_some());
        for tab in Tab::ALL {
            w.tab = tab;
            assert!(area::model(&w).is_some(), "{tab:?} has no scripted model");
        }
    }

    #[test]
    fn settings_switches_and_buttons_act_through_the_script() {
        let mut rt = runtime(window(Tab::Appearance), true);
        let before = rt.state.prefs.confirm_shell_close;
        press(&mut rt, "confirm-shell-close");
        assert_eq!(rt.state.prefs.confirm_shell_close, !before);
        press(&mut rt, "appearance-theme-2");
        assert_eq!(rt.state.prefs.app_appearance, crate::theme::Appearance::Dark);

        let mut w = window(Tab::Diagnostics);
        w.prefs.discobox_refresh_policy.manual = true;
        w.prefs.disable_terminal_recovery = true;
        let mut rt = runtime(w, true);
        press(&mut rt, "pause-details");
        assert!(!rt.state.prefs.discobox_refresh_policy.pause_details, "a disabled switch pressed");
        press(&mut rt, "restore-refresh");
        let p = &rt.state.prefs;
        assert!(!p.discobox_refresh_policy.manual && !p.disable_terminal_recovery);
    }

    #[test]
    fn scene_settings_pages() {
        let a11y = scene(window(Tab::Appearance));
        says(&a11y, &["Theme", "Confirm before closing a shell", "Show compact rail", "confirm-shell-close"]);
        let mut w = window(Tab::Notifications);
        w.notification_test = Some(Err("blocked".into()));
        says(
            &scene(w),
            &["Approval notifications", "Test Notification", "Couldn’t send the test notification: blocked"],
        );
        let a11y = scene(window(Tab::Diagnostics));
        says(&a11y, &["Demo computer", "1 in flight · 12 finished · 2 cancelled", "Restore normal refresh"]);
        never_says(&a11y, &["Clear launch override for next launch", "Iroh identity"]);
        let mut w = window(Tab::Diagnostics);
        w.launch_guest_reads_disabled = true;
        w.prefs.disable_automatic_guest_reads = true;
        w.legacy_identity_used = true;
        says(&scene(w), &["Clear launch override for next launch", "Iroh identity"]);
        // With no secure store, the identity file is named, and where it is.
        crate::net::identity::TEST_FILE.with(|f| *f.borrow_mut() = Some("/state/discobox/desktop-identity.pem".into()));
        let a11y = scene(window(Tab::Diagnostics));
        says(&a11y, &["Iroh identity", "kept in a private file: /state/discobox/desktop-identity.pem"]);
        assert!(crate::settings::diagnostics_text(&window(Tab::Diagnostics)).contains(
            "Key: kept in /state/discobox/desktop-identity.pem because the OS secure store was unavailable."
        ));
        crate::net::identity::TEST_FILE.with(|f| *f.borrow_mut() = None);
        // A computer that failed to connect says which step, the route tried and the error.
        let mut w = window(Tab::Diagnostics);
        w.hosts[0].status = crate::settings::RowStatus::Issue;
        let error = crate::client::ClientError::new("The store is locked").step(crate::net::diagnosis::Step::KeyRead);
        w.hosts[0].diagnosis = Some(crate::net::diagnosis::report("https://lab.example.com", &error));
        let a11y = scene(w);
        says(&a11y, &["Connections", "Connection issue", "Copy Diagnostics", "Reveal diagnostics log", "Route: "]);
        says(&a11y, &["Step that failed: Key store: reading the key", "Route tried: HTTPS https://lab.example.com"]);
        says(&a11y, &["Error: The store is locked"]);
        let mut w = window(Tab::Diagnostics);
        w.hosts[0].diagnosis = Some("Step that failed: Route: reaching the server".into());
        let text = crate::settings::diagnostics_text(&w);
        assert!(text.starts_with("Discobox ") && text.contains("Route: ") && text.contains("Step that failed: Route"));
        let a11y = scene(window(Tab::Keybindings));
        says(&a11y, &["App Shortcuts · No Leader Required", "Start a command with", "Control–A", "Save Keybindings"]);
        says(&a11y, &["\"o\":\"textbox\"", "Restore Defaults"]);
        let a11y = scene(two_computers());
        says(&a11y, &["Demo computer (This computer)", "\"t\":\"Lab\""]);
        says(&a11y, &["Add Connection", "This computer’s name", "Show Boxes returns to the main window"]);
    }

    // ---- The harness window (`harness.rs`, `psycho/settings/harness.tsx`) ----------------------

    const HARNESS_SIZE: (u32, u32) = (760, 700);

    /// The demo agent's window, saving from the running demo-ui box.
    fn harness() -> Settings {
        let mut w = catalog_window(Tab::Harnesses);
        w.open_harness("demo-harness".into(), "Demo agent".into(), Some("demo-ui".into()));
        w.tick();
        assert!(w.harness_manager.current.as_ref().is_some_and(|m| !m.details.is_null()), "the details loaded");
        w
    }

    /// The same, reviewing the box's changes.
    fn harness_review() -> Settings {
        let mut w = harness();
        w.review_harness();
        w.tick();
        assert!(w.harness_manager.current.as_ref().is_some_and(|m| m.preview.is_some()), "the changes loaded");
        w
    }

    fn manager(w: &mut Settings) -> &mut crate::harness_management::Manager {
        w.harness_manager.current.as_mut().unwrap()
    }

    fn with(w: impl Fn() -> Settings, f: impl Fn(&mut Settings)) -> impl Fn() -> Settings {
        move || {
            let mut w = w();
            f(&mut w);
            w
        }
    }

    fn harness_runtime(w: Settings) -> Runtime<Settings> {
        let size = (HARNESS_SIZE.0 as f32, HARNESS_SIZE.1 as f32);
        let mut rt = Runtime::new(w, crate::ui::settings::harness::window, size, Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        if let Some(error) = rt.state.psycho.script().error() {
            panic!("script error: {error}");
        }
        rt
    }

    #[test]
    fn scene_harness_window() {
        let a11y = harness_runtime(harness()).a11y_json();
        says(
            &a11y,
            &["Demo agent", "Saved login", "Agent subscription", "Enable Discobox API access", "harness-review"],
        );
        let a11y = harness_runtime(harness_review()).a11y_json();
        says(
            &a11y,
            &[
                "1 credential update · 1 file change",
                "Demo subscription",
                "Share these login and configuration changes",
            ],
        );
        let a11y = harness_runtime(with(harness_review, |w| manager(w).confirm_discard = true)()).a11y_json();
        says(&a11y, &["Discard unsaved changes?", "confirm-harness-discard"]);
    }

    #[test]
    fn the_harness_window_presses_through_the_script() {
        let mut rt = harness_runtime(harness());
        press(&mut rt, "binding-login");
        assert_eq!(manager(&mut rt.state).expanded.as_deref(), Some("binding-login"));
        says(&rt.a11y_json(), &["Login saved · Refreshable OAuth", "Environment variable · AGENT_TOKEN"]);
        press(&mut rt, "binding-login");
        assert_eq!(manager(&mut rt.state).expanded, None);
        let before = rt.state.harness_default_enabled();
        press(&mut rt, "manager-default");
        assert_ne!(rt.state.harness_default_enabled(), before, "the switch's row toggles the default");
        rt.state.tick();
        rt.frame(2.0);
        press(&mut rt, "harness-review");
        rt.state.tick();
        assert!(manager(&mut rt.state).preview.is_some(), "Review changes loads the box's changes");

        let mut rt = harness_runtime(harness_review());
        press(&mut rt, "change-0");
        assert_eq!(manager(&mut rt.state).expanded.as_deref(), Some("change-0"));
        press(&mut rt, "reviewed-harness");
        assert!(manager(&mut rt.state).reviewed);
    }

    #[test]
    fn the_harness_window_refuses_what_its_body_disables() {
        use super::super::harness;
        // A section the body doesn't show, and the review's toggle on the overview.
        let mut w = harness();
        harness::apply(&mut w, Action::ToggleHarnessSection { key: "change-9".into() }, None);
        assert_eq!(manager(&mut w).expanded, None);
        harness::apply(&mut w, Action::ToggleHarnessReviewed {}, None);
        assert!(!manager(&mut w).reviewed);
        // Busy: nothing toggles, loads or opens.
        let mut w = harness();
        manager(&mut w).busy = true;
        let before = w.harness_default_enabled();
        harness::apply(&mut w, Action::ToggleHarnessManagerDefault {}, None);
        harness::apply(&mut w, Action::ReviewHarness {}, None);
        assert_eq!(w.harness_default_enabled(), before);
        assert!(manager(&mut w).preview.is_none());
        // A legacy harness can't review from a box.
        let mut w = harness();
        manager(&mut w).details["harness"]["configured"] = serde_json::json!(true);
        harness::apply(&mut w, Action::ReviewHarness {}, None);
        w.tick();
        assert!(manager(&mut w).preview.is_none());
        // While reviewing, the overview's actions don't apply; the toggle does once saveable.
        let mut w = harness_review();
        let before = w.harness_default_enabled();
        harness::apply(&mut w, Action::ToggleHarnessManagerDefault {}, None);
        assert_eq!(w.harness_default_enabled(), before);
        harness::apply(&mut w, Action::ToggleHarnessReviewed {}, None);
        assert!(manager(&mut w).reviewed);
        manager(&mut w).preview.as_mut().unwrap()["changes"] = serde_json::json!({"state": "idle"});
        harness::apply(&mut w, Action::ToggleHarnessReviewed {}, None);
        assert!(manager(&mut w).reviewed, "toggled with nothing to save");
        // With no harness open, nothing runs.
        let mut w = catalog_window(Tab::Harnesses);
        harness::apply(&mut w, Action::ToggleHarnessManagerDefault {}, None);
        assert!(w.harness_manager.current.is_none());
    }

    /// Typed text has ink in the light theme in Connections and its editor.
    #[test]
    fn typed_text_shows_in_light_connections() {
        use crate::ui::parity;
        let Some(gpu) = parity::gpu() else { return };
        let mut w = two_computers();
        w.computer_name = rune::TextEdit::new("Studio Mac");
        let system_name = w.system_computer_name;
        let frame = parity::render_view(&gpu, w, crate::ui::settings::view, SIZE, false);
        parity::keep("light-typed-connections", &frame);
        let mut seen = vec![("computer-name", parity::darkest_in(&frame, system_name))];

        let mut w = two_computers();
        w.edit(None);
        let e = w.editor.as_mut().unwrap();
        e.name = rune::TextEdit::new("Studio");
        e.address = rune::TextEdit::new("discobox://d1-lab");
        e.relays = rune::TextEdit::new("https://relay.example.test");
        e.advanced = true;
        let frame = parity::render_view(&gpu, w, crate::ui::settings::view, SIZE, false);
        parity::keep("light-typed-editor", &frame);
        // The name field is focused, which leaves it out of the tree; the relays field is the same
        // `field`.
        for key in ["Server address", "Optional, comma-separated"] {
            seen.push((key, parity::darkest_in(&frame, key)));
        }
        let invisible: Vec<String> = seen
            .into_iter()
            .map(|(key, darkest)| (key, darkest.unwrap_or_else(|| panic!("no text box {key}"))))
            .filter(|(_, darkest)| *darkest >= 128)
            .map(|(key, darkest)| format!("{key} (darkest {darkest})"))
            .collect();
        assert!(invisible.is_empty(), "typed text is invisible in light: {}", invisible.join(", "));
    }
}

// The Commands sheet (`commands.rs`, `psycho/commands/sheet.tsx`).
mod commands_sheet {
    use super::*;
    use crate::keys::{AppAction, Command};

    fn open() -> State {
        let mut s = demo("demo-ui", "services");
        s.commands_open = true;
        s
    }

    #[test]
    fn scene_commands_sheet() {
        let a11y = super::scene(open());
        says(&a11y, &["Workspace commands", "Press these shortcuts directly; no leader needed.", "Leader shortcuts"]);
        says(&a11y, &[AppAction::ALL[0].title(), "Show Commands", "Done"]);
        let mut s = open();
        s.shortcuts.0.insert(AppAction::ALL[0], String::new());
        let m = super::commands::model(&s);
        assert_eq!(m.shortcuts[0].keys, "—");
        assert_eq!(m.commands.len(), Command::ALL.len());
    }

    #[test]
    fn a_leader_command_closes_the_sheet_and_runs() {
        let mut rt = runtime(open());
        rt.frame(0.25);
        let Some((x, y)) = rt.find("command-Tools") else { panic!("no command-Tools in {}", rt.a11y_json()) };
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.5);
        assert!(!rt.state.commands_open, "Tools left the sheet open");
        // Refused once the sheet is closed.
        let mut s = demo("demo-ui", "services");
        super::commands::apply(&mut s, Action::RunCommand { command: Command::Help }, None);
        assert!(!s.commands_open);
    }
}

// The Pool resources sheet (`psycho/pool/sheet.tsx`).

/// The demo with the Pool resources sheet open; `start` wakes the stopped demo box first.
fn pool_sheet(start: bool) -> State {
    let mut s = demo("demo-ui", "services");
    if start {
        s.box_action(&BoxRef::new("demo", "demo-api"), "start", None);
        s.tick(0.0);
        s.notice = None;
    }
    s.open_pool_resources("demo");
    s.tick(0.0);
    s
}

/// A named way to build a pool sheet state.
type PoolScene = (&'static str, Box<dyn Fn() -> State>);

fn pool_scenes() -> Vec<PoolScene> {
    vec![
        ("pool-running", Box::new(|| pool_sheet(true))),
        (
            "pool-running-light",
            Box::new(|| {
                let mut s = pool_sheet(true);
                s.prefs.app_appearance = crate::theme::Appearance::Light;
                s
            }),
        ),
        ("pool-stopped", Box::new(|| pool_sheet(false))),
        (
            "pool-selected",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.toggle_resource_box("demo-ui".into());
                s
            }),
        ),
        (
            "pool-sorted-by-cpu",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().sort = crate::resources::Sort::Cpu;
                s
            }),
        ),
        (
            "pool-confirm-stop",
            Box::new(|| {
                let mut s = pool_sheet(true);
                s.toggle_resource_box("demo-api".into());
                s.review_pool_action(false);
                s
            }),
        ),
        (
            "pool-confirm-clear",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.review_pool_action(true);
                s
            }),
        ),
        (
            "pool-confirm-clear-light",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.prefs.app_appearance = crate::theme::Appearance::Light;
                s.review_pool_action(true);
                s
            }),
        ),
        (
            "pool-busy",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().busy = true;
                s
            }),
        ),
        (
            "pool-reading",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let r = s.pool_resources.as_mut().unwrap();
                r.snapshot.pools.clear();
                r.busy = true;
                s
            }),
        ),
        (
            "pool-none",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().snapshot.pools.clear();
                s
            }),
        ),
        (
            "pool-error-and-notice",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let r = s.pool_resources.as_mut().unwrap();
                r.error = Some("The server answered 500".into());
                r.notice = Some("2 boxes stopped.".into());
                s
            }),
        ),
        (
            "pool-notice-reconnected",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.pool_resources.as_mut().unwrap().notice = Some("Caches cleared. 1 boxes stopped.".into());
                s.hosts[0].generation += 1;
                s
            }),
        ),
        (
            "pool-reconnected-confirm",
            Box::new(|| {
                let mut s = pool_sheet(false);
                s.review_pool_action(true);
                s.hosts[0].generation += 1;
                s
            }),
        ),
        (
            "pool-not-demo-unplaced",
            Box::new(|| {
                let mut s = pool_sheet(false);
                let mut unplaced = s.hosts[0].boxes[0].clone();
                unplaced.id = "elsewhere".into();
                unplaced.pool_id = None;
                s.hosts[0].boxes.push(unplaced);
                let r = s.pool_resources.as_mut().unwrap();
                r.demo = false;
                assert!(r.snapshot.pools.len() > 1);
                s
            }),
        ),
    ]
}

/// The accessibility item whose text starts with `label`.
fn item(a11y: &str, label: &str) -> serde_json::Value {
    let items: Vec<serde_json::Value> = serde_json::from_str(a11y).unwrap();
    items
        .into_iter()
        .find(|i| i["t"].as_str().is_some_and(|t| t.starts_with(label)))
        .unwrap_or_else(|| panic!("no {label:?} in {a11y}"))
}

#[test]
fn scene_pool_resources() {
    let a11y = scene(pool_sheet(false));
    says(&a11y, &["Pool resources", "Pool · Development…", "Network & Trust…", "Sort by Disk…", "Healthy"]);
    says(&a11y, &["Boxes in this pool", "Stop Selected…", "Clear Caches…", "Close", "Refresh"]);
    // Two boxes fit: no note about hidden rows.
    never_says(&a11y, &["Showing", "Scroll this window"]);
    // The stopped box is listed with its disk, idle, and can't be selected.
    let stopped = item(&a11y, "Review API pagination, lead Native macOS workspace");
    assert_eq!((stopped["o"].as_str(), stopped["dis"].as_bool()), (Some("checkbox"), Some(true)), "{stopped}");
    let rows = pool::model(&pool_sheet(false), 850.0).pool.unwrap().boxes;
    let row = |id: &str| rows.iter().find(|b| b.id == id).unwrap();
    let api = row("demo-api");
    assert_eq!(
        (api.running, api.cpu.as_str(), api.memory.as_str(), api.disk.as_str()),
        (false, "Idle", "Idle", "5.0 GiB")
    );
    let ui = row("demo-ui");
    assert_eq!(
        (ui.running, ui.cpu.as_str(), ui.memory.as_str(), ui.disk.as_str()),
        (true, "1.20 cores", "2.0 GiB", "3.0 GiB")
    );
    let running = item(&a11y, "Native macOS workspace");
    assert_eq!(running["o"], "checkbox");
    assert!(running["dis"].is_null(), "{running}");
    assert_eq!(item(&a11y, "Stop Selected…")["dis"], true);

    let mut s = pool_sheet(false);
    s.toggle_resource_box("demo-ui".into());
    let details = pool::model(&s, 850.0).pool.unwrap().boxes.into_iter().find(|b| b.id == "demo-ui").unwrap().details;
    assert_eq!(
        details.map(|d| (d.sources, d.data, d.resident)),
        Some(("1.0 GiB".into(), "2.0 GiB".into(), "1.5 GiB".into()))
    );
    let a11y = scene(s);
    assert!(item(&a11y, "Stop Selected…")["dis"].is_null());
}

#[test]
fn scene_pool_resources_states() {
    for (name, make) in pool_scenes() {
        let a11y = scene(make());
        match name {
            "pool-confirm-stop" => {
                says(&a11y, &["Stop selected boxes?", "Stop the selected demo boxes.", "Stop Boxes", "Cancel"])
            }
            "pool-confirm-clear" => {
                says(&a11y, &["Clear pool caches?", "Demo computer · Development", "Stop Boxes & Clear Caches"])
            }
            "pool-reading" => says(&a11y, &["Reading stored pool reports…"]),
            "pool-none" => says(&a11y, &["No pools reported."]),
            "pool-error-and-notice" => says(&a11y, &["The server answered 500", "2 boxes stopped.", "Stale"]),
            "pool-notice-reconnected" => says(
                &a11y,
                &["Caches cleared. 1 boxes stopped.", "The computer reconnected. Reopen this view to continue."],
            ),
            "pool-not-demo-unplaced" => {
                says(&a11y, &["1 boxes have no reported pool."]);
                never_says(&a11y, &["Stop Selected…", "Clear Caches…"]);
            }
            _ => {}
        }
    }
}

#[test]
fn the_scripted_pool_sheet_selects_stops_and_opens_menus() {
    let mut rt = runtime(pool_sheet(false));
    // A stopped box can't be selected; a running one can, and Stop stops it.
    press(&mut rt, "pool-box-demo-api");
    assert!(rt.state.pool_resources.as_ref().unwrap().selected.is_empty());
    press(&mut rt, "pool-box-demo-ui");
    assert!(rt.state.pool_resources.as_ref().unwrap().selected.contains("demo-ui"));
    press(&mut rt, "pool-stop");
    assert!(rt.state.pool_resources.as_ref().unwrap().confirm.is_some());
    press(&mut rt, "pool-confirm");
    for _ in 0..3 {
        rt.state.tick(2.0);
    }
    rt.invalidate();
    let r = rt.state.pool_resources.as_ref().unwrap();
    assert!(r.confirm.is_none());
    assert_eq!(r.notice.as_deref(), Some("1 boxes stopped."));
    assert!(rt.state.resource_boxes().iter().all(|b| !b.is_running()));

    press(&mut rt, "pool-sort");
    assert!(rt.popup_menu().unwrap().find("CPU").is_some());
    rt.resolve_popup(Some("CPU")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.pool_resources.as_ref().unwrap().sort, crate::resources::Sort::Cpu);
    // Network & Trust is the Rust page; Close goes back, and Close again closes the sheet.
    press(&mut rt, "pool-network");
    rt.state.tick(3.0);
    rt.invalidate();
    rt.frame(rt.state.now + 0.03);
    let r = rt.state.pool_resources.as_ref().unwrap();
    assert!(r.network.is_some(), "busy {} error {:?} current {}", r.busy, r.error, rt.state.pool_resources_current());
    assert!(rt.a11y_json().contains("Pool network & trust"));
    press(&mut rt, "pool-close");
    assert!(rt.state.pool_resources.as_ref().unwrap().network.is_none());
    press(&mut rt, "select-pool");
    rt.resolve_popup(Some("remote")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.pool_resources.as_ref().unwrap().pool.as_deref(), Some("remote"));

    press(&mut rt, "pool-close");
    assert!(rt.state.pool_resources.is_none());
}

#[test]
fn pool_actions_are_checked_again() {
    for refused in [
        r#"{"type":"togglePoolBox"}"#,
        r#"{"type":"togglePoolBox","id":"demo-ui","host":"demo"}"#,
        r#"{"type":"commitPool","ids":["demo-ui"]}"#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
    let mut s = pool_sheet(false);
    // A stopped box isn't selectable, and nothing selected means nothing to stop.
    apply(&mut s, Action::TogglePoolBox { id: "demo-api".into() }, None);
    apply(&mut s, Action::TogglePoolBox { id: "unknown".into() }, None);
    apply(&mut s, Action::ReviewPoolStop {}, None);
    assert!(s.pool_resources.as_ref().unwrap().selected.is_empty());
    assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
    // Busy or reconnected: no network read, no confirmation, no commit.
    s.pool_resources.as_mut().unwrap().busy = true;
    apply(&mut s, Action::PoolNetwork {}, None);
    apply(&mut s, Action::ReviewPoolClear {}, None);
    apply(&mut s, Action::ClosePool {}, None);
    let r = s.pool_resources.as_ref().unwrap();
    assert!(r.network.is_none() && r.confirm.is_none());
    s.pool_resources.as_mut().unwrap().busy = false;
    s.hosts[0].generation += 1;
    apply(&mut s, Action::PoolNetwork {}, None);
    apply(&mut s, Action::ReviewPoolClear {}, None);
    let r = s.pool_resources.as_ref().unwrap();
    assert!(r.network.is_none() && r.confirm.is_none());
    // Outside the demo, Stop and Clear Caches are refused.
    let mut s = pool_sheet(false);
    s.pool_resources.as_mut().unwrap().demo = false;
    apply(&mut s, Action::TogglePoolBox { id: "demo-ui".into() }, None);
    apply(&mut s, Action::ReviewPoolStop {}, None);
    apply(&mut s, Action::ReviewPoolClear {}, None);
    assert!(s.pool_resources.as_ref().unwrap().confirm.is_none());
}

// The task rail's task list (`psycho/tasks/list.tsx`).

/// The demo's lead `demo-ui` with its task pane closed and the rail showing, plus `extra`
/// boxes (JSON, as the inventory lists them) edited in before the rail is read.
fn rail_with(edit: impl FnOnce(&mut Vec<crate::model::Sandbox>)) -> State {
    let mut s = demo("demo-ui", "services");
    s.prefs.inspector_open = false;
    edit(&mut s.edit_host_inventory("demo").expect("the demo").boxes);
    s.open_lead(BoxRef::new("demo", "demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s
}

fn rail() -> State {
    rail_with(|_| {})
}

fn sandbox(json: serde_json::Value) -> crate::model::Sandbox {
    serde_json::from_value(json).expect("a sandbox")
}

/// A task box under `demo-ui`.
fn task(id: &str, name: &str, tags: serde_json::Value, runtime: serde_json::Value) -> crate::model::Sandbox {
    sandbox(serde_json::json!({
        "id": id, "projectId": "demo", "parentSandboxId": "demo-ui", "displayName": name,
        "runtime": runtime, "meta": {"tags": tags}, "poolId": "local",
    }))
}

fn running(message: Option<&str>) -> serde_json::Value {
    let program =
        message.map_or(serde_json::json!({"state": "idle"}), |m| serde_json::json!({"state": "working", "msg": m}));
    serde_json::json!({
        "state": "ready", "runtimeState": "running",
        "agentStatus": {"sessions": [{"primary": true, "execStatus": "running", "programStatus": program}]},
    })
}

/// Tasks with every kind of light, and links of every kind.
fn busy_rail() -> State {
    rail_with(|boxes| {
        let repo = serde_json::json!({"repo": "acme/discobox", "issue": "12", "pr": "18", "job": "implement"});
        boxes.push(task("task-working", "Implement pagination", repo, running(Some("Writing the cursor tests"))));
        boxes.push(task(
            "task-idle",
            "Update the docs",
            serde_json::json!({"repo": "acme/discobox", "pr": "21"}),
            running(None),
        ));
        boxes.push(task(
            "task-failed",
            "Bump the toolchain",
            serde_json::json!({"repo": "../escape", "pr": "10"}),
            serde_json::json!({"state": "failed", "errorMessage": "Source delivery needs attention."}),
        ));
    })
}

/// The lead's own issue, with no task boxes.
fn rail_without_tasks() -> State {
    rail_with(|boxes| {
        boxes.retain(|b| b.id != "demo-api");
        let lead = boxes.iter_mut().find(|b| b.id == "demo-ui").expect("the lead");
        let tags = lead.meta.get_or_insert_default().tags.get_or_insert_default();
        tags.insert("repo".into(), "acme/discobox".into());
        tags.insert("issue".into(), "7".into());
    })
}

fn needs_you_rail() -> State {
    let mut s = rail();
    let client = crate::client::DemoClient::new(false);
    client.set_worker_approval_pending(true);
    s.hosts[0].client = std::sync::Arc::new(client);
    s.refresh_approvals();
    s.tick(0.0);
    s
}

fn s_family(s: &State) -> std::rc::Rc<crate::work::Family> {
    s.selected_family().expect("the lead's family")
}

fn light(s: &mut State) {
    s.prefs.app_appearance = crate::theme::Appearance::Light;
}

#[test]
fn scene_task_rail() {
    let a11y = scene(rail());
    says(&a11y, &["Tasks · 1", "Native macOS workspace", "Services", "Review API pagination", "Issue #12"]);
    says(&a11y, &["acme/discobox #12"]);
    let family = s_family(&rail());
    let m = tasks::model(&rail(), &family, false);
    assert_eq!(m.work.iter().flat_map(|w| &w.tasks).next().map(|c| c.note.as_str()), Some("review · Stopped"));
    never_says(&a11y, &["No child boxes reported."]);
    assert!(scene(rail()).contains("work.task.demo-api"), "the task card is keyed by its box");
}

#[test]
fn scene_task_rail_states() {
    let a11y = scene(busy_rail());
    says(&a11y, &["Tasks · 4", "Issue #12", "PR #18", "PR #21", "acme/discobox PR #21", "../escape PR #10"]);
    says(&a11y, &["Bump the toolchain", "Update the docs", "Implement pagination"]);
    let s = busy_rail();
    let m = tasks::model(&s, &s_family(&s), false);
    let cards: Vec<_> = m.work.iter().flat_map(|w| &w.tasks).collect();
    let working = cards.iter().find(|c| c.key.id == "task-working").expect("the working task");
    assert!(working.note.starts_with("implement · "), "{}", working.note);
    assert_eq!(working.activity.as_deref(), Some("Writing the cursor tests"));
    assert!(working.working);
    let failed = cards.iter().find(|c| c.key.id == "task-failed").expect("the failed task");
    assert_eq!(failed.light, boxes::Light::Error);
    assert!(failed.activity.is_none());
    // A repository that isn't owner/name has a title and no links.
    let s = busy_rail();
    let m = tasks::model(&s, &s_family(&s), false);
    let escape = m.work.iter().find(|w| w.title.as_deref() == Some("../escape PR #10")).expect("the unsafe repository");
    assert!(escape.links.is_empty());
    let a11y = scene(rail_without_tasks());
    says(&a11y, &["Tasks · 0", "Issue #7", "No child boxes reported."]);
    // A lead with nothing to list draws no rail.
    let mut s = rail();
    s.hosts[0].boxes.retain(|b| b.id != "demo-api");
    s.tick(0.0);
    never_says(&scene(s), &["Tasks · "]);
    // The rail needs the inspector closed.
    let mut s = rail();
    s.prefs.inspector_open = true;
    never_says(&scene(s), &["Tasks · "]);
    let a11y = scene(needs_you_rail());
    says(&a11y, &["Review API pagination"]);
}

#[test]
fn task_cards_open_tasks_and_services() {
    let mut rt = runtime(rail());
    press(&mut rt, "work.task.demo-api");
    assert_eq!(rt.state.task_rail.surface.pane().map(|p| p.target.clone()), Some(BoxRef::new("demo", "demo-api")));
    // Services shows the network pane, and closing it returns to the list.
    let mut rt = runtime(rail());
    press(&mut rt, "task-services");
    assert!(matches!(rt.state.task_rail.surface, crate::app::task_rail::Surface::Network(_)));
    rt.state.toggle_task_services();
    assert!(matches!(rt.state.task_rail.surface, crate::app::task_rail::Surface::Tasks));
    // The selected task's card is disabled and opens nothing.
    rt.state.selected = Some(BoxRef::new("demo", "demo-api"));
    rt.frame(rt.state.now + 0.5);
    assert!(rt.find("work.task.demo-api").is_none(), "a disabled card can't be pressed");
    apply(&mut rt.state, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-api"}}"#), None);
    assert!(rt.state.task_rail.surface.pane().is_none());
}

#[test]
fn task_actions_recheck_what_the_rail_shows() {
    // A box that isn't in the lead's family opens nothing.
    let mut s = rail();
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-tests"}}"#), None);
    assert!(s.task_rail.surface.pane().is_none());
    // Nor does the lead itself.
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-ui"}}"#), None);
    assert!(s.task_rail.surface.pane().is_none());
    // Without the rail showing, nothing runs.
    let mut s = rail();
    s.prefs.inspector_open = true;
    apply(&mut s, json_action(r#"{"type":"openTask","key":{"host":"demo","box":"demo-api"}}"#), None);
    apply(&mut s, json_action(r#"{"type":"toggleTaskServices"}"#), None);
    assert!(s.task_rail.surface.pane().is_none());
}

#[test]
fn task_links_open_only_the_works_own_pages() {
    let url = "https://github.com/acme/discobox/issues/12";
    assert_eq!(
        press_probe_view(rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{url}" }}"#))
            .take_url_requests(),
        vec![url.to_owned()]
    );
    for other in ["https://example.com/", "https://github.com/acme/discobox/issues/13", "file:///etc/passwd"] {
        assert!(
            press_probe_view(rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{other}" }}"#))
                .take_url_requests()
                .is_empty(),
            "{other} isn't one of the work's links"
        );
    }
    let pr = "https://github.com/acme/discobox/pull/18";
    assert_eq!(
        press_probe_view(busy_rail(), "taskList", &format!(r#"{{ type: "openTaskLink", url: "{pr}" }}"#))
            .take_url_requests(),
        vec![pr.to_owned()]
    );
}

// The New box sheet (`psycho/newbox/view.tsx`).

/// The demo with the New box sheet open and its catalog loaded.
fn new_box() -> State {
    let mut s = demo("demo-ui", "services");
    s.open_new_box();
    s.tick(0.0);
    s
}

fn draft(s: &mut State) -> &mut crate::app::new_box::NewBox {
    s.new_box.as_mut().unwrap()
}

/// The demo's pool, with `resources` as the pool reported them.
fn with_pool(resources: serde_json::Value) -> impl Fn() -> State {
    move || {
        let mut s = new_box();
        draft(&mut s).catalog.pools[0].resources = resources.clone();
        s
    }
}

fn reported(disk_free_gib: f64, memory_free_gib: f64, cpu: f64, age_seconds: f64) -> serde_json::Value {
    let gib = crate::resources::GIB;
    let at = chrono::DateTime::<chrono::Utc>::from(
        std::time::SystemTime::now() - std::time::Duration::from_secs_f64(age_seconds),
    );
    serde_json::json!({"reportedAt": at.to_rfc3339(),
        "memory": {"availableBytes": memory_free_gib * gib, "capacityBytes": 16.0 * gib},
        "total": {"cpuVcpus": cpu, "capacityVcpus": 8},
        "storage": {"filesystem": {"totalBytes": 100.0 * gib, "freeBytes": disk_free_gib * gib}}})
}

fn secret(s: &mut State, environment: &str, host: &str, token: &str) {
    let d = draft(s);
    d.show_secrets = true;
    d.add_secret();
    let item = d.secrets.last_mut().unwrap();
    item.environment = rune::TextEdit::new(environment);
    item.host = rune::TextEdit::new(host);
    item.token = rune::TextEdit::new(token);
}

type NewBoxScene = (&'static str, Box<dyn Fn() -> State>);

fn new_box_scenes() -> Vec<NewBoxScene> {
    let light = |mut s: State| {
        s.prefs.app_appearance = crate::theme::Appearance::Light;
        s
    };
    let long = "Review the workspace setup and trace how the application loads its settings. Update the setup guide with the steps a new contributor needs to run the demo locally. ".repeat(8);
    vec![
        ("new-box", Box::new(new_box)),
        ("new-box-light", Box::new(move || light(new_box()))),
        (
            "new-box-loading",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).loading = true;
                s
            }),
        ),
        (
            "new-box-catalog-not-loaded",
            Box::new(|| {
                let mut s = demo("demo-ui", "services");
                s.jobs.set_inline(false);
                s.open_new_box();
                s
            }),
        ),
        (
            "new-box-creating",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).creating = true;
                s
            }),
        ),
        (
            "new-box-creating-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).creating = true;
                light(s)
            }),
        ),
        (
            "new-box-error",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).error = Some("The selected pool is no longer accepting boxes.".into());
                s
            }),
        ),
        ("new-box-pool-unknown", Box::new(with_pool(serde_json::Value::Null))),
        ("new-box-pool-stale", Box::new(with_pool(reported(55.0, 10.0, 1.0, 600.0)))),
        ("new-box-pool-warning", Box::new(with_pool(reported(1.0, 0.1, 7.5, 1.0)))),
        ("new-box-pool-warning-light", Box::new(move || light(with_pool(reported(1.0, 0.1, 7.5, 1.0))()))),
        ("new-box-pool-blocked-disk", Box::new(with_pool(reported(0.0, 10.0, 1.0, 1.0)))),
        (
            "new-box-pool-blocked",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).pool = "remote".into();
                s
            }),
        ),
        (
            "new-box-pool-error",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).catalog.pool_error = Some("The server answered 500 for pool resources.".into());
                s
            }),
        ),
        (
            "new-box-details",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).show_resources = true;
                s
            }),
        ),
        (
            "new-box-details-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).show_resources = true;
                light(s)
            }),
        ),
        (
            "new-box-details-warning",
            Box::new(|| {
                let mut s = with_pool(reported(1.0, 0.1, 7.5, 1.0))();
                draft(&mut s).show_resources = true;
                s
            }),
        ),
        (
            "new-box-details-no-pool",
            Box::new(|| {
                let mut s = new_box();
                let d = draft(&mut s);
                d.show_resources = true;
                d.catalog.pools.clear();
                s
            }),
        ),
        (
            "new-box-harness-review",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-review".into();
                s
            }),
        ),
        (
            "new-box-harness-legacy",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-legacy".into();
                s
            }),
        ),
        (
            "new-box-harness-unconfigured",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = "demo-unconfigured".into();
                s
            }),
        ),
        (
            "new-box-harness-none",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).harness = String::new();
                s
            }),
        ),
        (
            "new-box-pool-chosen",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).pool = "local".into();
                s
            }),
        ),
        (
            "new-box-repository",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).repository = rune::TextEdit::new("acme/discobox-ui");
                s
            }),
        ),
        (
            "new-box-repository-remote",
            Box::new(|| {
                let mut s = lab("demo-ui", "services");
                s.open_new_box();
                s.tick(0.0);
                draft(&mut s).repository = rune::TextEdit::new("acme/discobox-ui@main");
                s
            }),
        ),
        (
            "new-box-repository-folder",
            Box::new(|| {
                let mut s = lab("demo-ui", "services");
                s.open_new_box();
                s.tick(0.0);
                draft(&mut s).repository = rune::TextEdit::new("~/src/app");
                s
            }),
        ),
        (
            "new-box-prompt",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).prompt = rune::TextEdit::new("Review the new layout.");
                s
            }),
        ),
        (
            "new-box-prompt-focused",
            Box::new(|| {
                let mut s = new_box();
                let d = draft(&mut s);
                d.prompt = rune::TextEdit::new("Review the new layout.");
                d.prompt.focused = true;
                s
            }),
        ),
        (
            "new-box-long-prompt",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).prompt.replace_text(long.clone());
                s
            }),
        ),
        (
            "new-box-long-prompt-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).prompt.replace_text("Trace how the application loads its settings. ".repeat(40));
                light(s)
            }),
        ),
        (
            "new-box-manager-on",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).manager = crate::app::new_box::ManagerAccess::On;
                s
            }),
        ),
        (
            "new-box-manager-on-light",
            Box::new(move || {
                let mut s = new_box();
                draft(&mut s).manager = crate::app::new_box::ManagerAccess::On;
                light(s)
            }),
        ),
        (
            "new-box-manager-off",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).manager = crate::app::new_box::ManagerAccess::Off;
                s
            }),
        ),
        (
            "new-box-manager-default-on",
            Box::new(|| {
                let mut s = new_box();
                let host = s.host("demo").unwrap();
                let key = crate::prefs::HarnessLaunchDefaults::key(
                    &host.address,
                    host.project_id.as_deref().unwrap(),
                    "demo-harness",
                );
                s.prefs.harness_launch_defaults.set(key, true);
                s
            }),
        ),
        (
            "new-box-secrets-open",
            Box::new(|| {
                let mut s = new_box();
                draft(&mut s).show_secrets = true;
                s
            }),
        ),
        (
            "new-box-secret",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                s
            }),
        ),
        (
            "new-box-secret-light",
            Box::new(move || {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                light(s)
            }),
        ),
        (
            "new-box-secret-invalid",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "1BAD", "https://mcp.example.com", "");
                s
            }),
        ),
        (
            "new-box-secrets-two",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                secret(&mut s, "OTHER_TOKEN", "api.example.com", "another-token");
                s
            }),
        ),
        (
            "new-box-secrets-closed",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                draft(&mut s).show_secrets = false;
                s
            }),
        ),
        (
            "new-box-secrets-creating",
            Box::new(|| {
                let mut s = new_box();
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "fixture-token");
                draft(&mut s).creating = true;
                s
            }),
        ),
        (
            "new-box-secrets-full",
            Box::new(|| {
                let mut s = new_box();
                for i in 0..16 {
                    secret(&mut s, &format!("TOKEN_{i}"), "mcp.example.com", "t");
                }
                s
            }),
        ),
        (
            "new-box-everything",
            Box::new(|| {
                let mut s = with_pool(reported(1.0, 0.1, 7.5, 1.0))();
                let d = draft(&mut s);
                d.show_resources = true;
                d.manager = crate::app::new_box::ManagerAccess::On;
                d.repository = rune::TextEdit::new("acme/discobox-ui");
                d.prompt = rune::TextEdit::new("Review the new layout.\nThen the next one.");
                d.error = Some("The selected pool is no longer accepting boxes.".into());
                secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", "");
                s
            }),
        ),
    ]
}

#[test]
fn scene_new_box() {
    let a11y = scene(new_box());
    says(
        &a11y,
        &["New box", "Create a workspace for your agent.", "DESTINATION & AGENT", "Computer", "Pool", "Harness"],
    );
    says(&a11y, &["Demo computer", "Development", "Demo agent · Default", "Recent repositories", "Starting prompt"]);
    says(&a11y, &["MANAGER ACCESS", "Discobox API access", "Harness default · Off", "Box secrets", "Optional"]);
    says(&a11y, &["55.0 GiB data disk available", "Details", "Cancel", "Create Box"]);
    // The keycap shows the New Box shortcut as this platform writes it.
    let s = new_box();
    let shortcut = super::new_box::model(&s, s.new_box.as_ref().unwrap(), 850.0).shortcut.expect("a shortcut");
    says(&a11y, &[&shortcut]);
    never_says(&a11y, &["Hide Details", "Remove secret", "Creating your box…", "Credential 1"]);
    assert!(item(&a11y, "Create Box")["dis"].is_null());
    for key in ["new-box-computer", "new-box-pool", "new-box-harness", "new-box-manager", "new-box-repositories"] {
        assert!(a11y.contains(key), "{key} missing");
    }
}

#[test]
fn scene_new_box_states() {
    for (name, make) in new_box_scenes() {
        let a11y = scene(make());
        match name {
            "new-box-loading" => {
                says(&a11y, &["Loading harnesses…"]);
                assert_eq!(item(&a11y, "Create Box")["dis"], true);
            }
            "new-box-creating" => {
                says(&a11y, &["Creating your box…"]);
                for label in ["Cancel", "Create Box", "Details", "Box secrets"] {
                    assert_eq!(item(&a11y, label)["dis"], true, "{label} while creating");
                }
            }
            "new-box-error" => says(&a11y, &["The selected pool is no longer accepting boxes."]),
            "new-box-pool-unknown" => says(&a11y, &["Resource availability is unverified"]),
            "new-box-pool-stale" => says(&a11y, &["Resource measurements are out of date"]),
            "new-box-pool-warning" => says(
                &a11y,
                &[
                    "Pool resources need attention",
                    "Data disk space is low.",
                    "Available memory is low.",
                    "CPU usage is high.",
                ],
            ),
            "new-box-pool-blocked" | "new-box-pool-blocked-disk" => {
                says(&a11y, &["Pool cannot accept a new box"]);
                assert_eq!(item(&a11y, "Create Box")["dis"], true);
            }
            "new-box-pool-error" => says(&a11y, &["The server answered 500 for pool resources."]),
            "new-box-details" => says(
                &a11y,
                &[
                    "Hide Details",
                    "Memory available 10.0 GiB · CPU",
                    "Cache free space is unavailable.",
                    "Manage Resources…",
                ],
            ),
            "new-box-details-no-pool" => {
                says(&a11y, &["Cache free space is unavailable."]);
                never_says(&a11y, &["Memory available"]);
            }
            "new-box-harness-legacy" => {
                says(&a11y, &["Legacy agent", "This host uses the legacy harness API."]);
                assert_eq!(item(&a11y, "Harness default · Off")["dis"], true);
            }
            "new-box-harness-unconfigured" => says(&a11y, &["Choose a configured harness.", "Unavailable agent"]),
            "new-box-harness-none" => says(&a11y, &["Choose a harness"]),
            "new-box-repository-remote" => {
                never_says(&a11y, &["Rune can’t"]);
                assert_ne!(item(&a11y, "Create Box")["dis"], true);
            }
            "new-box-repository-folder" => {
                says(&a11y, &["Enter a Git URL or owner/repo. Rune can’t send a folder from this computer yet."]);
            }
            "new-box-manager-on" => says(
                &a11y,
                &[
                    "Enable for this box",
                    "Create Manager Box",
                    "Creating this box also enables its Discobox API access",
                ],
            ),
            "new-box-manager-off" => says(&a11y, &["Off for this box", "Create Box"]),
            "new-box-manager-default-on" => says(&a11y, &["Harness default · Enabled", "Create Manager Box"]),
            "new-box-secrets-open" => says(
                &a11y,
                &["API keys and MCP tokens used by this box.", "Add secret", "Use ${VARIABLE} in your MCP headers."],
            ),
            "new-box-secret" => {
                says(&a11y, &["Box secret", "Remove secret", "Environment variable", "Allowed host", "Secret value"]);
                says(&a11y, &["Add another secret", "Token drafts are cleared when you change computers"]);
                says(&a11y, &["OBOT_MCP_TOKEN", "mcp.example.com"]);
                // The token's field is secure: its text isn't in the tree.
                never_says(&a11y, &["fixture-token"]);
            }
            "new-box-secret-invalid" => {
                says(&a11y, &["Credential 1: enter an environment variable such as OBOT_MCP_TOKEN."])
            }
            "new-box-secrets-closed" => {
                says(&a11y, &["Box secrets", "1"]);
                never_says(&a11y, &["Remove secret", "Add another secret"]);
            }
            "new-box-secrets-full" => never_says(&a11y, &["Add another secret", "Add secret"]),
            _ => {}
        }
    }
}

fn new_box_runtime(s: State) -> Runtime<State> {
    runtime(s)
}

/// Scrolls the sheet's form by `dy` points, from the repository field's row.
fn scroll_new_box(rt: &mut Runtime<State>, dy: f32) {
    let (x, y) = rt.find("new-box-repository").unwrap();
    rt.wheel(x, y, -dy);
    for _ in 0..30 {
        rt.frame(rt.state.now + 0.02);
    }
}

#[test]
fn the_scripted_new_box_sheet_toggles_and_edits_its_drafts() {
    let mut rt = new_box_runtime(new_box());
    press(&mut rt, "new-box-resources");
    assert!(rt.state.new_box.as_ref().unwrap().show_resources);
    says(&rt.a11y_json(), &["Hide Details", "Manage Resources…"]);
    press(&mut rt, "new-box-resources");
    assert!(!rt.state.new_box.as_ref().unwrap().show_resources);

    press(&mut rt, "new-box-secrets");
    assert!(rt.state.new_box.as_ref().unwrap().show_secrets);
    // The form scrolls: the buttons below the fold are reached by scrolling to them.
    scroll_new_box(&mut rt, 400.0);
    press(&mut rt, "new-box-add-secret");
    press(&mut rt, "new-box-add-secret");
    let ids: Vec<_> = rt.state.new_box.as_ref().unwrap().secrets.iter().map(|secret| secret.id).collect();
    assert_eq!(ids.len(), 2);
    // Each draft's fields are Rust text fields, found by their keys.
    for id in &ids {
        for key in ["new-box-environment-", "new-box-allowed-host-", "new-box-secret-value-"] {
            assert!(rt.find(&format!("{key}{id}")).is_some(), "{key}{id}");
        }
    }
    press(&mut rt, &format!("new-box-remove-secret-{}", ids[0]));
    let left: Vec<_> = rt.state.new_box.as_ref().unwrap().secrets.iter().map(|secret| secret.id).collect();
    assert_eq!(left, [ids[1]]);
    press(&mut rt, "new-box-secrets");
    assert!(!rt.state.new_box.as_ref().unwrap().show_secrets);
    assert_eq!(rt.state.new_box.as_ref().unwrap().secrets.len(), 1, "closing keeps the drafts");

    press(&mut rt, "new-box-cancel");
    assert!(rt.state.new_box.is_none());
}

#[test]
fn typing_in_a_new_box_field_draws_the_sheet_again() {
    use rune::{Ime, Key, KeyEvent, Mods};
    let mut rt = new_box_runtime(new_box());
    let (x, y) = rt.find("new-box-repository").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.ime(Ime::Commit("owner/repo".into()));
    rt.frame(1.0);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "owner/repo");
    assert!(rt.accessibility_json().to_string().contains("owner/repo"), "the field shows what was typed");
    // The footer follows the draft: outside the demo a repository blocks Create, and clearing it
    // frees Create again.
    rt.key(KeyEvent { key: Key::Backspace, mods: Mods::default() });
    rt.frame(1.1);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "owner/rep");
}

#[test]
fn a_secret_token_stays_out_of_the_model_and_its_hash() {
    use std::hash::{Hash, Hasher};
    let hash = |token: &str| {
        let mut s = new_box();
        secret(&mut s, "OBOT_MCP_TOKEN", "mcp.example.com", token);
        let d = s.new_box.as_ref().unwrap();
        let model = super::new_box::model(&s, d, 850.0);
        let json = serde_json::to_string(&model).unwrap();
        assert!(!json.contains(token), "the token is in the model: {json}");
        let mut h = std::hash::DefaultHasher::new();
        model.hash(&mut h);
        h.finish()
    };
    // Same length, different text: the sheet needn't draw again, and the token isn't hashed.
    assert_eq!(hash("secret-token-aaaa"), hash("secret-token-bbbb"));
    assert_ne!(hash("secret-token-aaaa"), hash("secret-token"));
}

#[test]
fn the_new_box_menus_are_rust_popups() {
    let mut rt = new_box_runtime(new_box());
    let items = |rt: &Runtime<State>, ids: &[&str]| {
        let menu = rt.popup_menu().expect("a menu opened");
        for id in ids {
            assert!(menu.find(id).is_some(), "{id} missing");
        }
    };
    // Pool: Automatic placement and each pool; picking one chooses it.
    press(&mut rt, "new-box-pool");
    items(&rt, &["", "local", "remote"]);
    rt.resolve_popup(Some("remote")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.new_box.as_ref().unwrap().pool, "remote");
    says(&rt.a11y_json(), &["Experiments", "Pool cannot accept a new box"]);
    // Harness: a harness that isn't configured is listed, but can't be chosen. Choosing one
    // resets the manager access.
    rt.state.new_box.as_mut().unwrap().manager = crate::app::new_box::ManagerAccess::On;
    press(&mut rt, "new-box-harness");
    let menu = rt.popup_menu().unwrap();
    assert!(menu.find("demo-unconfigured").is_some_and(|item| !item.is_enabled()));
    assert!(menu.find("demo-review").is_some_and(|item| item.is_enabled()));
    rt.resolve_popup(Some("demo-review")).unwrap();
    rt.frame(rt.state.now + 0.03);
    let d = rt.state.new_box.as_ref().unwrap();
    assert!(d.harness == "demo-review" && d.manager == crate::app::new_box::ManagerAccess::Default);
    // Manager access.
    press(&mut rt, "new-box-manager");
    items(&rt, &["default", "off", "on"]);
    rt.resolve_popup(Some("on")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert!(rt.state.new_box.as_ref().unwrap().manager == crate::app::new_box::ManagerAccess::On);
    says(&rt.a11y_json(), &["Create Manager Box", "Enable for this box"]);
    // Recent repositories: the selected box's repository, then the field has it.
    press(&mut rt, "new-box-repositories");
    items(&rt, &["current-heading", "https://github.com/acme/discobox-ui.git", ""]);
    rt.resolve_popup(Some("https://github.com/acme/discobox-ui.git")).unwrap();
    rt.frame(rt.state.now + 0.03);
    assert_eq!(rt.state.new_box.as_ref().unwrap().repository.text, "https://github.com/acme/discobox-ui.git");
    // Dismissing a menu changes nothing.
    press(&mut rt, "new-box-pool");
    rt.resolve_popup(None).unwrap();
    assert_eq!(rt.state.new_box.as_ref().unwrap().pool, "remote");
    // Computer: the one connected computer, already chosen.
    press(&mut rt, "new-box-computer");
    items(&rt, &["demo"]);
}

#[test]
fn the_scripted_new_box_sheet_manages_resources_and_creates_in_the_demo() {
    let mut rt = new_box_runtime(new_box());
    press(&mut rt, "new-box-resources");
    press(&mut rt, "new-box-manage-resources");
    assert!(rt.state.pool_resources.is_some(), "Manage Resources… opens the pool sheet");
    rt.state.close_pool_resources();

    let mut rt = new_box_runtime(new_box());
    rt.state.new_box.as_mut().unwrap().prompt = rune::TextEdit::new("Set up a workspace.");
    rt.invalidate();
    press(&mut rt, "new-box-create");
    assert!(rt.state.new_box.as_ref().unwrap().creating, "the Create slot starts the demo box");
    says(&rt.a11y_json(), &["Creating your box…"]);
    for _ in 0..4 {
        rt.state.tick(1.0);
    }
    assert!(rt.state.new_box.is_none());
    assert_eq!(rt.state.selected_box().unwrap().1.id, "demo-new-1");
}

#[test]
fn new_box_actions_are_checked_again() {
    for refused in [
        r#"{"type":"newBoxMenu"}"#,
        r#"{"type":"newBoxMenu","picker":"project"}"#,
        r#"{"type":"newBoxMenu","picker":"pool","id":"remote"}"#,
        r#"{"type":"removeNewBoxSecret"}"#,
        r#"{"type":"removeNewBoxSecret","id":-1}"#,
        r#"{"type":"removeNewBoxSecret","id":"1"}"#,
        r#"{"type":"closeNewBox","force":true}"#,
        r#"{"type":"addNewBoxSecret","token":"x"}"#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
    // Nothing runs without an open sheet.
    let mut s = demo("demo-ui", "services");
    for action in [Action::CloseNewBox {}, Action::ToggleNewBoxSecrets {}, Action::AddNewBoxSecret {}] {
        apply(&mut s, action, None);
    }
    assert!(s.new_box.is_none());

    // While the box is created, nothing on the form changes and the sheet can't close.
    let mut s = new_box();
    secret(&mut s, "A", "a.example.com", "t");
    let id = draft(&mut s).secrets[0].id as u32;
    draft(&mut s).creating = true;
    for action in [
        Action::CloseNewBox {},
        Action::ToggleNewBoxSecrets {},
        Action::AddNewBoxSecret {},
        Action::RemoveNewBoxSecret { id },
        Action::ToggleNewBoxResources {},
        Action::ManageNewBoxResources {},
    ] {
        apply(&mut s, action, None);
    }
    let d = s.new_box.as_ref().unwrap();
    assert!(d.show_secrets && d.secrets.len() == 1 && !d.show_resources, "the drafts are unchanged");
    assert!(s.pool_resources.is_none());

    // A secret that isn't there is ignored, and the 16th draft is the last.
    let mut s = new_box();
    secret(&mut s, "A", "a.example.com", "t");
    apply(&mut s, Action::RemoveNewBoxSecret { id: 99 }, None);
    assert_eq!(draft(&mut s).secrets.len(), 1);
    for _ in 0..20 {
        apply(&mut s, Action::AddNewBoxSecret {}, None);
    }
    assert_eq!(draft(&mut s).secrets.len(), 16);
    // Add secret is only on the open card.
    let mut s = new_box();
    apply(&mut s, Action::AddNewBoxSecret {}, None);
    assert!(draft(&mut s).secrets.is_empty());

    // Menus that the button disables don't open: loading, creating, a legacy harness, no catalog.
    let opened = |s: State, picker: &str| {
        let mut rt = new_box_runtime(s);
        let action = Action::decode(&json(&format!(r#"{{"type":"newBoxMenu","picker":"{picker}"}}"#))).unwrap();
        rt.update(|s, tx| apply(s, action, Some(tx)));
        rt.frame(rt.state.now + 0.03);
        rt.popup_menu().is_some()
    };
    assert!(opened(new_box(), "pool"));
    for picker in ["pool", "harness", "manager", "computer", "repositories"] {
        let mut s = new_box();
        draft(&mut s).creating = true;
        assert!(!opened(s, picker), "{picker} opened while creating");
    }
    for picker in ["pool", "harness"] {
        let mut s = new_box();
        draft(&mut s).loading = true;
        assert!(!opened(s, picker), "{picker} opened while loading");
    }
    let mut s = new_box();
    draft(&mut s).harness = "demo-legacy".into();
    assert!(!opened(s, "manager"), "a legacy harness can't grant API access");
    let mut s = new_box();
    draft(&mut s).harness = String::new();
    assert!(!opened(s, "manager"), "no harness, no manager access");
    let mut s = new_box();
    draft(&mut s).catalog.pools.clear();
    assert!(!opened(s, "pool"));
}

/// Every accessibility item of a laid-out frame, with its rectangle.
fn items(rt: &Runtime<State>) -> Vec<serde_json::Value> {
    serde_json::from_str(&rt.a11y_json()).unwrap()
}

fn rect(i: &serde_json::Value) -> [f32; 4] {
    let r = i["r"].as_array().unwrap_or_else(|| panic!("no rectangle in {i}"));
    std::array::from_fn(|n| r[n].as_f64().unwrap() as f32)
}

/// The ids of the pool's box rows with at least `part` of their height in view: not clipped by
/// the list or the window.
fn pool_rows_in_view(rt: &Runtime<State>, part: f32) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter_map(|e| {
            let id = e.key.as_deref()?.strip_prefix("pool-box-")?;
            (id != "list" && e.visible[3] > 0.0 && e.visible[3] >= e.rect[3] * part - 0.5).then(|| id.to_owned())
        })
        .collect()
}

fn visible_pool_rows(rt: &Runtime<State>) -> Vec<String> {
    pool_rows_in_view(rt, 1.0)
}

/// What a crowded sheet shows besides its boxes: a plain pool, a pool with warnings, a storage
/// walk and an unplaced box, and that pool again with a read error and a notice.
#[derive(Clone, Copy)]
enum Header {
    Plain,
    Warnings,
    ErrorAndNotice,
}

fn crowded_runtime(height: f32, header: Header) -> Runtime<State> {
    let mut s = pool_sheet(false);
    let (pools, boxes) = match header {
        Header::Plain => crate::app::pool_resources::crowded_pool(),
        _ => crate::app::pool_resources::crowded_pool_with_warnings(),
    };
    s.answer_pool_read(pools, boxes);
    if let Header::ErrorAndNotice = header {
        let r = s.pool_resources.as_mut().unwrap();
        r.error =
            Some("The pool agent answered 502 while reading stored reports. Try Refresh again in a minute.".into());
        r.notice = Some("2 boxes stopped.".into());
    }
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, height), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    assert!(rt.state.psycho.script.error().is_none(), "{:?}", rt.state.psycho.script.error());
    rt
}

/// A pool with more boxes than fit must still let the user see every one: rows scroll within the
/// list (the controls and the footer stay in the window), and a note says there are more.
#[test]
fn the_pool_list_shows_a_cue_and_reaches_every_box_at_any_window_height() {
    for header in [Header::Plain, Header::Warnings, Header::ErrorAndNotice] {
        for height in [850.0, 700.0, 650.0, 560.0] {
            let at = format!("{height} px, header {}", header as u8);
            let mut rt = crowded_runtime(height, header);
            let all = items(&rt);
            let close = all.iter().find(|i| i["t"] == "Close").unwrap();
            let [_, y, _, h] = rect(close);
            assert!(y + h <= height, "{at}: the footer is below the window: {close}");
            let heading =
                all.iter().find(|i| i["t"].as_str().is_some_and(|t| t.starts_with("Boxes in this pool"))).unwrap();
            assert_eq!(heading["t"], "Boxes in this pool · 10", "{at}");

            // The note tells the truth: it never claims more rows in view than there are, and
            // it is there whenever a row is out of view.
            let first = visible_pool_rows(&rt);
            let note = all
                .iter()
                .filter_map(|i| i["t"].as_str())
                .find(|t| t.starts_with("Showing ") || t.contains("boxes in this pool."));
            let by_list = note.is_some_and(|n| n.starts_with("Showing "));
            match note {
                Some(n) if by_list => {
                    let shown: usize = n.split_whitespace().nth(1).unwrap().parse().unwrap();
                    assert!(shown >= 2 && n.contains("of 10"), "{at}: {n}");
                    assert_eq!(first.len(), shown, "{at}: the note says {shown} but {first:?} are in view");
                }
                Some(n) => assert!(first.len() < 10 && n.starts_with("10 boxes"), "{at}: {n}, {first:?}"),
                None => assert_eq!(first.len(), 10, "{at}: only {first:?} are in view and no note says more"),
            }

            // Scroll with the wheel until the end: every box comes into view on the way. The
            // list scrolls itself when it has a note of its own, else the whole sheet does.
            let mut seen: std::collections::BTreeSet<String> = first.into_iter().collect();
            let (x, y) = rt.find(if by_list { "pool-box-list" } else { "pool-sort" }).unwrap();
            for _ in 0..40 {
                rt.wheel(x, y, -60.0);
                for _ in 0..60 {
                    rt.frame(1.0 / 60.0);
                }
                seen.extend(pool_rows_in_view(&rt, 0.5));
                // Every box is reachable: no need to scroll (and draw 60 frames per step) further.
                if seen.len() == 10 {
                    break;
                }
            }
            assert_eq!(seen.len(), 10, "{at}: only {seen:?} were reachable");
        }
    }
}

/// The managers shell (docs/design/new-shell), behind `shellLayout`.
mod new_shell {
    use super::*;
    use crate::app::shell::ManagerTab;
    use crate::prefs::ShellLayout;
    use crate::ui::parity;

    /// The demo in the new shell: boxes listed, harnesses and approvals read.
    pub(super) fn shell() -> State {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.prefs.inspector_open = false;
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..8 {
            s.tick(0.0);
        }
        s
    }

    /// Running is green in the sidebar, as it is in Classic: not the ink that stopped rows and
    /// text use. (Pixels: the box list is the only thing in the sidebar column that can be green.)
    #[test]
    fn running_boxes_are_green_in_the_sidebar() {
        let Some(gpu) = parity::gpu() else { return };
        let green = |s: State| {
            let f = parity::render(&gpu, s, (1320, 850), true);
            let mut n = 0;
            for y in 0..f.height {
                for x in 0..250 {
                    let i = ((y * f.width + x) * 4) as usize;
                    let [r, g, b] = [f.rgba[i] as i32, f.rgba[i + 1] as i32, f.rgba[i + 2] as i32];
                    if g > r + 30 && g > b + 30 {
                        n += 1;
                    }
                }
            }
            n
        };
        assert!(green(shell()) > 8, "a running box should draw a green dot");
        let mut stopped = shell();
        for b in &mut stopped.hosts[0].boxes {
            b.runtime.display_state = Some("stopped".into());
            b.runtime.runtime_state = Some("stopped".into());
        }
        assert!(green(stopped) < green(shell()), "stopped boxes draw hollow rings, not green");
    }

    #[test]
    fn scene_shell_sidebar() {
        let a11y = scene(shell());
        // Sections are headings; Home, Review, All and the setup icons are buttons.
        says(
            &a11y,
            &[
                "Discobox",
                "Computers: Demo",
                "Home",
                "Needs you",
                "Managers, 1, expanded",
                "Boxes, 3, expanded",
                "New manager",
                "All",
            ],
        );
        says(&a11y, &["Approve GitHub access", "Approve GitHub sharing", "Turn on Discobox API", "Review"]);
        says(&a11y, &["terraform-manager", "Triage 4 new issues", "Nudge reviews over 7 days"]);
        says(&a11y, &["Native macOS workspace", "Review API pagination", "Investigate integration tests"]);
        // The harness is ready, so the icon carries no badge.
        says(&a11y, &["Harnesses", "Credentials", "Settings"]);
        never_says(&a11y, &["Set up", "Nothing needs you.", "A manager follows a factory repo"]);
    }

    #[test]
    fn the_sidebar_lists_a_manager_with_its_workers_and_not_under_boxes() {
        let s = shell();
        let m = crate::ui::psycho::shell::model(&s, false);
        let manager = m.managers.iter().find(|g| g.item.key.id == "demo-manager").expect("a manager");
        let workers: Vec<_> = manager.workers.iter().map(|w| (w.item.key.id.as_str(), w.depth)).collect();
        assert_eq!(workers, [("demo-worker-reviews", 1), ("demo-worker-triage", 1)]);
        let boxes: Vec<_> = m.boxes.iter().map(|b| b.item.key.id.as_str()).collect();
        assert!(!boxes.contains(&"demo-manager") && !boxes.contains(&"demo-worker-triage"));
        // demo-api is a child of demo-ui: a tree under Boxes.
        let tree: Vec<_> = m.boxes.iter().map(|b| (b.item.key.id.as_str(), b.depth)).collect();
        assert!(tree.windows(2).any(|w| w[0] == ("demo-ui", 0) && w[1] == ("demo-api", 1)), "{tree:?}");
    }

    #[test]
    fn nothing_needing_you_no_manager_and_no_harness_say_so() {
        let host = crate::app::Host::new(
            "demo",
            "Demo computer",
            "demo://",
            true,
            std::sync::Arc::new(crate::client::DemoClient::new(false)),
        );
        let mut s = State::new(vec![host], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..8 {
            s.tick(0.0);
        }
        s.hosts[0]
            .boxes
            .retain(|b| b.id != "demo-manager" && b.id != "demo-worker-triage" && b.id != "demo-worker-reviews");
        s.set_harness_configs_for_test("demo", Vec::new());
        s.tick(0.5);
        let a11y = scene(s);
        says(
            &a11y,
            &["Nothing needs you.", "A manager runs on a harness. Set one up first, then ask it for a manager with +."],
        );
        says(&a11y, &["Harnesses: Set up"]);
        never_says(&a11y, &["NEEDS YOU · "]);
        // With a harness ready the empty text points at "+".
        let mut s = shell();
        s.hosts[0].boxes.retain(|b| !b.id.starts_with("demo-manager") && !b.id.starts_with("demo-worker"));
        says(&scene(s), &["A manager follows a factory repo and runs its jobs. Ask your harness for one with +."]);
    }

    #[test]
    fn pressing_a_row_opens_it_and_review_opens_the_sheet() {
        let mut rt = runtime(shell());
        press(&mut rt, "side-box-demo-demo-worker-triage");
        assert_eq!(rt.state.selected.as_ref().map(|b| b.id.as_str()), Some("demo-worker-triage"));
        press(&mut rt, "side-box-demo-demo-manager");
        assert_eq!(rt.state.selected.as_ref().map(|b| b.id.as_str()), Some("demo-manager"), "a manager opens its box");
        press(&mut rt, "side-needs-demo-credential-demo-request");
        assert!(rt.state.approvals.open);
        assert_eq!(rt.state.approvals.review.as_ref().map(|r| r.item.key.id.clone()).as_deref(), Some("demo-request"));
    }

    /// The approval sheet names the box the way the sidebar does, not by its id.
    #[test]
    fn the_approval_sheet_names_the_box_not_its_id() {
        let mut rt = runtime(shell());
        press(&mut rt, "side-needs-demo-credential-demo-request");
        rt.frame(0.5);
        let a11y = rt.a11y_json();
        says(&a11y, &["Native macOS workspace"]);
        never_says(&a11y, &["demo-ui"]);
        // A request for GitHub links to where GitHub logins are kept.
        says(&a11y, &["GitHub accounts…"]);
        press(&mut rt, "approval-github-accounts"); // opens the Settings window, which a test has none of
    }

    /// A notice belongs to the page it appeared on.
    #[test]
    fn a_notice_goes_when_you_open_another_page_or_box() {
        let mut s = shell();
        s.open_home();
        s.notice = Some(("Sign-in to X cancelled. Nothing was saved.".into(), false));
        s.tick(1.0);
        s.tick(2.0);
        assert!(s.notice.is_some(), "it stays while you stay");
        s.open_onboarding(crate::app::onboarding::Step::Harness);
        s.tick(3.0);
        assert!(s.notice.is_none(), "another page lets it go");
        // One set while it navigates (the result of an action) is seen on the page it lands on.
        s.notice = Some(("Archived X.".into(), false));
        s.open_home();
        s.tick(4.0);
        assert!(s.notice.is_some());
        let first = s.hosts[0].boxes[0].id.clone();
        s.select(BoxRef::new("demo", &first));
        s.tick(5.0);
        assert!(s.notice.is_none(), "another box too");
    }

    #[test]
    fn home_all_and_plus_do_what_the_sidebar_says() {
        let mut rt = runtime(shell());
        press(&mut rt, "side-manager-add");
        assert!(rt.state.new_box.is_none(), "never a form");
        assert!(matches!(rt.state.shell.page, crate::app::shell::Page::Onboarding(_)));
        let mut rt = runtime(shell());
        press(&mut rt, "nav-home");
        assert!(rt.state.selected.is_none());
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Home);
        let mut rt = runtime(shell());
        press(&mut rt, "side-inbox-open");
        assert!(rt.state.approvals.open && rt.state.approvals.review.is_none(), "All opens the inbox");
    }

    #[test]
    fn an_answered_approval_leaves_the_sidebar_without_a_refresh() {
        use crate::approvals::Update;
        let mut s = shell();
        assert_eq!(crate::ui::psycho::shell::model(&s, false).needs.len(), 4);
        let generation = s.hosts[0].generation;
        let left: Vec<_> = s.approvals.host_items("demo").filter(|i| i.key.id != "demo-request").cloned().collect();
        s.apply(crate::app::Msg::Approvals { host: "demo".into(), generation, update: Update::Inbox(Ok(left)) }, 1.0);
        assert_eq!(crate::ui::psycho::shell::model(&s, false).needs.len(), 3);
        says(&scene(s), &["Needs you"]);
    }

    /// The demo in the new shell with `id` open.
    fn open_box(id: &str) -> State {
        let mut s = shell();
        s.select(BoxRef::new("demo", id));
        for _ in 0..4 {
            s.tick(0.0);
        }
        s
    }

    #[test]
    fn a_worker_opens_on_activity_and_other_boxes_keep_terminal_first() {
        use crate::app::shell::WorkerTab;
        let s = open_box("demo-worker-triage");
        assert_eq!(s.worker_tab(), Some(WorkerTab::Activity));
        let a11y = scene(s);
        says(&a11y, &["Activity", "Terminal", "Files", "What it did", "Asked to", "This box", "Open the terminal"]);
        // A manager and a plain box have no Activity tab: they stay on their terminal.
        let manager = open_box("demo-manager");
        assert_eq!(manager.worker_tab(), None);
        assert_eq!(manager.manager_tab(), crate::app::shell::ManagerTab::Terminal);
        let plain = open_box("demo-api");
        assert_eq!(plain.worker_tab(), None);
        never_says(&scene(plain), &["What it did", "box-tab-Activity"]);
    }

    #[test]
    fn a_workers_tabs_switch_between_activity_and_its_panes() {
        use crate::app::shell::WorkerTab;
        let mut rt = runtime(open_box("demo-worker-triage"));
        press(&mut rt, "box-tab-Terminal");
        assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Terminal));
        assert!(!rt.state.files.visible && !rt.state.worker_page());
        press(&mut rt, "box-tab-Files");
        assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Files));
        assert!(rt.state.files.visible);
        press(&mut rt, "box-tab-Activity");
        assert!(rt.state.worker_page());
        press(&mut rt, "open-terminal");
        assert_eq!(rt.state.worker_tab(), Some(WorkerTab::Terminal));
        // Another worker opens on Activity again.
        rt.state.select(BoxRef::new("demo", "demo-worker-reviews"));
        assert!(rt.state.worker_page());
    }

    #[test]
    fn an_activity_with_nothing_to_show_says_so() {
        let mut s = open_box("demo-worker-reviews");
        let h = s.edit_host_inventory("demo").unwrap();
        let b = h.boxes.iter_mut().find(|b| b.id == "demo-worker-reviews").unwrap();
        b.created_at = None;
        b.config.source = None;
        let a11y = scene(s);
        says(&a11y, &["Nothing yet. Steps show here as it works."]);
    }

    #[test]
    fn the_oldest_steps_fold_after_twenty_until_asked_for() {
        let mut s = open_box("demo-worker-triage");
        let now = crate::activity::now();
        for i in 0..30 {
            s.push_home_feed_box_for_test(
                "demo",
                "demo-worker-triage",
                "Triage 4 new issues went to idle",
                now - f64::from(i) * 60.0,
            );
        }
        let h = s.host("demo").unwrap();
        let b = h.find("demo-worker-triage").unwrap();
        let m = activity::model(&s, h, b, false);
        assert_eq!(m.steps.len(), activity::SHOWN);
        assert!(m.earlier > 0);
        // The link sits below the fold of a 850 pt window: send its action.
        let mut rt = runtime(s);
        rt.frame(0.25);
        says(&rt.a11y_json(), &[&format!("Show {} earlier steps", m.earlier)]);
        activity::apply(&mut rt.state, Action::ShowEarlierSteps {});
        let h = rt.state.host("demo").unwrap();
        let m = activity::model(&rt.state, h, h.find("demo-worker-triage").unwrap(), false);
        assert_eq!(m.earlier, 0);
        assert!(m.steps.len() > activity::SHOWN);
    }

    #[test]
    fn a_request_names_the_credential_it_would_use() {
        let mut s = inline_state();
        let item = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
        // Before the computer's credentials are known: the request's own name.
        assert_eq!(home::credential_phrase(&s, &item), "GitHub");
        s.shell.home.credentials.insert(
            "demo".into(),
            vec![crate::app::home::Credential { name: "github-acme".into(), well_known: String::new() }],
        );
        assert_eq!(home::credential_phrase(&s, &item), "GitHub token github-acme", "the only one is the one");
        s.shell.home.credentials.insert(
            "demo".into(),
            vec![
                crate::app::home::Credential { name: "github-other".into(), well_known: String::new() },
                crate::app::home::Credential { name: "Work token".into(), well_known: String::new() },
            ],
        );
        assert_eq!(home::credential_phrase(&s, &item), "GitHub", "two could be, so it doesn’t guess");
        // The demo reads the credentials by itself while the card shows.
        let mut s = inline_state();
        for t in 6..12 {
            s.tick(f64::from(t));
        }
        let item = s.approvals.rows().find(|r| r.key.id == "demo-request").unwrap().clone();
        assert_eq!(home::credential_phrase(&s, &item), "GitHub token", "the one made for GitHub, by its own name");
    }

    #[test]
    fn a_request_waiting_on_a_worker_is_a_step_with_its_answers() {
        let mut s = open_box("demo-worker-triage");
        // Make the box with requests a worker, and open it.
        s.edit_host_inventory("demo")
            .unwrap()
            .boxes
            .iter_mut()
            .find(|b| b.id == "demo-ui")
            .unwrap()
            .parent_sandbox_id = Some("demo-manager".into());
        s.select(BoxRef::new("demo", "demo-ui"));
        s.tick(0.0);
        let h = s.host("demo").unwrap();
        let m = activity::model(&s, h, h.find("demo-ui").unwrap(), false);
        let requests: Vec<_> = m.steps.iter().filter_map(|st| st.request.as_ref()).collect();
        assert!(requests.len() >= 2 && m.steps[0].state == "waiting", "requests lead the timeline");
        assert!(requests.iter().any(|r| r.inline), "a GitHub one for a single repository answers in place");
        assert!(requests.iter().any(|r| !r.inline), "a trust request only opens the sheet");
        says(&scene(s), &["Wants to trust", "Review"]);
    }

    #[test]
    fn scene_header_b() {
        let a11y = scene(open_box("demo-ui"));
        says(&a11y, &["Terminal", "Files", "Desktop", "Details", "Stop", "Native macOS workspace", "4 needs you"]);
        says(&a11y, &["Running · acme/discobox-ui · feature/native-workspace"]);
        never_says(&a11y, &["Close inspector", "Tasks · "]);
        // A stopped box offers Start; a worker speaks of its manager.
        let a11y = scene(open_box("demo-api"));
        says(&a11y, &["Start"]);
        let a11y = scene(open_box("demo-worker-triage"));
        says(&a11y, &["Triage 4 new issues", "a worker of terraform-manager"]);
        let a11y = scene(open_box("demo-manager"));
        says(&a11y, &["Watching"]);
        // Nothing open: Home.
        let mut s = shell();
        s.open_home();
        says(&scene(s), &["Managers", "Since you were here"]);
    }

    #[test]
    fn details_opens_the_panel_at_its_details_section_and_files_switch_the_pane() {
        let mut rt = runtime(open_box("demo-ui"));
        press(&mut rt, "box-details");
        assert!(rt.state.details_showing() && rt.state.shell.panel.tab == PanelTab::Details);
        let a11y = rt.a11y_json();
        says(&a11y, &["Details", "Tags", "Tuck the panel"]);
        never_says(&a11y, &["Close inspector", "workspace-inspector"]);
        press(&mut rt, "box-details");
        assert!(!rt.state.details_showing());
        assert!(rt.state.terminal_mut().is_some());
        press(&mut rt, "box-tab-Files");
        assert!(rt.state.files.visible);
        press(&mut rt, "box-tab-Terminal");
        assert!(!rt.state.files.visible);
        assert!(rt.state.terminal_mut().is_some(), "the terminal is kept across Files");
    }

    #[test]
    fn start_shows_working_on_it_and_then_stop() {
        let mut rt = runtime(open_box("demo-api"));
        rt.state.jobs.set_inline(true);
        press(&mut rt, "box-primary");
        let a11y = rt.a11y_json();
        says(&a11y, &["Working on it\u{2026}"]);
        for t in 1..8 {
            rt.state.tick(f64::from(t));
        }
        rt.invalidate();
        rt.frame(rt.state.now + 0.3);
        let a11y = rt.a11y_json();
        says(&a11y, &["Stop"]);
        never_says(&a11y, &["Working on it"]);
    }

    #[test]
    fn the_new_shell_has_header_b_and_no_classic_chrome() {
        let a11y = scene(open_box("demo-ui"));
        // Header B is the only header row: no toolbar, no shell-tab row, no status bar.
        says(&a11y, &["Terminal", "Files", "Details", "Agent terminal"]);
        never_says(&a11y, &["Toggle sidebar", "Toggle inspector", "Refresh workspace", "New box"]);
        never_says(&a11y, &["Shells", "Maximize agent", "Reload terminals", "Approvals (", "Demo computer"]);
        never_says(&a11y, &["Ctrl+Alt+I", "Toggle details"]);
        let mut agent = open_box("demo-ui");
        agent.shell.forced_classic = true;
        let a11y = scene(agent);
        says(&a11y, &["Toggle sidebar", "Approvals ("]);
    }

    #[test]
    fn a_paused_read_policy_does_not_bring_the_classic_status_bar_into_the_new_shell() {
        let mut s = open_box("demo-ui");
        s.prefs.discobox_refresh_policy.manual = true;
        never_says(&scene(s), &["Manual refresh", "Approvals ("]);
    }

    #[test]
    fn a_failed_box_offers_repair_and_the_ports_pill_hides_when_there_are_none() {
        let a11y = scene(open_box("demo-tests"));
        says(&a11y, &["Repair"]);
        never_says(&a11y, &["0 ports", "ports"]);
    }

    #[test]
    fn scene_manager_tabs() {
        let a11y = scene(open_box("demo-manager"));
        // A manager opens on Terminal, with its five tabs, its status and its workers counted.
        says(
            &a11y,
            &["Terminal", "Files", "Overview", "Reports", "Jobs", "terraform-manager", "Watching", "2 workers"],
        );
        says(&a11y, &["Agent terminal"]);
        never_says(&a11y, &["box-details", "box-desktop", "box-primary"]);
        let overview = scene(manager_on(ManagerTab::Overview));
        says(&overview, &["Working on acme/terraform-provider-acme \u{b7} from discobox-ai/factory-demo"]);
        says(&overview, &["Workers \u{b7} 2", "Triage 4 new issues", "Nudge reviews over 7 days", "Open box"]);
        never_says(&overview, &["Agent terminal"]);
        // Before its box has been read, the pages say so rather than that nothing is there.
        let mut s = open_box("demo-manager");
        s.shell.manager_files.clear();
        s.set_manager_tab(ManagerTab::Reports);
        says(&scene(s), &["Reading its box…"]);
        let a11y = scene(manager_on(ManagerTab::Jobs));
        says(&a11y, &["Jobs", "Jobs are the manager\u{2019}s own."]);
    }

    /// The leader's `f` shows the Files tab from a manager's page, and from a plain box's terminal.
    #[test]
    fn the_leader_files_key_shows_the_files_tab() {
        let mut s = manager_on(ManagerTab::Reports);
        assert_eq!(s.manager_tab(), ManagerTab::Reports);
        s.show_files_tab();
        assert_eq!(s.manager_tab(), ManagerTab::Files);
        assert!(s.files.visible);
        s.show_files_tab();
        assert!(s.files.visible, "pressing it again keeps Files showing");
        let mut plain = open_box("demo-ui");
        assert!(!plain.files.visible);
        plain.show_files_tab();
        assert!(plain.files.visible);
    }

    /// A manager's page with its box read: the demo manager has two reports and two wakes.
    fn manager_on(tab: ManagerTab) -> State {
        let mut s = open_box("demo-manager");
        s.set_manager_tab(tab);
        // One tick reads its box, the next takes the answer.
        s.tick(0.0);
        s.tick(0.0);
        s
    }

    /// The shell as this box's own identity sees a real server: it leads no box, so harnesses,
    /// requests and files are all refused (shapes copied from the real server, ids scrubbed).
    fn refused() -> State {
        let mut s = State::new(vec![crate::hosts::demo_refused()], Prefs::default());
        s.prefs.shell_layout = ShellLayout::Managers;
        s.prefs.inspector_open = false;
        s.jobs.set_inline(true);
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        s
    }

    #[test]
    fn a_box_this_sign_in_does_not_lead_lands_on_a_readable_page() {
        let mut s = refused();
        s.own_box = None;
        s.select(BoxRef::new("demo", "demo-ui"));
        for t in 0..40 {
            s.tick(40.0 + f64::from(t));
        }
        let a11y = scene(s);
        says(
            &a11y,
            &[
                "Can\u{2019}t open this terminal",
                "doesn\u{2019}t lead this box",
                "discobox adopt <box>",
                "Terminal",
                "Files",
            ],
        );
        never_says(&a11y, &["Loading the terminal", "A box can\u{2019}t open itself"]);
    }

    #[test]
    fn the_box_the_app_runs_in_is_labelled_and_says_a_box_cant_open_itself() {
        let mut s = refused();
        s.own_box = Some("demo-ui".into());
        s.select(BoxRef::new("demo", "demo-ui"));
        for t in 0..4 {
            s.tick(40.0 + f64::from(t));
        }
        assert!(s.details.as_ref().is_some_and(|d| d.error_refused && !d.loaded));
        let a11y = scene(s);
        says(
            &a11y,
            &["This box", "Can\u{2019}t open this terminal", "A box can\u{2019}t open itself through the server."],
        );
        never_says(&a11y, &["doesn\u{2019}t lead this box", "discobox adopt <box>"]);
        let a11y = scene(open_box("demo-ui"));
        never_says(&a11y, &["This box \u{b7}"]);
    }

    #[test]
    fn a_sign_in_that_may_not_read_harnesses_gets_home_and_the_sidebar_that_say_so() {
        let a11y = scene(refused());
        says(&a11y, &["Managers", "terraform-manager", "Harnesses can\u{2019}t be read with this sign-in"]);
        says(&a11y, &["Couldn\u{2019}t read requests."]);
        never_says(&a11y, &["Connecting to Discobox", "Nothing needs you", "No harness is ready", "First, a harness"]);
        // The sentence the server's two refusals become, not the CLI hint they carry.
        let mut s = refused();
        s.open_harnesses(crate::app::shell::HarnessTab::Harnesses);
        let a11y = scene(s);
        says(&a11y, &["This sign-in isn\u{2019}t allowed to read that here."]);
        never_says(&a11y, &["discobox adopt", "sandbox role permission"]);
    }

    #[test]
    fn a_manager_this_sign_in_does_not_lead_says_so_instead_of_claiming_it_is_empty() {
        let mut s = refused();
        s.select(BoxRef::new("demo", "demo-manager"));
        s.set_manager_tab(ManagerTab::Overview);
        s.tick(10.0);
        s.tick(10.0);
        let a11y = scene(s);
        says(
            &a11y,
            &[
                "Can\u{2019}t read its reports and jobs",
                "This sign-in doesn\u{2019}t lead this box, so Discobox can\u{2019}t open it from here.",
            ],
        );
        never_says(&a11y, &["No reports yet", "No jobs yet", "Latest report", "discobox adopt", "HTTP 403"]);
        // The Reports and Jobs pages say the same.
        for tab in [ManagerTab::Reports, ManagerTab::Jobs] {
            let mut s = refused();
            s.select(BoxRef::new("demo", "demo-manager"));
            s.set_manager_tab(tab);
            s.tick(10.0);
            s.tick(10.0);
            let a11y = scene(s);
            says(&a11y, &["Can\u{2019}t read its reports and jobs"]);
            never_says(&a11y, &["No reports yet", "No jobs yet"]);
        }
    }

    #[test]
    fn a_refused_read_of_a_managers_box_is_not_repeated_every_fifteen_seconds() {
        let mut s = refused();
        // Home asked first; this pins the manager page's own read.
        s.shell.manager_files.clear();
        s.select(BoxRef::new("demo", "demo-manager"));
        s.set_manager_tab(ManagerTab::Overview);
        s.tick(100.0);
        s.tick(100.0);
        let next = s.manager_files_wake().expect("it asks again, eventually");
        assert!(next >= 100.0 + 100.0, "a refusal waits minutes, not seconds: next at {next}");
    }

    #[test]
    fn the_panel_of_a_box_whose_requests_cant_be_read_does_not_say_nothing_needs_you() {
        let mut s = refused();
        s.select(BoxRef::new("demo", "demo-ui"));
        s.open_panel(PanelTab::Overview);
        let a11y = scene(s);
        says(&a11y, &["Needs you", "Couldn\u{2019}t read requests."]);
        never_says(&a11y, &["Nothing needs you."]);
    }

    #[test]
    fn scene_manager_reports() {
        let a11y = scene(manager_on(ManagerTab::Reports));
        // Newest first, the newest shown and rendered as Markdown, with its path in Files.
        says(&a11y, &["Reports \u{b7} 2", "2026-w50-review-queue.md", "first-assessment.md", "Finished 1 hr ago"]);
        says(&a11y, &["Open in Files", "Review queue, week 50", "#1174 is still red"]);
        never_says(&a11y, &["No reports yet", "Reading its box"]);
        // Choosing the older one shows it instead.
        let mut rt = runtime(manager_on(ManagerTab::Reports));
        press(&mut rt, "report-/home/demo/reports/first-assessment.md");
        rt.state.tick(40.0);
        rt.invalidate();
        rt.frame(0.25);
        let a11y = rt.a11y_json();
        says(
            &a11y,
            &["acme/terraform-provider-acme, at a glance", "Pull requests waiting on someone", "Finished 3 days ago"],
        );
        never_says(&a11y, &["#1174 is still red"]);
    }

    #[test]
    fn scene_manager_jobs_and_overview() {
        let a11y = scene(manager_on(ManagerTab::Jobs));
        // Soonest first; a wake's title is its note's first line; a file in .done/ is not a wake.
        says(
            &a11y,
            &["Triage new issues", "Wakes tomorrow \u{b7} 09:00", "Nudge reviews that have waited over 7 days"],
        );
        // The second is three days out, on a clean time too.
        assert_eq!(a11y.matches("\u{b7} 09:00").count(), 2, "both wakes at 09:00: {a11y}");
        says(&a11y, &["/home/demo/.discobox/wake/triage-new-issues"]);
        never_says(&a11y, &["triage-last-week", "No jobs yet."]);
        let a11y = scene(manager_on(ManagerTab::Overview));
        says(&a11y, &["Latest report", "Review queue, week 50", "Finished 1 hr ago", "Open report"]);
        says(&a11y, &["Two pull requests moved this week, and three are still waiting on a first review."]);
        says(&a11y, &["/home/demo/reports/2026-w50-review-queue.md", "Triage new issues"]);
        never_says(&a11y, &["No reports yet"]);
    }

    #[test]
    fn a_manager_with_nothing_in_its_folders_says_so_and_a_stopped_one_is_not_read() {
        let empty = |tab| {
            let mut s = open_box("demo-manager");
            s.set_manager_tab(tab);
            s.set_manager_files_empty_for_test(&BoxRef::new("demo", "demo-manager"));
            scene(s)
        };
        says(&empty(ManagerTab::Reports), &["No reports yet", "The first assessment is still running."]);
        says(&empty(ManagerTab::Jobs), &["No jobs yet."]);
        says(&empty(ManagerTab::Overview), &["No reports yet"]);
        // Stopped: nothing is asked of its box, and the page says it is stopped.
        let mut s = open_box("demo-manager");
        // What Home read while the manager ran.
        s.shell.manager_files.clear();
        for b in &mut s.hosts[0].boxes {
            if b.id == "demo-manager" {
                b.runtime.runtime_state = Some("stopped".into());
            }
        }
        s.set_manager_tab(ManagerTab::Reports);
        s.tick(0.0);
        let target = BoxRef::new("demo", "demo-manager");
        assert!(s.manager_files(&target).is_none_or(|f| !f.loaded), "a stopped box isn't read");
        says(&scene(s), &["terraform-manager is stopped. Start it to wake its jobs."]);
    }

    #[test]
    fn the_panel_lists_a_managers_wakes_and_what_it_wrote() {
        let mut s = manager_on(ManagerTab::Terminal);
        s.open_panel(crate::app::shell::PanelTab::Overview);
        s.tick(0.0);
        s.tick(0.0);
        let a11y = scene(s);
        says(&a11y, &["Triage new issues", "Nudge reviews that have waited over 7 days", "Wakes "]);
        let mut s = manager_on(ManagerTab::Terminal);
        s.open_panel(crate::app::shell::PanelTab::Activity);
        s.tick(0.0);
        s.tick(0.0);
        says(&scene(s), &["Wrote 2026-w50-review-queue.md", "Wrote first-assessment.md", "1 hr ago"]);
    }

    #[test]
    fn open_in_files_leaves_the_files_tab_in_the_reports_folder() {
        let mut rt = runtime(manager_on(ManagerTab::Reports));
        press(&mut rt, "report-files");
        assert_eq!(rt.state.manager_tab(), ManagerTab::Files);
        rt.state.tick(1.0);
        assert_eq!(rt.state.files.directory, "/home/demo/reports", "the folder the report is in");
    }

    #[test]
    fn the_tabs_switch_pages_and_a_manager_reopens_on_terminal() {
        let mut rt = runtime(open_box("demo-manager"));
        press(&mut rt, "box-tab-Overview");
        assert_eq!(rt.state.manager_tab(), ManagerTab::Overview);
        press(&mut rt, "box-tab-Files");
        assert_eq!(rt.state.manager_tab(), ManagerTab::Files);
        assert!(rt.state.files.visible);
        press(&mut rt, "box-tab-Jobs");
        press(&mut rt, "box-tab-Terminal");
        assert_eq!(rt.state.manager_tab(), ManagerTab::Terminal);
        assert!(!rt.state.files.visible);
        press(&mut rt, "box-tab-Reports");
        rt.state.select(BoxRef::new("demo", "demo-ui"));
        rt.state.select(BoxRef::new("demo", "demo-manager"));
        assert_eq!(rt.state.manager_tab(), ManagerTab::Terminal, "leaving a manager forgets its page");
    }

    #[test]
    fn open_box_on_a_worker_selects_it() {
        let mut rt = runtime(open_box("demo-manager"));
        press(&mut rt, "box-tab-Overview");
        press(&mut rt, "worker-open-demo-worker-triage");
        assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-worker-triage")));
    }

    #[test]
    fn a_stopped_manager_offers_start_and_says_so_on_its_pages() {
        let mut s = open_box("demo-manager");
        for h in s.hosts.iter_mut() {
            if let Some(b) = h.boxes.iter_mut().find(|b| b.id == "demo-manager") {
                b.runtime.runtime_state = Some("stopped".into());
            }
        }
        s.set_manager_tab(ManagerTab::Overview);
        let a11y = scene(s);
        says(&a11y, &["Start", "Stopped", "terraform-manager is stopped."]);
    }

    /// Files splits the workspace: the terminal stays live beside it, with a draggable divider
    /// whose ratio is remembered. *Maximize* is the old full view; *Close* returns to the terminal.
    #[test]
    fn files_split_the_workspace_and_maximize_and_close_go_back() {
        let mut rt = runtime(open_box("demo-ui"));
        for t in 0..4 {
            rt.state.tick(1.0 + f64::from(t));
        }
        rt.state.live_selection = rt.state.selected.clone();
        for t in 0..4 {
            rt.state.tick(10.0 + f64::from(t));
        }
        assert!(rt.state.terminal_mut().is_some(), "the terminal is live before Files opens");
        press(&mut rt, "box-tab-Files");
        assert!(rt.state.files.visible && !rt.state.files_cover_terminal(), "a split, not a takeover");
        assert!(rt.state.terminal_mut().is_some(), "the terminal is still live beside the files");
        let a11y = rt.a11y_json();
        says(&a11y, &["Files", "Maximize", "Close", "Agent terminal"]);
        assert!(rt.find("files-split-v").is_some(), "a divider between them (stacked at 1320 wide)");
        // The divider's ratio is remembered in the prefs.
        rt.state.set_pane_fraction("files-split-v", 0.4);
        assert!((rt.state.prefs.pane_fractions["files-split-v"] - 0.4).abs() < 1e-6);
        // Maximize covers the terminal; Restore splits again.
        press(&mut rt, "files-maximize");
        assert!(rt.state.files_cover_terminal() && rt.state.terminal_mut().is_none());
        says(&rt.a11y_json(), &["Restore split"]);
        press(&mut rt, "files-maximize");
        assert!(!rt.state.files_cover_terminal());
        // Close (and Esc, which calls it) returns to the terminal alone, with the keyboard there.
        press(&mut rt, "files-close");
        assert!(!rt.state.files.visible && !rt.state.shell.files_max);
        assert_eq!(rt.state.task_rail.focus_agent, rt.state.selected, "the keyboard goes back to the terminal");
        never_says(&rt.a11y_json(), &["Maximize"]);
        // Opening again starts as a split, not as the last maximized state.
        press(&mut rt, "box-tab-Files");
        press(&mut rt, "files-maximize");
        press(&mut rt, "files-close");
        press(&mut rt, "box-tab-Files");
        assert!(!rt.state.shell.files_max);
    }

    /// In a narrow window the split stacks (terminal above, files below) rather than squeezing the
    /// terminal.
    #[test]
    fn a_narrow_window_stacks_the_files_split() {
        let mut s = open_box("demo-ui");
        s.toggle_files();
        let find = |width: f32, key: &str| {
            let mut rt = Runtime::new(s_clone(&s), crate::ui::view, (width, 860.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            rt.find(key)
        };
        fn s_clone(_s: &State) -> State {
            let mut s = open_box("demo-ui");
            s.toggle_files();
            s
        }
        assert!(find(1100.0, "files-split-v").is_some(), "stacked at 1100 wide");
        assert!(find(1100.0, "files-split-h").is_none());
        assert!(find(1500.0, "files-split-h").is_some(), "side by side at 1500 wide");
    }

    #[test]
    fn a_manager_has_no_details_button_but_its_panel_has_the_details_section() {
        never_says(&scene(open_box("demo-manager")), &["box-details"]);
        let mut s = open_box("demo-manager");
        s.open_panel(PanelTab::Details);
        says(&scene(s), &["Details", "Tags"]);
    }

    use crate::app::shell::PanelTab;

    /// The path of the agent terminal's region: the same node means the terminal wasn't remounted.
    fn terminal_path(a11y: &str) -> String {
        let nodes: serde_json::Value = serde_json::from_str(a11y).unwrap();
        nodes
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["t"] == "Agent terminal")
            .map(|n| n["p"].as_str().unwrap().to_owned())
            .expect("an agent terminal")
    }

    #[test]
    fn scene_panel() {
        // Tucked: the pill bar says what needs you, its ports and usage, and how to open it.
        let a11y = scene(open_box("demo-ui"));
        says(&a11y, &["4 needs you", "3 ports", "claude-sonnet 38% \u{b7} 5h / 62% wk", "Open the panel"]);
        says(&scene(open_box("demo-tests")), &["No harness"]);
        never_says(&a11y, &["Tuck the panel", "Nothing needs you."]);

        // Floating: tabs, sections, corners, Dock and the footer.
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Overview);
        let a11y = scene(s);
        says(&a11y, &["Overview", "Services", "Needs you", "Services and ports", "Usage", "Tuck the panel", "Dock"]);
        says(&a11y, &["Move the panel"]);
        says(&a11y, &["Typing in the terminal tucks it back into the pill bar."]);
        never_says(&a11y, &["Workers", "Activity", "Jobs"]);

        // A manager's panel adds Workers and Activity, and its Jobs.
        let mut s = open_box("demo-manager");
        // Before its box is read (Home may have read it already).
        s.shell.manager_files.clear();
        s.open_panel(PanelTab::Overview);
        let a11y = scene(s);
        says(&a11y, &["Workers", "Activity", "Workers", "Jobs", "No jobs yet.", "Triage 4 new issues", "Showing"]);

        // Docked: Undock and its own footer.
        let mut s = open_box("demo-ui");
        s.dock_panel(true);
        let a11y = scene(s);
        says(&a11y, &["Undock", "Docked beside the terminal."]);
        never_says(&a11y, &["Move the panel", "Typing in the terminal tucks it"]);
    }

    // ---- signing a harness in -------------------------------------------------------------

    const UNSET: (&str, &str) = ("demo", "demo-unconfigured");

    fn signin_phase(s: &State) -> Option<crate::app::signin::Phase> {
        s.signin().map(|f| f.phase)
    }

    /// Ticks through `n` poll intervals.
    fn wait(s: &mut State, from: f64, n: u32) -> f64 {
        let mut t = from;
        for _ in 0..n {
            t += 3.5;
            s.tick(t);
        }
        t
    }

    fn start_sign_in() -> (State, f64) {
        let mut s = harnesses_page();
        apply(&mut s, Action::HarnessSignIn { host: UNSET.0.into(), id: UNSET.1.into() }, None);
        let t = wait(&mut s, 100.0, 2);
        (s, t)
    }

    #[test]
    fn sign_in_makes_a_box_on_the_harness_and_opens_its_terminal_live() {
        let (mut s, _) = start_sign_in();
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Signing));
        let id = s.signin().unwrap().box_id.clone().expect("a box");
        let b = s.host("demo").unwrap().find(&id).expect("in the inventory");
        assert_eq!(b.config.harness_config_id.as_deref(), Some("demo-unconfigured"));
        assert!(b.tag(crate::app::signin::TAG).is_some() && b.title() == "Sign in to Unavailable agent");
        assert_eq!(s.selected, Some(BoxRef::new("demo", &id)));
        assert_eq!(s.live_selection, Some(BoxRef::new("demo", &id)), "the terminal is live, not a saved screen");
        assert!(s.take_terminal_focus(), "and it has the keyboard, with no click");
        let a11y = scene(s);
        says(&a11y, &["Sign Unavailable agent in", "Cancel", "Sign Unavailable agent in, in the terminal."]);
        never_says(&a11y, &["Save this sign-in"]);
    }

    #[test]
    fn a_pending_change_offers_save_and_saving_signs_the_harness_in_and_removes_the_box() {
        let (mut s, mut t) = start_sign_in();
        t = wait(&mut s, t, 3);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Ready));
        let id = s.signin().unwrap().box_id.clone().unwrap();
        let a11y = look(&mut s);
        says(&a11y, &["Save this sign-in", "This saves", "Demo subscription sign-in", "Cancel"]);
        // Nothing has been saved yet.
        assert!(
            s.shell
                .configs("demo")
                .unwrap()
                .configs
                .as_ref()
                .unwrap()
                .iter()
                .any(|c| c.id == "demo-unconfigured" && c.configured == Some(false))
        );
        apply(&mut s, Action::SignInSave {}, None);
        wait(&mut s, t, 4);
        assert!(s.signin().is_none(), "the flow is over");
        assert!(s.host("demo").unwrap().find(&id).is_none(), "the sign-in box is removed");
        assert_eq!(s.shell.page, crate::app::shell::Page::Harnesses(crate::app::shell::HarnessTab::Harnesses));
        let config = s
            .shell
            .configs("demo")
            .unwrap()
            .configs
            .as_ref()
            .unwrap()
            .iter()
            .find(|c| c.id == "demo-unconfigured")
            .unwrap();
        assert_ne!(config.configured, Some(false), "it is set up now");
        let a11y = scene(s);
        says(&a11y, &["Unavailable agent is signed in."]);
    }

    /// The demo's Review agent starts with an expired saved login; signing it in again and saving
    /// must leave its card reading signed in, not the old expiry.
    #[test]
    fn signing_an_expired_harness_in_again_refreshes_its_card() {
        let mut s = harnesses_page();
        says(&look(&mut s), &["Saved login \u{b7} expired"]);
        apply(&mut s, Action::HarnessSignIn { host: "demo".into(), id: "demo-review".into() }, None);
        let t = wait(&mut s, 100.0, 5);
        apply(&mut s, Action::SignInSave {}, None);
        wait(&mut s, t, 6);
        assert!(s.signin().is_none());
        let a11y = look(&mut s);
        never_says(&a11y, &["Saved login \u{b7} expired"]);
        says(&a11y, &["Review agent is signed in."]);
    }

    /// Onboarding step 1: an unsigned harness has Sign X in, which starts the sign-in; once it is
    /// saved the harness reads signed in and Run the check unlocks.
    #[test]
    fn onboarding_signs_the_harness_in_and_then_unlocks_the_check() {
        let mut s = harness_step();
        s.choose_onboarding_harness("demo", "demo-unconfigured");
        let a11y = look(&mut s);
        says(&a11y, &["Sign Unavailable agent in", "Run the check"]);
        let before = crate::ui::psycho::onboarding::harness_step(&s, false);
        assert!(!before.signed_in, "not signed in yet");
        apply(&mut s, Action::HarnessSignIn { host: "demo".into(), id: "demo-unconfigured".into() }, None);
        let t = wait(&mut s, 100.0, 5);
        apply(&mut s, Action::SignInSave {}, None);
        wait(&mut s, t, 5);
        assert!(s.signin().is_none());
        assert_eq!(
            s.shell.page,
            crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness),
            "back on step 1"
        );
        let model = crate::ui::psycho::onboarding::harness_step(&s, false);
        assert!(model.signed_in, "signed in: {}", model.sign_in);
        assert_eq!(model.sign_in, "Signed in (saved login)");
        // The sign-in button is gone and the check is the next thing.
        says(&look(&mut s), &["Signed in (saved login)", "Run the check"]);
    }

    #[test]
    fn the_card_says_sign_in_and_goes_back_to_one_under_way() {
        let mut s = harnesses_page();
        let a11y = look(&mut s);
        // Not set up: its button starts the sign-in.
        says(&a11y, &["Set up"]);
        apply(&mut s, Action::HarnessSignIn { host: "demo".into(), id: "demo-unconfigured".into() }, None);
        wait(&mut s, 100.0, 2);
        // Another sign-in doesn't start beside it.
        apply(&mut s, Action::HarnessSignIn { host: "demo".into(), id: "demo-review".into() }, None);
        assert_eq!(s.signin().unwrap().harness, "demo-unconfigured");
        apply(&mut s, Action::SignInCancel {}, None);
        wait(&mut s, 200.0, 4);
        assert!(s.signin().is_none());
    }

    /// The classic status bar (Approvals (n), Manual refresh) isn't the new shell's.
    #[test]
    fn the_new_shell_draws_no_classic_status_bar_for_manual_refresh() {
        let mut s = shell();
        s.prefs.discobox_refresh_policy.manual = true;
        let a11y = scene(s);
        never_says(&a11y, &["Manual refresh", "Approvals (", "approval-inbox"]);
    }

    /// The header's stats pill and the panel's Details read the same listing the same way: CPU,
    /// memory and disk for a running box, disk alone for a stopped one, and when it was last active.
    #[test]
    fn the_stats_pill_and_the_panel_say_the_same_readings() {
        let mut s = open_box("demo-ui");
        let sel = s.live_selection.clone().expect("open");
        let at = (chrono::Utc::now() - chrono::Duration::minutes(5)).to_rfc3339();
        for b in &mut s.hosts[0].boxes {
            if b.id == sel.id {
                b.runtime.last_active_at = Some(at.clone());
            }
        }
        let h = &s.hosts[0];
        let b = h.find(&sel.id).unwrap();
        let stats = crate::resources::box_stats(b);
        let (cpu, memory, disk) =
            (stats.cpu.clone().expect("cpu"), stats.memory.clone().expect("memory"), stats.disk.clone().expect("disk"));
        let header = crate::ui::psycho::workspace::box_header_model(&s, h, b, false, 1600.0);
        assert_eq!(header.pills.stats, format!("{cpu} \u{b7} {memory} \u{b7} {disk} disk"));
        assert!(header.pills.compact == 0 && header.pills.stats_fit);
        let panel = crate::ui::psycho::panel::model(&s, h, b, false);
        let fact = |label: &str| panel.facts.iter().find(|f| f.label == label).map(|f| f.value.clone());
        assert_eq!((fact("CPU"), fact("Memory"), fact("Disk")), (Some(cpu), Some(memory), Some(disk)));
        assert_eq!(fact("Last active").as_deref(), Some("5 min ago"));
        // On screen: the pill in a wide header, the facts under Details.
        let mut rt = Runtime::new(s, crate::ui::view, (1800.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        says(&rt.a11y_json(), &[&header.pills.stats]);
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Details);
        says(&scene(s), &["CPU", "Memory", "Disk"]);
        // A stopped box reports disk only; with no report at all there's no pill.
        let s = open_box("demo-api");
        let h = &s.hosts[0];
        let b = h.find("demo-api").unwrap();
        let stats = crate::resources::box_stats(b);
        assert!(stats.cpu.is_none() && stats.memory.is_none() && stats.disk.is_some());
        let mut quiet = b.clone();
        quiet.runtime.resources = None;
        assert_eq!(crate::resources::box_stats(&quiet).pill(), "");
    }

    /// A narrow header drops the stats before anything else, and never forces the rest to shrink.
    #[test]
    fn a_narrower_header_drops_the_stats_pill_first() {
        let s = open_box("demo-ui");
        let h = &s.hosts[0];
        let b = h.find("demo-ui").unwrap();
        let pills = |w: f32| crate::ui::psycho::workspace::box_header_model(&s, h, b, false, w).pills;
        assert!(pills(2400.0).stats_fit);
        let first_loss =
            (800..2400).step_by(10).rev().map(|w| w as f32).find(|w| !pills(*w).stats_fit).expect("it drops");
        let (kept, lost) = (pills(first_loss + 10.0), pills(first_loss));
        assert_eq!((kept.compact, lost.compact), (0, 0), "the rest is still in full when the stats go");
    }

    /// Home's harness line says how the harness is signed in as the Harnesses page does
    /// (`harness_login(..).title()`), not a made-up "Signed in · not checked yet".
    #[test]
    fn homes_harness_line_uses_the_same_sign_in_words_as_the_harnesses_page() {
        let mut s = shell();
        for t in 0..4 {
            s.tick(500.0 + f64::from(t) * 70.0);
        }
        let config =
            s.shell.configs("demo").unwrap().configs.as_ref().unwrap().iter().find(|c| c.id == "demo-harness").unwrap();
        let title = s.harness_login("demo", config).title().to_owned();
        assert_eq!(title, "Signed in (saved login)");
        let home = crate::ui::psycho::home::model(&s, 1300.0, false);
        let note = home.harness.expect("a harness").note;
        assert_eq!(note, format!("{title} \u{b7} runs new managers"));
        let a11y = scene(s);
        never_says(&a11y, &["Signed in \u{b7} not checked yet"]);
    }

    /// Draws the state and hands it back, so a flow can go on after looking.
    fn look(s: &mut State) -> String {
        let taken = std::mem::replace(s, State::new(Vec::new(), Prefs::default()));
        let mut rt = Runtime::new(taken, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        if let Some(error) = rt.state.psycho.script.error() {
            panic!("script error: {error}");
        }
        let a11y = rt.a11y_json();
        *s = rt.state;
        a11y
    }

    #[test]
    fn cancel_discards_and_removes_the_box_and_saves_nothing() {
        let (mut s, t) = start_sign_in();
        let id = s.signin().unwrap().box_id.clone().unwrap();
        apply(&mut s, Action::SignInCancel {}, None);
        wait(&mut s, t, 4);
        assert!(s.signin().is_none());
        assert!(s.host("demo").unwrap().find(&id).is_none(), "the box is gone");
        assert!(
            s.shell
                .configs("demo")
                .unwrap()
                .configs
                .as_ref()
                .unwrap()
                .iter()
                .any(|c| c.id == "demo-unconfigured" && c.configured == Some(false)),
            "still not set up"
        );
        says(&scene(s), &["Sign-in to Unavailable agent cancelled. Nothing was saved."]);
    }

    #[test]
    fn a_failed_start_says_why_and_try_again_makes_the_box() {
        let mut s = harnesses_page();
        let server = std::sync::Arc::new(Server {
            extra: Vec::new(),
            demo: crate::client::DemoClient::new(true),
            asked: Default::default(),
            fail_meta: false.into(),
            demo_ui_is: None,
            fail_once: std::sync::Mutex::new(vec![crate::client::Operation::CreateBox]),
        });
        s.hosts[0].client = server.clone();
        apply(&mut s, Action::HarnessSignIn { host: UNSET.0.into(), id: UNSET.1.into() }, None);
        let t = wait(&mut s, 100.0, 2);
        let a11y = look(&mut s);
        says(&a11y, &["Couldn’t start the sign-in. HTTP 500: the pool is busy.", "Try again", "Cancel"]);
        apply(&mut s, Action::SignInRetry {}, None);
        wait(&mut s, t, 2);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Signing));
        let creates =
            server.asked.lock().unwrap().iter().filter(|r| r.operation == crate::client::Operation::CreateBox).count();
        assert_eq!(creates, 2);
    }

    #[test]
    fn a_failed_save_keeps_the_sign_in_and_try_again_saves_it() {
        let mut s = harnesses_page();
        let server = std::sync::Arc::new(Server {
            extra: Vec::new(),
            demo: crate::client::DemoClient::new(true),
            asked: Default::default(),
            fail_meta: false.into(),
            demo_ui_is: None,
            fail_once: std::sync::Mutex::new(vec![crate::client::Operation::SaveHarnessChanges]),
        });
        s.hosts[0].client = server.clone();
        apply(&mut s, Action::HarnessSignIn { host: UNSET.0.into(), id: UNSET.1.into() }, None);
        let mut t = wait(&mut s, 100.0, 5);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Ready));
        apply(&mut s, Action::SignInSave {}, None);
        t = wait(&mut s, t, 1);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Ready), "still there to save");
        let a11y = look(&mut s);
        says(&a11y, &["Couldn’t save the sign-in. HTTP 500: the pool is busy.", "Try again"]);
        apply(&mut s, Action::SignInRetry {}, None);
        wait(&mut s, t, 4);
        assert!(s.signin().is_none(), "saved and removed");
        let saves = server
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.operation == crate::client::Operation::SaveHarnessChanges)
            .count();
        assert_eq!(saves, 2);
    }

    /// Saving a sign-in begins only once the computer can be asked: with it gone the flow stays
    /// where it can be retried or cancelled, instead of waiting in Saving for good.
    #[test]
    fn a_save_with_the_computer_gone_does_not_stick_in_saving() {
        let (mut s, t) = start_sign_in();
        wait(&mut s, t, 3);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Ready));
        s.hosts[0].project_id = None;
        apply(&mut s, Action::SignInSave {}, None);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Ready), "not Saving");
        assert!(s.signin().unwrap().error.as_ref().is_some_and(|(_, m)| m.contains("isn’t connected")));
        apply(&mut s, Action::SignInCancel {}, None);
        assert_eq!(signin_phase(&s), Some(crate::app::signin::Phase::Removing), "Cancel is still accepted");
    }

    /// An answer lost to a reconnect keeps the sign-in box it was about: no second box is made.
    #[test]
    fn a_reconnect_keeps_the_sign_in_box_and_try_again_does_not_make_a_second() {
        let (mut s, t) = start_sign_in();
        let id = s.signin().unwrap().box_id.clone().unwrap();
        let (host, run) = (s.hosts[0].id.clone(), s.signin().unwrap().run());
        let old = s.hosts[0].generation;
        s.hosts[0].generation += 1;
        s.apply(
            crate::app::Msg::SignIn(Box::new(crate::app::signin::Update::Changes {
                host: host.clone(),
                generation: old,
                run,
                result: Err(crate::client::ClientError::new("gone")),
            })),
            t,
        );
        assert_eq!(s.signin().unwrap().box_id.as_deref(), Some(id.as_str()), "the box is still ours");
        // The answer to making a box was lost: try again finds it rather than making another.
        let f = s.shell.signin.current.as_mut().unwrap();
        f.box_id = None;
        f.phase = crate::app::signin::Phase::Starting;
        f.error = Some((crate::app::signin::Retry::Start, "The connection changed. Try again.".into()));
        let before = s.host("demo").unwrap().boxes.len();
        apply(&mut s, Action::SignInRetry {}, None);
        wait(&mut s, t, 2);
        assert_eq!(s.signin().unwrap().box_id.as_deref(), Some(id.as_str()), "the same box is used");
        assert_eq!(s.host("demo").unwrap().boxes.len(), before, "and none was made");
    }

    /// Archive a box the way the sheet does, and let the demo answer.
    fn archive(s: &mut State, ids: &[&str]) {
        for id in ids {
            s.box_action(&BoxRef::new("demo", id), "archive", None);
        }
        // The server archives for a moment before a box is archived and can be purged; read the
        // inventory until it has, as the app does while it polls.
        for _ in 0..10 {
            s.refresh_host("demo");
            s.tick(1.0);
            if ids.iter().all(|id| s.host("demo").unwrap().find(id).is_some_and(crate::model::Sandbox::can_purge)) {
                break;
            }
        }
    }

    fn archived_key(id: &str) -> crate::ui::psycho::boxes::BoxKey {
        let s = shell();
        let h = s.host("demo").unwrap();
        crate::ui::psycho::boxes::BoxKey::of(h, h.find(id).unwrap())
    }

    /// MANAGERS and BOXES collapse from their headers; a collapsed header keeps its count and a dot
    /// when something in it needs you; each manager's workers collapse too; all of it is remembered.
    #[test]
    fn sidebar_sections_collapse_and_are_remembered() {
        let mut s = shell();
        let a11y = scene(open_box("demo-ui"));
        says(&a11y, &["Review API pagination", "Triage 4 new issues"]);
        apply(&mut s, Action::ToggleSidebar { key: "boxes".into() }, None);
        assert!(s.prefs.sidebar_collapsed.contains(&"boxes".to_owned()), "kept in prefs");
        let a11y = scene({
            let mut s = open_box("demo-ui");
            apply(&mut s, Action::ToggleSidebar { key: "boxes".into() }, None);
            s
        });
        never_says(&a11y, &["Review API pagination"]);
        // The header says it is collapsed, keeps the count, and flags a box that needs you.
        says(&a11y, &["Boxes, 3, collapsed, needs you"]);
        says(&a11y, &["Triage 4 new issues"]);
        // Managers collapse on their own, and the workers of one manager apart from the rest.
        let a11y = scene({
            let mut s = open_box("demo-ui");
            apply(&mut s, Action::ToggleSidebar { key: "managers".into() }, None);
            s
        });
        never_says(&a11y, &["terraform-manager", "Triage 4 new issues"]);
        says(&a11y, &["Managers, 1, collapsed", "Review API pagination"]);
        let a11y = scene({
            let mut s = open_box("demo-ui");
            apply(&mut s, Action::ToggleSidebar { key: "workers:demo/demo-manager".into() }, None);
            s
        });
        says(&a11y, &["terraform-manager", "Review API pagination", "2 workers, collapsed"]);
        never_says(&a11y, &["Triage 4 new issues"]);
        // Expanding again forgets it.
        apply(&mut s, Action::ToggleSidebar { key: "boxes".into() }, None);
        assert!(s.prefs.sidebar_collapsed.is_empty());
        // Archived is remembered too.
        assert!(!s.prefs.shell_archived_open);
        apply(&mut s, Action::ToggleArchived {}, None);
        assert!(s.prefs.shell_archived_open);
    }

    /// The headers are buttons the keyboard reaches (focusable, like the Archived toggle).
    #[test]
    fn sidebar_section_headers_are_buttons() {
        let a11y = scene(shell());
        for label in ["Boxes, 3, expanded", "Managers, 1, expanded"] {
            let at = a11y.find(&format!("\"t\":\"{label}\"")).unwrap_or_else(|| panic!("{label} in {a11y}"));
            assert!(a11y[..at].rsplit("{\"k\":").next().unwrap().starts_with("\"button\""), "{label} is a button");
        }
    }

    /// Pool resources is reachable from the new shell: a button on each computer's Home card, the
    /// brand row's computer menu, and View.
    #[test]
    fn pool_resources_has_entry_points_in_the_new_shell() {
        let mut s = home_ready();
        let a11y = scene(home_ready());
        says(&a11y, &["Your computers", "Pool resources"]);
        // The card's button opens the sheet for that computer.
        apply(&mut s, Action::OpenPoolResources { host: "demo".into() }, None);
        assert!(s.pool_resources.is_some(), "the sheet opened");
        // One computer: the brand row offers it directly; the menu lists it; so does View.
        let s = shell();
        assert!(crate::ui::psycho::shell::model(&s, false).pool);
        let entries = crate::ui::sidebar::pool_entries(&s);
        assert_eq!(entries, vec![("pool:demo".to_owned(), "Pool resources\u{2026}".to_owned())]);
        assert_eq!(crate::ui::sidebar::pool_target(&s).as_deref(), Some("demo"));
    }

    /// Archived boxes aren't in the tree; they sit in a collapsed section at the bottom, with
    /// when the server will purge each.
    #[test]
    fn archived_boxes_wait_in_a_collapsed_section_with_restore_and_purge() {
        let mut s = shell();
        archive(&mut s, &["demo-api", "demo-tests"]);
        s.shell.archived_open = false;
        s.shell.archive_picks.clear();
        // A box open, so Home's feed (which says what was archived) isn't on screen.
        s.select(BoxRef::new("demo", "demo-manager"));
        let a11y = scene(s);
        says(&a11y, &["Archived, 2"]);
        never_says(&a11y, &["Review API pagination", "Purged automatically", "Restore"]);

        let mut s = shell();
        archive(&mut s, &["demo-api", "demo-tests"]);
        s.shell.archive_picks.clear();
        s.shell.archived_open = false;
        apply(&mut s, Action::ToggleArchived {}, None);
        let a11y = scene(s);
        says(&a11y, &["Review API pagination", "Investigate integration tests", "Restore", "Purge", "Select all"]);
        says(&a11y, &["Purged automatically in 24 hr."]);
        never_says(&a11y, &["Purge 1"]);
    }

    #[test]
    fn archiving_opens_the_section_but_never_ticks_a_box_for_purge() {
        let mut s = shell();
        assert!(!s.shell.archived_open);
        // The box just archived is never ticked, but ticks on other boxes (an unrelated archive,
        // say onboarding archiving its own source) are the person's and stay.
        s.shell.archive_picks = vec![BoxRef::new("demo", "demo-tests"), BoxRef::new("demo", "demo-api")];
        archive(&mut s, &["demo-api"]);
        assert!(s.shell.archived_open);
        assert_eq!(s.shell.archive_picks, vec![BoxRef::new("demo", "demo-tests")], "only the archived box is unticked");
        let a11y = scene(s);
        says(&a11y, &["Review API pagination"]);
        never_says(&a11y, &["Purge 1"]);
    }

    #[test]
    fn restore_and_purge_use_the_confirmation_sheet_and_bulk_purge_takes_the_ticked_boxes() {
        let mut s = shell();
        archive(&mut s, &["demo-api", "demo-tests"]);
        s.shell.archive_picks.clear();
        // Restore, then Purge for one row.
        apply(&mut s, Action::ConfirmBox { key: archived_key("demo-api"), action: "unarchive".into() }, None);
        let sheet = s.action_sheet.take().expect("the Restore sheet");
        assert!(sheet.action == crate::app::actions::Action::Restore && sheet.targets.len() == 1);
        apply(&mut s, Action::ConfirmBox { key: archived_key("demo-api"), action: "purge".into() }, None);
        assert!(s.action_sheet.take().unwrap().action == crate::app::actions::Action::Purge);
        // Nothing ticked: nothing to purge.
        apply(&mut s, Action::PurgePicked {}, None);
        assert!(s.action_sheet.is_none());
        // Tick both, purge them together; a live box can't be ticked.
        apply(&mut s, Action::PickArchived { key: archived_key("demo-api") }, None);
        apply(&mut s, Action::PickArchived { key: archived_key("demo-ui") }, None);
        assert_eq!(s.shell.archive_picks.len(), 1);
        apply(&mut s, Action::PickAllArchived {}, None);
        assert_eq!(s.shell.archive_picks.len(), 2);
        apply(&mut s, Action::PurgePicked {}, None);
        let sheet = s.action_sheet.take().expect("the Purge sheet");
        assert!(sheet.action == crate::app::actions::Action::Purge && sheet.targets.len() == 2);
        // Select all twice unticks.
        apply(&mut s, Action::PickAllArchived {}, None);
        assert!(s.shell.archive_picks.is_empty());
    }

    /// Two computers, archived boxes on both: the section lists them all.
    fn two_computers_with_archived_boxes() -> State {
        let mut s = shell();
        let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
        s.hosts.push(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        let boxes: Vec<_> = ["demo", "lab"]
            .iter()
            .flat_map(|h| {
                s.host(h).unwrap().boxes.iter().take(2).map(move |b| BoxRef::new(h, &b.id)).collect::<Vec<_>>()
            })
            .collect();
        for b in &boxes {
            s.box_action(b, "archive", None);
        }
        for _ in 0..10 {
            for h in ["demo", "lab"] {
                s.refresh_host(h);
            }
            s.tick(1.0);
            if boxes.iter().all(|b| s.host(&b.host).unwrap().find(&b.id).is_some_and(crate::model::Sandbox::can_purge))
            {
                break;
            }
        }
        s.shell.archive_picks.clear();
        s.shell.archived_open = true;
        s
    }

    /// Select all with archived boxes on two computers used to open nothing: a sheet takes one
    /// computer's boxes. It purges the first computer's, keeps the other's ticked and says so.
    #[test]
    fn purging_picks_across_computers_purges_one_computer_at_a_time_and_says_so() {
        let mut s = two_computers_with_archived_boxes();
        apply(&mut s, Action::PickAllArchived {}, None);
        assert_eq!(s.shell.archive_picks.len(), 4);
        apply(&mut s, Action::PurgePicked {}, None);
        let sheet = s.action_sheet.take().expect("a Purge sheet opens, not nothing");
        assert!(sheet.action == crate::app::actions::Action::Purge);
        assert_eq!(sheet.targets.len(), 2);
        assert!(sheet.targets.iter().all(|t| t.id.host == sheet.targets[0].id.host));
        assert_eq!(s.shell.archive_picks.len(), 4, "the other computer's boxes stay ticked");
        let (text, warning) = s.notice.clone().expect("it says why only some are purged now");
        assert!(text.contains("Lab") && warning, "{text}");
    }

    /// Ticks on a computer that is out of scope are out of view: the Purge link and the purge
    /// ignore them, and they are still ticked when that computer is shown again.
    #[test]
    fn purge_acts_only_on_ticks_in_the_computer_in_scope() {
        let mut s = two_computers_with_archived_boxes();
        let archived = |s: &State, host: &str| -> Vec<BoxRef> {
            s.host(host).unwrap().boxes.iter().filter(|b| b.is_archived()).map(|b| BoxRef::new(host, &b.id)).collect()
        };
        // Tick one on Lab, then one on Demo, in that order, with every computer shown.
        let (lab, demo) = (archived(&s, "lab")[0].clone(), archived(&s, "demo")[0].clone());
        s.shell.archive_picks = vec![lab.clone(), demo.clone()];
        s.set_scope(Some("demo".into()));
        let a11y = scene(std::mem::replace(&mut s, shell()));
        says(&a11y, &["Purge 1"]);
        never_says(&a11y, &["on Lab"]);

        let mut s = two_computers_with_archived_boxes();
        s.shell.archive_picks = vec![lab.clone(), demo.clone()];
        s.set_scope(Some("demo".into()));
        apply(&mut s, Action::PurgePicked {}, None);
        let sheet = s.action_sheet.take().expect("a Purge sheet opens for what is in view");
        assert_eq!(sheet.targets.iter().map(|t| t.id.clone()).collect::<Vec<_>>(), vec![demo.clone()]);
        assert!(s.shell.archive_picks.contains(&lab), "the hidden tick is kept, not acted on");

        // Only a hidden tick: nothing to purge here, and no sheet opens for the other computer.
        let mut s = two_computers_with_archived_boxes();
        s.shell.archive_picks = vec![lab.clone()];
        s.set_scope(Some("demo".into()));
        apply(&mut s, Action::PurgePicked {}, None);
        assert!(s.action_sheet.is_none(), "{:?}", s.action_sheet.as_ref().map(|a| a.targets.len()));
    }

    /// Select all (and clear all) only touches what is in view; ticks on another computer stay.
    #[test]
    fn select_all_in_one_computer_keeps_the_ticks_of_another() {
        let mut s = two_computers_with_archived_boxes();
        let lab =
            s.host("lab").unwrap().boxes.iter().find(|b| b.is_archived()).map(|b| BoxRef::new("lab", &b.id)).unwrap();
        s.shell.archive_picks = vec![lab.clone()];
        s.set_scope(Some("demo".into()));
        apply(&mut s, Action::PickAllArchived {}, None);
        assert!(s.shell.archive_picks.contains(&lab), "the hidden tick survives select all");
        assert_eq!(s.shell.archive_picks.iter().filter(|t| t.host == "demo").count(), 2);
        apply(&mut s, Action::PickAllArchived {}, None);
        assert_eq!(s.shell.archive_picks, vec![lab], "clearing what is in view leaves the other one");
    }

    /// With two computers shown each archived row names its computer, and the link says what it
    /// purges next: all of them when they are on one computer, one computer's when they span two.
    #[test]
    fn archived_rows_name_their_computer_and_the_link_says_what_it_purges_next() {
        let mut s = two_computers_with_archived_boxes();
        apply(&mut s, Action::PickAllArchived {}, None);
        let a11y = scene(s);
        says(
            &a11y,
            &[
                "Purge 2 on Demo computer",
                "Purged automatically in 24 hr. · Lab",
                "Purged automatically in 24 hr. · Demo computer",
            ],
        );
        never_says(&a11y, &["Purge 4"]);
        let mut s = two_computers_with_archived_boxes();
        apply(&mut s, Action::PickAllArchived {}, None);
        s.shell.archive_picks.retain(|t| t.host == "lab");
        let a11y = scene(s);
        says(&a11y, &["Purge 2"]);
        never_says(&a11y, &["on Lab"]);
        // One computer in view: no computer in the note.
        let mut one = shell();
        archive(&mut one, &["demo-api"]);
        never_says(&scene(one), &["24 hr. ·"]);
    }

    /// The whole round trip: purge one computer's boxes, then the other's. The run isn't cut short
    /// ("The box or connection changed"), purged boxes leave the ticks and the count, and what is
    /// left stays ticked for the second round.
    #[test]
    fn purging_every_archived_box_takes_two_rounds_and_leaves_nothing_ticked() {
        let mut s = two_computers_with_archived_boxes();
        apply(&mut s, Action::PickAllArchived {}, None);
        for round in 0..2 {
            apply(&mut s, Action::PurgePicked {}, None);
            assert!(s.action_sheet.is_some(), "round {round} opens a sheet");
            s.action_sheet.as_mut().unwrap().input = rune::TextEdit::new("DELETE");
            s.submit_action_sheet();
            for _ in 0..20 {
                s.tick(1.0);
                if s.action_sheet.is_none() {
                    break;
                }
            }
            let sheet = s.action_sheet.as_ref();
            assert!(
                sheet.is_none(),
                "round {round}: the sheet closes with nothing failed: {:?}",
                sheet.and_then(|d| d.summary.as_ref().map(|m| &m.failures))
            );
            for h in ["demo", "lab"] {
                s.refresh_host(h);
            }
            s.tick(1.0);
        }
        let left = s.scoped_hosts().flat_map(|h| h.boxes.iter()).filter(|b| b.is_archived()).count();
        assert_eq!(left, 0, "every archived box is purged");
        assert!(s.shell.archive_picks.is_empty(), "{:?}", s.shell.archive_picks);
    }

    /// A pick that can't be purged yet doesn't stop the others, and when none can go the sidebar
    /// says so instead of doing nothing; an open sheet is named too.
    #[test]
    fn purge_picked_never_does_nothing_silently() {
        let mut s = two_computers_with_archived_boxes();
        apply(&mut s, Action::PickAllArchived {}, None);
        let demo: Vec<BoxRef> = s.shell.archive_picks.iter().filter(|t| t.host == "demo").cloned().collect();
        // One of the first computer's boxes is still busy.
        s.pending_actions.push((demo[0].clone(), "start".into()));
        apply(&mut s, Action::PurgePicked {}, None);
        let sheet = s.action_sheet.take().expect("the other box still purges");
        assert_eq!(sheet.targets.len(), 1);
        let (text, _) = s.notice.take().expect("and the busy one is explained");
        assert!(text.contains("can’t be purged yet"), "{text}");
        // Both of them busy: the next computer goes instead of nothing happening.
        s.pending_actions.push((demo[1].clone(), "start".into()));
        apply(&mut s, Action::PurgePicked {}, None);
        let sheet = s.action_sheet.take().expect("the next computer's boxes purge");
        assert!(sheet.targets.iter().all(|t| t.id.host == "lab"));
        // Only busy boxes are ticked: a message, no sheet.
        s.shell.archive_picks = demo;
        apply(&mut s, Action::PurgePicked {}, None);
        assert!(s.action_sheet.is_none());
        assert!(s.notice.take().is_some_and(|(t, bad)| bad && t.contains("can’t be purged yet")));
        // Another sheet is open: it is named.
        s.shell.archive_picks = s
            .host("lab")
            .unwrap()
            .boxes
            .iter()
            .filter(|b| b.is_archived())
            .map(|b| BoxRef::new("lab", &b.id))
            .collect();
        apply(&mut s, Action::PurgePicked {}, None);
        assert!(s.action_sheet.is_some());
        apply(&mut s, Action::PurgePicked {}, None);
        assert!(s.notice.take().is_some_and(|(t, _)| t.contains("open first")));
    }

    #[test]
    fn the_purge_note_counts_down_the_servers_day() {
        use crate::ui::psycho::shell::purge_note;
        assert_eq!(purge_note(None, 0), "Purged automatically 24 hours after it was archived.");
        assert_eq!(purge_note(Some(0), 3_600), "Purged automatically in 23 hr.");
        assert_eq!(purge_note(Some(0), 86_400 - 600), "Purged automatically in 10 min.");
        assert_eq!(purge_note(Some(0), 86_400 - 30), "Purged automatically in under a minute.");
        assert_eq!(purge_note(Some(0), 90_000), "Purged automatically soon.");
    }

    /// Archive is in the ⋯ menu and the sidebar's context menu (both are the box menu) for a box
    /// that isn't archived; an archived one offers Restore and Purge instead.
    #[test]
    fn the_box_menu_offers_archive_then_restore_and_purge() {
        use crate::app::actions::Action as A;
        let mut s = shell();
        let live = s.host("demo").unwrap().find("demo-api").unwrap().clone();
        assert!(A::Archive.available(&live) && !A::Purge.available(&live) && !A::Restore.available(&live));
        archive(&mut s, &["demo-api"]);
        let gone = s.host("demo").unwrap().find("demo-api").unwrap().clone();
        assert!(!A::Archive.available(&gone) && A::Purge.available(&gone) && A::Restore.available(&gone));
    }

    /// The header's ports pill and the panel's Services count the same forwards, the desktop
    /// included.
    #[test]
    fn the_ports_pill_counts_every_forward_the_services_tab_lists() {
        let s = open_box("demo-ui");
        let listed = s.services.ports().count();
        assert!(listed >= 3, "the demo box forwards the desktop and two more: {listed}");
        let sel = s.live_selection.clone().expect("a box is open");
        let h = s.hosts.iter().find(|h| h.id == sel.host).expect("its computer");
        let b = h.find(&sel.id).expect("the box");
        let model = crate::ui::psycho::workspace::box_header_model(&s, h, b, false, 1400.0);
        assert_eq!(model.pills.ports as usize, listed);
        let desktops = s.services.ports().filter(|f| f.report.is_desktop()).count();
        assert!(desktops >= 1 && model.pills.ports as usize > listed - desktops, "the desktop is counted");
        says(&scene(open_box("demo-ui")), &[&format!("{listed} ports")]);
    }

    /// One place shows a box's facts: the panel. Its sections are built from the same models the
    /// separate Details view used, so the pill, the panel and the classic inspector can't disagree.
    #[test]
    fn the_panel_shows_the_desktop_ports_and_facts_the_details_view_showed() {
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Services);
        let a11y = scene(s);
        says(&a11y, &["Desktop", "Open Desktop", "Box 6900 \u{b7} HTTP", "Box 5432 \u{b7} TCP"]);
        // The Overview says the same of the desktop, shortly.
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Overview);
        says(&scene(s), &["Desktop \u{b7} Box 6900 \u{b7} HTTP", "Open Desktop", "All services and ports"]);
        // With no declared service at all, the desktop alone is still something to show.
        let mut s = open_box("demo-ui");
        s.services.rows.clear();
        s.open_panel(PanelTab::Overview);
        let a11y = scene(s);
        says(&a11y, &["Open Desktop"]);
        never_says(&a11y, &["No services yet"]);
        // The inspector (classic) says the same of the same box.
        says(&scene(demo("demo-ui", "services")), &["Open Desktop", "Box 6900 \u{b7} HTTP"]);
        // Details: the facts and tags, identical to the inspector's model.
        let s = open_box("demo-ui");
        let (h, b) = s.selected_box().unwrap();
        let inspector = crate::ui::psycho::inspector::model(&s, h, b);
        let panel = crate::ui::psycho::panel::model(&s, h, b, false);
        // The panel adds the box's readings after the inspector's facts.
        let shared = &panel.facts[..inspector.facts.len()];
        assert_eq!(serde_json::to_string(shared).unwrap(), serde_json::to_string(&inspector.facts).unwrap());
        assert!(
            panel.facts[inspector.facts.len()..]
                .iter()
                .all(|f| ["CPU", "Memory", "Disk", "Last active"].contains(&f.label.as_str()))
        );
        assert_eq!(serde_json::to_string(&panel.tags).unwrap(), serde_json::to_string(&inspector.tags).unwrap());
        assert!(!panel.facts.is_empty());
        let labels: Vec<_> = panel.facts.iter().map(|f| f.label.as_str()).collect();
        for want in ["Harness", "Status", "Pool"] {
            assert!(labels.iter().any(|l| l.contains(want)), "{want} in {labels:?}");
        }
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Details);
        let a11y = scene(s);
        for fact in &panel.facts {
            says(&a11y, &[fact.label.as_str()]);
        }
    }

    #[test]
    fn the_services_tab_says_so_when_there_are_none() {
        let mut s = open_box("demo-api");
        s.open_panel(PanelTab::Services);
        says(&scene(s), &["Start this box to open its services and ports."]);
    }

    #[test]
    fn pills_open_the_panel_at_their_section_and_the_toggle_tucks_it() {
        let mut rt = runtime(open_box("demo-ui"));
        press(&mut rt, "pill-ports");
        assert!(rt.state.shell.panel.open && rt.state.shell.panel.tab == PanelTab::Services);
        press(&mut rt, "pill-needs");
        assert!(rt.state.shell.panel.open && rt.state.shell.panel.tab == PanelTab::Overview);
        press(&mut rt, "pill-toggle");
        assert!(!rt.state.shell.panel.open, "the toggle tucks it");
        press(&mut rt, "pill-toggle");
        assert!(rt.state.shell.panel.open, "and opens it again");
        press(&mut rt, "panel-tab-services");
        assert_eq!(rt.state.shell.panel.tab, PanelTab::Services);
        press(&mut rt, "pill-usage");
        assert_eq!(rt.state.shell.panel.tab, PanelTab::Overview);
    }

    #[test]
    fn a_manager_has_a_workers_pill_that_opens_its_workers() {
        let mut rt = runtime(open_box("demo-manager"));
        press(&mut rt, "pill-workers");
        assert!(rt.state.shell.panel.open && rt.state.shell.panel.tab == PanelTab::Workers);
        says(&rt.a11y_json(), &["Nudge reviews over 7 days", "Triage 4 new issues", "Open"]);
        press(&mut rt, "panel-open-demo-worker-triage");
        assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-worker-triage")));
        assert_eq!(
            crate::ui::psycho::panel::tab(&rt.state, false),
            PanelTab::Overview,
            "a worker has no Workers section"
        );
    }

    #[test]
    fn dock_and_undock_are_kept_in_the_prefs_and_the_panel_comes_back_where_it_was_dropped() {
        let mut rt = runtime(open_box("demo-ui"));
        press(&mut rt, "pill-toggle");
        rt.state.shell.panel.area = [900.0, 700.0];
        rt.state.shell.panel.size = [372.0, 400.0];
        rt.state.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
        rt.state.drag_panel(rune::Phase::Move, -200.0, 100.0, false);
        rt.state.drag_panel(rune::Phase::Up, -200.0, 100.0, false);
        let dropped = rt.state.prefs.panel_position;
        assert!(dropped.is_some());
        press(&mut rt, "panel-dock");
        assert!(rt.state.prefs.panel_docked);
        press(&mut rt, "panel-dock");
        assert!(!rt.state.prefs.panel_docked && rt.state.shell.panel.open, "Undock puts it back over the terminal");
        assert_eq!(rt.state.prefs.panel_position, dropped, "where it was last dropped");
        press(&mut rt, "panel-tuck");
        assert!(!rt.state.shell.panel.open);
    }

    #[test]
    fn dragging_the_panel_keeps_it_inside_snaps_to_edges_and_scales_with_the_window() {
        use crate::app::shell::{PANEL_MARGIN, PANEL_SNAP};
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Overview);
        s.shell.panel.area = [900.0, 700.0];
        s.shell.panel.size = [372.0, 400.0];
        // The corner it starts in is the top right.
        assert_eq!(s.panel_offset(), Some([900.0 - 372.0 - PANEL_MARGIN, PANEL_MARGIN]));
        // Dragged far past the left and top edges it stops at the margin, and the drop is saved.
        s.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
        s.drag_panel(rune::Phase::Move, -2000.0, -2000.0, false);
        assert_eq!(s.panel_offset(), Some([PANEL_MARGIN, PANEL_MARGIN]));
        s.drag_panel(rune::Phase::Up, -2000.0, -2000.0, false);
        assert!(s.save_at.is_some());
        // Dropped near an edge it snaps; farther away it stays where it is.
        s.shell.panel.grab = Some([PANEL_MARGIN, PANEL_MARGIN]);
        s.drag_panel(rune::Phase::Up, PANEL_SNAP - 2.0, 200.0, false);
        let [x, y] = s.panel_offset().unwrap();
        assert_eq!(x, PANEL_MARGIN, "within 12 points of the left edge snaps to it");
        assert_eq!(y, PANEL_MARGIN + 200.0);
        // A smaller window moves it with the same fractions and keeps it inside.
        s.shell.panel.area = [600.0, 500.0];
        let [x, y] = s.panel_offset().unwrap();
        assert!(x + 372.0 + PANEL_MARGIN <= 600.0 && y + 400.0 + PANEL_MARGIN <= 500.0);
        // Too small to hold it: it sits at the margin instead of leaving the window's top left.
        s.shell.panel.area = [300.0, 300.0];
        assert_eq!(s.panel_offset(), Some([PANEL_MARGIN, PANEL_MARGIN]));
        // A cancelled drag puts it back.
        s.shell.panel.area = [900.0, 700.0];
        let before = s.prefs.panel_position;
        let [x, y] = s.panel_offset().unwrap();
        s.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
        s.drag_panel(rune::Phase::Move, 50.0, 50.0, false);
        s.drag_panel(rune::Phase::Up, 50.0, 50.0, true);
        assert_eq!(s.panel_offset(), Some([x, y]));
        assert_eq!(s.prefs.panel_position, before);
    }

    #[test]
    fn a_long_title_wraps_to_two_lines_in_the_panel_and_keeps_its_full_name() {
        let long = "Triage the four new issues in the terraform provider and label each by area and severity until the queue is empty";
        let mut s = open_box("demo-worker-triage");
        for b in &mut s.hosts[0].boxes {
            if b.id == "demo-worker-triage" {
                b.display_name = long.into();
            }
        }
        s.open_panel(PanelTab::Overview);
        let a11y: serde_json::Value = serde_json::from_str(&scene(s)).unwrap();
        let title = a11y
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["p"].as_str().is_some_and(|p| p.contains("panel-floating") && p.ends_with("#1/#0")))
            .expect("the panel's title");
        let h = title["r"][3].as_f64().unwrap();
        assert!(h > 20.0 && h < 40.0, "two lines, not one and not three: {h}");
        assert!(title["r"][2].as_f64().unwrap() > 250.0, "the title has the row, not a sliver");
        assert_eq!(title["t"].as_str(), Some(long), "the accessible name is the whole title");
    }

    #[test]
    fn the_grip_moves_the_panel_with_the_arrow_keys() {
        let mut rt = runtime(open_box("demo-ui"));
        press(&mut rt, "pill-toggle");
        says(&rt.a11y_json(), &["Move the panel"]);
        rt.state.shell.panel.area = [900.0, 700.0];
        rt.state.shell.panel.size = [372.0, 400.0];
        let [x, y] = rt.state.panel_offset().unwrap();
        rt.state.nudge_panel(-16.0, 16.0);
        let [nx, ny] = rt.state.panel_offset().unwrap();
        assert!((nx - (x - 16.0)).abs() < 0.01 && (ny - (y + 16.0)).abs() < 0.01);
        assert!(rt.state.save_at.is_some(), "a nudge is remembered");
    }

    #[test]
    fn the_box_switcher_lists_the_manager_and_its_workers_and_switches_between_them() {
        let mut rt = runtime(open_box("demo-worker-triage"));
        press(&mut rt, "pill-toggle");
        says(&rt.a11y_json(), &["Worker"]);
        press(&mut rt, "panel-box-menu");
        let menu = rt.popup_menu().expect("the box switcher");
        assert!(menu.find("box:demo-manager").is_some() && menu.find("box:demo-worker-triage").is_some());
        assert!(menu.find("page").is_none(), "a worker has no manager page");
        rt.resolve_popup(Some("box:demo-manager")).unwrap();
        assert_eq!(rt.state.selected, Some(BoxRef::new("demo", "demo-manager")));
        assert!(rt.state.shell.panel.open, "the panel keeps its state across the move");
        press(&mut rt, "panel-box-menu");
        assert!(rt.popup_menu().expect("the manager's switcher").find("page").is_some());
    }

    #[test]
    fn the_terminal_is_the_same_node_tucked_floating_and_docked() {
        let tucked = terminal_path(&scene(open_box("demo-ui")));
        let mut s = open_box("demo-ui");
        s.open_panel(PanelTab::Overview);
        let floating = terminal_path(&scene(s));
        let mut s = open_box("demo-ui");
        s.dock_panel(true);
        let docked = terminal_path(&scene(s));
        assert_eq!(tucked, floating);
        assert_eq!(tucked, docked);
    }

    fn key(rt: &mut Runtime<State>, key: rune::Key, shift_ctrl: bool) {
        let mut mods = rune::Mods::default();
        if shift_ctrl {
            mods.ctrl = true;
            mods.shift = true;
        }
        rt.key(rune::KeyEvent { key, mods });
        rt.frame(rt.state.now + 0.02);
    }

    fn typing_runtime(id: &str) -> Runtime<State> {
        let mut rt = runtime(open_box(id));
        rt.on_key = Some(crate::on_key);
        // Clicking the terminal gives it the keyboard.
        let (x, y) = rt.find(crate::ui::terminal::FOCUS_KEY).expect("a terminal");
        rt.pointer_down(x + 4.0, y + 4.0);
        rt.pointer_up(x + 4.0, y + 4.0);
        rt.frame(rt.state.now + 0.02);
        rt
    }

    fn rect_of(rt: &Runtime<State>, key: &str) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .unwrap_or_else(|| panic!("no {key}"))
            .rect
    }

    /// One click anywhere in the terminal pane, its margin included, gives the terminal the
    /// keyboard: no second click, whatever had focus before.
    #[test]
    fn one_click_in_the_terminal_pane_gives_the_terminal_the_keyboard() {
        let focused = |rt: &Runtime<State>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
        let pane = |rt: &Runtime<State>| rect_of(rt, "pane-agent");
        let vt = |rt: &Runtime<State>| rect_of(rt, crate::ui::terminal::FOCUS_KEY);
        let (p, v) = (pane(&typing_runtime("demo-ui")), vt(&typing_runtime("demo-ui")));
        assert!(p[0] < v[0] && p[1] < v[1], "the pane has a margin around the terminal: {p:?} {v:?}");
        // The pane's own corner, its left margin, and the terminal's top-left.
        for (dx, dy) in [(3.0, 3.0), (3.0, v[1] - p[1] + 20.0), (v[0] - p[0] + 3.0, v[1] - p[1] + 3.0)] {
            let mut rt = typing_runtime("demo-ui");
            // Something else has the focus first.
            rt.state.focus_agent_pane();
            let (x, y) = (p[0] + dx, p[1] + dy);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(rt.state.now + 0.02);
            assert_eq!(
                focused(&rt).as_deref(),
                Some(crate::ui::terminal::FOCUS_KEY),
                "one click at +({dx}, {dy}) in the pane focuses the terminal"
            );
        }
    }

    /// The box header drags the window (macOS has no titlebar below the traffic lights), and a
    /// double press on it does not zoom; its controls keep their presses (act 4, `window_drag_only`).
    #[test]
    fn the_box_header_drags_the_window_without_taking_its_controls_presses() {
        use rune::TitlebarAction;
        let mut rt = runtime(open_box("demo-ui"));
        rt.frame(0.5);
        let _ = rt.take_titlebar_action();
        // A bare part of the header: between the tabs and the pill bar.
        let (x, y) = (595.0, 26.0);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 20.0, y);
        assert_eq!(rt.take_titlebar_action(), Some(TitlebarAction::Drag), "dragging the header moves the window");
        rt.pointer_up(x + 20.0, y);
        // Two quick presses: no zoom or minimise.
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        assert_ne!(rt.take_titlebar_action(), Some(TitlebarAction::DoubleClick), "a double press must not zoom");
        // A tab keeps its press: it switches the tab and does not start a drag.
        rt.frame(rt.state.now + 0.5);
        let (tx, ty) = rt.find("box-tab-Files").expect("the Files tab");
        let _ = rt.take_titlebar_action();
        rt.pointer_down(tx, ty);
        rt.pointer_move(tx + 1.0, ty);
        rt.pointer_up(tx, ty);
        assert_eq!(rt.take_titlebar_action(), None, "a press on a control is not a window drag");
        rt.frame(rt.state.now + 0.02);
        assert!(rt.state.files.visible, "the press reached the tab");
    }

    /// Losing and regaining the window's focus (Cmd+Tab, a click on another app) leaves the
    /// terminal as the focused element, so the activating click and the next key reach it.
    #[test]
    fn window_activation_leaves_the_terminal_focused() {
        let mut rt = typing_runtime("demo-ui");
        for focused in [false, true] {
            rt.state.set_window_focus(focused);
            rt.frame(rt.state.now + 0.02);
        }
        let key = rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
        assert_eq!(key.as_deref(), Some(crate::ui::terminal::FOCUS_KEY));
    }

    #[test]
    fn typing_in_the_terminal_tucks_a_floating_panel_but_not_a_docked_one() {
        let mut rt = typing_runtime("demo-ui");
        rt.state.open_panel(PanelTab::Overview);
        rt.frame(rt.state.now + 0.02);
        key(&mut rt, rune::Key::Text("a".into()), false);
        assert!(!rt.state.shell.panel.open, "a typed key tucks the floating panel");

        let mut rt = typing_runtime("demo-ui");
        rt.state.dock_panel(true);
        rt.frame(rt.state.now + 0.02);
        key(&mut rt, rune::Key::Text("a".into()), false);
        assert!(rt.state.prefs.panel_docked && rt.state.panel_showing(), "typing doesn't tuck a docked panel");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_chord_toggles_the_panel_and_never_reaches_the_terminal() {
        let mut rt = typing_runtime("demo-ui");
        key(&mut rt, rune::Key::Text("i".into()), true);
        assert!(rt.state.shell.panel.open, "Ctrl+Shift+I opens it");
        key(&mut rt, rune::Key::Text("i".into()), true);
        assert!(!rt.state.shell.panel.open, "and tucks it");
    }

    /// Selecting a box only reads it: no attach, no new terminal, no tool, no box action, and no
    /// request to a service or file route, whatever tab, panel or dock is showing. The reads the
    /// app makes of a stopped or sleeping box are its inventory row, its terminals and its saved
    /// screen (the Classic behaviour: a saved screen is shown read-only, and Start is explicit).
    #[test]
    fn selecting_a_stopped_or_sleeping_box_sends_nothing_that_starts_or_attaches() {
        use crate::app::shell::PanelTab;
        use crate::client::Operation;
        for (label, state, display) in
            [("stopped", "stopped", "stopped"), ("sleeping", "sleeping", "running"), ("idle", "idle", "stopped")]
        {
            for (interactive, docked, tab) in [
                (true, false, None),
                (false, false, None),
                (true, true, Some(PanelTab::Overview)),
                (true, false, Some(PanelTab::Services)),
                (true, false, Some(PanelTab::Workers)),
                (true, false, Some(PanelTab::Activity)),
            ] {
                let mut s = shell();
                let server = std::sync::Arc::new(Server {
                    extra: Vec::new(),
                    demo: crate::client::DemoClient::new(true),
                    asked: Default::default(),
                    fail_meta: false.into(),
                    demo_ui_is: Some((state, display)),
                    fail_once: Default::default(),
                });
                s.hosts[0].client = server.clone();
                for b in &mut s.hosts[0].boxes {
                    if b.id == "demo-ui" {
                        b.runtime.runtime_state = Some(state.into());
                        b.runtime.display_state = Some(display.into());
                    }
                }
                let target = BoxRef::new("demo", "demo-ui");
                assert!(!s.find_box(&target).unwrap().has_running_runtime(), "{label} isn’t running");
                s.dock_panel(docked);
                if interactive {
                    s.select(target.clone());
                } else {
                    s.select_preview(target.clone());
                }
                if let Some(tab) = tab {
                    s.open_panel(tab);
                }
                s.set_manager_tab(ManagerTab::Terminal);
                for t in 0..14 {
                    s.tick(100.0 + f64::from(t) * 4.0);
                }
                let mut rt = runtime(s);
                rt.frame(1.0);
                let s = &mut rt.state;
                assert_eq!(s.live_selection, None, "{label}: no live terminal");
                assert!(s.terminal().is_none(), "{label}: nothing attached");
                assert!(s.pending_actions.is_empty(), "{label}: no action pending");
                for r in server.asked.lock().unwrap().iter().filter(|r| r.sandbox_id.as_deref() == Some("demo-ui")) {
                    assert!(
                        !matches!(
                            r.operation,
                            Operation::NewShell
                                | Operation::NewAgent
                                | Operation::OpenTool
                                | Operation::BoxAction
                                | Operation::Services
                                | Operation::Files
                                | Operation::CreateBox
                                | Operation::CloseShell
                                | Operation::CloseTerminal
                        ),
                        "{label} ({interactive}/{docked}/{tab:?}): {:?} was sent on select: {}",
                        r.operation,
                        serde_json::to_string(r).unwrap_or_default()
                    );
                }
            }
        }
    }

    #[test]
    fn clicking_a_running_box_puts_the_keyboard_in_its_terminal_docked_or_not() {
        let mut s = shell();
        assert!(!s.prefs.panel_docked);
        s.select(BoxRef::new("demo", "demo-ui"));
        assert!(s.find_box(&BoxRef::new("demo", "demo-ui")).unwrap().has_running_runtime());
        assert_eq!(s.task_rail.focus_agent, s.selected, "a running box takes the keyboard");
        let mut s = shell();
        s.select(BoxRef::new("demo", "demo-api"));
        assert!(!s.find_box(&BoxRef::new("demo", "demo-api")).unwrap().has_running_runtime());
        assert_eq!(s.task_rail.focus_agent, None, "a stopped box has no terminal to focus");
    }

    #[test]
    fn docked_follows_you_to_a_worker_and_back_to_its_managers_terminal() {
        let mut rt = runtime(open_box("demo-manager"));
        rt.state.dock_panel(true);
        rt.state.set_manager_tab(ManagerTab::Overview);
        rt.state.select(BoxRef::new("demo", "demo-worker-triage"));
        assert!(rt.state.panel_showing(), "docking is window-wide");
        rt.state.select(BoxRef::new("demo", "demo-manager"));
        assert!(rt.state.prefs.panel_docked && rt.state.panel_showing());
        assert_eq!(rt.state.manager_tab(), ManagerTab::Terminal, "a docked manager opens on its Terminal");
        assert_eq!(rt.state.task_rail.focus_agent, rt.state.selected, "with the keyboard in the terminal");
    }

    #[test]
    fn the_panel_needs_a_box_and_the_new_shell() {
        let mut s = open_box("demo-ui");
        s.open_home();
        s.open_panel(PanelTab::Overview);
        s.toggle_panel();
        assert!(!s.panel_showing() && !s.shell.panel.open);
        let mut classic = open_box("demo-ui");
        classic.shell.forced_classic = true;
        classic.open_panel(PanelTab::Overview);
        assert!(!classic.panel_showing());
    }

    /// Right edge of a node in the a11y tree, by the tail of its path.
    fn right_edge(a11y: &str, key: &str) -> Option<f64> {
        let nodes: serde_json::Value = serde_json::from_str(a11y).unwrap();
        nodes.as_array().unwrap().iter().find(|n| n["p"].as_str().is_some_and(|p| p.ends_with(key))).map(|n| {
            let r = n["r"].as_array().unwrap();
            r[0].as_f64().unwrap() + r[2].as_f64().unwrap()
        })
    }

    #[test]
    fn the_headers_menu_stays_inside_the_window_at_every_width() {
        for (id, long) in [
            ("demo-ui", false),
            ("demo-manager", false),
            ("demo-api", false),
            ("demo-tests", false),
            ("demo-worker-triage", false),
        ]
        .into_iter()
        .chain([("demo-ui", true), ("demo-manager", true)])
        {
            // The window can't be narrower than its minimum, 1000.
            for width in (1000..=1700).step_by(20) {
                let mut s = open_box(id);
                if long {
                    // A long harness name makes the widest usage pill.
                    for h in s.hosts.iter_mut() {
                        for b in h.boxes.iter_mut() {
                            b.config.model = Some("Claude Code Enterprise Edition".into());
                        }
                    }
                }
                let mut rt = Runtime::new(s, crate::ui::view, (width as f32, 850.0), Env::new(true, 1.0));
                rt.frame(0.0);
                rt.frame(0.1);
                let a11y = rt.a11y_json();
                let edge = right_edge(&a11y, "box-more").unwrap_or_else(|| panic!("no menu at {width} for {id}"));
                let left = |key: &str| {
                    let nodes: serde_json::Value = serde_json::from_str(&a11y).unwrap();
                    nodes
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|n| n["p"].as_str().is_some_and(|p| p.ends_with(key)))
                        .map(|n| n["r"][0].as_f64().unwrap())
                };
                let tabs_right =
                    right_edge(&a11y, if id == "demo-manager" { "box-tab-Jobs" } else { "box-tab-Files" }).unwrap();
                let bar_left = left("pill-needs")
                    .or(left("pill-workers"))
                    .or(left("pill-ports"))
                    .or(left("pill-usage"))
                    .or(left("pill-toggle"))
                    .unwrap();
                assert!(bar_left - tabs_right >= 10.0, "{id} at {width}: the pills touch the tabs");
                assert!(edge <= f64::from(width), "{id} at {width}: the menu ends at {edge}");
            }
        }
    }

    /// Text measures differently on each platform, so no width is named here: the header is swept
    /// from wide to narrow and the test asserts the order in which its pieces go.
    #[test]
    fn a_narrow_header_drops_the_pill_bar_a_piece_at_a_time() {
        // (the full usage label, the bare numbers, the ports pill) at each width, widest first.
        let mut seen: Vec<(i32, bool, bool, bool)> = Vec::new();
        for width in (800..=1600).rev().step_by(20) {
            let mut rt = Runtime::new(open_box("demo-ui"), crate::ui::view, (width as f32, 850.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.1);
            let a11y = rt.a11y_json();
            // Always there, however narrow.
            says(&a11y, &["4 needs you", "Open the panel", "Box actions"]);
            let full = a11y.contains("claude-sonnet 38% \u{b7} 5h / 62% wk");
            let numbers = a11y.contains("38% / 62%") && !a11y.contains("claude-sonnet");
            let ports = a11y.contains("3 ports");
            // Never the usage in two forms at once.
            assert!(!(full && numbers), "{width}: both usage forms");
            seen.push((width, full, numbers, ports));
        }
        let widest = seen[0];
        assert!(widest.1 && widest.3, "the widest header shows the full label and the ports: {widest:?}");
        // Where a piece was last shown, as the width falls; None when it never was.
        let last =
            |show: fn(&(i32, bool, bool, bool)) -> bool| seen.iter().filter(|row| show(row)).map(|row| row.0).min();
        let (full, numbers, ports) = (last(|r| r.1), last(|r| r.2), last(|r| r.3));
        let (full, numbers) = (full.expect("the label showed"), numbers.expect("the numbers showed"));
        // The full label goes first, then the numbers, then the ports pill.
        assert!(full > numbers, "the numbers outlast the full label: {full} vs {numbers}");
        if let Some(ports) = ports {
            assert!(numbers >= ports, "the ports pill outlasts the numbers: {numbers} vs {ports}");
        }
        // Each piece goes once and stays gone: nothing comes back at a narrower width.
        for (name, show) in
            [("label", (|r: &(i32, bool, bool, bool)| r.1) as fn(&(i32, bool, bool, bool)) -> bool), ("ports", |r| r.3)]
        {
            let first_gone = seen.iter().position(|r| !show(r)).unwrap_or(seen.len());
            assert!(seen[first_gone..].iter().all(|r| !show(r)), "the {name} came back at a narrower width");
        }
    }

    fn harnesses_page() -> State {
        let mut s = shell();
        s.open_harnesses(crate::app::shell::HarnessTab::Harnesses);
        s
    }

    /// The grid is even: every card is the same size, in rows of as many as fit, and one harness's
    /// check results (a full-width row below its row of cards) never stretch or move a card.
    #[test]
    fn harness_cards_are_one_size_in_even_rows_and_check_results_sit_below_them() {
        let cards = [
            "harness-card-demo-demo-harness",
            "harness-card-demo-demo-review",
            "harness-card-demo-demo-legacy",
            "harness-card-demo-demo-unconfigured",
        ];
        let rects = |s: State, width: f32| -> Vec<[f32; 4]> {
            let mut rt = Runtime::new(s, crate::ui::view, (width, 900.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            cards.iter().map(|k| rt.presented(k).unwrap_or_else(|| panic!("no {k} at {width}")).0).collect()
        };
        for (width, columns) in [(1100.0, 1), (1400.0, 2), (2000.0, 3)] {
            assert_eq!(harnesses::columns(width - 232.0), columns, "{width}");
            let quiet = rects(harnesses_page(), width);
            let heights: Vec<f32> = quiet.iter().map(|r| r[3]).collect();
            assert!(heights.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "equal heights at {width}: {heights:?}");
            let widths: Vec<f32> = quiet.iter().map(|r| r[2]).collect();
            assert!(widths.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "equal widths at {width}: {widths:?}");
            // A row's cards share a top edge.
            for row in quiet.chunks(columns as usize) {
                assert!(row.iter().all(|r| (r[1] - row[0][1]).abs() < 0.5), "aligned tops at {width}: {row:?}");
            }
            // Opening one harness's check results changes no card's size.
            let mut s = harnesses_page();
            s.jobs.set_inline(true);
            s.run_harness_check("demo", "demo-harness");
            for t in 0..3 {
                s.tick(10.0 + f64::from(t));
            }
            let open = rects(s, width);
            let open_heights: Vec<f32> = open.iter().map(|r| r[3]).collect();
            assert_eq!(heights, open_heights, "a check's results don't stretch the cards at {width}");
            assert!(open.iter().zip(&quiet).take(columns as usize).all(|(a, b)| (a[1] - b[1]).abs() < 0.5));
        }
    }

    /// Pages use the width they are given: harness cards and usage cards wrap into as many
    /// columns as fit, in a centred column of at most 1500, so a wide window isn't one narrow
    /// column at the left. Positions, not text, so it holds with any font.
    #[test]
    fn wide_windows_get_more_columns_on_harnesses_and_usage() {
        let at = |s: State, width: f32, keys: &[&str]| -> Vec<(f32, f32)> {
            let mut rt = Runtime::new(s, crate::ui::view, (width, 900.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            keys.iter().map(|k| rt.find(k).unwrap_or_else(|| panic!("no {k} at {width}"))).collect()
        };
        let cards = ["harness-card-demo-demo-harness", "harness-card-demo-demo-review"];
        let narrow = at(harnesses_page(), 1100.0, &cards);
        let wide = at(harnesses_page(), 2800.0, &cards);
        assert!(narrow[1].1 > narrow[0].1 + 20.0, "one column in a narrow window: {narrow:?}");
        assert!((wide[1].1 - wide[0].1).abs() < 20.0 && wide[1].0 > wide[0].0 + 200.0, "two columns: {wide:?}");
        assert!(wide[1].0 < 2800.0 - 100.0, "inside the window");
        // Usage cards sit side by side once there is room for them.
        let mut u = shell();
        u.open_harnesses(crate::app::shell::HarnessTab::Usage);
        let usage = ["usage-limits-Demo agent", "usage-limits-Review agent"];
        let wide = at(u, 2000.0, &usage);
        assert!((wide[1].1 - wide[0].1).abs() < 20.0 && wide[1].0 > wide[0].0 + 200.0, "usage side by side: {wide:?}");
    }

    /// Home with managers and a harness set up.
    fn home_ready() -> State {
        let mut s = shell();
        s.open_home();
        s
    }

    #[test]
    fn scene_home_with_a_harness_and_managers() {
        let a11y = scene(home_ready());
        // What needs you: requests with Review, the box in error with Open.
        let waiting = shell().approvals.rows().count();
        assert!(waiting > 0, "the demo has requests");
        says(&a11y, &["Needs you", "Review", "Investigate integration tests has a problem", "Open"]);
        // The manager's card: its next job, its latest report and its workers.
        says(&a11y, &["Managers", "terraform-manager", "Next: tomorrow \u{b7} 09:00 \u{b7} Triage new issues"]);
        says(&a11y, &["Report \u{b7} 1 hr ago", "Triage 4 new issues, working", "Nudge reviews over 7 days, stopped"]);
        says(&a11y, &["12.0 GiB", "New manager"]);
        never_says(&a11y, &["for a manager"]);
        // The feed starts empty; the computer is counted.
        says(&a11y, &["Since you were here", "Nothing since you were here.", "Your computers", "Demo computer"]);
        says(&a11y, &["running \u{b7}", "across 6 boxes", "2 stopped boxes hold 17.0 GiB"]);
        // The harness bar, the greeting and the help sentence are gone.
        never_says(
            &a11y,
            &["Welcome back", "Each manager runs in a box of its own", "Watching", "No harness is ready"],
        );
        never_says(&a11y, &["First, a harness", "Start over", "Nothing needs you."]);
    }

    /// What a real server lists, as `discobox ls -o json` shows it (names changed): the extra
    /// objects a box carries (`pool`, `harnessConfig`, `config.prompt` as a list), boxes with no
    /// resources, no activity and no tags, an event-shaped box with `displayState` and no
    /// `runtimeState`, an archived box and a box purged mid-archive.
    fn real_listing() -> Vec<crate::model::Sandbox> {
        let list = serde_json::json!({"sandboxes": [
            {"id":"sbx_a","displayName":"Getting started","projectId":"p","poolId":"pool_1","platform":"linux/arm64",
             "createdAt":"2026-12-10T11:00:47-07:00","createdByUserId":"user_default",
             "config":{"harnessConfigId":"harness_1","name":"box-1","prompt":["You are helping set up a Discobox manager."],
               "user":{"gid":1000,"homeDirectory":"/home/discobox","name":"discobox","uid":1000}},
             "pool":{"cpuVcpus":0,"id":"pool_1","health":"ready","ready":true,"availableCpuVcpus":32},
             "meta":{"name":"Getting started","tags":{"onboarding":""}},"metaObservedAt":"2026-12-10T18:25:30Z",
             "runtime":{"state":"ready","runtimeState":"running","displayState":"running","lastActiveAt":"2026-12-10T18:00:48Z",
               "stateReportedAt":"2026-12-10T18:25:00Z","agentStatus":{"ports":[{"port":6900,"protocol":"http"}]}}},
            {"id":"sbx_m","displayName":"obot manager","projectId":"p","poolId":"pool_1","discoboxApi":true,
             "config":{"harnessConfigId":"harness_1","name":"box-2"},
             "meta":{"name":"obot manager","tags":{"manager":"","repo":"obot-platform/obot"}},
             "runtime":{"state":"ready","runtimeState":"stopped","displayState":"stopped","lastActiveAt":"2026-12-08T18:03:46Z"}},
            {"id":"sbx_w","displayName":"Worker","projectId":"p","poolId":"pool_1","parentSandboxId":"sbx_m",
             "config":{"harnessConfigId":"harness_1"},"meta":{"tags":{"job":"triage"}},
             "runtime":{"state":"ready","displayState":"running"}},
            {"id":"sbx_bare","projectId":"p","runtime":{"state":"ready"}},
            {"id":"sbx_old","displayName":"Old","projectId":"p","runtime":{"state":"archived","displayState":"archived","stateChangedAt":"2026-12-09T00:00:00Z"}},
            {"id":"sbx_gone","displayName":"Going","projectId":"p","runtime":{"state":"archiving","displayState":"archiving"}}
        ]});
        serde_json::from_value::<crate::model::SandboxList>(list).unwrap().sandboxes
    }

    /// Home on data shaped like a real server's, in each way it can be thin: it always draws, and
    /// a manager with nothing read says so instead of leaving a gap. (The demo's data is always
    /// whole, which is how a blank Home on a real server went unseen.)
    #[test]
    fn home_draws_on_real_shaped_data_however_thin() {
        let draw = |mut s: State| {
            s.edit_host_inventory("demo").unwrap().boxes = real_listing();
            s.open_home();
            let a11y = scene(s);
            says(&a11y, &["Managers", "Since you were here", "Your computers"]);
            a11y
        };
        // A manager with no reports or wakes folder read (stopped, so nothing is read), a worker
        // with no stats and no activity, a box with no name or tags, archived boxes not counted.
        let a11y = draw(home_ready());
        says(&a11y, &["obot manager", "No reports yet", "Worker", "4 boxes"]);
        never_says(&a11y, &["Old", "Going"]);
        // A running manager whose folders haven't been read yet says it is reading.
        let mut s = home_ready();
        s.edit_host_inventory("demo").unwrap().boxes = real_listing();
        s.edit_host_inventory("demo").unwrap().boxes[1].runtime.runtime_state = Some("running".into());
        s.edit_host_inventory("demo").unwrap().boxes[1].runtime.display_state = Some("running".into());
        s.open_home();
        says(&scene(s), &["obot manager", "Reading reports…"]);
        // No harness, no approvals, no computers' stats: still a page.
        let mut s = home_ready();
        s.approvals = Default::default();
        s.set_harness_configs_for_test("demo", Vec::new());
        s.edit_host_inventory("demo").unwrap().boxes = real_listing();
        s.open_home();
        says(&scene(s), &["No harness is ready", "obot manager"]);
        // Nothing listed at all, and no computer loaded.
        let mut s = home_ready();
        s.edit_host_inventory("demo").unwrap().boxes.clear();
        s.open_home();
        says(&scene(s), &["First, a harness"]);
    }

    /// A second computer, one still connecting and one with only archived boxes: Home names each
    /// and counts only what is on it.
    #[test]
    fn home_draws_with_a_second_computer() {
        let mut s = home_ready();
        let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
        s.hosts.push(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
        s.connect_all();
        for t in 0..8 {
            s.tick(f64::from(t));
        }
        s.edit_host_inventory("lab").unwrap().boxes = real_listing().into_iter().filter(|b| b.is_archived()).collect();
        s.open_home();
        let a11y = scene(s);
        says(&a11y, &["Demo computer", "Lab", "terraform-manager"]);
    }

    /// A view that throws, draws nothing, or can't be given its data shows a panel that says which
    /// view and why, never a blank page.
    #[test]
    fn a_view_that_cannot_draw_says_so_instead_of_leaving_a_blank_page() {
        let mut s = home_ready();
        s.open_home();
        let source = "export function home() { throw new Error(\"no reports directory\"); }";
        s.psycho.script.reload(crate::ui::psycho::embedded().with("init.tsx", source)).unwrap();
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let a11y = rt.a11y_json();
        says(&a11y, &["no reports directory"]);
        // A view that returns nothing is named too.
        let mut s = home_ready();
        s.open_home();
        let source = "export function home() { return null; }";
        s.psycho.script.reload(crate::ui::psycho::embedded().with("init.tsx", source)).unwrap();
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        says(&rt.a11y_json(), &["The home view couldn’t be drawn", "it drew nothing"]);
    }

    fn inline_state() -> State {
        let mut s = shell();
        s.jobs.set_inline(true);
        for t in 0..6 {
            s.tick(f64::from(t));
        }
        s
    }

    fn key_of(s: &State, id: &str) -> crate::approvals::Key {
        s.approvals.rows().find(|r| r.key.id == id).unwrap().key.clone()
    }

    #[test]
    fn only_repository_scoped_github_requests_answer_inline() {
        let s = inline_state();
        let item = |id: &str| s.approvals.rows().find(|r| r.key.id == id).unwrap();
        assert_eq!(item("demo-scoped").github_repo().as_deref(), Some("example/project"));
        assert_eq!(item("demo-request").github_repo().as_deref(), Some("example/project"));
        for other in s.approvals.rows().filter(|r| r.key.id != "demo-request") {
            assert!(!other.answerable_inline(), "{} opens the sheet", other.key.id);
        }
        assert!(item("demo-request").answerable_inline());
        assert!(!item("demo-scoped").answerable_inline(), "it asks to share access on, so it is Review only");
        // Wider than one repository: another host, a wildcard repository, GraphQL.
        let wide = |routes: serde_json::Value| {
            let mut i = item("demo-scoped").clone();
            i.data["use"] = serde_json::json!({ "routes": routes });
            i.data["delegate"] = serde_json::Value::Null;
            i.github_repo()
        };
        assert_eq!(wide(serde_json::json!(["github.com/acme/web.git/**,/acme/web/**"])).as_deref(), Some("acme/web"));
        assert_eq!(wide(serde_json::json!(["GET api.github.com/repos/acme/*/**"])), None);
        assert_eq!(wide(serde_json::json!(["api.github.com/graphql graphql=query"])), None);
        assert_eq!(wide(serde_json::json!(["GET example.com/repos/acme/web/**"])), None);
        assert_eq!(
            wide(serde_json::json!(["GET api.github.com/repos/acme/web/**", "GET api.github.com/repos/acme/other/**"])),
            None
        );
    }

    /// The card says one thing ("open a pull request"), so Allow once is only offered when that is
    /// the whole of what would be granted: no sharing, and no second kind of action beside it.
    #[test]
    fn allow_once_is_offered_only_when_the_card_can_say_all_of_it() {
        let s = inline_state();
        let base = s.approvals.rows().find(|r| r.key.id == "demo-scoped").unwrap().clone();
        let with = |use_routes: serde_json::Value, delegate: serde_json::Value| {
            let mut i = base.clone();
            i.data["use"] = serde_json::json!({ "routes": use_routes });
            i.data["delegate"] = delegate;
            i.answerable_inline()
        };
        let pr = "POST api.github.com/repos/acme/web/pulls";
        let push = "github.com/acme/web.git/**,/acme/web/**";
        let read = "GET api.github.com/repos/acme/web/**";
        assert!(with(serde_json::json!([pr]), serde_json::Value::Null), "one action, no sharing");
        assert!(with(serde_json::json!([push]), serde_json::Value::Null));
        assert!(with(serde_json::json!([read]), serde_json::Value::Null));
        assert!(
            !with(serde_json::json!([pr, push]), serde_json::Value::Null),
            "a pull request with a push beside it is Review only"
        );
        assert!(!with(serde_json::json!([pr, read]), serde_json::Value::Null), "so is a pull request with reads");
        assert!(
            !with(serde_json::json!([pr]), serde_json::json!({ "routes": [pr] })),
            "a request to share it on is Review only"
        );
        // Anything that isn't plainly a read, a push or opening a pull request is Review only,
        // however much it looks like one.
        assert!(with(serde_json::json!(["GET,HEAD api.github.com/repos/acme/web/**"]), serde_json::Value::Null));
        for wider in [
            "DELETE api.github.com/repos/acme/web/**",
            "PUT,PATCH api.github.com/repos/acme/web/**",
            "POST api.github.com/repos/acme/web/**",
            "api.github.com/repos/acme/web/**",
            "POST api.github.com/repos/acme/web/pulls/**",
            "PUT api.github.com/repos/acme/web/pulls/*/merge",
            "GET,POST api.github.com/repos/acme/web/**",
            "github.com/acme/web/**",
        ] {
            assert!(!with(serde_json::json!([wider]), serde_json::Value::Null), "{wider} is Review only");
        }
        // And the card never calls a write a read.
        let mut write = base.clone();
        write.data["use"] = serde_json::json!({ "routes": ["DELETE api.github.com/repos/acme/web/**"] });
        write.data["delegate"] = serde_json::Value::Null;
        assert!(!super::super::home::action_phrase(&write).contains("read"));
    }

    #[test]
    fn allow_once_answers_a_scoped_request_without_opening_the_sheet_and_the_result_shows_for_two_seconds() {
        let mut s = inline_state();
        let key = key_of(&s, "demo-request");
        s.answer_inline(key.clone(), false);
        for t in 6..12 {
            s.tick(f64::from(t));
        }
        assert!(!s.approvals.open && s.approvals.review.is_none(), "the sheet never opened");
        assert!(s.approvals.rows().all(|r| r.key != key), "the request is answered");
        let answered = s.shell.home.answered.clone().expect("the result shows in place");
        assert_eq!(answered.result, "Allowed once");
        assert!(s.shell.home.inline.is_none());
        let m = home::model(&s, 1200.0, false);
        assert_eq!(m.answered.map(|a| a.result).as_deref(), Some("Allowed once"));
        // After two seconds the card is gone.
        assert!(s.tick_home(answered.until + 0.1));
        assert!(home::model(&s, 1200.0, false).answered.is_none());
    }

    #[test]
    fn deny_answers_inline_and_a_request_that_needs_the_sheet_is_left_alone() {
        let mut s = inline_state();
        let key = key_of(&s, "demo-request");
        s.answer_inline(key.clone(), true);
        for t in 6..12 {
            s.tick(f64::from(t));
        }
        assert!(s.approvals.rows().all(|r| r.key != key));
        assert_eq!(s.shell.home.answered.as_ref().map(|a| a.result.as_str()), Some("Denied"));
        // A trust request has no inline answer: asking changes nothing.
        let trust = s.approvals.rows().find(|r| r.key.kind == "trust").unwrap().key.clone();
        s.answer_inline(trust.clone(), false);
        assert!(s.approvals.review.is_none() && s.shell.home.inline.is_none());
        assert!(s.approvals.rows().any(|r| r.key == trust));
    }

    #[test]
    fn scene_home_with_nothing_waiting_says_so_in_one_line() {
        let mut s = home_ready();
        s.approvals = Default::default();
        s.edit_host_inventory("demo").unwrap().boxes.retain(|b| !b.needs_attention());
        let a11y = scene(s);
        says(&a11y, &["Nothing needs you.", "Managers", "Since you were here"]);
        never_says(&a11y, &["home-need-go-request", "has a problem"]);
    }

    #[test]
    fn scene_home_feed_marks_what_came_after_the_last_visit() {
        let mut s = home_ready();
        let now = crate::activity::now();
        s.push_home_feed_for_test("demo", "Old box deleted", now - 3_600.0);
        s.push_home_feed_for_test("demo", "Triage 4 new issues went to working", now - 120.0);
        s.shell.home.since = Some(now - 600.0);
        let m = super::home::model(&s, 1000.0, false);
        let row = |t: &str| m.feed.iter().find(|r| r.text == t).unwrap().clone();
        assert!(row("Triage 4 new issues went to working").new);
        assert_eq!(row("Triage 4 new issues went to working").when, "2 min");
        assert!(!row("Old box deleted").new);
        let a11y = scene(s);
        says(&a11y, &["Triage 4 new issues went to working", "2 min", "Old box deleted", "1 hr"]);
        never_says(&a11y, &["Nothing since you were here."]);
    }

    #[test]
    fn scene_home_with_managers_and_no_harness() {
        let mut s = home_ready();
        s.set_harness_configs_for_test("demo", Vec::new());
        let a11y = scene(s);
        says(&a11y, &["No harness is ready", "Harnesses", "terraform-manager"]);
        says(&a11y, &["Every box runs a harness. Sign one in and run its check before you ask for another manager."]);
        never_says(&a11y, &["Ask "]);
        let mut rt = runtime(home_without_harness());
        press(&mut rt, "home-need-go-harness");
        assert!(matches!(rt.state.shell.page, crate::app::shell::Page::Harnesses(_)));
    }

    fn home_without_harness() -> State {
        let mut s = home_ready();
        s.set_harness_configs_for_test("demo", Vec::new());
        s
    }

    fn without_managers(mut s: State) -> State {
        s.hosts[0].boxes.retain(|b| !crate::app::managers::is_manager(b) && b.parent_sandbox_id.is_none());
        s
    }

    #[test]
    fn scene_home_first_run() {
        // A harness is set up: step 1 is done and step 2 is the way in.
        let a11y = scene(without_managers(home_ready()));
        says(&a11y, &["First, a harness", "Every box runs a harness: the coding agent that works in it, Claude Code"]);
        says(
            &a11y,
            &["Demo agent is ready", "Signed in and checked. Signing in set it up for every box that runs it."],
        );
        says(&a11y, &["Set up your first manager with it", "Start with Demo agent"]);
        never_says(&a11y, &["Welcome back", "Set up a harness"]);
        // No harness at all: the same page, with step 1 to do.
        let mut s = without_managers(home_ready());
        s.set_harness_configs_for_test("demo", Vec::new());
        let a11y = scene(s);
        says(
            &a11y,
            &["First, a harness", "Pick one, sign it in, and let Discobox check that it runs.", "Set up a harness"],
        );
        never_says(&a11y, &["Start with", "is ready"]);
        // With no harness configs read, the sidebar badge says Set up.
        says(&a11y, &["Set up"]);
    }

    #[test]
    fn home_is_what_the_window_opens_on_and_its_buttons_lead_where_the_sidebars_do() {
        let mut rt = runtime(shell());
        assert!(rt.state.selected.is_none(), "no box is picked for the person");
        press(&mut rt, "home-manager-demo-demo-manager");
        assert_eq!(rt.state.selected.as_ref().map(|b| b.id.as_str()), Some("demo-manager"));
        // A stopped worker's row opens it and starts nothing.
        let mut rt = runtime(shell());
        press(&mut rt, "home-worker-demo-demo-worker-reviews");
        assert_eq!(rt.state.selected.as_ref().map(|b| b.id.as_str()), Some("demo-worker-reviews"));
        assert!(rt.state.pending_actions.is_empty(), "opening a worker starts nothing");
        let b = rt.state.host("demo").unwrap().find("demo-worker-reviews").unwrap();
        assert!(!b.is_running());
        let mut rt = runtime(shell());
        press(&mut rt, "home-new-manager");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness));
        // A request's Review opens the approval sheet on it.
        let mut rt = runtime(shell());
        let newest = rt.state.approvals.rows().last().unwrap().key.clone();
        press(&mut rt, "home-card-review");
        assert!(rt.state.approvals.open);
        assert_eq!(rt.state.approvals.review.as_ref().map(|r| r.item.key.clone()), Some(newest));
        // The box in error opens.
        let mut rt = runtime(shell());
        press(&mut rt, "home-need-go-error-demo-demo-tests");
        assert_eq!(rt.state.selected.as_ref().map(|b| b.id.as_str()), Some("demo-tests"));
        // Review under a computer selects the stopped boxes holding disk, and starts none.
        let mut rt = runtime(shell());
        press(&mut rt, "home-review-demo");
        let mut picked: Vec<&str> = rt.state.box_selection.iter().map(|b| b.id.as_str()).collect();
        picked.sort_unstable();
        assert_eq!(picked, ["demo-api", "demo-worker-reviews"]);
        assert!(rt.state.pending_actions.is_empty());
    }

    /// Home's manager cards fill the column; the feed and the computers sit side by side in a wide
    /// window and stack in a narrow one.
    #[test]
    fn home_puts_the_managers_beside_the_feed_and_computers_when_wide() {
        let at = |width: f32| -> ((f32, f32), (f32, f32)) {
            let mut rt = Runtime::new(home_ready(), crate::ui::view, (width, 900.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            (rt.find("home-managers").unwrap(), rt.find("home-feed").unwrap())
        };
        let (managers, feed) = at(1100.0);
        assert!(feed.0 > managers.0 + 300.0, "side by side: {managers:?} {feed:?}");
        let (managers, feed) = at(1000.0);
        assert!((feed.0 - managers.0).abs() < 20.0 && feed.1 > managers.1 + 40.0, "stacked: {managers:?} {feed:?}");
    }

    /// In a wide window the two columns end on the same line, whatever the number of managers and
    /// computers: the last card of each grows to fill. Stacked, nothing stretches.
    #[test]
    fn home_columns_end_on_the_same_line() {
        let bottom = |rt: &Runtime<State>, key: &str| {
            let r = rect_of(rt, key);
            r[1] + r[3]
        };
        for (managers, labs) in [(1, 0), (3, 0), (1, 1), (3, 1)] {
            for width in [1100.0_f32, 1500.0] {
                let mut s = home_ready();
                if let Some(h) = s.edit_host_inventory("demo") {
                    let template = h.boxes.iter().find(|b| crate::app::managers::is_manager(b)).cloned().unwrap();
                    for i in 1..managers {
                        let mut m = template.clone();
                        m.id = format!("extra-manager-{i}");
                        m.display_name = format!("extra-manager-{i}");
                        h.boxes.push(m);
                    }
                }
                s.jobs.set_inline(true);
                for lab in 0..labs {
                    let id = format!("lab{lab}");
                    s.hosts.push(crate::Host::new(
                        &id,
                        "Lab",
                        "discobox://lab",
                        false,
                        crate::Arc::new(crate::DemoClient::new(false)),
                    ));
                    s.connect(&id);
                    s.tick(0.0);
                    s.tick(0.0);
                }
                let mut rt = Runtime::new(s, crate::ui::view, (width, 1100.0), Env::new(true, 1.0));
                rt.frame(0.0);
                rt.frame(0.25);
                let cards: Vec<String> = rt
                    .elements()
                    .into_iter()
                    .filter_map(|e| e.key)
                    .filter(|k| k.starts_with("home-manager-") || k.starts_with("home-computer-"))
                    .collect();
                let last_manager = cards.iter().rfind(|k| k.starts_with("home-manager-")).expect("a manager card");
                let last_computer = cards.iter().rfind(|k| k.starts_with("home-computer-")).expect("a computer card");
                let (a, b) = (bottom(&rt, last_manager), bottom(&rt, last_computer));
                assert!((a - b).abs() < 1.0, "{managers} managers, {} computers, {width} wide: {a} vs {b}", 1 + labs);
            }
        }
    }

    /// Side by side, "Your managers" (its New manager button makes the row taller) and "Since you
    /// were here" sit on one line.
    #[test]
    fn home_column_headings_share_a_line() {
        {
            let s = home_ready();
            let mut rt = Runtime::new(s, crate::ui::view, (1400.0, 900.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            let y = |text: &str| {
                rt.elements()
                    .into_iter()
                    .find(|e| e.text.as_deref() == Some(text))
                    .unwrap_or_else(|| panic!("no {text}"))
                    .rect[1]
            };
            assert!(
                (y("Your managers") - y("Since you were here")).abs() < 1.0,
                "{} vs {}",
                y("Your managers"),
                y("Since you were here")
            );
        }
    }

    /// The briefing is one paragraph that wraps inside 640 points, its facts in semibold, and says
    /// its whole sentence to assistive technology.
    #[test]
    fn the_briefing_is_one_wrapping_paragraph() {
        let mut rt = Runtime::new(home_ready(), crate::ui::view, (1400.0, 900.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let r = rect_of(&rt, "home-briefing");
        assert!(r[2] <= 640.5 && r[3] > 10.0, "{r:?}");
        says(&rt.a11y_json(), &["things are waiting on you."]);
        let mut narrow = Runtime::new(home_ready(), crate::ui::view, (700.0, 900.0), Env::new(true, 1.0));
        narrow.frame(0.0);
        narrow.frame(0.25);
        assert!(rect_of(&narrow, "home-briefing")[3] > r[3] + 10.0, "it wraps to more lines in a narrow window");
    }

    fn harness_step() -> State {
        let mut s = shell();
        s.open_onboarding(crate::app::onboarding::Step::Harness);
        s
    }

    #[test]
    fn scene_harness_step() {
        let a11y = scene(harness_step());
        says(
            &a11y,
            &["Step 1 of 2", "Set up a harness", "Every box runs a harness: the coding agent that works in it."],
        );
        says(&a11y, &["Harness", "Demo agent", "Review agent", "Sign Demo agent in", "Check it runs"]);
        says(&a11y, &["Run the check", "Continue with Demo agent", "Cancel", "Signed in"]);
        says(&a11y, &["Run the check first: onboarding starts once the harness has answered."]);
        never_says(&a11y, &["Welcome back"]);
    }

    #[test]
    fn the_harness_step_picks_a_harness_runs_its_check_and_cancels_to_home() {
        let mut rt = runtime(harness_step());
        // The default is picked; picking another changes what is signed in and checked.
        press(&mut rt, "onboarding-harness-demo-demo-review");
        assert_eq!(rt.state.onboarding_harness(), Some(("demo".into(), "demo-review".into())));
        press(&mut rt, "onboarding-harness-demo-demo-harness");
        press(&mut rt, "onboarding-check");
        for t in 1..=40 {
            rt.state.tick(f64::from(t));
            std::thread::sleep(std::time::Duration::from_millis(30));
            if rt
                .state
                .harness_check("demo", "demo-harness")
                .is_some_and(|c| c.outcome != crate::app::harness_check::Outcome::Running)
            {
                break;
            }
        }
        rt.invalidate();
        rt.frame(rt.state.now + 0.03);
        let a11y = rt.a11y_json();
        says(&a11y, &["Start a harness-check box", "Read its answer"]);
        never_says(&a11y, &["Run the check first"]);
        press(&mut rt, "onboarding-cancel");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Home);
        // With no manager there is nowhere to cancel to.
        let mut s = harness_step();
        s.hosts[0].boxes.retain(|b| !crate::app::managers::is_manager(b) && b.parent_sandbox_id.is_none());
        never_says(&scene(s), &["Cancel"]);
    }

    /// The harness step with the demo harness checked, ready to start.
    fn checked_step() -> State {
        let mut s = harness_step();
        s.run_harness_check("demo", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        assert_eq!(
            s.harness_check("demo", "demo-harness").map(|c| c.outcome),
            Some(crate::app::harness_check::Outcome::Passed)
        );
        s
    }

    fn onboarding_boxes(s: &State) -> Vec<&crate::model::Sandbox> {
        s.hosts[0].boxes.iter().filter(|b| b.tag(crate::app::onboarding::TAG).is_some()).collect()
    }

    #[test]
    fn starting_onboarding_makes_one_tagged_box_with_the_prompt_and_opens_its_terminal() {
        let mut s = checked_step();
        s.start_onboarding();
        for t in 0..6 {
            s.tick(60.0 + f64::from(t));
        }
        let boxes = onboarding_boxes(&s);
        assert_eq!(boxes.len(), 1, "one onboarding box");
        assert_eq!(boxes[0].title(), "Getting started");
        assert_eq!(boxes[0].config.harness_config_id.as_deref(), Some("demo-harness"));
        assert!(
            crate::app::onboarding::PROMPT.contains("~/.discobox/proposals/"),
            "the prompt asks for the proposal file"
        );
        assert!(boxes[0].parent_sandbox_id.is_none());
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent));
        assert_eq!(s.selected.as_ref().map(|b| b.id.as_str()), Some(boxes[0].id.as_str()));
        // Pressing Start again goes back to the box and makes no second one.
        s.open_home();
        s.start_onboarding();
        for t in 0..4 {
            s.tick(70.0 + f64::from(t));
        }
        assert_eq!(onboarding_boxes(&s).len(), 1);
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent));
    }

    fn api_step_two() -> State {
        let mut s = checked_step();
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        assert!(s.on_onboarding_agent());
        s
    }

    /// Getting started has the Discobox API: its agent makes the manager, and the app says so,
    /// shows the draft read-only and never opens the confirmation sheet.
    #[test]
    fn getting_started_can_create_boxes_and_the_agent_makes_the_manager() {
        let mut s = api_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        assert!(s.find_box(&agent).unwrap().discobox_api == Some(true), "made with the Discobox API");
        assert!(s.agent_creates());
        let a11y = scene_of(&mut s);
        says(&a11y, &["It can create boxes for you", "Only you can approve access"]);
        // It has no GitHub access: nothing asks for it, and the panel has no Read access row.
        never_says(&a11y, &["Create it", "Read access", "Access request"]);
        assert!(s.approvals.rows().all(|r| r.key.id != "demo-onboarding-read"));
        // The agent drafts: the app shows it, read-only, and the budget as repositories are added.
        s.shell.onboarding.proposal = crate::app::onboarding::Proposal::parse(
            r#"{"name":"triage","repo":"acme/web","watch":["acme/web","acme/api"],"self":"acme/manager-triage","policies":28,"files":["manager.yaml","roles/manager-request.json"],"ready":true}"#,
        );
        s.shell.onboarding.drafts = crate::app::onboarding::Drafts {
            yaml: Some("owner: acme\nrepos:\n  - name: acme/web\n".into()),
            diff: Some("-owner: you\n+owner: acme\n".into()),
        };
        assert!(s.proposal_waiting().is_none() && !s.shell.onboarding.sheet, "no confirmation sheet");
        let a11y = scene_of(&mut s);
        says(
            &a11y,
            &[
                "manager.yaml, as drafted",
                "owner: acme",
                "What it changes",
                "acme/manager-triage",
                "Files it changes in its copy (2)",
                "roles/manager-request.json",
            ],
        );
        says(&a11y, &["Claude Code, fixed", "28 of 31 policies: close to the limit", "must hold no personal data"]);
        s.shell.onboarding.proposal.as_mut().unwrap().policies = Some(33);
        says(&scene_of(&mut s), &["33 of 31 policies: over the limit"]);
        // The agent made the manager and let go of it: the app finds it by who created it.
        let host = s.hosts[0].id.clone();
        s.hosts[0].boxes.extend(
            serde_json::from_value::<Vec<crate::model::Sandbox>>(
                serde_json::json!([{"id":"sbx_m","displayName":"triage",
                "createdBySandboxId": agent.id, "parentSandboxId": agent.id, "discoboxApi": true,
                "meta":{"tags":{"manager":""}},"runtime":{"state":"ready","displayState":"running"}}]),
            )
            .unwrap(),
        );
        // Still the agent's child: it hasn't finished copying and released it, so it isn't offered.
        assert!(s.find_handed_manager().is_none(), "not handed over while the agent still parents it");
        s.hosts[0].boxes.iter_mut().find(|b| b.id == "sbx_m").unwrap().parent_sandbox_id = None;
        assert!(s.find_handed_manager().is_some(), "handed over once it is released");
        s.tick(210.0);
        assert_eq!(s.shell.onboarding.created, Some(BoxRef::new(&host, "sbx_m")));
        says(&scene_of(&mut s), &["Manager created", "Open terraform-manager", "approve it once in Needs you"]);
    }

    /// The sheet-made manager gets the agent's edited files once it runs, so both ways end the same.
    #[test]
    fn the_sheet_made_manager_gets_the_agents_edited_files() {
        let mut s = shell();
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::write(dir.join("MANAGER-NOTES.md"), "owner: acme\n").unwrap();
        s.shell.onboarding.agent = Some(BoxRef::new("demo", "demo-api"));
        s.shell.onboarding.created = Some(BoxRef::new("demo", "demo-manager"));
        s.shell.onboarding.staged = Some(crate::app::onboarding::Staged::new(tmp, vec!["MANAGER-NOTES.md".into()]));
        s.jobs.set_inline(true);
        s.tick(10.0);
        s.tick(11.0);
        // The offline demo has no file transfer, so the copy is tried once and the person told;
        // a real server takes it ("Copied 1 edited file into the manager.").
        assert!(s.shell.onboarding.staged.is_none(), "tried once, so nothing keeps retrying");
        let note = s.shell.onboarding.files_note.clone().expect("the person is told");
        assert!(note.starts_with("Couldn’t copy the edited files into the manager."), "{note}");
        s.tick(12.0);
        assert_eq!(s.shell.onboarding.files_note.as_deref(), Some(note.as_str()), "and it is not tried again");
        // A failed copy keeps the files, and says where, rather than deleting what the agent edited.
        assert!(dir.exists(), "the local copy is kept after a failed copy");
        assert!(note.contains(&dir.display().to_string()), "and the note says where: {note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scene_of(s: &mut State) -> String {
        let taken = std::mem::replace(s, State::new(Vec::new(), Prefs::default()));
        let mut rt = Runtime::new(taken, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let a11y = rt.a11y_json();
        *s = std::mem::replace(&mut rt.state, State::new(Vec::new(), Prefs::default()));
        a11y
    }

    #[test]
    fn scene_onboarding_terminal_with_the_agents_request_pinned_under_it() {
        let mut s = checked_step();
        s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        let a11y = scene(s);
        says(&a11y, &["Getting started with Demo agent", "Step 2 of 2 \u{b7} its live session in the onboarding box"]);
        says(
            &a11y,
            &[
                "Terminal",
                "Harness settings",
                "So far",
                "Repositories",
                "Fork",
                "Its own repo",
                "Read access",
                "Manager",
                "Its access",
            ],
        );
        says(&a11y, &["What it may do", "Discobox creates what you confirm, as you"]);
        says(
            &a11y,
            &["Access request \u{b7} Getting started", "Approve GitHub access", "Details\u{2026}", "Waiting for you"],
        );
        never_says(&a11y, &["Chat", "Welcome back"]);
    }

    #[test]
    fn answering_the_agents_request_settles_read_access() {
        let mut s = checked_step();
        s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").expect("the agent asked").key.clone();
        s.review_approval_row(key);
        for t in 0..6 {
            s.tick(120.0 + f64::from(t) * 5.0);
        }
        s.answer_approval(false);
        s.close_approvals();
        for t in 0..8 {
            s.tick(160.0 + f64::from(t) * 5.0);
        }
        s.dismiss_proposal_sheet();
        let a11y = scene(s);
        never_says(&a11y, &["Waiting for you"]);
        says(&a11y, &["Answered"]);
    }

    /// The onboarding step after the agent's request was answered and it wrote its proposal.
    fn proposed_step() -> State {
        let mut s = checked_step();
        s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").expect("asked").key.clone();
        s.review_approval_row(key);
        for t in 0..6 {
            s.tick(120.0 + f64::from(t) * 5.0);
        }
        s.answer_approval(false);
        s.close_approvals();
        for t in 0..12 {
            s.tick(160.0 + f64::from(t) * 6.0);
        }
        s
    }

    fn manager_count(s: &State) -> usize {
        s.hosts.iter().flat_map(|h| h.boxes.iter()).filter(|b| b.tag("manager").is_some()).count()
    }

    #[test]
    fn scene_the_agents_proposal_shows_a_card_with_create_it() {
        let mut s = proposed_step();
        assert!(s.shell.onboarding.proposal.is_some(), "the proposal was read");
        s.dismiss_proposal_sheet();
        let a11y = scene(s);
        says(&a11y, &["New manager", "terraform-manager", "Works on", "acme/terraform-provider-acme"]);
        says(&a11y, &["Standing job", "Triage new issues every morning", "Source", "discobox-ai/factory-demo"]);
        says(&a11y, &["Created by", "You, in a box of its own", "Create it"]);
        says(&a11y, &["Proposed by Demo agent. Discobox creates it as you; the agent can\u{2019}t create boxes."]);
    }

    #[test]
    fn create_it_makes_one_manager_box_tagged_and_not_a_child_of_the_onboarding_box() {
        let mut s = proposed_step();
        let before = manager_count(&s);
        s.create_proposed_manager();
        s.create_proposed_manager();
        for t in 0..4 {
            s.tick(300.0 + f64::from(t) * 6.0);
        }
        assert_eq!(manager_count(&s), before + 1, "pressing it twice made one");
        let target = s.shell.onboarding.created.clone().expect("created");
        let h = s.host(&target.host).unwrap();
        let b = h.find(&target.id).unwrap();
        assert_eq!(b.tag("manager"), Some(""));
        assert_eq!(b.tag("factory"), Some("discobox-ai/factory-demo"));
        assert_eq!(b.tag("repo"), Some("acme/terraform-provider-acme"));
        assert!(b.parent_sandbox_id.is_none(), "a box of its own");
        // Onboarding winds itself down: the new manager is open, and the Getting started box is
        // archived (after the create, never before).
        assert_eq!(s.selected, Some(target.clone()));
        assert_eq!(s.shell.page, crate::app::shell::Page::Box);
        assert!(!s.shell.onboarding.sheet);
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for t in 0..4 {
            s.tick(400.0 + f64::from(t) * 6.0);
        }
        assert!(s.find_box(&agent).is_none_or(|b| b.is_archived()), "the Getting started box was archived");
    }

    /// A connected computer's server, as recorded: it answers a create with the box and no `meta`
    /// (the body carries none), and the app then names and tags it with the `meta` box action.
    struct Server {
        demo: crate::client::DemoClient,
        asked: std::sync::Mutex<Vec<crate::client::Request>>,
        fail_meta: std::sync::atomic::AtomicBool,
        /// The runtime state and display state the inventory reports for `demo-ui`, when set.
        demo_ui_is: Option<(&'static str, &'static str)>,
        /// Operations that fail once, each with a plain server error.
        fail_once: std::sync::Mutex<Vec<crate::client::Operation>>,
        /// Boxes this computer lists besides the demo's (the onboarding box, which a real server
        /// would still list), as the server's JSON.
        extra: Vec<serde_json::Value>,
    }

    impl crate::client::Client for Server {
        fn perform(&self, r: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
            use std::sync::atomic::Ordering;
            self.asked.lock().unwrap().push(r.clone());
            {
                let mut failing = self.fail_once.lock().unwrap();
                if let Some(at) = failing.iter().position(|op| *op == r.operation) {
                    failing.remove(at);
                    return Err(crate::client::ClientError::new("HTTP 500: the pool is busy."));
                }
            }
            if r.action.as_deref() == Some("meta") && self.fail_meta.swap(false, Ordering::Relaxed) {
                return Err(crate::client::ClientError::new("HTTP 500: the pool is busy."));
            }
            let mut body = self.demo.perform(r)?;
            if let Some((state, display)) = self.demo_ui_is {
                let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let patch = |b: &mut serde_json::Value| {
                    if b["id"] == "demo-ui" {
                        b["runtime"]["runtimeState"] = state.into();
                        b["runtime"]["displayState"] = display.into();
                    }
                };
                match r.operation {
                    crate::client::Operation::Sandboxes => {
                        v["sandboxes"].as_array_mut().unwrap().iter_mut().for_each(patch)
                    }
                    crate::client::Operation::Sandbox => patch(&mut v),
                    _ => {}
                }
                body = serde_json::to_vec(&v).unwrap();
            }
            if r.operation == crate::client::Operation::Sandboxes && !self.extra.is_empty() {
                let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let list = v["sandboxes"].as_array_mut().unwrap();
                for b in &self.extra {
                    if !list.iter().any(|x| x["id"] == b["id"]) {
                        list.push(b.clone());
                    }
                }
                body = serde_json::to_vec(&v).unwrap();
            }
            if r.operation == crate::client::Operation::CreateBox {
                let mut b: serde_json::Value = serde_json::from_slice(&body).unwrap();
                b.as_object_mut().unwrap().remove("meta");
                return Ok(serde_json::to_vec(&b).unwrap());
            }
            Ok(body)
        }
    }

    fn on_a_connected_computer(s: &mut State, fail_meta: bool) -> std::sync::Arc<Server> {
        let agent = s.shell.onboarding.agent.clone().unwrap();
        let host = agent.host.clone();
        let project = s.host(&host).unwrap().project_id.clone().unwrap_or_default();
        let old = s.host(&host).unwrap().client.clone();
        let mut one =
            crate::client::Request::new(crate::client::Operation::Sandbox).project(project).sandbox(&agent.id);
        one.sandbox_id = Some(agent.id.clone());
        let extra = old.perform(&one).ok().and_then(|b| serde_json::from_slice(&b).ok()).into_iter().collect();
        let server = std::sync::Arc::new(Server {
            extra,
            demo: crate::client::DemoClient::new(true),
            asked: Default::default(),
            fail_meta: fail_meta.into(),
            demo_ui_is: None,
            fail_once: Default::default(),
        });
        s.hosts.iter_mut().find(|h| h.id == host).unwrap().client = server.clone();
        server
    }

    #[test]
    fn a_connected_computer_makes_the_manager_then_names_and_tags_it() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let server = on_a_connected_computer(&mut s, false);
        let before = manager_count(&s);
        s.create_proposed_manager();
        s.create_proposed_manager();
        for t in 0..6 {
            s.tick(300.0 + f64::from(t) * 6.0);
        }
        let asked = server.asked.lock().unwrap().clone();
        let creates: Vec<_> = asked.iter().filter(|r| r.operation == Operation::CreateBox).collect();
        assert_eq!(creates.len(), 1, "pressing it twice made one");
        assert_eq!(creates[0].repository.as_deref(), Some("you/terraform-manager"), "it starts in its own repo");
        let prompt = creates[0].prompt.as_deref().unwrap();
        assert!(prompt.contains("acme/terraform-docs"), "what it watches");
        assert!(prompt.contains("fork you/terraform-provider-acme"), "its fork");
        assert_eq!(creates[0].discobox_api, Some(true));
        assert!(creates[0].prompt.as_deref().unwrap().contains("Triage new issues every morning"), "the standing job");
        let metas: Vec<_> = asked.iter().filter(|r| r.action.as_deref() == Some("meta")).collect();
        assert_eq!(metas.len(), 1, "named and tagged once");
        assert_eq!(metas[0].name.as_deref(), Some("terraform-manager"));
        let tags = metas[0].tags.as_ref().unwrap();
        assert_eq!(tags.get("manager").map(String::as_str), Some(""));
        assert_eq!(tags.get("factory").map(String::as_str), Some("discobox-ai/factory-demo"));
        assert_eq!(tags.get("repo").map(String::as_str), Some("acme/terraform-provider-acme"));
        assert_eq!(manager_count(&s), before + 1);
        assert!(s.shell.onboarding.created.is_some(), "Created once it is tagged");
    }

    /// Run *Create it* on a recorded computer and let every job land.
    fn create_and_settle(s: &mut State) {
        // Each call ticks later than the last, so a second press is a later moment.
        static ROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let base = 300.0 + 100.0 * f64::from(ROUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1000);
        s.create_proposed_manager();
        for t in 0..10 {
            s.tick(base + f64::from(t) * 6.0);
        }
    }

    fn asked_of(server: &Server, op: crate::client::Operation) -> Vec<crate::client::Request> {
        server.asked.lock().unwrap().iter().filter(|r| r.operation == op).cloned().collect()
    }

    /// The onboarding box, as the app had it before the test's own computer replaced the inventory.
    fn agent_of(s: &State) -> crate::model::Sandbox {
        let agent = s.shell.onboarding.agent.clone().unwrap();
        s.host(&agent.host).unwrap().find(&agent.id).unwrap().clone()
    }

    /// The test's computer doesn't list the onboarding box, so a re-read drops it: put it back, as
    /// a real server would still list it.
    fn restore_agent(s: &mut State, b: &crate::model::Sandbox) {
        let agent = s.shell.onboarding.agent.clone().unwrap();
        let h = s.hosts.iter_mut().find(|h| h.id == agent.host).unwrap();
        if !h.boxes.iter().any(|x| x.id == b.id) {
            h.boxes.push(b.clone());
        }
    }

    fn ops(server: &Server) -> Vec<crate::client::Operation> {
        server.asked.lock().unwrap().iter().map(|r| r.operation).collect()
    }

    #[test]
    fn a_pasted_github_token_is_saved_first_and_the_manager_is_created_with_it_bound_in_one_request() {
        use crate::app::github_access::Progress;
        use crate::client::Operation;
        let mut s = proposed_step();
        let server = on_a_connected_computer(&mut s, false);
        s.choose_github("paste");
        // Choosing to paste and pasting nothing doesn't create anything.
        s.create_proposed_manager();
        assert!(!s.shell.onboarding.creating && asked_of(&server, Operation::CreateBox).is_empty());
        s.shell.onboarding.github.token.replace_text("ghp_not_a_real_token");
        create_and_settle(&mut s);
        let made = asked_of(&server, Operation::CreateSecret);
        assert_eq!(made.len(), 1);
        let payload = made[0].payload.clone().unwrap();
        assert_eq!(payload["name"], "github-acme-terraform-provider-acme");
        assert_eq!(payload["type"], "token");
        assert_eq!(payload["maxBindingTTLSeconds"], 0);
        let routes = payload["routes"].as_array().unwrap();
        assert_eq!(routes[0]["hosts"][0], "github.com");
        // Through the fork: pushes to the fork and its own repo, reads of the upstreams.
        assert_eq!(routes[0]["paths"][0], "/you/terraform-provider-acme.git/**");
        assert_eq!(routes[1]["paths"][0], "/repos/you/terraform-provider-acme/**");
        assert_eq!(routes[2]["paths"][0], "/you/terraform-manager.git/**");
        let has = |path: &str, methods: serde_json::Value| {
            routes.iter().any(|r| r["paths"].as_array().unwrap().iter().any(|p| p == path) && r["methods"] == methods)
        };
        assert!(has("/repos/acme/terraform-provider-acme/**", serde_json::json!(["GET", "HEAD"])), "upstream is read");
        assert!(has("/repos/acme/terraform-docs/**", serde_json::json!(["GET", "HEAD"])));
        assert!(has("/repos/acme/terraform-provider-acme/pulls", serde_json::json!(["POST"])), "PRs go upstream");
        assert_eq!(routes.last().unwrap()["graphql"]["operations"][0], "query");
        assert!(made[0].sensitive_value.is_some(), "the token travels as the sensitive value");
        assert!(!payload.to_string().contains("ghp_"), "and never in the payload");
        // The secret first, then one create that carries its binding: nothing binds afterwards.
        let order = ops(&server);
        let at = |op| order.iter().position(|o| *o == op).unwrap();
        assert!(at(Operation::CreateSecret) < at(Operation::CreateBox));
        let creates = asked_of(&server, Operation::CreateBox);
        assert_eq!(creates.len(), 1);
        assert_eq!(
            creates[0].payload.as_ref().unwrap()["bindings"],
            serde_json::json!([{"secret":"demo-secret-1","envVar":"GH_TOKEN","use":true,"delegate":true}])
        );
        assert!(s.shell.onboarding.created.is_some());
        assert!(matches!(s.shell.onboarding.github.progress, Progress::Done(_)));
        assert!(s.shell.onboarding.github.token.text.is_empty(), "the field was cleared");
    }

    #[test]
    fn an_existing_github_secret_is_picked_and_bound_in_the_create_without_making_another() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let server = on_a_connected_computer(&mut s, false);
        s.shell.onboarding.github.secrets = vec![("demo-github".into(), "github-acme".into())];
        s.shell.onboarding.github.secrets_read = true;
        s.choose_github("not-a-secret");
        assert_eq!(s.shell.onboarding.github.choice, crate::app::github_access::Choice::None, "only a listed one");
        s.choose_github("demo-github");
        create_and_settle(&mut s);
        assert!(asked_of(&server, Operation::CreateSecret).is_empty(), "no new secret");
        let creates = asked_of(&server, Operation::CreateBox);
        assert_eq!(creates.len(), 1);
        assert_eq!(creates[0].payload.as_ref().unwrap()["bindings"][0]["secret"], "demo-github");
        assert_eq!(creates[0].payload.as_ref().unwrap()["bindings"][0]["delegate"], true);
        assert!(s.shell.onboarding.created.is_some());
    }

    #[test]
    fn with_no_github_choice_the_create_binds_nothing() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let server = on_a_connected_computer(&mut s, false);
        create_and_settle(&mut s);
        assert!(s.shell.onboarding.created.is_some());
        assert!(asked_of(&server, Operation::CreateSecret).is_empty());
        assert!(asked_of(&server, Operation::CreateBox)[0].payload.is_none(), "no bindings, no secrets");
    }

    #[test]
    fn a_failed_create_keeps_the_new_secret_for_try_again_or_deletes_it_on_request() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let agent_box = agent_of(&s);
        let server = on_a_connected_computer(&mut s, false);
        server.fail_once.lock().unwrap().push(Operation::CreateBox);
        s.choose_github("paste");
        s.shell.onboarding.github.token.replace_text("ghp_not_a_real_token");
        create_and_settle(&mut s);
        assert!(s.shell.onboarding.created.is_none(), "no manager: the box and its binding are one request");
        assert!(s.shell.onboarding.create_error.as_deref().unwrap().contains("Couldn’t create the manager"));
        let (id, name) = s.shell.onboarding.github.made.clone().expect("the secret exists");
        assert_eq!(name, "github-acme-terraform-provider-acme");
        assert!(s.shell.onboarding.github.token.text.is_empty(), "the token is in the server's secret now");
        // Try again reuses the secret: no second one, and the box is made with its binding.
        restore_agent(&mut s, &agent_box);
        create_and_settle(&mut s);
        assert!(s.shell.onboarding.created.is_some(), "{:?}", s.shell.onboarding.create_error);
        assert_eq!(asked_of(&server, Operation::CreateSecret).len(), 1);
        let creates = asked_of(&server, Operation::CreateBox);
        assert_eq!(creates.len(), 2);
        assert_eq!(creates[1].payload.as_ref().unwrap()["bindings"][0]["secret"], id);

        // Or the person deletes it instead: it is deleted on the server, and a new token is wanted.
        let mut s = proposed_step();
        let agent_box2 = agent_of(&s);
        let server = on_a_connected_computer(&mut s, false);
        server.fail_once.lock().unwrap().push(Operation::CreateBox);
        s.choose_github("paste");
        s.shell.onboarding.github.token.replace_text("ghp_not_a_real_token");
        create_and_settle(&mut s);
        let id = s.shell.onboarding.github.made.clone().unwrap().0;
        s.discard_github_secret();
        for t in 0..4 {
            s.tick(500.0 + f64::from(t));
        }
        let deleted = asked_of(&server, Operation::DeleteSecret);
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0].secret_id.as_deref(), Some(id.as_str()));
        assert!(s.shell.onboarding.github.made.is_none());
        restore_agent(&mut s, &agent_box2);
        s.create_proposed_manager();
        assert!(!s.shell.onboarding.creating, "a new token is wanted");
        assert_eq!(asked_of(&server, Operation::CreateBox).len(), 1);
    }

    #[test]
    fn when_the_token_cannot_be_saved_no_box_is_made_and_the_token_stays_to_try_again() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let agent_box = agent_of(&s);
        let server = on_a_connected_computer(&mut s, false);
        server.fail_once.lock().unwrap().push(Operation::CreateSecret);
        s.choose_github("paste");
        s.shell.onboarding.github.token.replace_text("ghp_not_a_real_token");
        create_and_settle(&mut s);
        assert!(asked_of(&server, Operation::CreateBox).is_empty(), "nothing is created");
        let said = s.shell.onboarding.create_error.clone().unwrap();
        assert!(said.contains("Couldn’t save the GitHub token"), "{said}");
        assert!(s.shell.onboarding.github.made.is_none());
        assert_eq!(s.shell.onboarding.github.token.text, "ghp_not_a_real_token", "still there to retry");
        let before = ops(&server).len();
        restore_agent(&mut s, &agent_box);
        create_and_settle(&mut s);
        assert!(ops(&server)[before..].contains(&Operation::CreateSecret), "tried the secret again");
        assert!(s.shell.onboarding.created.is_some());
        assert_eq!(asked_of(&server, Operation::CreateSecret).len(), 2);
    }

    /// Step 2 as the app left it with a Getting started box, for the restart and navigation tests.
    fn on_step_two() -> State {
        let mut s = checked_step();
        s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        assert!(s.on_onboarding_agent());
        s
    }

    /// The script draws again only when its model changes, and the terminal slot is Rust's: the
    /// model has to move with the terminal, or the pane stays on "Loading the terminal…".
    #[test]
    fn step_two_draws_again_when_its_terminal_changes() {
        use std::hash::{Hash, Hasher};
        let mut s = on_step_two();
        let hash = |s: &State| {
            let (h, b) = super::onboarding::agent_box(s).expect("step 2 shows its box");
            let mut hasher = std::hash::DefaultHasher::new();
            super::onboarding::agent_step(s, h, b, false).hash(&mut hasher);
            hasher.finish()
        };
        let before = hash(&s);
        assert!(s.terminal().is_some(), "the demo box has a terminal here");
        s.terminal_mut().unwrap().output(b"hello from the agent");
        assert_ne!(before, hash(&s), "new terminal output moves the model");
    }

    fn settle(s: &mut State, from: f64) {
        for t in 0..4 {
            s.tick(from + f64::from(t) * 3.0);
        }
    }

    fn drew_step_two(s: State) {
        let a11y = scene(s);
        says(&a11y, &["Getting started with Demo agent"]);
        never_says(&a11y, &["couldn’t be drawn"]);
    }

    /// After an app restart: nothing in memory but the box on the server. *Resume onboarding* (and
    /// step 2 itself) finds it, selects it and draws it.
    #[test]
    fn step_two_after_a_restart_finds_the_box_from_the_server_and_resume_opens_it() {
        let mut s = on_step_two();
        let id = s.shell.onboarding.agent.clone().unwrap();
        // A restart: no agent, no selection, Home.
        s.shell.onboarding.agent = None;
        s.open_home();
        settle(&mut s, 200.0);
        assert_eq!(s.shell.onboarding.agent, Some(id.clone()), "adopted from the inventory on startup");
        assert_eq!(s.shell.page, crate::app::shell::Page::Home);
        // Resume.
        s.shell.onboarding.agent = None;
        s.start_onboarding();
        assert!(s.on_onboarding_agent());
        assert_eq!(s.selected, Some(id.clone()));
        settle(&mut s, 260.0);
        drew_step_two(s);
        // Landing on step 2 with no agent and no selection (a page restored without them) heals.
        let mut s = on_step_two();
        s.shell.onboarding.agent = None;
        s.selected = None;
        settle(&mut s, 200.0);
        assert!(s.on_onboarding_agent(), "adopted and selected on the next tick");
        drew_step_two(s);
    }

    /// A refresh that drops the selection, or a generation bump that empties the inventory while the
    /// computer reconnects, never shows an error: it draws, then comes back to the box.
    #[test]
    fn a_dropped_selection_or_a_reconnect_returns_to_the_box_without_an_error() {
        let mut s = on_step_two();
        s.selected = None;
        settle(&mut s, 200.0);
        assert!(s.on_onboarding_agent(), "re-selected");
        drew_step_two(s);
        // The computer reconnects: its inventory is empty and unread for a moment.
        let mut s = on_step_two();
        let boxes = std::mem::take(&mut s.hosts[0].boxes);
        s.hosts[0].loaded = false;
        s.selected = None;
        s.tick(300.0);
        assert_eq!(
            s.shell.page,
            crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent),
            "not bounced"
        );
        let a11y = scene(s);
        never_says(&a11y, &["couldn’t be drawn"]);
        let mut s = on_step_two();
        s.hosts[0].boxes.clear();
        s.hosts[0].loaded = false;
        s.selected = None;
        s.tick(300.0);
        s.hosts[0].boxes = boxes;
        s.hosts[0].loaded = true;
        settle(&mut s, 320.0);
        assert!(s.on_onboarding_agent(), "back on the box once it is listed again");
        drew_step_two(s);
    }

    /// Home and any other box leave step 2 cleanly; the Getting started row comes back to it.
    #[test]
    fn leaving_step_two_and_coming_back_through_the_sidebar_row() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        let other = s.hosts[0]
            .boxes
            .iter()
            .find(|b| b.id != agent.id && b.tag("onboarding").is_none() && !b.is_archived())
            .map(|b| crate::app::BoxRef::new(&s.hosts[0].id, &b.id))
            .expect("another box");
        s.select(other.clone());
        settle(&mut s, 200.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Box, "another box leaves the page");
        assert_eq!(s.selected, Some(other));
        assert!(!s.on_onboarding_agent());
        // The Getting started row returns to step 2.
        s.select(agent.clone());
        settle(&mut s, 220.0);
        assert!(s.on_onboarding_agent());
        drew_step_two(s);
        // Home leaves it too, and the agent is remembered.
        let mut s = on_step_two();
        s.open_home();
        settle(&mut s, 200.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Home);
        assert!(s.selected.is_none());
        assert!(!s.on_onboarding_agent());
    }

    /// A box that is only *named* Getting started (no tag, no recorded id) is not onboarding's: an
    /// ordinary box can be called that (review #5). Onboarding asks before going on with it, never
    /// records it, and never archives it when the manager is made.
    #[test]
    fn a_box_only_named_getting_started_is_asked_about_and_never_archived() {
        use crate::app::onboarding::Step;
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.meta.as_mut().unwrap().tags = None;
        }
        // The server keeps what it was told: an old build's box has no tag there either.
        let mut meta = crate::client::Request::new(crate::client::Operation::BoxAction)
            .project("demo")
            .sandbox(&agent.id)
            .action("meta");
        meta.name = Some("Getting started".into());
        meta.tags = Some(Default::default());
        s.hosts[0].client.perform(&meta).unwrap();
        // A restart: nothing remembered.
        s.shell.onboarding.agent = None;
        s.prefs.onboarding_box.clear();
        s.selected = None;
        assert!(s.onboarding_box().is_none(), "a name alone is not onboarding's box");
        assert_eq!(s.onboarding_name_only().map(|(b, _)| b), Some(agent.clone()), "it is offered");
        settle(&mut s, 200.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(Step::Harness), "step 2 doesn't take it");
        assert!(
            s.prefs.onboarding_box.is_empty(),
            "nothing is recorded behind the person's back: {:?}",
            s.prefs.onboarding_box
        );
        let mut rt = runtime(s);
        rt.frame(0.5);
        says(&rt.a11y_json(), &["Continue this conversation"]);
        let mut s = rt.state;

        // The person says yes: it is used for this session, not recorded, and left alone at the end.
        s.adopt_onboarding_box();
        settle(&mut s, 200.0);
        assert_eq!(s.onboarding_box().map(|(b, _)| b), Some(agent.clone()));
        assert!(s.prefs.onboarding_box.is_empty(), "an adopted box is not recorded as onboarding's");
        assert!(s.onboarding_name_only().is_none());
        s.wind_down_onboarding(&BoxRef::new(&agent.host, "demo-manager"));
        let asked = s.pending_actions.iter().any(|(b, a)| b == &agent && a == "archive");
        assert!(!asked, "winding down never archives a box onboarding didn't make");
        // Control: a box onboarding did make is archived.
        let mut t = on_step_two();
        let made = t.shell.onboarding.agent.clone().unwrap();
        t.wind_down_onboarding(&BoxRef::new(&made.host, "demo-manager"));
        assert!(t.pending_actions.iter().any(|(b, a)| b == &made && a == "archive"), "{:?}", t.pending_actions);
    }

    /// The id recorded when the box was made finds it even if it were renamed.
    #[test]
    fn the_recorded_id_finds_a_renamed_onboarding_box() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        assert_eq!(s.prefs.onboarding_box.get(&agent.host), Some(&agent.id), "recorded when it was made");
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.meta = None;
            b.display_name = "Renamed".into();
        }
        s.shell.onboarding.agent = None;
        assert_eq!(s.onboarding_box().map(|(b, _)| b), Some(agent), "found by the recorded id");
    }

    /// Opening an untagged Getting started box from the sidebar goes to its step too, not to the
    /// plain box page.
    #[test]
    fn the_sidebar_row_of_an_untagged_getting_started_box_opens_its_step() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.meta.as_mut().unwrap().tags = None;
        }
        s.open_home();
        s.shell.onboarding.agent = None;
        s.prefs.onboarding_box.clear();
        s.select(agent.clone());
        settle(&mut s, 300.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent));
    }

    /// A Getting started box that has stopped (it idles out) is no dead end: step 2 says so and
    /// offers to start it, and the terminal goes live again once it runs.
    #[test]
    fn step_two_with_a_stopped_box_says_so_and_offers_to_start_it() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.runtime.state = "ready".into();
            b.runtime.display_state = Some("stopped".into());
            b.runtime.runtime_state = Some("stopped".into());
        }
        let mut rt = rune::Runtime::new(s, crate::ui::view, (1320.0, 850.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let a11y = rt.a11y_json();
        says(&a11y, &["Getting started is stopped", "Start it"]);
        let mut s = rt.state;
        let before = s.pending_actions.len();
        crate::ui::psycho::onboarding::apply(&mut s, crate::ui::psycho::model::Action::OnboardingResume {});
        assert!(s.pending_actions.len() > before || s.notice.is_some(), "pressing it asks the box to start");
        assert!(s.shell.onboarding.go_live, "and the terminal goes live when it runs");
        let a11y = scene(on_step_two());
        never_says(&a11y, &["Start it", "is stopped"]);
    }

    /// The diagnostics log says which box was taken for Getting started and by which rule, or why
    /// none was, and never a secret.
    #[test]
    fn the_diagnostics_log_explains_each_onboarding_box_decision() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.meta.as_mut().unwrap().tags = None;
        }
        s.shell.onboarding.agent = None;
        s.prefs.onboarding_box.clear();
        settle(&mut s, 400.0);
        let log = crate::diag::lines().join("\n");
        assert!(log.contains("onboarding"), "{log}");
        assert!(log.contains(&agent.id) && log.contains("matched by name"), "{log}");
        assert!(log.contains("chose"), "{log}");
        // Archived: it says why it no longer counts.
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.runtime.state = "archived".into();
            b.runtime.display_state = Some("archived".into());
        }
        settle(&mut s, 500.0);
        let log = crate::diag::lines().join("\n");
        assert!(log.contains("not counted: archived") && log.contains("-> none"), "{log}");
    }

    #[test]
    fn the_diagnostics_log_records_how_a_harness_sign_in_was_derived() {
        let s = shell();
        let (host, id) = s.onboarding_harness().unwrap();
        let config = s.offered_harnesses().iter().find(|o| o.config.id == id).unwrap().config.clone();
        let login = s.harness_login(&host, &config);
        let log = crate::diag::lines().join("\n");
        assert!(log.contains("signin") && log.contains("declared_secrets=[\"AGENT_TOKEN\"]"), "{log}");
        assert!(log.contains(login.title()), "{log}");
        assert!(!log.contains("ghp_"));
    }

    /// Step 1 with a Getting started box already there offers to continue in it, in words that say
    /// what the button does ("Back to Claude Code" meant nothing to the person pressing it).
    #[test]
    fn step_one_with_an_existing_conversation_says_what_its_button_does() {
        let mut s = on_step_two();
        s.open_onboarding(crate::app::onboarding::Step::Harness);
        let a11y = scene(s);
        says(&a11y, &["Continue in Getting started"]);
        never_says(&a11y, &["Back to Demo agent", "Start onboarding with"]);
    }

    /// After a relaunch with a Getting started box still running, Home offers to continue in it,
    /// and *New manager* goes straight to its conversation instead of through step 1 again.
    #[test]
    fn home_continues_in_an_existing_getting_started_box_and_skips_step_one() {
        let mut s = on_step_two();
        s.open_home();
        let model = super::home::model(&s, 1000.0, false);
        assert!(model.resume, "an existing box is offered");
        s.new_manager();
        assert!(s.on_onboarding_agent(), "straight to the conversation");
        assert!(matches!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Agent)));
    }

    #[test]
    fn scene_home_offers_to_continue_in_getting_started() {
        let mut s = on_step_two();
        s.open_home();
        says(&scene(s), &["Continue in Getting started"]);
    }

    #[test]
    fn home_starts_fresh_when_there_is_no_getting_started_box() {
        let mut s = shell();
        s.open_home();
        assert!(!super::home::model(&s, 1000.0, false).resume);
        s.new_manager();
        assert!(matches!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness)));
    }

    /// The demo and a second computer, Lab, each offering the demo harness.
    fn two_computers_for_onboarding() -> State {
        let mut s = shell();
        let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
        s.hosts.push(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
        s.connect_all();
        for t in 0..10 {
            s.tick(f64::from(t));
        }
        for h in ["demo", "lab"] {
            s.refresh_host(h);
        }
        s.tick(11.0);
        assert!(s.host("lab").unwrap().connection.is_connected());
        s
    }

    /// A Getting started box, stopped and not archived, on a computer.
    fn plant_getting_started(s: &mut State, host: &str) -> crate::app::BoxRef {
        let mut b = s.host(host).unwrap().boxes.iter().find(|b| !b.is_archived() && b.meta.is_some()).unwrap().clone();
        b.id = format!("{host}-getting-started");
        b.display_name = "Getting started".into();
        b.meta.as_mut().unwrap().tags =
            Some(std::collections::BTreeMap::from([("onboarding".to_owned(), String::new())]));
        s.edit_host_inventory(host).unwrap().boxes.push(b);
        crate::app::BoxRef::new(host, &format!("{host}-getting-started"))
    }

    /// A Getting started box on one computer used to be every New manager's destination, whichever
    /// computer was meant. Now it is found only on the computer a manager runs on, and the other
    /// computers' are offered by name.
    #[test]
    fn a_getting_started_box_on_another_computer_does_not_hijack_new_manager() {
        let mut s = two_computers_for_onboarding();
        let old = plant_getting_started(&mut s, "lab");
        s.choose_onboarding_computer("demo");
        s.open_home();
        s.new_manager();
        assert!(matches!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness)));
        assert!(s.onboarding_box().is_none(), "none on Demo computer");
        assert_eq!(s.onboarding_computer().as_deref(), Some("demo"));
        let model = super::onboarding::harness_step(&s, false);
        assert_eq!(model.elsewhere.len(), 1);
        assert_eq!(model.elsewhere[0].computer, "Lab");
        assert!(model.choices.iter().all(|c| c.host == "demo"), "only the picked computer's harnesses");
        assert_eq!(model.computers.len(), 2);
        let a11y = scene(s);
        says(&a11y, &["Getting started is already on Lab", "Continue on Lab", "Demo computer", "Lab"]);
        // Continuing it there goes to its conversation, on Lab.
        let mut s = two_computers_for_onboarding();
        plant_getting_started(&mut s, "lab");
        s.choose_onboarding_computer("demo");
        s.open_home();
        s.new_manager();
        s.continue_onboarding_on("lab");
        assert!(s.on_onboarding_agent());
        assert_eq!(s.shell.onboarding.agent, Some(old));
    }

    /// With the computer picked, New manager resumes the Getting started box there, and the last
    /// computer picked is where the next one starts.
    #[test]
    fn new_manager_resumes_on_the_picked_computer_and_remembers_it() {
        let mut s = two_computers_for_onboarding();
        let old = plant_getting_started(&mut s, "lab");
        s.choose_onboarding_computer("lab");
        s.open_home();
        s.new_manager();
        assert!(s.on_onboarding_agent());
        assert_eq!(s.shell.onboarding.agent, Some(old));
        assert_eq!(s.prefs.shell_onboarding_computer.as_deref(), Some("lab"));
        // Without one on Lab, the harness step opens on Lab again, not on the first computer.
        let mut s = two_computers_for_onboarding();
        s.choose_onboarding_computer("lab");
        s.open_home();
        s.new_manager();
        assert_eq!(s.onboarding_harness().map(|(h, _)| h).as_deref(), Some("lab"));
        let model = super::onboarding::harness_step(&s, false);
        assert!(model.computers.iter().any(|c| c.host == "lab" && c.selected));
        assert_eq!(model.computer.as_deref(), Some("Lab"));
        says(&scene(s), &["Harness on Lab", "Continue with Demo agent on Lab"]);
    }

    /// One computer, or one in scope: no picker, and that computer is the one.
    #[test]
    fn a_single_computer_in_scope_is_the_one_with_no_picker() {
        let s = shell();
        let model = super::onboarding::harness_step(&s, false);
        assert!(model.computers.is_empty() && model.computer.is_none() && model.elsewhere.is_empty());
        let mut s = two_computers_for_onboarding();
        plant_getting_started(&mut s, "lab");
        s.choose_onboarding_computer("lab");
        s.set_scope(Some("demo".into()));
        assert_eq!(s.onboarding_computer().as_deref(), Some("demo"), "the scope decides");
        assert!(s.onboarding_box().is_none() && s.onboarding_box_elsewhere().is_empty());
        let model = super::onboarding::harness_step(&s, false);
        assert!(model.computers.is_empty() && model.elsewhere.is_empty());
    }

    /// The box, the conversation, the confirmation and the manager are all on the picked computer.
    #[test]
    fn onboarding_runs_on_the_picked_computer_end_to_end() {
        let mut s = two_computers_for_onboarding();
        s.choose_onboarding_computer("lab");
        s.open_onboarding(crate::app::onboarding::Step::Harness);
        s.shell.onboarding.api_unavailable = true;
        s.run_harness_check("lab", "demo-harness");
        for t in 0..30 {
            s.tick(10.0 + f64::from(t));
        }
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        let agent = s.shell.onboarding.agent.clone().expect("started");
        assert_eq!(agent.host, "lab");
        assert!(s.host("lab").unwrap().boxes.iter().any(|b| b.tag("onboarding").is_some()));
        assert!(s.host("demo").unwrap().boxes.iter().all(|b| b.tag("onboarding").is_none()));
        says(&scene_of(&mut s), &["Getting started with Demo agent", "on Lab"]);
        s.shell.onboarding.proposal = Some(ready("lab manager"));
        s.tick(500.0);
        assert!(s.shell.onboarding.sheet);
        says(&scene_of(&mut s), &["Create lab manager?", "Computer", "Lab"]);
        s.create_proposed_manager();
        for t in 0..10 {
            s.tick(600.0 + f64::from(t) * 5.0);
        }
        let made = |h: &str| s.host(h).unwrap().boxes.iter().any(|b| b.title() == "lab manager");
        assert!(made("lab") && !made("demo"), "the manager is made on the computer picked");
    }

    /// A manager that watches only the repository it works on doesn't say it twice.
    #[test]
    fn the_confirmation_does_not_repeat_works_on_as_watches() {
        let mut s = proposed_step();
        let p = s.shell.onboarding.proposal.as_mut().expect("proposed");
        p.watch = vec![p.repo.clone()];
        let a11y = scene(s);
        says(&a11y, &["Works on"]);
        never_says(&a11y, &["Watches"]);
    }

    /// *New manager* (Home, or the sidebar's +) starts from the default harness, whatever was picked
    /// the last time.
    #[test]
    fn a_new_manager_starts_on_the_default_harness_not_the_last_pick() {
        let mut s = shell();
        let (host, default) = s.onboarding_harness().expect("a harness");
        let other = s.offered_harnesses().iter().find(|o| o.config.id != default).map(|o| o.config.id.clone()).unwrap();
        s.choose_onboarding_harness(&host, &other);
        assert_eq!(s.onboarding_harness().unwrap().1, other);
        s.open_home();
        s.new_manager();
        assert_eq!(s.onboarding_harness().unwrap().1, default);
    }

    /// The box was archived (or purged) while step 2 showed: step 1 with a note, not an error.
    #[test]
    fn an_archived_onboarding_box_sends_step_two_back_to_step_one_with_a_note() {
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        s.hosts[0].boxes.retain(|b| b.id != agent.id);
        settle(&mut s, 200.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness));
        let a11y = scene(s);
        says(&a11y, &["The Getting started box is gone, so onboarding starts again here."]);
        never_says(&a11y, &["couldn’t be drawn"]);
        // Archived rather than gone is the same.
        let mut s = on_step_two();
        let agent = s.shell.onboarding.agent.clone().unwrap();
        for b in s.hosts[0].boxes.iter_mut().filter(|b| b.id == agent.id) {
            b.runtime.state = "archived".into();
            b.runtime.display_state = Some("archived".into());
        }
        settle(&mut s, 200.0);
        assert_eq!(s.shell.page, crate::app::shell::Page::Onboarding(crate::app::onboarding::Step::Harness));
    }

    fn ready(name: &str) -> crate::app::onboarding::Proposal {
        crate::app::onboarding::Proposal::parse(&format!(
            r#"{{"name":"{name}","repo":"acme/web","job":"Triage issues","ready":true}}"#
        ))
        .unwrap()
    }

    /// The agent marks its proposal ready while any page shows: the confirmation opens over it.
    #[test]
    fn the_confirmation_opens_over_whatever_page_shows_when_the_proposal_becomes_ready() {
        use crate::app::shell::HarnessTab;
        type Go = fn(&mut State);
        let pages: [(&str, Go); 4] = [
            ("step two", |_| {}),
            ("Home", |s| s.open_home()),
            ("Harnesses", |s| s.open_harnesses(HarnessTab::Harnesses)),
            ("another box", |s| {
                let agent = s.shell.onboarding.agent.clone().unwrap();
                let other = s.hosts[0]
                    .boxes
                    .iter()
                    .find(|b| b.id != agent.id && b.tag("onboarding").is_none())
                    .map(|b| crate::app::BoxRef::new(&s.hosts[0].id, &b.id))
                    .unwrap();
                s.select(other);
            }),
        ];
        for (page, go) in pages {
            let mut s = on_step_two();
            go(&mut s);
            assert!(!s.shell.onboarding.sheet, "{page}: not before it is ready");
            s.shell.onboarding.proposal = Some(ready("home-lab manager"));
            s.tick(500.0);
            assert!(s.shell.onboarding.sheet, "{page}: the sheet opened");
            let a11y = scene(s);
            says(&a11y, &["Create home-lab manager?", "Create it", "Not now"]);
        }
    }

    /// Ready while the app was closed: the next start finds the box from the server, reads the
    /// proposal and opens the sheet on Home.
    #[test]
    fn a_proposal_marked_ready_while_the_app_was_closed_opens_the_sheet_on_startup() {
        let mut s = proposed_step();
        s.dismiss_proposal_sheet();
        // A restart: nothing in memory, Home showing.
        let o = &mut s.shell.onboarding;
        o.proposal = None;
        o.agent = None;
        o.sheet = false;
        o.sheet_seen = None;
        s.open_home();
        for t in 0..6 {
            s.tick(700.0 + f64::from(t) * 7.0);
        }
        assert!(s.shell.onboarding.sheet, "opened from the proposal file on the box");
        assert_eq!(s.shell.page, crate::app::shell::Page::Home, "over Home, not instead of it");
        says(&scene(s), &["Create terraform-manager?", "Not now"]);
    }

    /// *Not now* closes the sheet and leaves *Needs you* items, in the sidebar and on Home, whose
    /// *Review* reopens it; the Getting started row shows the proposal card with *Create it*.
    #[test]
    fn not_now_leaves_a_needs_you_item_that_reopens_the_sheet() {
        let mut s = proposed_step();
        assert!(s.shell.onboarding.sheet);
        s.dismiss_proposal_sheet();
        assert!(!s.shell.onboarding.sheet);
        for t in 0..4 {
            s.tick(800.0 + f64::from(t) * 7.0);
        }
        assert!(!s.shell.onboarding.sheet, "a later read doesn’t reopen what was put off");
        let need = crate::ui::psycho::shell::proposal_need(&s).expect("a Needs you item");
        assert_eq!(
            (need.kind.as_str(), need.short.as_str()),
            ("proposal", "Manager proposal ready: terraform-manager")
        );
        // On Home and in the sidebar.
        let mut home = proposed_step();
        home.dismiss_proposal_sheet();
        home.open_home();
        let a11y = scene(home);
        says(&a11y, &["Manager proposal ready: terraform-manager", "Review"]);
        // Review reopens the sheet, from the same key the row dispatches.
        let mut s2 = proposed_step();
        s2.dismiss_proposal_sheet();
        s2.open_home();
        let key = crate::approvals::Key { host: need.host.clone(), kind: need.kind.clone(), id: need.id.clone() };
        s2.review_approval_row(key);
        assert!(s2.shell.onboarding.sheet);
        // The Getting started row: step 2 with the proposal card.
        let mut s3 = proposed_step();
        s3.dismiss_proposal_sheet();
        let agent = s3.shell.onboarding.agent.clone().unwrap();
        s3.open_home();
        s3.select(agent);
        for t in 0..3 {
            s3.tick(900.0 + f64::from(t) * 7.0);
        }
        says(&scene(s3), &["New manager", "Create it"]);
    }

    /// The Getting started box is archived only after the manager is made; a failed create keeps
    /// it, shows the plain error and *Try again*, and the retry then winds onboarding down.
    #[test]
    fn create_it_archives_the_onboarding_box_only_after_the_manager_exists() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let agent_box = agent_of(&s);
        let agent = s.shell.onboarding.agent.clone().unwrap();
        let server = on_a_connected_computer(&mut s, false);
        server.fail_once.lock().unwrap().push(Operation::CreateBox);
        create_and_settle(&mut s);
        let archives = |server: &Server| {
            server
                .asked
                .lock()
                .unwrap()
                .iter()
                .filter(|r| {
                    r.action.as_deref() == Some("archive") && r.sandbox_id.as_deref() == Some(agent.id.as_str())
                })
                .count()
        };
        assert!(s.shell.onboarding.created.is_none());
        assert_eq!(archives(&server), 0, "a failed create keeps the Getting started box");
        assert!(s.shell.onboarding.sheet, "the sheet stays, with the error");
        let said = s.shell.onboarding.create_error.clone().unwrap();
        assert!(said.contains("Couldn’t create the manager") && said.contains("the pool is busy"), "{said}");
        let a11y = scene_of_sheet(&s);
        says(&a11y, &["Couldn’t create the manager.", "Try again"]);
        restore_agent(&mut s, &agent_box);
        create_and_settle(&mut s);
        let manager = s.shell.onboarding.created.clone().expect("the retry made it");
        assert_eq!(s.selected, Some(manager), "the new manager is open");
        assert_eq!(archives(&server), 1, "then the Getting started box is archived, once");
        let order: Vec<_> = server.asked.lock().unwrap().iter().map(|r| (r.operation, r.action.clone())).collect();
        let create = order.iter().rposition(|(op, _)| *op == Operation::CreateBox).unwrap();
        let archive = order.iter().position(|(_, a)| a.as_deref() == Some("archive")).unwrap();
        assert!(create < archive, "created first");
    }

    /// The sheet's text, from a copy of the state's page.
    fn scene_of_sheet(s: &State) -> String {
        let mut copy = proposed_step();
        copy.shell.onboarding.create_error = s.shell.onboarding.create_error.clone();
        scene(copy)
    }

    #[test]
    fn scene_the_confirmation_offers_github_access_and_says_what_each_choice_grants() {
        let mut s = proposed_step();
        s.shell.onboarding.github.secrets = vec![("demo-github".into(), "github-acme".into())];
        let a11y = scene(s);
        says(
            &a11y,
            &["Create terraform-manager?", "Works on", "acme/terraform-provider-acme", "Harness", "Demo agent"],
        );
        says(&a11y, &["The Discobox API, on the boxes it leads only."]);
        // What it watches, whether its work goes through a fork, and its own repo.
        says(
            &a11y,
            &[
                "Watches",
                "acme/terraform-provider-acme, acme/terraform-docs",
                "Fork",
                "you/terraform-provider-acme: it pushes branches there and opens pull requests upstream",
                "Its own repo",
                "you/terraform-manager",
                "Source",
                "discobox-ai/factory-demo",
            ],
        );
        says(&a11y, &["GitHub access", "No GitHub access", "Use github-acme", "Paste a token", "Create it", "Not now"]);
        says(&a11y, &["No GitHub access. It can use the Discobox API on the boxes it leads, and nothing else."]);
        let mut s = proposed_step();
        s.choose_github("paste");
        let a11y = scene(s);
        says(&a11y, &["GitHub token", "Saves your token as github-acme-terraform-provider-acme"]);
        says(&a11y, &["GH_TOKEN", "The token never enters the box."]);
        says(
            &a11y,
            &[
                "read and push to you/terraform-provider-acme, you/terraform-manager",
                "read acme/terraform-provider-acme, acme/terraform-docs",
                "open pull requests on acme/terraform-provider-acme, acme/terraform-docs",
            ],
        );
    }

    /// The card on step 2 says the same as the sheet.
    #[test]
    fn scene_the_proposal_card_shows_what_it_watches_its_fork_and_its_own_repo() {
        let a11y = scene(proposed_step());
        says(
            &a11y,
            &[
                "Watches",
                "Fork",
                "you/terraform-provider-acme: it pushes branches there and opens pull requests upstream",
                "Its own repo",
                "you/terraform-manager",
            ],
        );
    }

    #[test]
    fn when_tagging_the_manager_fails_try_again_finishes_it_without_a_second_box() {
        use crate::client::Operation;
        let mut s = proposed_step();
        let server = on_a_connected_computer(&mut s, true);
        s.create_proposed_manager();
        for t in 0..6 {
            s.tick(300.0 + f64::from(t) * 6.0);
        }
        assert!(s.shell.onboarding.created.is_none());
        let said = s.shell.onboarding.create_error.clone().expect("the card says why");
        assert!(said.contains("the pool is busy") && said.contains("won’t make a second box"), "{said}");
        s.create_proposed_manager();
        for t in 0..6 {
            s.tick(400.0 + f64::from(t) * 6.0);
        }
        assert!(s.shell.onboarding.created.is_some(), "the retry finished it");
        let asked = server.asked.lock().unwrap().clone();
        assert_eq!(asked.iter().filter(|r| r.operation == Operation::CreateBox).count(), 1);
    }

    #[test]
    fn a_failed_create_says_why_in_plain_words_and_can_be_tried_again() {
        let mut s = checked_step();
        struct Refuse;
        impl crate::client::Client for Refuse {
            fn perform(&self, _: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
                Err(crate::client::ClientError::new("HTTP 503: no pool is accepting boxes."))
            }
        }
        s.hosts[0].client = std::sync::Arc::new(Refuse);
        s.start_onboarding();
        for t in 0..4 {
            s.tick(60.0 + f64::from(t));
        }
        let said = s.shell.onboarding.error.clone().expect("the card says why");
        assert!(
            said.starts_with("Couldn’t start onboarding.") && said.contains("no pool is accepting boxes"),
            "{said}"
        );
        assert!(!s.shell.onboarding.starting, "and it can be pressed again");
    }

    #[test]
    fn onboarding_goes_live_with_the_keyboard_once_the_box_runs() {
        let mut s = checked_step();
        s.shell.onboarding.api_unavailable = true; // the confirmation sheet's way
        s.start_onboarding();
        for t in 0..8 {
            s.tick(60.0 + f64::from(t) * 5.0);
        }
        let agent = s.shell.onboarding.agent.clone().unwrap();
        assert!(s.find_box(&agent).unwrap().has_running_runtime());
        assert!(!s.shell.onboarding.go_live, "it went live");
        assert_eq!(s.live_selection.as_ref(), Some(&agent), "not a saved screen");
    }

    #[test]
    fn scene_harnesses() {
        let a11y = scene(harnesses_page());
        says(&a11y, &["Harnesses", "Every box runs a harness: the coding agent that works in it."]);
        says(&a11y, &["HARNESSES", "New managers run the default. A manager keeps the harness it started with."]);
        says(&a11y, &["Demo agent", "Default for new managers", "Review agent", "Legacy agent", "Unavailable agent"]);
        says(
            &a11y,
            &[
                "Signed in (saved login) · not checked yet",
                "Uses a credential · not checked yet",
                "Not set up",
                "Set up",
                "Make default",
                "Run the check",
                "Sign out",
            ],
        );
        says(&a11y, &["ONBOARDING", "Not set up with an agent", "Set up with an agent"]);
        // No harness is a Gemini the server doesn't offer, and no box is open.
        never_says(&a11y, &["Gemini", "Claude Code"]);
    }

    /// Whether a harness needs a sign-in comes from what its config DECLARES (`secrets`,
    /// `saveBack.providers`), not from its name: OpenCode, GitHub Copilot, omp and pi all take a
    /// key or a login. Only a harness that declares no credential at all needs none.
    #[test]
    fn a_harness_needs_a_sign_in_when_its_config_declares_a_credential() {
        use crate::app::shell::{HarnessConfig, needs_no_sign_in};
        let config = |json: serde_json::Value| serde_json::from_value::<HarnessConfig>(json).unwrap();
        for (id, name, key) in [
            ("opencode", "OpenCode", "OPENCODE_API_KEY"),
            ("copilot", "GitHub Copilot", "GH_TOKEN"),
            ("omp", "omp", "OMP_API_KEY"),
            ("pi", "pi", "PI_API_KEY"),
        ] {
            let c = config(serde_json::json!({"id": id, "name": name, "secrets": [{"name": key, "required": true}]}));
            assert!(!needs_no_sign_in(&c), "{name} declares {key}");
        }
        // A save-back sign-in provider counts too.
        let c = config(
            serde_json::json!({"id": "x", "name": "Pi", "saveBack": {"version": 1, "providers": [{"id": "p", "envName": "PI_TOKEN", "types": ["oauth"]}]}}),
        );
        assert!(!needs_no_sign_in(&c));
        // Shell declares nothing: it needs none, by its config and not by its name.
        assert!(needs_no_sign_in(&config(serde_json::json!({"id": "shell", "name": "Shell", "secrets": []}))));
        assert!(needs_no_sign_in(&config(serde_json::json!({"id": "shell", "name": "Shell"}))));
        // A harness NAMED Shell that declares a credential is not exempt.
        assert!(!needs_no_sign_in(&config(
            serde_json::json!({"id": "shell", "name": "Shell", "secrets": [{"name": "K"}]})
        )));
    }

    /// What the card says of a sign-in is what the server's bound secrets say, never "a config
    /// exists": an `oauth` secret is a saved login, any other is a credential, none is not signed
    /// in, a harness with no sign-in says so, and an unread or refused one says it is unknown.
    #[test]
    fn a_harness_is_only_signed_in_when_the_server_says_it_has_a_login() {
        use crate::app::shell::{HarnessConfig, Login, login_of, needs_no_sign_in};
        use serde_json::json;
        let now = crate::usage::unix_now() as f64;
        let secrets = json!([{"id":"o","type":"oauth","oauth":{"accessTokenExpiresAt": ((now + 3600.0) * 1000.0) as i64}},{"id":"t","type":"token"}]);
        let bound = |ids: &[(&str, bool)]| json!({"secrets": secrets, "bindings": ids.iter().map(|(id, used)| json!({"secretId": id, "use": used})).collect::<Vec<_>>()});
        assert_eq!(login_of(&bound(&[("o", true)]), now), Login::Saved);
        assert_eq!(login_of(&bound(&[("t", true)]), now), Login::Credential);
        assert_eq!(login_of(&bound(&[("t", true), ("o", true)]), now), Login::Saved);
        assert_eq!(login_of(&bound(&[("o", false)]), now), Login::NotSignedIn, "an unused binding isn’t a sign-in");
        assert_eq!(login_of(&bound(&[]), now), Login::NotSignedIn);
        assert_eq!(login_of(&json!({"bindings": null, "notice": "This server does not report…"}), now), Login::Unknown);
        // Only Shell declares no credential; every other harness here declares the variable it takes.
        let config = |id: &str, name: &str| HarnessConfig {
            id: id.into(),
            name: name.into(),
            secrets: (id != "shell").then(|| vec![crate::app::shell::DeclaredSecret { name: "KEY".into() }]),
            ..Default::default()
        };
        assert!(needs_no_sign_in(&config("shell", "Shell")));
        for (id, name) in
            [("x1", "OpenCode"), ("x2", "GitHub Copilot"), ("omp", "omp"), ("p", "pi"), ("claude", "Claude Code")]
        {
            assert!(!needs_no_sign_in(&config(id, name)), "{name}");
        }

        // On the page: Shell says it needs none and has no Sign out; Claude, read as unknown, says
        // so and has none either; only a saved login offers to be forgotten.
        let mut s = harnesses_page();
        s.set_harness_configs_for_test(
            "demo",
            vec![
                config("shell", "Shell"),
                config("demo-harness", "Demo agent"),
                config("demo-unread", "Mystery agent"),
                config("demo-review", "Review agent"),
            ],
        );
        for t in 0..4 {
            s.tick(500.0 + f64::from(t) * 70.0);
        }
        let model = harnesses::model(&s, crate::app::shell::HarnessTab::Harnesses, false, 1400.0);
        let card = |id: &str| model.cards.iter().find(|c| c.id == id).unwrap();
        assert!(card("shell").status.starts_with("No sign-in needed") && !card("shell").can_sign_out);
        assert!(
            card("demo-harness").status.starts_with("Signed in (saved login)") && card("demo-harness").can_sign_out
        );
        assert!(card("demo-unread").status.starts_with("Not signed in") && !card("demo-unread").can_sign_out);
        let a11y = scene(s);
        says(&a11y, &["No sign-in needed", "Signed in (saved login)", "Not signed in"]);
        never_says(&a11y, &["Signed in · not checked yet"]);
    }

    #[test]
    fn the_check_says_what_it_does_and_what_a_pass_means() {
        let said = scene(harnesses_page());
        says(
            &said,
            &["asks it to say hello, then removes the box", "A pass means the harness started, signed in and answered"],
        );
        let said = scene(harness_step());
        says(&said, &["asks it to say hello, then removes the box"]);
    }

    #[test]
    fn a_harness_the_server_wont_describe_is_unknown_not_signed_in() {
        struct Refuse(crate::client::DemoClient);
        impl crate::client::Client for Refuse {
            fn perform(&self, r: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
                if r.operation == crate::client::Operation::HarnessDetails {
                    let mut e = crate::client::ClientError::new("This sign-in isn’t allowed to read that here.");
                    e.http_status = Some(403);
                    return Err(e);
                }
                self.0.perform(r)
            }
        }
        let mut s = harnesses_page();
        s.hosts[0].client = std::sync::Arc::new(Refuse(crate::client::DemoClient::new(true)));
        for t in 0..4 {
            s.tick(500.0 + f64::from(t) * 70.0);
        }
        let model = harnesses::model(&s, crate::app::shell::HarnessTab::Harnesses, false, 1400.0);
        let card = model.cards.iter().find(|c| c.id == "demo-harness").unwrap();
        assert!(card.status.starts_with("Sign-in unknown"), "{}", card.status);
        assert!(!card.can_sign_out);
    }

    #[test]
    fn the_sidebars_harnesses_icon_and_plus_without_a_harness_open_the_page() {
        let mut rt = runtime(shell());
        press(&mut rt, "nav-harnesses");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Harnesses(crate::app::shell::HarnessTab::Harnesses));
        assert!(rt.state.selected.is_none(), "the page replaces the box");
        let mut s = shell();
        s.set_harness_configs_for_test("demo", Vec::new());
        let mut rt = runtime(s);
        press(&mut rt, "side-manager-add");
        assert!(
            matches!(rt.state.shell.page, crate::app::shell::Page::Onboarding(_)),
            "+ with no harness sets one up in onboarding's first step"
        );
    }

    #[test]
    fn making_another_harness_the_default_enables_the_old_ones_sign_out() {
        let mut rt = runtime(harnesses_page());
        let card = |s: &State, id: &str| {
            harnesses::model(s, crate::app::shell::HarnessTab::Harnesses, false, 1400.0)
                .cards
                .into_iter()
                .find(|c| c.id == id)
                .unwrap()
        };
        assert!(card(&rt.state, "demo-harness").is_default && !card(&rt.state, "demo-review").is_default);
        rt.frame(0.5);
        let a11y = rt.a11y_json();
        says(&a11y, &["The default can’t be signed out. Make another harness the default first."]);
        press(&mut rt, "harness-default-demo-demo-review");
        for t in 0..4 {
            rt.state.tick(20.0 + f64::from(t));
        }
        assert!(card(&rt.state, "demo-review").is_default, "the server confirmed it");
        assert!(!card(&rt.state, "demo-harness").is_default);
        rt.invalidate();
        rt.frame(rt.state.now + 1.0);
        let a11y = rt.a11y_json();
        let sign_out = |id: &str| {
            let rows = item_rows(&a11y);
            let row = rows
                .iter()
                .find(|r| r["p"].as_str().is_some_and(|p| p.ends_with(&format!("harness-sign-out-demo-{id}"))))
                .unwrap_or_else(|| panic!("no sign out for {id}"));
            row["dis"].as_bool() == Some(true)
        };
        assert!(sign_out("demo-review"), "the new default can't be signed out");
        assert!(!sign_out("demo-harness"), "the old one can");
    }

    fn item_rows(a11y: &str) -> Vec<serde_json::Value> {
        fn walk(node: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
            match node {
                serde_json::Value::Array(items) => items.iter().for_each(|n| walk(n, out)),
                serde_json::Value::Object(map) => {
                    out.push(node.clone());
                    map.values().for_each(|n| walk(n, out));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        walk(&serde_json::from_str(a11y).unwrap(), &mut out);
        out
    }

    #[test]
    fn running_the_check_shows_each_step_and_then_a_pass() {
        let mut rt = runtime(harnesses_page());
        press(&mut rt, "harness-check-demo-demo-harness");
        rt.state.tick(30.0);
        rt.invalidate();
        rt.frame(rt.state.now + 0.5);
        says(&rt.a11y_json(), &["Running its check…", "Start a harness-check box", "The harness starts"]);
        for t in 0..8 {
            rt.state.tick(31.0 + f64::from(t));
        }
        rt.invalidate();
        rt.frame(rt.state.now + 1.0);
        let a11y = rt.a11y_json();
        says(
            &a11y,
            &[
                "Signed in (saved login) · checked",
                "Ask it to say hello",
                "Read its answer",
                "Ready for your next message.",
            ],
        );
        says(
            &a11y,
            &["The check starts a short-lived box on this harness, asks it to say hello, then removes the box."],
        );
    }

    fn usage_page() -> State {
        let mut s = shell();
        for t in 0..6 {
            s.tick(5.0 + f64::from(t) * 25.0);
        }
        s.open_harnesses(crate::app::shell::HarnessTab::Usage);
        s
    }

    /// Usage's "No usage reported" list uses the Harnesses page's sign-in words, so a harness that
    /// merely has a saved login, or has none, is never called signed in.
    #[test]
    fn usage_without_a_reading_says_how_it_is_signed_in_not_signed_in() {
        let a11y = scene(usage_page());
        says(&a11y, &["No usage reported", "Legacy agent"]);
        never_says(&a11y, &["signed in with"]);
    }

    /// A Getting started box that exists is offered back, not started again.
    #[test]
    fn harnesses_onboarding_offers_to_resume_a_getting_started_box() {
        let mut s = harnesses_page();
        s.hosts[0].boxes.push(
            serde_json::from_value(serde_json::json!({"id":"sbx_ob","displayName":"Getting started","projectId":"p",
                "meta":{"tags":{"onboarding":""}},"runtime":{"state":"ready","displayState":"stopped"}}))
            .unwrap(),
        );
        let a11y = scene(s);
        says(&a11y, &["Getting started is under way", "Resume onboarding"]);
        never_says(&a11y, &["Not set up with an agent"]);
    }

    #[test]
    fn scene_usage() {
        let a11y = scene(usage_page());
        says(
            &a11y,
            &["Harnesses", "Usage", "Each harness’s limits and when they reset. Each harness runs on its own plan"],
        );
        // Two harnesses report, side by side, each with its windows and when they reset.
        says(&a11y, &["Demo agent", "Review agent", "5-hour window", "Weekly", "38%", "62%", "82%", "47%"]);
        says(&a11y, &["resets in 1 hr", "resets in 2 hr", "Last reading 3 min ago", "Last reading 5 min ago"]);
        // 82% of the 5-hour window is close to its limit; 38% is fine.
        says(&a11y, &["Close to its 5-hour limit", "Fine"]);
        // The others say so, and Where this comes from stays.
        says(&a11y, &["No usage reported", "Legacy agent", "Unavailable agent", "Set up"]);
        says(
            &a11y,
            &["Discobox only sees usage a provider reports in its answers: Claude and ChatGPT sign-ins today."],
        );
        says(&a11y, &["Where this comes from"]);
        never_says(&a11y, &["Weekly window, by day", "BY MANAGER"]);
    }

    #[test]
    fn a_reading_at_80_percent_is_close_to_its_limit_and_turns_the_pill_accent() {
        let s = usage_page();
        let page = harnesses::model(&s, crate::app::shell::HarnessTab::Usage, false, 1400.0).usage.unwrap();
        let card = |name: &str| page.cards.iter().find(|c| c.name == name).unwrap();
        assert_eq!(card("Review agent").verdict, "Close to its 5-hour limit");
        assert!(card("Review agent").close && !card("Demo agent").close);
        assert_eq!(card("Demo agent").verdict, "Fine");
        // The worker on the Review agent has the accent usage pill.
        let (h, b) = {
            let h = s.host("demo").unwrap();
            (h, h.find("demo-worker-reviews").unwrap())
        };
        assert!(crate::ui::psycho::panel::usage(&s, h, b).hot);
    }

    #[test]
    fn the_panels_usage_link_and_the_tabs_open_the_usage_tab() {
        let mut rt = runtime(usage_page());
        press(&mut rt, "harnesses-tab-harnesses");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Harnesses(crate::app::shell::HarnessTab::Harnesses));
        press(&mut rt, "harnesses-tab-usage");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Harnesses(crate::app::shell::HarnessTab::Usage));
        let mut s = open_box("demo-ui");
        s.open_panel(crate::app::shell::PanelTab::Overview);
        let mut rt = runtime(s);
        press(&mut rt, "panel-usage");
        assert_eq!(rt.state.shell.page, crate::app::shell::Page::Harnesses(crate::app::shell::HarnessTab::Usage));
    }
}
