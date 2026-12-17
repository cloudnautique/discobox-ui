//! Review in the pane (Act 6 SPEC §5): the request being reviewed, as the Needs you page's right
//! side draws it (`psycho/asks/review.tsx`). It keeps the retired approval sheet's model, checks
//! and words, from `features::approvals::Review`. The text fields and the consent text (whose end must be
//! read) stay Rust, placed by name (`slot`, `ui::review`); the pickers are Rust popups opened by
//! `AsksAction::Menu`.
//!
//! Every confirming button carries the key suffix it was drawn with (`Review::bound`), and its
//! press is refused unless that is still what the review would send (P1).

use super::boxes::Avatar;
use super::home::item_card;
use crate::app::{BoxRef, State};
use crate::features::approvals::{Item, Review, ReviewEdit, duration_label, string};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A label and what it says: *Environment variable*, *GH_TOKEN*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReviewFact {
    pub label: String,
    pub value: String,
}

/// A picker: what it shows now, and whether it can be pressed.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReviewMenu {
    pub title: String,
    pub disabled: bool,
}

/// *More options*, on a request scoped to routes.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReviewOptions {
    pub open: bool,
    /// *Allow use*, when the request asks for use.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_use: Option<bool>,
    /// *Allow sharing*, when the request asks to share.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_sharing: Option<bool>,
    pub delivery: ReviewMenu,
    pub existing: ReviewMenu,
    pub scope: ReviewMenu,
    /// *Effect on existing access*.
    pub effect: String,
    /// *Keep existing access and add requested use*, when replacing would clash with access
    /// another task delegated. Its key suffix.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_existing: Option<String>,
}

/// What the review asks of the person, by the request's kind.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(tag = "is", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReviewBody {
    /// Leadership, API access or a refresh: text to read to the end (the `review-consent` slot),
    /// and for a refresh the new token (`review-token`).
    Consent { refresh: bool },
    /// A certificate to trust.
    Trust {
        certificate: ReviewMenu,
        #[cfg_attr(test, ts(optional))]
        #[serde(skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
        checked: bool,
    },
    /// A credential.
    Credential {
        /// *Requested access* or *Requested permissions*.
        heading: String,
        access: String,
        secret: ReviewMenu,
        /// *GitHub accounts…*.
        github: bool,
        /// Only the requested policy is sent.
        policy: bool,
        /// *New credential…* is chosen: its name and token (`review-secret-name`, `review-token`)
        /// and *Create credential*, keyed by this suffix.
        #[cfg_attr(test, ts(optional))]
        #[serde(skip_serializing_if = "Option::is_none")]
        creating: Option<String>,
        #[cfg_attr(test, ts(optional))]
        #[serde(skip_serializing_if = "Option::is_none")]
        options: Option<std::boxed::Box<ReviewOptions>>,
    },
}

/// A confirming button: its words, and whether it can be pressed.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReviewButton {
    pub title: String,
    pub disabled: bool,
}

/// The request being reviewed.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReviewModel {
    pub host: String,
    pub kind: String,
    pub id: String,
    /// Who asks.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<Avatar>,
    /// *Reproduce #409 wants to push a branch*.
    pub title: String,
    /// What for, of what, when and for which manager: Home's words.
    pub detail: String,
    /// The request's own words: its justification.
    pub reason: String,
    /// Task, Environment variable, Destination, Reason.
    pub facts: Vec<ReviewFact>,
    pub loading: bool,
    pub busy: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A kind this app doesn't know: *Request needs a compatible client*, and only *Later*.
    pub supported: bool,
    pub body: ReviewBody,
    /// The duration picker; none for a consent.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<ReviewMenu>,
    /// *Custom…* is chosen: the seconds field (`review-seconds`).
    pub custom: bool,
    /// *Full request*, when it can be shown, and its text when open.
    pub full_request: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full: Option<String>,
    /// Why the button is off, when nothing has gone wrong: *Read to the end to enable approval.*
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// *Reload*, on a request scoped to routes or one that changed under its id: whether it is off.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload: Option<bool>,
    /// *Later* is off: an answer is on its way.
    pub later: bool,
    pub deny: ReviewButton,
    pub approve: ReviewButton,
    /// The confirming buttons' key suffix: the request, its context and what an answer would send.
    pub bound: String,
    /// What the text fields show (text, caret, focus), so typing renders again. The token's text
    /// is never hashed, only its length.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub fields: u64,
}

/// The review's text fields, for the model's hash.
fn fields(review: &Review) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for edit in [review.name(), review.duration_custom()] {
        (&edit.text, edit.anchor, edit.focus, edit.focused).hash(&mut h);
    }
    let token = review.token();
    (token.text.len(), token.anchor, token.focus, token.focused).hash(&mut h);
    h.finish()
}

/// A picker of the review, each a Rust popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ReviewPicker {
    Secret,
    Certificate,
    Duration,
    Delivery,
    Existing,
    Scope,
}

impl ReviewPicker {
    /// The button's key, which is also the popup's anchor.
    pub fn key(self) -> &'static str {
        match self {
            Self::Secret => "review-secret",
            Self::Certificate => "review-certificate",
            Self::Duration => "review-duration",
            Self::Delivery => "review-delivery",
            Self::Existing => "review-existing",
            Self::Scope => "review-scope",
        }
    }
}

/// A switch or disclosure of the review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub enum ReviewToggle {
    Full,
    Options,
    Use,
    Sharing,
    Checked,
}

/// The approve button is off: an answer or read is on its way, a credential is being made, or the
/// answer isn't complete.
pub(crate) fn approve_off(review: &Review) -> bool {
    review.busy() || review.loading() || review.creating() || review.changed() || review.payload().is_err()
}

/// What a press in the review asks for (inside `AsksAction`).
pub(crate) fn toggle(s: &mut State, which: ReviewToggle) {
    let Some(review) = s.approvals.review() else { return };
    if review.busy() {
        return;
    }
    s.approvals.edit(match which {
        ReviewToggle::Full => ReviewEdit::ToggleFull,
        ReviewToggle::Options => ReviewEdit::ToggleAdvanced,
        ReviewToggle::Use => ReviewEdit::ToggleUse,
        ReviewToggle::Sharing => ReviewEdit::ToggleShare,
        ReviewToggle::Checked => ReviewEdit::ToggleChecked,
    });
}

/// The choices of a picker: id and words.
pub(crate) fn choices(review: &Review, picker: ReviewPicker) -> Vec<(String, String)> {
    let item = review.item();
    let pairs = |list: &[(&str, &str)]| list.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    match picker {
        ReviewPicker::Secret => {
            let mut secrets: Vec<(String, String)> = review
                .secrets()
                .filter_map(|secret| {
                    Some((secret["id"].as_str()?.to_string(), string(secret, "name", "Credential").to_string()))
                })
                .collect();
            if !item.scoped() {
                secrets.insert(0, (String::new(), "Use the server-configured credential".into()));
                secrets.push(("+".into(), "+ New credential…".into()));
            }
            secrets
        }
        ReviewPicker::Certificate => review
            .certificates()
            .iter()
            .enumerate()
            .map(|(i, cert)| (i.to_string(), string(cert, "subject", "Certificate").to_string()))
            .collect(),
        ReviewPicker::Duration => durations(review),
        ReviewPicker::Delivery => {
            if review.selected_secret().is_some_and(|secret| secret["allowRaw"] == true) {
                pairs(&[("sentinel", "Protected placeholder"), ("env", "Raw env"), ("file", "Raw file")])
            } else {
                pairs(&[("sentinel", "Protected placeholder")])
            }
        }
        ReviewPicker::Existing => pairs(&[("replace", "Replace"), ("add", "Add beside")]),
        ReviewPicker::Scope => {
            pairs(&[("routes", "Requested routes"), ("hosts", "Requested hosts"), ("anywhere", "Anywhere")])
        }
    }
}

/// What picking `id` changes.
pub(crate) fn pick(picker: ReviewPicker, id: String) -> ReviewEdit {
    match picker {
        ReviewPicker::Secret => ReviewEdit::PickSecret(id),
        ReviewPicker::Certificate => ReviewEdit::PickCertificate(id),
        ReviewPicker::Duration => ReviewEdit::Duration(id),
        ReviewPicker::Delivery => ReviewEdit::Delivery(id),
        ReviewPicker::Existing => ReviewEdit::Mode(id),
        ReviewPicker::Scope => ReviewEdit::Scope(id),
    }
}

/// Whether a picker can be pressed now.
pub(crate) fn picker_disabled(review: &Review, picker: ReviewPicker) -> bool {
    match picker {
        ReviewPicker::Secret => review.busy() || review.loading(),
        _ => review.busy(),
    }
}

/// *Automatic* (not for trust), 15 min to 24 h, *Custom…* and *No expiry* (not for trust). A trust
/// request's own duration leads when it is none of these.
fn durations(review: &Review) -> Vec<(String, String)> {
    let trust = review.item().kind() == "trust";
    let mut options: Vec<(String, String)> = [
        ("900", "15 min"),
        ("1800", "30 min"),
        ("3600", "1 h"),
        ("28800", "8 h"),
        ("86400", "24 h"),
        ("custom", "Custom…"),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect();
    if !trust {
        options.insert(0, ("automatic".into(), "Automatic".into()));
        options.push(("0".into(), "No expiry".into()));
    }
    if trust
        && !options.iter().any(|(value, _)| value == review.duration())
        && let Ok(seconds) = review.duration().parse()
    {
        options.insert(0, (review.duration().clone(), duration_label(seconds)));
    }
    options
}

/// What a picker shows: the chosen choice's words.
fn shown(review: &Review, picker: ReviewPicker, value: &str) -> ReviewMenu {
    let title =
        choices(review, picker).into_iter().find(|(k, _)| k == value).map_or_else(|| value.to_owned(), |(_, v)| v);
    ReviewMenu { title, disabled: picker_disabled(review, picker) }
}

fn justification(item: &Item) -> String {
    string(&item.data, "justification", string(&item.data, "message", "Review the requested access.")).into()
}

fn requested_access(item: &Item) -> String {
    let mut lines = Vec::new();
    for name in ["use", "delegate", "hosts", "policy"] {
        if !item.data[name].is_null() {
            lines.push(format!("{name}: {}", serde_json::to_string(&item.data[name]).unwrap_or_default()));
        }
    }
    lines.join("\n")
}

pub(crate) fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn credential(review: &Review) -> ReviewBody {
    let item = review.item();
    let selected = if review.creating() {
        "+ New credential…"
    } else {
        review.selected_secret().map(|s| string(s, "name", "Credential")).unwrap_or(if !review.secret_id().is_empty() {
            "Selected credential unavailable"
        } else if item.scoped() {
            "Choose a credential"
        } else {
            "Use the server-configured credential"
        })
    };
    // GitHub logins and tokens are kept in Settings ▸ Credentials; a request for GitHub links there.
    let github = item.data["wellKnownId"] == "github"
        || item.data["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().contains("github"));
    let options = item.scoped().then(|| -> std::boxed::Box<ReviewOptions> {
        let effect = if review.mode() == "add" {
            "This grant is added beside the existing grant."
        } else {
            "This grant replaces existing access for the same credential and variable."
        };
        let clash =
            review.mode() == "replace" && review.payload().err().is_some_and(|e| e.message.contains("delegated"));
        ReviewOptions {
            open: review.advanced(),
            allow_use: (!item.data["use"].is_null()).then_some(review.use_approved()),
            allow_sharing: (!item.data["delegate"].is_null()).then_some(review.share_approved()),
            delivery: shown(review, ReviewPicker::Delivery, review.delivery()),
            existing: shown(review, ReviewPicker::Existing, review.mode()),
            scope: shown(review, ReviewPicker::Scope, review.scope()),
            effect: effect.into(),
            keep_existing: clash.then(|| review.bound()),
        }
        .into()
    });
    ReviewBody::Credential {
        heading: if item.scoped() { "Requested access" } else { "Requested permissions" }.into(),
        access: requested_access(item),
        secret: ReviewMenu { title: selected.into(), disabled: picker_disabled(review, ReviewPicker::Secret) },
        github,
        policy: !item.scoped() && !item.data["policy"].is_null(),
        creating: review.creating().then(|| review.secret_bound()),
        options,
    }
}

fn trust(review: &Review) -> ReviewBody {
    let cert = review.certificates().get(review.certificate());
    let title =
        cert.map_or_else(|| "Choose a certificate".to_owned(), |c| string(c, "subject", "Certificate").to_owned());
    let fingerprint = cert.map(|c| string(c, if c["isCA"] == true { "sha256" } else { "spkiSha256" }, "").to_owned());
    ReviewBody::Trust {
        certificate: ReviewMenu { title, disabled: picker_disabled(review, ReviewPicker::Certificate) },
        fingerprint,
        checked: review.checked(),
    }
}

/// The review's model, for the request it is about.
pub fn model(s: &State, review: &Review) -> ReviewModel {
    let item = review.item();
    let key = &item.key;
    let card = item_card(s, item, &format!("review-{}-{}-{}", key.host, key.kind, key.id), crate::activity::now());
    let mut facts = Vec::new();
    for (field, label) in
        [("sandboxId", "Task"), ("envName", "Environment variable"), ("host", "Destination"), ("reason", "Reason")]
    {
        if let Some(value) = item.data[field].as_str().filter(|value| !value.is_empty()) {
            // A box is named the way the sidebar names it, without the status its title may
            // carry; its id is only the fallback.
            let value = if field == "sandboxId" {
                let title = s.box_title(&BoxRef::new(&key.host, value));
                crate::features::boxes::names::shown(&title).name
            } else {
                value.to_owned()
            };
            facts.push(ReviewFact { label: label.into(), value });
        }
    }
    let body = if item.consent() {
        ReviewBody::Consent { refresh: item.refresh() }
    } else if item.kind() == "trust" {
        trust(review)
    } else {
        credential(review)
    };
    let payload_error = review.payload().err().map(|e| e.message);
    let blocked = approve_off(review);
    ReviewModel {
        host: key.host.clone(),
        kind: key.kind.clone(),
        id: key.id.clone(),
        avatar: card.avatar.clone(),
        title: card.title.clone(),
        detail: card.detail.clone(),
        reason: justification(item),
        facts,
        loading: review.loading(),
        busy: review.busy(),
        error: review.error().clone(),
        supported: item.supported(),
        body,
        duration: (!item.consent()).then(|| shown(review, ReviewPicker::Duration, review.duration())),
        custom: !item.consent() && review.duration() == "custom",
        full_request: !item.consent(),
        full: (!item.consent() && review.full()).then(|| pretty(&item.data)),
        note: payload_error.filter(|_| review.error().is_none() && !review.loading()),
        reload: (item.scoped() || review.changed()).then_some(review.loading() || review.busy()),
        later: review.busy(),
        deny: ReviewButton {
            title: if item.refresh() { "Dismiss request" } else { "Deny" }.into(),
            disabled: review.busy() || review.loading(),
        },
        approve: ReviewButton { title: review.approve_label().into(), disabled: blocked },
        bound: review.bound(),
        fields: fields(review),
    }
}
