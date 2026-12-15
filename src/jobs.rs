//! Work off the UI thread. A job runs on a worker and its answer lands as a message, which `poll`
//! drains on the UI thread; the waker makes sure an idle window wakes to take it.

use rune::Waker;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Which connection an answer belongs to: the computer, and the generation of its connection when
/// the job started. The dispatcher drops an answer whose connection has since been replaced, so a
/// feature never has to compare generations itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub host: String,
    pub generation: u64,
}

impl Scope {
    pub fn new(host: impl Into<String>, generation: u64) -> Scope {
        Scope { host: host.into(), generation }
    }
}

/// An answer with what it was asked for: the connection it belongs to and the attempt (the
/// feature's own counter) that started it.
#[derive(Debug)]
pub struct Scoped<T> {
    pub scope: Scope,
    pub attempt: u64,
    pub value: T,
}

/// A feature's own count of attempts: starting one makes the earlier ones stale. Whatever a
/// feature starts carries the number it was given, and `accept` is the one place an answer is
/// checked against it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attempts(u64);

impl Attempts {
    /// Starts an attempt: every earlier one is now stale.
    pub fn begin(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }

    /// Makes the running attempt stale without starting another (the person left).
    pub fn cancel(&mut self) {
        self.0 += 1;
    }

    pub fn current(&self) -> u64 {
        self.0
    }

    /// The answer's value, if its attempt is still the current one.
    pub fn accept<T>(&self, answer: Scoped<T>) -> Option<(Scope, T)> {
        (answer.attempt == self.0).then_some((answer.scope, answer.value))
    }
}

pub struct Jobs<M> {
    tx: Sender<M>,
    rx: Receiver<M>,
    /// Shared with running jobs, so one started before the window had a waker still wakes it.
    waker: Arc<Mutex<Option<Waker>>>,
    /// Run jobs inline: headless scenes and tests want their answers before the first frame.
    inline: bool,
    inline_queue: Vec<M>,
}

pub struct Task(tokio::task::JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl<M: Send + 'static> Jobs<M> {
    pub fn new() -> Jobs<M> {
        let (tx, rx) = channel();
        Jobs { tx, rx, waker: Arc::new(Mutex::new(None)), inline: false, inline_queue: Vec::new() }
    }

    /// Install the window's waker, and wake once for any answer that landed before it existed.
    pub fn set_waker(&mut self, waker: Waker) {
        waker();
        *self.waker.lock().unwrap() = Some(waker);
    }

    pub fn set_inline(&mut self, inline: bool) {
        self.inline = inline;
    }

    pub fn spawn(&mut self, work: impl FnOnce() -> M + Send + 'static) {
        if self.inline {
            self.inline_queue.push(work());
            return;
        }
        let publish = self.publisher();
        std::thread::spawn(move || publish(work()));
    }

    /// Runs `work` and delivers its answer as a `Scoped`, which the dispatcher drops once the
    /// connection in `scope` is replaced and the feature drops once `attempt` is stale.
    pub fn spawn_scoped<T: Send + 'static>(
        &mut self,
        scope: Scope,
        attempt: u64,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(Scoped<T>) -> M,
    ) {
        self.spawn(move || wrap(Scoped { scope, attempt, value: work() }));
    }

    pub fn publisher(&self) -> impl Fn(M) + Send + Sync + use<M> {
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        move |message| {
            if tx.send(message).is_ok()
                && let Some(w) = waker.lock().unwrap().as_ref()
            {
                w();
            }
        }
    }

    pub fn spawn_task(&self, work: impl Future<Output = ()> + Send + 'static) -> Option<Task> {
        (!self.inline).then(|| Task(crate::net::transport::runtime().spawn(work)))
    }

    pub fn spawn_cancellable(&mut self, work: impl Future<Output = M> + Send + 'static) -> Option<Task> {
        let runtime = crate::net::transport::runtime();
        if self.inline {
            self.inline_queue.push(runtime.block_on(work));
            None
        } else {
            let publish = self.publisher();
            Some(Task(runtime.spawn(async move { publish(work.await) })))
        }
    }

    /// A long-lived job owns its channels. It wakes the same window as one-shot jobs.
    pub fn stream_waker(&self) -> impl Fn() + Send + Sync + 'static {
        let waker = self.waker.clone();
        move || {
            if let Some(w) = waker.lock().unwrap().as_ref() {
                w();
            }
        }
    }

    /// Every answer that has landed, oldest first.
    pub fn drain(&mut self) -> Vec<M> {
        let mut out: Vec<M> = std::mem::take(&mut self.inline_queue);
        out.extend(self.rx.try_iter());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scoped_answer_carries_its_scope_and_only_the_current_attempt_is_accepted() {
        let mut jobs = Jobs::<Scoped<u32>>::new();
        jobs.set_inline(true);
        let mut attempts = Attempts::default();
        let first = attempts.begin();
        jobs.spawn_scoped(Scope::new("a", 3), first, || 1, |s| s);
        let second = attempts.begin();
        jobs.spawn_scoped(Scope::new("a", 3), second, || 2, |s| s);
        let mut answers = jobs.drain().into_iter();
        let (stale, current) = (answers.next().unwrap(), answers.next().unwrap());
        assert!(attempts.accept(stale).is_none(), "an earlier attempt's answer is stale");
        assert_eq!(attempts.accept(current), Some((Scope::new("a", 3), 2)));
        let third = attempts.begin();
        attempts.cancel();
        jobs.spawn_scoped(Scope::new("a", 3), third, || 3, |s| s);
        assert!(attempts.accept(jobs.drain().pop().unwrap()).is_none(), "leaving makes the running one stale");
    }
}
