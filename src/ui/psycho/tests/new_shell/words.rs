//! Act 6, slice 0 (docs/UX-SPEC.md "Words"): nothing a snap scene draws says *worker*, or *box*
//! outside *Discobox*, *Box ID* and *Full request*.

use super::*;
use crate::settings::Settings;

/// Scenes allowed to show a word the rule forbids, each with why. Keep this the one list.
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    // (window, scene, reason)
    (
        "main",
        "shell-onboarding-stopped",
        "The terminal shows the prompt the onboarding agent is sent. It names the upstream discobox-ai/manager's own \
         `workers` skill, `workers.skills` key and `migrate-labels` worker skill, which are files in that repository.",
    ),
];

/// Whole words `worker`, `workers`, `box` and `boxes` in `text`, after setting aside the phrases
/// that keep them: *Discobox* (not a whole word anyway), *Box ID* and *Full request*.
fn forbidden(text: &str) -> Vec<String> {
    let lower = text.to_lowercase().replace("box id", "").replace("full request", "");
    lower
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| matches!(*w, "worker" | "workers" | "box" | "boxes"))
        .map(str::to_owned)
        .collect()
}

/// Everything drawn or named in the window: the text of every element, its label and its
/// accessible name.
fn drawn<S>(rt: &Runtime<S>) -> Vec<String> {
    let mut all = Vec::new();
    for e in rt.elements() {
        all.extend(e.text);
        all.extend(e.label);
        all.extend(e.accessible_name);
    }
    all.sort();
    all.dedup();
    all
}

fn offences<S>(window: &str, scene: &str, rt: &Runtime<S>, out: &mut Vec<String>) {
    if EXCEPTIONS.iter().any(|(w, s, _)| *w == window && *s == scene) {
        return;
    }
    for t in drawn(rt) {
        // A control's name that is an id (`box-attention-notifications`), not words anyone reads.
        let id_shaped = !t.contains(char::is_whitespace) && t.contains(['-', '_']);
        if !id_shaped && !forbidden(&t).is_empty() {
            out.push(format!("{window}/{scene}: {t:?}"));
        }
    }
}

fn settle<S>(rt: &mut Runtime<S>) {
    rt.frame(0.0);
    rt.frame(0.25);
}

#[test]
fn the_rule_sees_whole_words_only() {
    assert!(forbidden("Discobox starts boxes").contains(&"boxes".to_owned()));
    assert!(forbidden("Open box →").contains(&"box".to_owned()));
    assert!(forbidden("3 Workers").contains(&"workers".to_owned()));
    assert!(forbidden("Discobox · Box ID · Full request").is_empty());
    assert!(forbidden("Sandbox, boxed, outbox").is_empty());
}

#[test]
fn no_snap_scene_says_worker_or_box() {
    let mut found = Vec::new();
    for (name, scene) in crate::scenes::main() {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        scene(&mut s);
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        settle(&mut rt);
        offences("main", name, &rt, &mut found);
    }
    for (name, scene) in crate::scenes::settings() {
        let mut w = Settings::new(Prefs::default());
        scene(&mut w);
        let mut rt = Runtime::new(w, crate::ui::settings::view, (640.0, 680.0), Env::new(true, 1.0));
        settle(&mut rt);
        offences("settings", name, &rt, &mut found);
    }
    for (name, scene) in crate::scenes::harness() {
        let mut w = Settings::new(Prefs::default());
        w.is_harness_window = true;
        scene(&mut w);
        let mut rt = Runtime::new(w, crate::ui::settings::harness::window, (760.0, 700.0), Env::new(true, 1.0));
        settle(&mut rt);
        offences("harness", name, &rt, &mut found);
    }
    assert!(found.is_empty(), "{} strings still say worker or box:\n{}", found.len(), found.join("\n"));
}
