use super::Live;
use crate::app::{BoxRef, State};
use crate::client::attach::{Event, Session, Status};

/// A server-shaped fixture that serves inventory and screens from Demo.
/// Inline jobs never poll its websocket worker.
pub(crate) struct TerminalFixture {
    demo: crate::client::DemoClient,
    api: crate::client::ApiClient,
    requests: std::sync::Mutex<Vec<crate::client::Request>>,
    attaches: std::sync::atomic::AtomicUsize,
}

impl TerminalFixture {
    pub(crate) fn new() -> Self {
        use crate::net::endpoint::Endpoint;

        Self {
            demo: crate::client::DemoClient::new(false),
            api: crate::client::ApiClient::new(Endpoint::Http("http://127.0.0.1:0".into()), Default::default()),
            requests: Default::default(),
            attaches: Default::default(),
        }
    }

    pub(crate) fn attach_attempts(&self) -> usize {
        self.attaches.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(crate) fn operations(&self, sandbox: &str) -> Vec<crate::client::Operation> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.sandbox_id.as_deref() == Some(sandbox))
            .map(|r| r.operation)
            .collect()
    }
}

impl crate::client::Client for TerminalFixture {
    fn perform(&self, request: &crate::client::Request) -> crate::client::Result<Vec<u8>> {
        self.requests.lock().unwrap().push(request.clone());
        self.demo.perform(request)
    }

    fn terminal_transport(&self) -> Option<&crate::net::transport::Transport> {
        self.attaches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.api.terminal_transport()
    }
}

mod perf_tests {
    use super::*;

    #[test]
    fn hidden_terminal_output_updates_the_grid_without_invalidating_the_view() {
        let mut state = State::new(vec![crate::hosts::demo()], Default::default());
        state.jobs.set_inline(true);
        state.connect_all();
        for _ in 0..4 {
            state.tick(0.0);
        }
        state.select(BoxRef::new("demo", "demo-ui"));
        for _ in 0..4 {
            state.tick(0.0);
        }
        let mut pane = state.terminals.workspace.take().unwrap();
        let (session, sender) = Session::event_fixture();
        pane.live = Some(Live { session: Some(session), _task: None, status: Status::Connected, previous: None });
        state.terminals.cache.push(pane);
        sender
            .try_send(Event::Output(bytes::Bytes::from_static(b"\r\nfrom cached pane")))
            .unwrap_or_else(|_| panic!("fixture receiver"));
        assert!(state.terminal_next_wake().is_some());
        assert!(!state.drain_terminal());
        assert!(state.terminals.cache[0].term.all_text().contains("from cached pane"));

        state.terminals.workspace = state.terminals.cache.pop();
        sender
            .try_send(Event::Output(bytes::Bytes::from_static(b"\r\nfrom visible pane")))
            .unwrap_or_else(|_| panic!("fixture receiver"));
        assert!(state.drain_terminal());
        assert!(state.terminal().unwrap().all_text().contains("from visible pane"));
    }
}
