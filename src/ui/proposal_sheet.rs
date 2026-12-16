//! The confirmation sheet for the manager the Getting started agent proposed. It opens over
//! whatever page shows the moment the agent marks the proposal ready (or on startup, when it was
//! marked while the app was closed). *Create it* makes the manager with its bindings, opens it and
//! winds onboarding down; *Not now* leaves a *Needs you* item that reopens this.

use super::icons;
use super::widgets::{button, confirmation, field, sheet};
use crate::app::State;
use crate::features::github::{Choice, GithubAction, Progress, grants};
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, col, el, row, text};

fn fact(label: &str, value: &str, p: &Palette) -> El {
    row()
        .gap(8.0)
        .child(text(label.to_string()).font(font::CAPTION).color(p.text_secondary).w(96.0))
        .child(text(value.to_string()).font(font::CALLOUT).color(p.text).wrap_anywhere().grow(1.0).min_w(0.0))
}

pub fn view(s: &State, p: &Palette) -> El {
    let o = &s.onboarding;
    let Some(proposal) = o.proposal().as_ref() else { return el() };
    // What this sheet shows, sent back with *Create it*: a proposal that changed is not created.
    let Some(shown) = s.confirmation() else { return el() };
    let harness = o
        .agent()
        .as_ref()
        .and_then(|a| s.host(&a.host).map(|h| (h, a)))
        .and_then(|(h, a)| h.find(&a.id).map(|b| (h, b)))
        .and_then(|(h, b)| {
            b.config
                .harness_config_id
                .as_ref()
                .and_then(|id| {
                    s.harness
                        .configs(h.id())
                        .and_then(|c| c.configs().as_ref())
                        .and_then(|c| c.iter().find(|c| c.id == *id))
                })
                .map(|c| c.name.clone())
                .or_else(|| b.harness_name())
        })
        .unwrap_or_else(|| "its harness".to_owned());
    // What the agent wrote is shown without control or direction characters, and cut (sec:t1).
    let clean = |text: &str| crate::activity::clean_text(text, 160);
    let g = &s.github;
    let mut body = col().gap(10.0).w_full();
    body = body
        .child(fact("Name", &clean(&proposal.name), p))
        .child(fact("Works on", &clean(&proposal.repo), p))
        .children(
            // Watching only the repository it works on is already said by *Works on*.
            proposal.watches_more().then(|| fact("Watches", &clean(&proposal.watch.join(", ")), p)),
        )
        .child(fact("Fork", &clean(&proposal.fork_words()), p))
        .child(fact(
            "Its own repo",
            &if proposal.config_repo.is_empty() { "None yet".to_owned() } else { clean(&proposal.config_repo) },
            p,
        ));
    if !proposal.factory.is_empty() {
        body = body.child(fact("Source", &clean(&proposal.factory), p));
    }
    body = body.child(fact("Harness", &harness, p));
    if s.hosts.len() > 1
        && let Some(h) = o.agent().as_ref().and_then(|a| s.host(&a.host))
    {
        body = body.child(fact("Computer", h.name(), p));
    }
    if !proposal.job.is_empty() {
        body = body.child(fact("Standing job", &crate::activity::clean_text(&proposal.job, 600), p));
    }
    body = body.child(fact("Access", "The Discobox API, on the tasks it leads only.", p));
    if !proposal.files.is_empty() {
        let n = proposal.files.len();
        let mut files = col().gap(2.0).w_full();
        for path in &proposal.files {
            let shown = crate::activity::clean_text(path, 120);
            let line = match crate::features::onboarding::copy_problem(path) {
                Some(why) => format!("{shown} {why}"),
                None => shown,
            };
            files = files.child(text(line).font(font::CAPTION).color(p.text_secondary).wrap_anywhere());
        }
        body = body
            .child(fact("Files", &format!("{n} {} copied into it", if n == 1 { "file is" } else { "files are" }), p))
            .child(el().key("proposal-files").w_full().max_h(96.0).scroll(ScrollSpec::default()).child(files));
    }
    let busy = o.creating();
    // GitHub: pick a secret the server holds, or paste a token.
    let mut choices = row().gap(6.0).wrap();
    let mut add = |id: String, label: String, selected: bool| {
        choices = std::mem::replace(&mut choices, row()).child(
            button(&format!("proposal-github-{id}"), &label, selected, p)
                .on_press(move |s: &mut State| s.act_github(GithubAction::Choose { choice: id.clone() })),
        );
    };
    add("none".into(), "No GitHub access".into(), *g.choice() == Choice::None);
    for (id, name) in g.secrets() {
        add(id.clone(), format!("Use {name}"), *g.choice() == Choice::Existing(id.clone()));
    }
    add("paste".into(), "Paste a token".into(), *g.choice() == Choice::Paste);
    body = body.child(text("GitHub access".to_string()).font(font::CAPTION).color(p.text_secondary));
    if !matches!(g.progress(), Progress::Done(_)) && !busy {
        body = body.child(choices);
    }
    if *g.choice() == Choice::Paste {
        body = body.child(
            field("proposal-github-token", g.token(), "GitHub token", true, p)
                .secure()
                .on_edit(|s: &mut State| s.github.token_mut()),
        );
    }
    let named = match g.choice() {
        Choice::Existing(id) => g.secrets().iter().find(|(s, _)| s == id).map(|(_, n)| n.as_str()),
        _ => None,
    };
    body = body.child(
        text(grants(&proposal.repo, &crate::features::github::Reach::of(proposal), g.choice(), named))
            .font(font::CAPTION)
            .color(p.text_secondary)
            .wrap_anywhere(),
    );
    if let Some((saved, name)) = g.made().cloned().filter(|_| o.create_error().is_some()) {
        body = body.child(
            text(format!("Your token is saved as {name}. Try again uses it."))
                .font(font::CAPTION)
                .color(p.text_secondary)
                .wrap_anywhere(),
        );
        body = body.child(
            button(
                &format!("proposal-github-discard{}", crate::ui::bound::suffix(&[&saved, &name])),
                if g.discarding() { "Deleting…" } else { "Delete the saved secret" },
                false,
                p,
            )
            .on_press(move |s: &mut State| s.act_github(GithubAction::Discard { id: saved.clone() })),
        );
    }
    if let Some(error) = &o.create_error() {
        body = body.child(text(error.clone()).font(font::CALLOUT).color(p.accent).wrap_anywhere());
    }
    let label = if busy {
        "Creating…"
    } else if o.naming_blocked(&s.view()) {
        "Dismiss"
    } else if o.create_error().is_some() {
        "Try again"
    } else {
        "Create it"
    };
    let footer = row()
        .w_full()
        .gap(8.0)
        .child(el().grow(1.0))
        .child(
            button(&format!("proposal-not-now{}", crate::ui::bound::suffix(&[&shown])), "Not now", false, p)
                .on_press(|s: &mut State| s.dismiss_proposal_sheet()),
        )
        .child(
            button(&format!("proposal-create{}", crate::ui::bound::suffix(&[&shown])), label, true, p)
                .default_button()
                .on_press(move |s: &mut State| {
                    if !s.onboarding.creating() {
                        s.confirm_proposal_sheet(shown.clone());
                    }
                }),
        );
    let content = confirmation(
        &format!("Create {}?", proposal.name),
        &icons::ALERT,
        Some("Your Getting started agent proposed this manager. Discobox creates it as you."),
        // A long proposal scrolls rather than pushing the buttons off the sheet.
        body.max_h(380.0).scroll(ScrollSpec::default()),
        footer,
        p,
    );
    sheet("proposal-sheet", 520.0, content, p, |s: &mut State| s.dismiss_proposal_sheet())
}
