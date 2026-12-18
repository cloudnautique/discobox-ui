//! A transport that answers from an in-process fixture after a network's delay, and records every
//! call it is asked: which operation, for which box, when it started, how long it took and how
//! many were in flight. It measures what the app asks of a computer (`--demo --demo-boxes N`),
//! never reaching a server.

use super::{Client, Request, Result, files};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One call, as [`Timed`] saw it.
#[derive(Clone, Debug)]
pub struct Call {
    pub host: String,
    pub operation: String,
    pub sandbox: String,
    /// Since the log was made.
    pub start: Duration,
    pub took: Duration,
    /// Calls in flight on this log when it started, itself included.
    pub in_flight: usize,
}

/// What every [`Timed`] transport of one window records, in the order calls finished.
#[derive(Clone)]
pub struct CallLog {
    origin: Instant,
    calls: Arc<Mutex<Vec<Call>>>,
    in_flight: Arc<AtomicUsize>,
}

impl CallLog {
    pub fn new() -> CallLog {
        CallLog { origin: Instant::now(), calls: Arc::default(), in_flight: Arc::default() }
    }

    /// The window's log, started the first time it is asked for (at launch).
    pub fn global() -> CallLog {
        static LOG: std::sync::OnceLock<CallLog> = std::sync::OnceLock::new();
        LOG.get_or_init(CallLog::new).clone()
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn begin(&self) -> (Duration, usize) {
        (self.origin.elapsed(), self.in_flight.fetch_add(1, Ordering::SeqCst) + 1)
    }

    fn end(&self, host: &str, operation: String, sandbox: String, (start, in_flight): (Duration, usize)) {
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        let took = self.origin.elapsed() - start;
        let call = Call { host: host.to_owned(), operation, sandbox, start, took, in_flight };
        if std::env::var_os("DISCOBOX_CALL_LOG").is_some() {
            eprintln!(
                "call {:>8.1}ms {:>6.1}ms x{:<3} {:<8} {:<16} {}",
                start.as_secs_f64() * 1e3,
                took.as_secs_f64() * 1e3,
                in_flight,
                call.host,
                call.operation,
                call.sandbox
            );
        }
        self.calls.lock().unwrap().push(call);
    }
}

/// `inner`'s answers, each after `latency`, recorded in `log` under `host`. It is the demo when
/// `inner` is.
pub struct Timed {
    inner: Arc<dyn Client>,
    host: String,
    latency: Duration,
    log: CallLog,
}

impl Timed {
    pub fn new(inner: Arc<dyn Client>, host: &str, latency: Duration, log: CallLog) -> Timed {
        Timed { inner, host: host.to_owned(), latency, log }
    }
}

impl Client for Timed {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        let started = self.log.begin();
        std::thread::sleep(self.latency);
        let answer = self.inner.perform(request);
        let operation = format!("{:?}", request.operation);
        self.log.end(&self.host, operation, request.sandbox_id.clone().unwrap_or_default(), started);
        answer
    }

    fn files<'a>(
        &'a self,
        project: &'a str,
        sandbox: &'a str,
        path: &'a str,
        operation: files::FileOp,
        progress: files::Progress,
    ) -> files::FileFuture<'a> {
        Box::pin(async move {
            let started = self.log.begin();
            let name = match &operation {
                files::FileOp::List => "Files:List",
                files::FileOp::Stat => "Files:Stat",
                files::FileOp::Mkdir => "Files:Mkdir",
                files::FileOp::Download { .. } => "Files:Download",
                files::FileOp::ReadPrefix(_) => "Files:Read",
                files::FileOp::Upload { .. } => "Files:Upload",
            }
            .to_owned();
            tokio::time::sleep(self.latency).await;
            let answer = self.inner.files(project, sandbox, path, operation, progress).await;
            self.log.end(&self.host, name, format!("{sandbox} {path}"), started);
            answer
        })
    }

    fn is_demo(&self) -> bool {
        self.inner.is_demo()
    }
}

/// Says, under `DISCOBOX_CALL_LOG`, how long after launch `what` happened (the first frame, every
/// computer listed), on the same clock as the calls.
pub fn mark(what: &str) {
    if std::env::var_os("DISCOBOX_CALL_LOG").is_some() {
        eprintln!("mark {:>8.1}ms {what}", CallLog::global().origin.elapsed().as_secs_f64() * 1e3);
    }
}

/// Says, under `DISCOBOX_CALL_LOG`, that `what` took from `started` until now (a step of a
/// connection: the identity read, the dial).
pub fn took(what: &str, started: Instant) {
    if std::env::var_os("DISCOBOX_CALL_LOG").is_some() {
        let end = CallLog::global().origin.elapsed().as_secs_f64() * 1e3;
        eprintln!("step {end:>8.1}ms {:>7.1}ms {what}", started.elapsed().as_secs_f64() * 1e3);
    }
}

/// What holds a [`Gated`] computer's answers until the test opens it: a computer that never answers, as far as
/// the window can tell. A watchdog opens it after `limit`, so a window that waits on it fails
/// instead of hanging.
#[cfg(test)]
pub(crate) struct Gate {
    open: Mutex<bool>,
    opened: std::sync::Condvar,
    /// Calls that reached the gate while it was shut.
    held: AtomicUsize,
    /// Set when the watchdog, not the test, opened it.
    forced: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
impl Gate {
    pub(crate) fn new(limit: Duration) -> Arc<Gate> {
        let gate = Arc::new(Gate {
            open: Mutex::new(false),
            opened: std::sync::Condvar::new(),
            held: Default::default(),
            forced: Default::default(),
        });
        let watchdog = Arc::downgrade(&gate);
        std::thread::spawn(move || {
            std::thread::sleep(limit);
            if let Some(gate) = watchdog.upgrade()
                && !std::mem::replace(&mut *gate.open.lock().unwrap(), true)
            {
                gate.forced.store(true, Ordering::SeqCst);
                gate.opened.notify_all();
            }
        });
        gate
    }

    pub(crate) fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }

    /// Calls that reached the gate while it was shut.
    pub(crate) fn held(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }

    /// Whether the watchdog had to open it: something waited on the computer behind it.
    pub(crate) fn forced(&self) -> bool {
        self.forced.load(Ordering::SeqCst)
    }
}

/// `inner`, behind `gate`.
#[cfg(test)]
pub(crate) struct Gated(Arc<dyn Client>, Arc<Gate>);

#[cfg(test)]
impl Gated {
    pub(crate) fn new(inner: Arc<dyn Client>, gate: Arc<Gate>) -> Gated {
        Gated(inner, gate)
    }
}

#[cfg(test)]
impl Client for Gated {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        let mut open = self.1.open.lock().unwrap();
        if !*open {
            self.1.held.fetch_add(1, Ordering::SeqCst);
        }
        while !*open {
            open = self.1.opened.wait(open).unwrap();
        }
        drop(open);
        self.0.perform(request)
    }

    fn is_demo(&self) -> bool {
        self.0.is_demo()
    }
}
