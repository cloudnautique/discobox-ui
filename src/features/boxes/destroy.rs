//! The one way a box is archived or purged. Nothing else in the app sends those two requests:
//! the raw requests are built here and only here, and each needs a `Confirmed`, a token that is
//! made either by the confirmation sheet (or the person's own direct request) inside this
//! feature, or by `Confirmed::automatic` for one of the few sanctioned automatic cases in `Reason`.
//! Every one is logged with how it was confirmed.

use super::Action;
use crate::app::BoxRef;
use crate::client::{Operation, Request, Result, SharedClient, decode};
use crate::model::Sandbox;
use std::time::{Duration, Instant};

/// The cases in which the app archives or purges a box without a person's confirmation, and no
/// others. Each is a box this desktop made for its own purpose and is finished with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A harness check's box, once the check is over.
    HarnessCheck,
    /// A sign-in box, once the sign-in was saved or given up.
    SignIn,
    /// The Getting started box, once the manager it led to exists.
    GettingStarted,
}

impl Reason {
    /// Every sanctioned automatic case.
    pub const ALL: [Reason; 3] = [Reason::HarnessCheck, Reason::SignIn, Reason::GettingStarted];

    fn words(self) -> &'static str {
        match self {
            Reason::HarnessCheck => "a harness check is over",
            Reason::SignIn => "a sign-in ended",
            Reason::GettingStarted => "the manager it led to exists",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum How {
    /// The person pressed the confirmation sheet's button.
    Sheet,
    /// The person asked for this one box directly (its menu), which keeps its data.
    Person,
    Automatic(Reason),
}

/// Proof that archiving or purging was confirmed, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed(How);

impl Confirmed {
    pub(super) fn sheet() -> Self {
        Confirmed(How::Sheet)
    }

    pub(super) fn person() -> Self {
        Confirmed(How::Person)
    }

    pub fn automatic(reason: Reason) -> Self {
        Confirmed(How::Automatic(reason))
    }

    fn describe(&self) -> String {
        match &self.0 {
            How::Sheet => "confirmed on the sheet".to_owned(),
            How::Person => "asked for by the person".to_owned(),
            How::Automatic(r) => format!("automatic: {}", r.words()),
        }
    }
}

/// Boxes to archive, with the reason they may be, for another feature to ask for. Only an
/// automatic one can be made outside this feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destruction {
    pub(super) targets: Vec<BoxRef>,
    pub(super) confirmed: Confirmed,
}

impl Destruction {
    /// Archive these boxes, for a sanctioned `reason`.
    pub fn automatic(targets: Vec<BoxRef>, reason: Reason) -> Self {
        Destruction { targets, confirmed: Confirmed::automatic(reason) }
    }
}

/// The request that archives or purges `target`, or for any other action the plain one.
pub(super) fn request(
    project: &str,
    target: &BoxRef,
    action: Action,
    confirmed: Option<&Confirmed>,
) -> Option<Request> {
    let destructive = matches!(action, Action::Archive | Action::Purge);
    if destructive {
        let confirmed = confirmed?;
        crate::diag::log(
            "destroy",
            format!("{} {} on {} ({})", action.id(), target.id, target.host, confirmed.describe()),
        );
    }
    Some(Request::new(Operation::BoxAction).project(project).sandbox(&target.id).action(action.id()))
}

const WAIT: Duration = if cfg!(test) { Duration::from_millis(40) } else { Duration::from_secs(90) };

fn pause() {
    std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 1000 }));
}

/// Archives, then purges, a box this desktop made, and waits for the server in between. An
/// archived box is the only kind the desktop purges, and the server archives for a moment before
/// the box is archived and refuses a purge in between (*Only archived boxes can be purged from
/// the desktop*), so the purge waits for that to end.
pub fn remove_blocking(client: &SharedClient, project: &str, box_id: &str, confirmed: &Confirmed) -> Result<()> {
    let target = BoxRef::new("", box_id);
    let action = |action: Action| {
        let request = request(project, &target, action, Some(confirmed)).expect("confirmed");
        client.perform(&request)
    };
    let read = || -> Result<Sandbox> {
        let body = client.perform(&Request::new(Operation::Sandbox).project(project).sandbox(box_id))?;
        decode::<Sandbox>(Operation::Sandbox, &body)
    };
    if !read()?.is_archived() {
        action(Action::Archive)?;
    }
    let start = Instant::now();
    loop {
        if read()?.can_purge() {
            break;
        }
        if start.elapsed() > WAIT {
            return Err(crate::client::ClientError::new("The box didn't finish archiving within 90 seconds."));
        }
        pause();
    }
    action(Action::Purge).map(drop)
}
