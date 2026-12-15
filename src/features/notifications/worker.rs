//! The thread that owns the native notification handles: it posts and withdraws in order, and
//! reports a refusal back as a failure to retry.

use super::Reply;
use super::notices::{Changes, Key};
use crate::app::Msg;
use crate::cx::Cx;
use crate::features::hosts::Host;
use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};

struct Delivery {
    host: String,
    generation: u64,
    changes: Changes,
}

#[cfg(target_os = "macos")]
fn identifier(host: &str, key: &Key) -> String {
    match key {
        Key::Approval { kind, id } => format!("discobox:{host}:approval:{kind}:{id}"),
        Key::Box(id) => format!("discobox:{host}:box:{id}"),
    }
}

/// A single worker owns native handles and applies posts and withdrawals in order.
pub struct NativeWorker(Sender<Delivery>);

impl NativeWorker {
    #[cfg(target_os = "macos")]
    fn new(publish: impl Fn(Msg) + Send + 'static) -> Self {
        let publish = std::sync::Arc::new(std::sync::Mutex::new(publish));
        let (sender, receiver) = channel::<Delivery>();
        std::thread::spawn(move || {
            let mut visible: HashMap<(String, Key), String> = HashMap::new();
            for Delivery { host, generation, changes } in receiver {
                for key in changes.withdraw {
                    if let Some(id) = visible.remove(&(host.clone(), key)) {
                        super::macos::withdraw(&id);
                    }
                }
                for (key, notice) in changes.post {
                    let id = identifier(&host, &key);
                    visible.insert((host.clone(), key.clone()), id.clone());
                    let (publish, host, title) = (publish.clone(), host.clone(), notice.title.clone());
                    // The answer arrives on a system queue; a refusal comes back as a failure to retry.
                    super::macos::post(&id, &notice.title, &notice.body, move |result| {
                        if let Err(error) = result {
                            eprintln!("Couldn’t deliver a Discobox notification: {error}");
                            let reply = Reply { host, generation, failures: vec![(key, title)] };
                            if let Ok(publish) = publish.lock() {
                                publish(Msg::Notifications(Box::new(reply)));
                            }
                        }
                    });
                }
            }
            for id in visible.into_values() {
                super::macos::withdraw(&id);
            }
        });
        Self(sender)
    }

    #[cfg(not(target_os = "macos"))]
    fn new(publish: impl Fn(Msg) + Send + 'static) -> Self {
        let (sender, receiver) = channel::<Delivery>();
        std::thread::spawn(move || {
            let mut visible: HashMap<(String, Key), Box<dyn FnOnce()>> = HashMap::new();
            for Delivery { host, generation, changes } in receiver {
                for key in changes.withdraw {
                    if let Some(dismiss) = visible.remove(&(host.clone(), key)) {
                        dismiss();
                    }
                }
                let mut failures = Vec::new();
                for (key, notice) in changes.post {
                    match notice.show() {
                        Ok(dismiss) => {
                            if let Some(old) = visible.insert((host.clone(), key), dismiss) {
                                old();
                            }
                        }
                        Err(error) => {
                            eprintln!("Couldn’t deliver a Discobox notification: {error}");
                            failures.push((key, notice.title));
                        }
                    }
                }
                if !failures.is_empty() {
                    publish(Msg::Notifications(Box::new(Reply { host, generation, failures })));
                }
            }
            for dismiss in visible.into_values() {
                dismiss();
            }
        });
        Self(sender)
    }
}

pub(super) fn queue(worker: &mut Option<NativeWorker>, cx: &Cx, host: &Host, changes: Changes) {
    if cfg!(test) || (changes.post.is_empty() && changes.withdraw.is_empty()) {
        return;
    }
    let worker = worker.get_or_insert_with(|| NativeWorker::new(cx.publisher()));
    let _ = worker.0.send(Delivery { host: host.id().to_owned(), generation: host.generation(), changes });
}
