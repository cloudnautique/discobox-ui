//! One way to keep a server resource fresh. A feature keeps one [`Poll`] per thing it reads (a
//! computer's requests, a manager's folders) and an [`Every`] that says how often, by how present
//! the window is. The feature still decides what it reads, what makes a read due sooner, and
//! whether Manual refresh or a pause switches it off; `Poll` holds the timing, the connection the
//! read belongs to, failures, and whether the server refused this sign-in.
//!
//! The four reads on it (usage, harness configurations and sign-ins, requests, manager folders)
//! keep their own cadences: this module only makes the parts they share one thing.

use crate::client::ClientError;

/// How long a read the server refused (401, 403: this sign-in may not read it) waits before
/// asking again. A refusal isn't lifted a few seconds later.
pub const REFUSED_SECONDS: f64 = 300.0;

/// The most failures in a row that are counted; the back-off stops growing there.
const MAX_FAILURES: u32 = 5;

/// How present the window is, which sets how often computers are read (§5.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    #[default]
    Focused,
    Visible,
    Hidden,
}

/// How often a resource is read at each presence. `None` is not on a schedule at that presence
/// (it is still read when the feature asks for it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Every {
    pub focused: Option<f64>,
    pub visible: Option<f64>,
    pub hidden: Option<f64>,
}

impl Every {
    /// The same interval whatever the window's presence.
    pub const fn always(seconds: f64) -> Every {
        Every { focused: Some(seconds), visible: Some(seconds), hidden: Some(seconds) }
    }

    /// The interval at `presence`, or none while `off` (Manual refresh, a pause).
    pub fn at(self, presence: Presence, off: bool) -> Option<f64> {
        if off {
            return None;
        }
        match presence {
            Presence::Focused => self.focused,
            Presence::Visible => self.visible,
            Presence::Hidden => self.hidden,
        }
    }
}

/// After `failures` failed reads in a row: 20 s, doubling.
pub fn backoff(failures: u32) -> f64 {
    20.0 * 2_f64.powi(failures.max(1) as i32 - 1)
}

/// One resource's reads: whether one is running, when the next is due, the connection they
/// belong to, and how the last ones went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poll {
    generation: u64,
    reading: bool,
    next: f64,
    read_at: Option<f64>,
    failures: u32,
    refused: bool,
}

impl Poll {
    /// Nothing read yet, for the connection `generation`, first due at `next`.
    pub fn new(generation: u64, next: f64) -> Poll {
        Poll { generation, next, ..Poll::default() }
    }

    /// The connection these reads belong to.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// An answer asked of `generation` is for these reads (not an earlier connection's).
    pub fn is_for(&self, generation: u64) -> bool {
        self.generation == generation
    }

    pub fn reading(&self) -> bool {
        self.reading
    }

    /// When the next read is due (`INFINITY`: not scheduled).
    pub fn next(&self) -> f64 {
        self.next
    }

    /// When the last answer landed.
    pub fn read_at(&self) -> Option<f64> {
        self.read_at
    }

    /// Failed reads in a row (at most 5).
    pub fn failures(&self) -> u32 {
        self.failures
    }

    /// The last answer was the server refusing this sign-in.
    pub fn refused(&self) -> bool {
        self.refused
    }

    /// A read should start: none is running and it is time.
    pub fn due(&self, now: f64) -> bool {
        !self.reading && self.next <= now
    }

    /// When to wake for the next read: none while one runs.
    pub fn wake(&self) -> Option<f64> {
        (!self.reading).then_some(self.next)
    }

    /// A read has started.
    pub fn start(&mut self) {
        self.reading = true;
    }

    /// The next read is due at `at`.
    pub fn schedule(&mut self, at: f64) {
        self.next = at;
    }

    /// The next read is due now.
    pub fn soon(&mut self) {
        self.next = 0.0;
    }

    /// Something happened that makes a failure worth retrying soon: start the back-off again.
    pub fn forgive(&mut self) {
        self.failures = 0;
    }

    /// The read's answer landed at `now`: it is no longer running, and its failures and refusal
    /// are counted. Scheduling the next is the caller's, usually with [`Poll::after`].
    pub fn finish<T>(&mut self, now: f64, result: &Result<T, ClientError>) {
        self.landed(now, result);
        self.judge(result);
    }

    /// The first half of [`Poll::finish`]: the read is over and its failure counted, but whether
    /// the server refused is left as it was (for an answer the feature then discards).
    pub fn landed<T>(&mut self, now: f64, result: &Result<T, ClientError>) {
        self.reading = false;
        self.read_at = Some(now);
        self.failures = if result.is_ok() { 0 } else { (self.failures + 1).min(MAX_FAILURES) };
    }

    /// The second half of [`Poll::finish`]: whether the answer was the server refusing this sign-in.
    pub fn judge<T>(&mut self, result: &Result<T, ClientError>) {
        self.refused = result.as_ref().err().is_some_and(ClientError::refused);
    }

    /// How long to wait after the last answer: `every`, or `refused` when the server refused.
    pub fn after(&self, every: f64, refused: f64) -> f64 {
        if self.refused { refused } else { every }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::ErrorKind;

    fn failed(status: Option<u16>, kind: ErrorKind) -> Result<(), ClientError> {
        let mut error = ClientError::new("no").kind(kind);
        error.http_status = status;
        Err(error)
    }

    #[test]
    fn a_read_is_due_once_its_time_comes_and_never_while_one_runs() {
        let mut poll = Poll::new(3, 10.0);
        assert!(!poll.due(9.0) && poll.due(10.0));
        assert_eq!(poll.wake(), Some(10.0));
        poll.start();
        assert!(!poll.due(100.0), "one read at a time");
        assert_eq!(poll.wake(), None);
        poll.finish(12.0, &Ok(()));
        poll.schedule(12.0 + poll.after(30.0, REFUSED_SECONDS));
        assert_eq!((poll.read_at(), poll.next()), (Some(12.0), 42.0));
        poll.soon();
        assert!(poll.due(13.0), "asked for now");
    }

    #[test]
    fn answers_carry_their_connection() {
        let poll = Poll::new(3, 0.0);
        assert!(poll.is_for(3) && !poll.is_for(2));
        assert_eq!(poll.generation(), 3);
    }

    #[test]
    fn a_refusal_waits_minutes_and_a_failure_is_counted() {
        let mut poll = Poll::new(1, 0.0);
        for status in [401, 403] {
            poll.start();
            poll.finish(0.0, &failed(Some(status), ErrorKind::Other));
            assert!(poll.refused(), "{status}");
            assert_eq!(poll.after(30.0, REFUSED_SECONDS), REFUSED_SECONDS);
        }
        poll.finish(0.0, &failed(None, ErrorKind::Unauthorized));
        assert!(poll.refused(), "a refused sign-in without a status");
        for status in [404, 500, 502] {
            poll.finish(0.0, &failed(Some(status), ErrorKind::Other));
            assert!(!poll.refused(), "{status}");
            assert_eq!(poll.after(30.0, REFUSED_SECONDS), 30.0);
        }
        assert_eq!(poll.failures(), 5, "counted up to five");
        poll.finish(0.0, &Ok(()));
        assert_eq!((poll.failures(), poll.refused()), (0, false));
    }

    #[test]
    fn intervals_follow_presence_and_switch_off() {
        let every = Every { focused: Some(20.0), visible: Some(60.0), hidden: None };
        assert_eq!(every.at(Presence::Focused, false), Some(20.0));
        assert_eq!(every.at(Presence::Visible, false), Some(60.0));
        assert_eq!(every.at(Presence::Hidden, false), None);
        assert_eq!(every.at(Presence::Focused, true), None, "Manual refresh or a pause");
        assert_eq!(Every::always(15.0).at(Presence::Hidden, false), Some(15.0));
    }

    #[test]
    fn back_off_doubles_from_twenty_seconds() {
        assert_eq!([1, 2, 3, 5].map(backoff), [20.0, 40.0, 80.0, 320.0]);
    }
}
