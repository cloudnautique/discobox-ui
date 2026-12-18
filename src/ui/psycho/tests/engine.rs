use super::*;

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
        // The export_bindings_* tests rewrite these while this runs; `generated_types_are_current`
        // checks them.
        if path.starts_with("model/") {
            continue;
        }
        assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), *text, "{path} is stale");
    }
    let paths: Vec<_> = EMBEDDED.iter().map(|(p, _)| *p).collect();
    for path in [
        "init.tsx",
        "model.ts",
        "inspector/services.tsx",
        "kit/avatar.tsx",
        "kit/buttons.tsx",
        "kit/cards.tsx",
        "kit/empty.tsx",
        "kit/form.tsx",
        "kit/indicators.tsx",
        "kit/notes.tsx",
        "kit/rows.tsx",
        "kit/text.tsx",
    ] {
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
    let s = demo("demo-ui");
    let without = embedded().with("init.tsx", "export const nothing = 1;");
    s.psycho.script.reload(without).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.a11y_json().contains("The shellSidebar view isn’t running"), "no error in the sidebar's place");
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
        let source = format!("export function settingsPage() {{ return <{node}{attrs}>{child}</{node}>; }}");
        let psycho = PsychoUi::start();
        psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
        let f = psycho.views.borrow()[0].clone().unwrap();
        let result = psycho.script.try_render_fn::<State>(true, &f, &[]);
        assert!(result.is_ok(), "<{node}> with {props:?}: {:?}", result.err());
        // ... and an undeclared one is refused, so the node's prop list isn't wider than the types.
        let source = format!("export function settingsPage() {{ return <{node} bogus={{1}}>{child}</{node}>; }}");
        psycho.script.reload(embedded().with("init.tsx", source.as_str())).unwrap();
        let f = psycho.views.borrow()[0].clone().unwrap();
        assert!(psycho.script.try_render_fn::<State>(true, &f, &[]).is_err(), "<{node} bogus> rendered");
    }
}

/// Discobox Dev compares the scripts folder's types, every area's, with the ones built in.
#[test]
fn a_dev_build_says_when_the_scripts_model_differs() {
    let dir = tempfile::tempdir().unwrap();
    assert!(model_mismatch(&built_model(), disk_model(dir.path()).as_deref()).is_some(), "no model.ts is reported");

    for (path, text) in EMBEDDED.iter().filter(|(path, _)| path.starts_with("model")) {
        let file = dir.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    assert_eq!(model_mismatch(&built_model(), disk_model(dir.path()).as_deref()), None);

    let pool = dir.path().join("model/pool.ts");
    let newer = std::fs::read_to_string(&pool).unwrap() + "export type Extra = { field: string };\n";
    std::fs::write(&pool, newer).unwrap();
    let notice =
        model_mismatch(&built_model(), disk_model(dir.path()).as_deref()).expect("one area's change is reported");
    assert!(notice.starts_with("This build doesn’t match your scripts: psycho/model.ts is "), "{notice}");
    assert!(notice.matches(|c: char| c.is_ascii_hexdigit()).count() >= 16, "{notice}");

    std::fs::remove_file(&pool).unwrap();
    assert!(model_mismatch(&built_model(), disk_model(dir.path()).as_deref()).is_some(), "a missing area is reported");
}

/// The committed `psycho/model/*.ts` are what the Rust types generate now: no stale file, none
/// missing and none left over, and `model.ts` re-exports each one. This runs the `export_bindings_*`
/// tests again into a folder of its own, since the ones in this run are rewriting the tree's, and
/// one at a time, since many types merge into each area's file. It compares them with the copy
/// built in, which nothing in this run writes.
#[test]
fn generated_types_are_current() {
    let dir = tempfile::tempdir().unwrap();
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["export_bindings", "--test-threads=1"])
        .env("TS_RS_EXPORT_DIR", dir.path().join("bindings"))
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stdout));

    let lf = |text: &str| text.replace("\r\n", "\n");
    let built: std::collections::BTreeMap<String, String> = EMBEDDED
        .iter()
        .filter(|(path, _)| path.starts_with("model/"))
        .map(|(path, text)| (path.to_string(), lf(text)))
        .collect();
    let now: std::collections::BTreeMap<String, String> = std::fs::read_dir(dir.path().join("psycho/model"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|p| (format!("model/{}", p.file_name().unwrap().to_str().unwrap()), std::fs::read_to_string(p).unwrap()))
        .collect();
    let names = |of: &std::collections::BTreeMap<String, String>| of.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&built), names(&now), "psycho/model/ has the wrong files: delete what no Rust type writes");
    for (path, text) in &now {
        assert!(
            built[path] == *text,
            "psycho/{path} is stale: a full cargo test rewrites it, so commit that and run again"
        );
    }

    let index = EMBEDDED.iter().find(|(path, _)| *path == "model.ts").expect("model.ts is embedded").1;
    let exported: Vec<_> = index.lines().filter(|line| line.starts_with("export ")).map(str::to_owned).collect();
    let wanted: Vec<_> =
        now.keys().map(|path| format!("export * from \"./{}\";", path.trim_end_matches(".ts"))).collect();
    assert_eq!(exported, wanted, "psycho/model.ts re-exports every area, in order");
}

#[test]
fn psycho_views_use_kit_components() {
    const KIT_NAMES: &[&str] = &["Card", "Button", "Pill", "Section", "Note"];
    let defines_kit_component = |line: &str| {
        let mut tokens =
            line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '$').filter(|token| !token.is_empty());
        if line.trim_start().starts_with(['/', '*']) {
            return false;
        }
        let declaration = tokens.find(|token| !matches!(*token, "export" | "default" | "async" | "declare"));
        matches!(declaration, Some("function" | "class" | "const" | "let" | "var"))
            && tokens.next().is_some_and(|name| KIT_NAMES.contains(&name))
    };

    for declaration in
        ["function Card(", "export default function Button(", "const Pill =", "let Section =", "class Note {"]
    {
        assert!(defines_kit_component(declaration), "{declaration}");
    }
    for allowed in ["import { Button } from \"../kit/buttons\";", "// function Card(", "function CardDetails("] {
        assert!(!defines_kit_component(allowed), "{allowed}");
    }

    assert!(EMBEDDED.iter().any(|(path, _)| *path == "init.tsx"), "the scan sees the views");
    let mut offenders = Vec::new();
    for (path, source) in EMBEDDED {
        if std::path::Path::new(path).starts_with("kit") {
            continue;
        }
        for (index, line) in source.lines().enumerate() {
            if defines_kit_component(line) {
                offenders.push(format!("{path}:{} {}", index + 1, line.trim()));
            }
        }
    }
    assert!(offenders.is_empty(), "import these components from psycho/kit: {offenders:#?}");
}

#[test]
fn actions_are_a_fixed_list() {
    assert_eq!(
        Action::decode(&json(r#"{"type":"workspace","action":{"op":"toggleDetails"}}"#)),
        Ok(Action::Workspace { action: WorkspaceAction::ToggleDetails {} })
    );
    assert_eq!(
        Action::decode(&json(r#"{"type":"services","action":{"op":"openPort","port":8080,"udp":false}}"#)),
        Ok(Action::Services { action: ServicesAction::OpenPort { port: 8080, udp: false } })
    );
    for refused in [
        r#"{"type":"workspace","action":{"op":"toggleDetails","section":"settings"}}"#,
        r#"{"type":"archiveBox"}"#,
        r#"{"type":"services","action":{"op":"openPort","port":8080,"udp":false,"scheme":"https"}}"#,
        r#"{"type":"services","action":{"op":"copyAddress","port":70000,"udp":false}}"#,
        r#"{"type":"services","action":{"op":"copyAddress","port":80}}"#,
        // A unit variant would accept this; the empty-struct variants refuse it.
        r#"{"type":"workspace","action":{"op":"toggleDetails","box":"demo-ui"}}"#,
        r#""toggleDetails""#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
}

/// Each window decodes its own areas and refuses the other's, in either direction.
#[test]
fn a_window_refuses_the_other_windows_actions() {
    let main = json(r#"{"type":"workspace","action":{"op":"toggleDetails"}}"#);
    assert!(Action::decode(&main).is_ok());
    assert!(SettingsAction::decode(&main).is_err());
    for settings in [
        r#"{"type":"identity","action":{"op":"addApp"}}"#,
        r#"{"type":"page","action":{"op":"setTheme","theme":"dark"}}"#,
        r#"{"type":"connections","action":{"op":"add"}}"#,
        r#"{"type":"catalog","action":{"op":"refresh"}}"#,
        r#"{"type":"harnessWindow","action":{"op":"review"}}"#,
        r#"{"type":"keybindings","action":{"op":"save"}}"#,
    ] {
        assert!(SettingsAction::decode(&json(settings)).is_ok(), "{settings} refused");
        assert!(Action::decode(&json(settings)).is_err(), "{settings} decoded in the main window");
    }
}

/// Every area's enum is tagged `op` and refuses another area's action, an unknown one and fields it
/// doesn't have.
#[test]
fn areas_are_strict_and_share_one_tag() {
    for good in [
        r#"{"type":"onboarding","action":{"op":"start"}}"#,
        r#"{"type":"github","action":{"op":"choose","choice":"none"}}"#,
        r#"{"type":"harness","action":{"op":"signInSave"}}"#,
        r#"{"type":"approvals","action":{"op":"inbox"}}"#,
        r#"{"type":"boxes","action":{"op":"selectAll"}}"#,
        r#"{"type":"shell","action":{"op":"review","host":"demo","kind":"trust","id":"x"}}"#,
    ] {
        assert!(Action::decode(&json(good)).is_ok(), "{good} refused");
    }
    for refused in [
        r#"{"type":"onboarding","action":{"kind":"start"}}"#,
        r#"{"type":"shell","action":{"what":"home"}}"#,
        r#"{"type":"shell","action":{"op":"selectAll"}}"#,
        r#"{"type":"boxes","action":{"op":"selectAll","all":true}}"#,
        r#"{"type":"boxes","action":{"op":"selectAll"},"extra":1}"#,
        r#"{"type":"boxes"}"#,
        r#"{"type":"tasks","action":{"op":"services","pane":"p","action":{"op":"toggleFiles"}}}"#,
    ] {
        assert!(Action::decode(&json(refused)).is_err(), "{refused} decoded");
    }
}
