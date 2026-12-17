//! The one way a box is archived or purged. Nothing else in the app sends those two requests:
//! the raw requests are built here and only here, and each needs a `Confirmed`, a token that is
//! made either by the confirmation sheet inside this feature, or by `authorise` for one of the few
//! sanctioned automatic cases in `Reason`, which asks the ledger first.
//! Every one is logged with how it was confirmed.

use super::Action;
use crate::api;
use crate::app::BoxRef;
use crate::client::{Request, Result, SharedClient};
use crate::cx::Cx;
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
    /// One of the sanctioned cases, for this box, which the ledger holds.
    Automatic(Reason, String),
}

/// Proof that archiving or purging was confirmed, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed(How);

impl Confirmed {
    pub(super) fn sheet() -> Self {
        Confirmed(How::Sheet)
    }

    /// For this box and no other. Only `authorise` makes one, after asking the ledger.
    pub(super) fn automatic(reason: Reason, id: &str) -> Self {
        Confirmed(How::Automatic(reason, id.to_owned()))
    }

    fn describe(&self) -> String {
        match &self.0 {
            How::Sheet => "confirmed on the sheet".to_owned(),
            How::Automatic(r, _) => format!("automatic: {}", r.words()),
        }
    }

    fn covers(&self, id: &str) -> bool {
        match &self.0 {
            How::Sheet => true,
            How::Automatic(_, only) => only == id,
        }
    }
}

impl Reason {
    /// What the ledger must hold about a box for this reason to apply to it: a tag value never
    /// puts a box in the ledger, so only a box this desktop recorded making can be removed unasked.
    fn purpose(self) -> crate::ledger::Purpose {
        use crate::ledger::Purpose;
        match self {
            Reason::HarnessCheck => Purpose::Check,
            Reason::SignIn => Purpose::Signin,
            Reason::GettingStarted => Purpose::Onboarding,
        }
    }
}

/// Permission to remove one box without asking: the ledger holds that this desktop made it, for
/// the purpose `reason` stands for. Nothing else makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authorised {
    confirmed: Confirmed,
    id: String,
}

impl Authorised {
    pub(super) fn into_confirmed(self) -> Confirmed {
        self.confirmed
    }
}

/// Asks the ledger (as this call will leave it) whether `reason` applies to box `id` on `host`.
pub(crate) fn authorise(cx: &Cx, host: &str, id: &str, reason: Reason) -> Option<Authorised> {
    let address = cx.host(host).map(|h| h.server_key())?;
    if cx.recorded(&address, id, reason.purpose()) {
        return Some(Authorised { confirmed: Confirmed::automatic(reason, id), id: id.to_owned() });
    }
    crate::diag::log("destroy", format!("refused {id} on {host}: not in the ledger for {}", reason.words()));
    None
}

/// Boxes to archive, for another feature to ask for with one of the sanctioned `Reason`s. Whether
/// each applies is decided here, from the ledger, when the request is carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destruction {
    pub(super) targets: Vec<BoxRef>,
    pub(super) reason: Reason,
}

impl Destruction {
    /// Archive these boxes, for a sanctioned `reason`.
    pub(crate) fn automatic(targets: Vec<BoxRef>, reason: Reason) -> Self {
        Destruction { targets, reason }
    }
}

/// The request that archives or purges `target`, or for any other action the plain one.
pub(super) fn request(
    project: &str,
    target: &BoxRef,
    action: Action,
    confirmed: Option<&Confirmed>,
) -> Option<Request> {
    let kind = match action {
        Action::Archive => Some(api::destroy::Kind::Archive),
        Action::Purge => Some(api::destroy::Kind::Purge),
        _ => None,
    };
    let Some(kind) = kind else {
        return api::destroy::other(project, &target.id, action.id());
    };
    let confirmed = confirmed.filter(|c| c.covers(&target.id))?;
    crate::diag::log("destroy", format!("{} {} on {} ({})", action.id(), target.id, target.host, confirmed.describe()));
    Some(api::destroy::request(project, &target.id, kind))
}

/// How long a removal waits for archiving to finish. Tests poll the demo, which archives after a
/// couple of reads, so this only has to outlast a slow runner: 40 ms didn't on macOS CI, and the
/// removal failed with the sign-in left open.
const WAIT: Duration = if cfg!(test) { Duration::from_secs(10) } else { Duration::from_secs(90) };

fn pause() {
    std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 1000 }));
}

/// Archives, then purges, a box this desktop made, and waits for the server in between. An
/// archived box is the only kind the desktop purges, and the server archives for a moment before
/// the box is archived and refuses a purge in between (*Only archived boxes can be purged from
/// the desktop*), so the purge waits for that to end.
pub(crate) fn remove_blocking(client: &SharedClient, project: &str, removal: &Authorised) -> Result<()> {
    let (box_id, confirmed) = (removal.id.as_str(), &removal.confirmed);
    let target = BoxRef::new("", box_id);
    let action = |action: Action| {
        let request = request(project, &target, action, Some(confirmed)).expect("confirmed");
        crate::api::destroy::send(client, &request)
    };
    let read = || -> Result<Sandbox> { Ok(crate::api::Api::new(client.clone(), project).sandbox(box_id)?) };
    if !read()?.is_archived() {
        action(Action::Archive)?;
    }
    let start = Instant::now();
    loop {
        if read()?.can_purge() {
            break;
        }
        if start.elapsed() > WAIT {
            return Err(crate::client::ClientError::new("The task didn't finish archiving within 90 seconds."));
        }
        pause();
    }
    action(Action::Purge).map(drop)
}
