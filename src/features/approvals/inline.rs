//! *Allow once* and *Deny* on Home's card: the review's own answer, without showing the review.

use super::*;

/// A request being answered from Home's card (Allow once or Deny), until the server replies.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InlineAnswer {
    pub(crate) key: Key,
    pub(crate) deny: bool,
    /// What the request asked, for the result line.
    pub(in crate::features::approvals) title: String,
}

/// The result of an inline answer, shown in the card's place for a moment before it leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    pub(crate) title: String,
    /// *Allowed once* or *Denied*.
    pub(crate) result: String,
    /// Wall time at which the card goes.
    pub(crate) until: f64,
}

/// How long an answered card stays, in seconds.
pub const ANSWERED_FOR: f64 = 2.0;

impl Approvals {
    /// *Allow once* or *Deny* on Home's card, for a repository-scoped GitHub request: the review's
    /// own review and answer, with its defaults (the requested routes, an automatic duration and
    /// the one credential that fits), without showing the review. A request that needs a choice
    /// leaves a note on the card to use Review. `facts` is what the card said: its title, and
    /// the credential it named, when it named one.
    pub(super) fn answer_inline(&mut self, cx: &mut Cx, key: Key, deny: bool, facts: Option<RequestFacts>) {
        // A review being answered is left to finish; one only being looked at is set aside, as
        // *Later* would (the person has left the page it was on).
        if self.review.as_ref().is_some_and(|r| r.busy) || self.inline.is_some() {
            return;
        }
        let Some(item) = self.rows().find(|row| row.key == key && row.answerable_inline()).cloned() else {
            return;
        };
        let Some(RequestFacts { title, credential, .. }) = facts else { return };
        let Some(generation) = cx.host(&key.host).map(|h| h.generation()) else { return };
        self.inline_error = None;
        self.inline = Some(InlineAnswer { key: key.clone(), deny, title });
        self.review_id = self.review_id.wrapping_add(1);
        let mut review = Review::new(self.review_id, generation, item);
        review.shown = Some((review.item.as_shown(), credential));
        review.auto = !deny;
        self.review = Some(review);
        if deny {
            self.answer(cx, true);
        } else {
            self.reload(cx);
        }
        self.settle_inline(false);
    }

    /// The context of an *Allow once* has loaded (or failed): pick the credential and answer.
    pub(super) fn continue_inline(&mut self, cx: &mut Cx) {
        let Some(review) = self.review.as_mut().filter(|r| r.auto && !r.loading) else { return };
        review.auto = false;
        const CHANGED: &str = "The request changed. Open Review.";
        // The request has been read again: it must be what the card showed.
        if review.error.is_none()
            && (review.changed || review.shown.as_ref().is_some_and(|(request, _)| *request != review.item.as_shown()))
        {
            review.error = Some(CHANGED.into());
        }
        if review.error.is_none() {
            // The one secret that is GitHub's and reaches every host asked for, whether the
            // sheet's own default picked it or not.
            let item = review.item.clone();
            let only = {
                let mut fitting = review.secrets().filter(|s| item.secret_fits(s));
                match (fitting.next(), fitting.next()) {
                    (Some(only), None) => Some((
                        only["id"].as_str().map(str::to_owned),
                        only["name"].as_str().map(str::to_owned).unwrap_or_default(),
                    )),
                    _ => None,
                }
            };
            match only {
                Some((Some(id), name)) => {
                    // And that very one, by id and name: the card must have named it. A card that
                    // named no credential bound nothing it showed (sec:t57, cx2:t41).
                    let same = matches!(&review.shown, Some((_, Some((shown_id, shown_name)))) if *shown_id == id && *shown_name == name);
                    review.secret_id = id;
                    match &review.shown {
                        Some((_, Some(_))) if same => {}
                        Some((_, Some(_))) => review.error = Some(CHANGED.into()),
                        _ => {
                            review.secret_id.clear();
                            review.error = Some("The card named no credential. Open Review to choose.".into());
                        }
                    }
                }
                _ => {
                    review.secret_id.clear();
                    review.error = Some("No single GitHub credential fits this request. Open Review to choose.".into());
                }
            }
        }
        if review.error.is_some() {
            return;
        }
        // Allow once is use only: sharing is never granted from the card.
        review.use_approved = true;
        review.share_approved = false;
        self.answer(cx, false);
    }

    /// Ends the inline answer when its review has an outcome: the result for the card, or why not.
    pub(super) fn settle_inline(&mut self, answered: bool) {
        let Some(inline) = self.inline.clone() else { return };
        let Some(review) = self.review.as_ref().filter(|r| r.item.key == inline.key) else {
            self.inline = None;
            return;
        };
        if review.busy || review.loading || (review.auto && review.error.is_none()) {
            return;
        }
        if answered && review.resolved {
            let wall = crate::activity::now();
            self.answered = Some(Answered {
                title: inline.title,
                result: if inline.deny { "Denied" } else { "Allowed once" }.into(),
                until: wall + ANSWERED_FOR,
            });
        } else if let Some(message) = review.error.clone() {
            self.inline_error = Some((inline.key, message));
        } else {
            return;
        }
        self.review = None;
        self.inline = None;
    }
}
