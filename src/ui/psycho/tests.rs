use super::inspector::{self, Section};
use super::*;
use crate::app::BoxRef;
use crate::prefs::Prefs;
use crate::ui::parity;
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
    let source = format!(
        "import {{ dispatch }} from \"@app\";\n\
         export function inspector() {{ return <col><box key=\"probe\" w={{40}} h={{40}} onPress={{() => dispatch({action})}} /></col>; }}"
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
            _ => "true",
        };
        let attrs: String = props.iter().map(|p| format!(" {p}={{{}}}", sample(p))).collect();
        let child = if node == "icon" {
            "x"
        } else if node == "spinner" {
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

// Pixel parity with the Rust inspector this replaced (`ui::parity`). Each scene renders the
// whole window twice, with the Rust view and with the script, and the frames must match exactly.

fn assert_parity(name: &str, make: impl Fn() -> State) {
    let Some(gpu) = parity::gpu() else { return };
    let dark = make().prefs.app_appearance.is_dark(true);
    let rust = parity::with_rust_views(|| parity::render(&gpu, make(), parity::SIZE, dark));
    let script = parity::render(&gpu, make(), parity::SIZE, dark);
    parity::assert_same(name, &rust, &script);
}

#[test]
fn parity_inspector_services() {
    assert_parity("inspector-services", || demo("demo-ui", "services"));
}

#[test]
fn parity_inspector_services_light() {
    assert_parity("inspector-services-light", || {
        let mut s = demo("demo-ui", "services");
        s.prefs.app_appearance = crate::theme::Appearance::Light;
        s
    });
}

#[test]
fn parity_inspector_box() {
    assert_parity("inspector-box", || demo("demo-ui", "box"));
}

#[test]
fn parity_inspector_tags() {
    assert_parity("inspector-tags", || demo("demo-ui", "tags"));
}

#[test]
fn parity_inspector_stopped_box() {
    assert_parity("inspector-stopped", || demo("demo-api", "services"));
    assert_parity("inspector-stopped-box", || demo("demo-api", "box"));
}

#[test]
fn parity_inspector_failed_box() {
    assert_parity("inspector-failed-box", || demo("demo-tests", "box"));
    assert_parity("inspector-failed-tags", || demo("demo-tests", "tags"));
}

#[test]
fn parity_inspector_finding_with_errors() {
    assert_parity("inspector-finding", || {
        let mut s = demo("demo-ui", "services");
        s.services.finding = true;
        s.services.read_error = Some(
            "Couldn’t read services: unix:///run/discobox/agent-socket-0123456789abcdef0123456789abcdef refused".into(),
        );
        s
    });
}

#[test]
fn parity_inspector_can_open() {
    assert_parity("inspector-can-open", || lab("demo-ui", "services"));
}

#[test]
fn parity_inspector_desktop_opening() {
    assert_parity("inspector-desktop-opening", || {
        let mut s = demo("demo-ui", "services");
        s.desktops.start_opening_for_test(BoxRef::new("demo", "demo-ui"));
        s
    });
}

#[test]
fn parity_inspector_no_ports() {
    // Services that declare ports the box doesn't report ("missing"), then nothing at all.
    assert_parity("inspector-no-ports", || {
        let mut s = demo("demo-ui", "services");
        s.services.clear_ports_for_test();
        s
    });
    assert_parity("inspector-empty", || {
        let mut s = demo("demo-ui", "services");
        s.services.clear_ports_for_test();
        s.services.rows.clear();
        s
    });
}

#[test]
fn parity_inspector_service_problem() {
    assert_parity("inspector-service-problem", || {
        let mut s = demo("demo-ui", "services");
        let row = s.services.rows.first_mut().expect("the demo box has services");
        row.problem = Some("The development server exited with status 1 after 3 restarts.".into());
        s
    });
}

// The usage shelf at the foot of the sidebar.

#[test]
fn parity_usage_shelf() {
    assert_parity("usage-expanded", || demo("demo-ui", "services"));
    assert_parity("usage-expanded-light", || {
        let mut s = demo("demo-ui", "services");
        s.prefs.app_appearance = crate::theme::Appearance::Light;
        s
    });
    assert_parity("usage-collapsed", || {
        let mut s = demo("demo-ui", "services");
        s.prefs.harness_usage_expanded = false;
        s
    });
}

#[test]
fn parity_usage_shelf_states() {
    assert_parity("usage-delayed-warning-reading", || {
        let mut s = demo("demo-ui", "services");
        s.prefs.harness_usage_shelf_height = 140.0;
        for computer in s.usage.computers.values_mut() {
            computer.reading = true;
            computer.error = Some("The usage records couldn’t be read.".into());
            for reading in computer.snapshot.readings.values_mut() {
                for window in &mut reading.windows {
                    window.used = 95.4;
                }
            }
        }
        s
    });
    assert_parity("usage-no-readings", || {
        let mut s = demo("demo-ui", "services");
        for computer in s.usage.computers.values_mut() {
            computer.snapshot.readings.clear();
        }
        s
    });
    assert_parity("usage-loading", || {
        let mut s = demo("demo-ui", "services");
        for computer in s.usage.computers.values_mut() {
            computer.snapshot.readings.clear();
            computer.reading = true;
        }
        s
    });
    assert_parity("usage-no-computers", || {
        let mut s = demo("demo-ui", "services");
        s.usage.computers.clear();
        s
    });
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
