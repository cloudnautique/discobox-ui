//! Work off the UI thread. A job runs on a worker and its answer lands as a message, which `poll`
//! drains on the UI thread; the waker makes sure an idle window wakes to take it.

use rune::Waker;
use std::sync::mpsc::{Receiver, Sender, channel};

pub struct Jobs<M> {
    tx: Sender<M>,
    rx: Receiver<M>,
    waker: Option<Waker>,
    /// Run jobs inline: headless scenes and tests want their answers before the first frame.
    inline: bool,
    inline_queue: Vec<M>,
}

impl<M: Send + 'static> Jobs<M> {
    pub fn new() -> Jobs<M> {
        let (tx, rx) = channel();
        Jobs { tx, rx, waker: None, inline: false, inline_queue: Vec::new() }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    pub fn set_inline(&mut self, inline: bool) {
        self.inline = inline;
    }

    pub fn spawn(&mut self, work: impl FnOnce() -> M + Send + 'static) {
        if self.inline {
            self.inline_queue.push(work());
            return;
        }
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            if let Some(w) = waker {
                w();
            }
        });
    }

    /// Every answer that has landed, oldest first.
    pub fn drain(&mut self) -> Vec<M> {
        let mut out: Vec<M> = std::mem::take(&mut self.inline_queue);
        out.extend(self.rx.try_iter());
        out
    }
}
