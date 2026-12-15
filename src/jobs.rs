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
