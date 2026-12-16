//! Agent icons (docs/design/act5/SPEC.md §2): every harness card, limit card, setup choice and the
//! sidebar's usage card carries the agent its config runs.

use super::*;
use crate::features::harness::AgentKind;

/// The demo's harness configs, the one with a usage reading renamed.
fn renamed(s: &mut State, name: &str) {
    let mut configs = s.harness.configs("demo").and_then(|c| c.configs().clone()).expect("demo configs");
    for c in configs.iter_mut().filter(|c| c.id == "demo-harness") {
        name.clone_into(&mut c.name);
    }
    s.set_harness_configs_for_test("demo", configs);
}

fn usage_page() -> State {
    let mut s = shell();
    for t in 0..6 {
        s.tick(5.0 + f64::from(t) * 25.0);
    }
    s.open_harnesses(crate::features::shell::HarnessTab::Usage);
    s
}

/// The kind comes from the config's id and name, never from what the reading reports: an
/// OpenCode config is `opencode` on its limit card and in the sidebar, whoever it signed in with.
#[test]
fn an_opencode_config_is_opencode_on_every_card() {
    let mut s = usage_page();
    renamed(&mut s, "OpenCode");
    let usage = super::harnesses::usage_page(&s);
    let card = usage.cards.iter().find(|c| c.name == "OpenCode").expect("a limit card");
    assert_eq!(card.agent, AgentKind::Opencode);
    s.tick_usage(1_000.0, false);
    let foot = super::shell::model(&s, false).usage.expect("the sidebar card");
    let row = foot.rows.iter().find(|r| r.name == "OpenCode").expect("its row");
    assert_eq!(row.agent, AgentKind::Opencode);
}

#[test]
fn a_harness_nobody_knows_is_other() {
    let s = usage_page();
    let page = super::harnesses::model(&s, crate::features::shell::HarnessTab::Harnesses, false, 1100.0);
    let demo = page.cards.iter().find(|c| c.id == "demo-harness").unwrap();
    assert_eq!((demo.name.as_str(), demo.agent), ("Demo agent", AgentKind::Other));
}

/// With the letter tile gone, the words beside it still say which is the default and which is
/// close: *Default for new managers* and the verdict.
#[test]
fn the_default_and_the_verdict_are_still_said_in_words() {
    let mut s = shell();
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    says(&scene(s), &["Default for new managers"]);
    let a11y = scene(usage_page());
    says(&a11y, &["Demo agent"]);
    assert!(a11y.contains("Fine") || a11y.contains("Close to its"), "a verdict shows");
}

fn config(id: &str, name: &str) -> crate::features::harness::HarnessConfig {
    serde_json::from_value(serde_json::json!({ "id": id, "name": name, "configured": true })).unwrap()
}

/// Harnesses › Harnesses with a Claude Code and a Codex config.
fn claude_and_codex() -> State {
    let mut s = shell();
    s.set_harness_configs_for_test("demo", vec![config("claude-code", "Claude Code"), config("codex", "Codex")]);
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    s
}

const CODEX: u32 = 0x2f62c9;
const CLAUDE: u32 = 0xb0532f;

/// The agent tile inside the element keyed `key`: a `size` square in the agent's colour, with
/// its glyph in it.
fn tile(rt: &Runtime<State>, key: &str, size: f32) -> Option<[f32; 4]> {
    let all = rt.elements();
    let path = all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).path.clone();
    let inside: Vec<_> = all.iter().filter(|e| e.path.starts_with(&path)).collect();
    let square = |e: &&&rune::ElementInfo| (e.rect[2] - size).abs() < 0.5 && (e.rect[3] - size).abs() < 0.5;
    inside.iter().filter(square).find_map(|t| {
        let glyph = inside.iter().any(|e| e.role == "icon" && e.path.starts_with(&t.path) && e.path != t.path);
        (glyph && t.fill == rune::Color::srgb(CODEX)).then_some(t.rect)
    })
}

fn laid_out(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, size, Env::new(false, 1.0));
    for i in 0..6 {
        rt.frame(f64::from(i) * 0.25);
    }
    rt
}

/// A Codex config's Harnesses card keeps its 28 px tile, in Codex's colour, with a glyph
/// (review #101 M1, L2).
#[test]
fn a_codex_harness_card_has_its_tile() {
    let rt = laid_out(claude_and_codex(), (1320.0, 850.0));
    assert!(tile(&rt, "harness-card-demo-codex", 28.0).is_some(), "a 28 px Codex tile with its glyph");
}

/// Setup's harness choice keeps its tile too (review #101 M1).
#[test]
fn a_codex_choice_in_setup_has_its_tile() {
    let mut s = shell();
    s.set_harness_configs_for_test("demo", vec![config("claude-code", "Claude Code"), config("codex", "Codex")]);
    s.open_onboarding(crate::features::onboarding::Step::Harness);
    let rt = laid_out(s, (1320.0, 850.0));
    assert!(tile(&rt, "onboarding-harness-demo-codex", 28.0).is_some(), "a 28 px Codex tile with its glyph");
}

/// Codex's glyph is its own (not Claude's), white, about 64% of its tile, on Codex's colour
/// (review #101 L2). Pixels: a glyph has no name in the element tree.
#[test]
fn the_codex_glyph_is_its_own_at_64_percent() {
    let Some(gpu) = parity::gpu() else { return };
    let size = (1320, 850);
    let rt = laid_out(claude_and_codex(), (size.0 as f32, size.1 as f32));
    let codex = tile(&rt, "harness-card-demo-codex", 28.0).expect("the Codex tile");
    let frame = parity::render(&gpu, claude_and_codex(), size, false);
    let all = rt.elements();
    let claude_card = all.iter().find(|e| e.key.as_deref() == Some("harness-card-demo-claude-code")).unwrap();
    let claude = all
        .iter()
        .find(|e| {
            e.path.starts_with(&claude_card.path)
                && (e.rect[2] - 28.0).abs() < 0.5
                && e.fill == rune::Color::srgb(CLAUDE)
        })
        .expect("the Claude tile")
        .rect;
    // The white pixels of a tile, as offsets from its corner, and its other pixels' colour.
    let read = |r: [f32; 4]| {
        let (mut white, mut colour) = (std::collections::BTreeSet::new(), std::collections::BTreeMap::new());
        for dy in 3..25u32 {
            for dx in 3..25u32 {
                let (x, y) = (r[0] as u32 + dx, r[1] as u32 + dy);
                let i = ((y * frame.width + x) * 4) as usize;
                let px = [frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]];
                if px.iter().all(|c| *c > 225) {
                    white.insert((dx, dy));
                } else {
                    *colour.entry(px).or_insert(0) += 1;
                }
            }
        }
        let most = colour.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c).unwrap();
        (white, most)
    };
    let (codex_glyph, codex_fill) = read(codex);
    let (claude_glyph, _) = read(claude);
    let near = |c: [u8; 3], rgb: u32| {
        let want = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
        c.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 6)
    };
    assert!(near(codex_fill, CODEX), "Codex's colour, not {codex_fill:?}");
    let differ = codex_glyph.symmetric_difference(&claude_glyph).count();
    assert!(differ > 20, "Codex's glyph is not Claude's ({differ} pixels differ)");
    let span = |axis: fn(&(u32, u32)) -> u32| {
        codex_glyph.iter().map(axis).max().unwrap_or(0) - codex_glyph.iter().map(axis).min().unwrap_or(0) + 1
    };
    let widest = span(|p| p.0).max(span(|p| p.1));
    assert!((14..=20).contains(&widest), "the glyph spans {widest} px of 28: about 64%");
}
