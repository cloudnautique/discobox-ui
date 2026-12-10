use super::wire::{self, Frame, Resume};
use super::{ConnectError, Target};
use crate::client::{Client, ErrorKind};
use crate::net::transport::WebSocket;
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep, sleep_until, timeout};
use tokio_tungstenite::tungstenite::Message;

const OUTPUT_CHUNK: usize = 64 << 10;
const INPUT_CHUNK: usize = 32 << 10;
const OP_TIMEOUT: Duration = Duration::from_secs(15);
/// How long the first attach waits for the pane to report its size. A pane that is never laid out
/// (or laid out before its session existed) would otherwise leave the terminal on "Connecting…"
/// for good; after this it attaches at 80×24 and takes the real size when it arrives.
const UNMEASURED_WAIT: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(3) };
const DEFAULT_SIZE: (u16, u16) = (80, 24);
const PING_INTERVAL: Duration = Duration::from_secs(15);
const PONG_TIMEOUT: Duration = Duration::from_secs(5);
const OUTPUT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Connected,
    Reconnecting(String),
    Disconnected(String),
    Ended(String),
    Stalled,
}

pub enum Event {
    Status(Status),
    Output(Bytes),
}

#[derive(Clone, Copy)]
struct Controls {
    size: Option<(u16, u16)>,
    visible: bool,
    reconnect: u64,
}

pub struct Session {
    pub events: mpsc::Receiver<Event>,
    input: Input,
    controls: watch::Sender<Controls>,
}

impl Session {
    /// Create channels on the UI thread, then run the returned worker through Jobs.
    pub fn new(
        client: Arc<dyn Client>,
        target: Target,
        size: Option<(u16, u16)>,
        visible: bool,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        Self::with_retry_delay(client, target, size, visible, wake, retry_delay)
    }

    pub(super) fn with_retry_delay(
        client: Arc<dyn Client>,
        target: Target,
        size: Option<(u16, u16)>,
        visible: bool,
        wake: impl Fn() + Send + Sync + 'static,
        retry_delay: fn(usize, bool) -> Duration,
    ) -> (Self, impl Future<Output = ()> + Send + 'static) {
        let (events_tx, events) = mpsc::channel(512);
        let (input, input_rx) = mpsc::channel(256);
        let (controls, controls_rx) = watch::channel(Controls { size, visible, reconnect: 0 });
        let session = Self { events, input: Input(input), controls };
        let worker = run(client, target, input_rx, controls_rx, Delivery { events: events_tx, wake }, retry_delay);
        (session, worker)
    }

    #[cfg(test)]
    pub(crate) fn event_fixture() -> (Self, mpsc::Sender<Event>) {
        let (sender, events) = mpsc::channel(16);
        let (input, _) = Input::channel_for_test();
        let (controls, _) = watch::channel(Controls { size: None, visible: false, reconnect: 0 });
        (Self { events, input, controls }, sender)
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        self.controls.send_if_modified(|current| {
            let changed = current.size != Some((cols, rows));
            current.size = Some((cols, rows));
            changed
        });
    }

    pub fn visible(&self, visible: bool) {
        self.controls.send_if_modified(|current| {
            let changed = current.visible != visible;
            current.visible = visible;
            changed
        });
    }

    pub fn reconnect(&self) {
        self.controls.send_modify(|current| current.reconnect += 1);
    }

    pub fn input(&self) -> Input {
        self.input.clone()
    }
}

#[derive(Clone)]
pub struct Input(mpsc::Sender<Bytes>);

impl Input {
    #[cfg(test)]
    pub(crate) fn channel_for_test() -> (Self, mpsc::Receiver<Bytes>) {
        let (sender, receiver) = mpsc::channel(16);
        (Self(sender), receiver)
    }

    /// Enqueue all chunks of a keystroke or paste, or decline the whole input.
    pub fn send(&self, data: &[u8]) -> bool {
        let count = data.len().div_ceil(INPUT_CHUNK);
        if count > self.0.max_capacity() {
            return false;
        }
        let Ok(permits) = self.0.try_reserve_many(count) else { return false };
        for (chunk, permit) in data.chunks(INPUT_CHUNK).zip(permits) {
            permit.send(Bytes::copy_from_slice(chunk));
        }
        true
    }
}

struct Delivery<F> {
    events: mpsc::Sender<Event>,
    wake: F,
}

impl<F: Fn()> Delivery<F> {
    async fn status(&self, status: Status) -> Result<(), Failure> {
        self.events.send(Event::Status(status)).await.map_err(|_| Failure::Closed)?;
        (self.wake)();
        Ok(())
    }

    async fn output(&self, bytes: Bytes) -> Result<(), Failure> {
        // A large wire frame should count against the queue by bytes, even if it arrived as one message.
        for chunk in bytes.chunks(OUTPUT_CHUNK) {
            let chunk = Bytes::copy_from_slice(chunk);
            self.events.send_timeout(Event::Output(chunk), OUTPUT_TIMEOUT).await.map_err(|error| match error {
                mpsc::error::SendTimeoutError::Timeout(_) => Failure::Stalled,
                mpsc::error::SendTimeoutError::Closed(_) => Failure::Closed,
            })?;
            (self.wake)();
        }
        Ok(())
    }
}

enum Failure {
    Closed,
    Retry(String),
    Rejected(String),
    Ended(String),
    Stalled,
}

impl From<&'static str> for Failure {
    fn from(message: &'static str) -> Self {
        Self::Rejected(message.into())
    }
}

impl From<ConnectError> for Failure {
    fn from(error: ConnectError) -> Self {
        match error {
            ConnectError::Ended(message) => Self::Ended(message.into()),
            ConnectError::Failed(error) if error.kind == ErrorKind::Transport => Self::Retry(error.message),
            ConnectError::Failed(error) => Self::Rejected(error.message),
        }
    }
}

struct Pipe {
    socket: WebSocket,
    decoder: wire::Decoder,
}

enum Incoming {
    Frame(Frame),
    Pong(Bytes),
}

impl Pipe {
    fn new(socket: WebSocket) -> Self {
        Self { socket, decoder: wire::Decoder::default() }
    }

    async fn send(&mut self, message: Message) -> Result<(), Failure> {
        timeout(OP_TIMEOUT, self.socket.send(message))
            .await
            .map_err(|_| Failure::Retry("The terminal server stopped reading".into()))?
            .map_err(|e| Failure::Retry(e.to_string()))
    }

    async fn binary(&mut self, bytes: Bytes) -> Result<(), Failure> {
        self.send(Message::Binary(bytes)).await
    }

    async fn message(&mut self) -> Result<Incoming, Failure> {
        loop {
            if let Some(frame) = self.decoder.next()? {
                return Ok(Incoming::Frame(frame));
            }
            match self.socket.next().await {
                Some(Ok(Message::Binary(bytes))) => self.decoder.append(&bytes),
                Some(Ok(Message::Pong(bytes))) => return Ok(Incoming::Pong(bytes)),
                Some(Ok(Message::Ping(_))) => {
                    // Tungstenite queues the response automatically.
                    timeout(OP_TIMEOUT, self.socket.flush())
                        .await
                        .map_err(|_| Failure::Retry("The terminal server stopped reading".into()))?
                        .map_err(|e| Failure::Retry(e.to_string()))?;
                }
                Some(Ok(Message::Close(_))) | None => {
                    return Err(Failure::Retry("The terminal connection closed".into()));
                }
                Some(Err(error)) => return Err(Failure::Retry(error.to_string())),
                Some(Ok(_)) => {
                    return Err(Failure::Rejected("The terminal websocket sent a non-binary message".into()));
                }
            }
        }
    }

    async fn frame(&mut self) -> Result<Frame, Failure> {
        loop {
            if let Incoming::Frame(frame) = self.message().await? {
                return Ok(frame);
            }
        }
    }

    async fn resize(&mut self, (cols, rows): (u16, u16)) -> Result<(), Failure> {
        let json = format!(r#"{{"cols":{cols},"rows":{rows}}}"#);
        self.binary(wire::encode(wire::RESIZE, json.as_bytes())).await
    }

    async fn handshake<F: Fn()>(
        &mut self,
        session: &mut Resume,
        controls: &mut watch::Receiver<Controls>,
        delivery: &Delivery<F>,
    ) -> Result<(u16, u16), Failure> {
        self.binary(session.hello()).await?;
        let frame = self.frame().await?;
        if frame.kind != wire::SESSION_OK {
            return Err(if frame.kind == wire::ERROR {
                Failure::Rejected(frame_text(&frame.payload))
            } else {
                Failure::Rejected("The terminal server did not accept the resume session".into())
            });
        }
        session.session_ok(&frame.payload)?;
        while let Some((position, bytes)) = session.pending() {
            self.binary(bytes).await?;
            while session.position() < position {
                let frame = self.frame().await?;
                deliver_frame(frame, session, delivery).await?;
            }
        }
        let size = controls.borrow_and_update().size.unwrap_or(DEFAULT_SIZE);
        self.resize(size).await?;
        self.binary(wire::encode(wire::READY, &[])).await?;
        Ok(size)
    }

    async fn stream<F: Fn()>(
        &mut self,
        session: &mut Resume,
        input: &mut mpsc::Receiver<Bytes>,
        controls: &mut watch::Receiver<Controls>,
        delivery: &Delivery<F>,
        mut size: (u16, u16),
    ) -> Result<(), Failure> {
        let mut ping_at = Instant::now() + PING_INTERVAL;
        let mut pong_by = ping_at + PONG_TIMEOUT;
        let mut ping_number: u64 = 0;
        let mut awaiting_pong = false;
        loop {
            tokio::select! {
                incoming = self.message() => match incoming? {
                    Incoming::Frame(frame) => deliver_frame(frame, session, delivery).await?,
                    Incoming::Pong(data) if data.as_ref() == ping_number.to_be_bytes() => awaiting_pong = false,
                    Incoming::Pong(_) => {}
                },
                data = input.recv(), if session.can_accept() => {
                    let Some(data) = data else { return Err(Failure::Closed) };
                    self.binary(session.accept(&data)).await?;
                }
                changed = controls.changed() => {
                    changed.map_err(|_| Failure::Closed)?;
                    let current = controls.borrow_and_update().size.unwrap_or(DEFAULT_SIZE);
                    if size != current {
                        self.resize(current).await?;
                        size = current;
                    }
                }
                _ = sleep_until(ping_at), if !awaiting_pong => {
                    ping_number += 1;
                    self.send(Message::Ping(Bytes::copy_from_slice(&ping_number.to_be_bytes()))).await?;
                    awaiting_pong = true;
                    let now = Instant::now();
                    ping_at = now + PING_INTERVAL;
                    pong_by = now + PONG_TIMEOUT;
                }
                _ = sleep_until(pong_by), if awaiting_pong => {
                    return Err(Failure::Retry("The terminal server did not answer its keepalive".into()));
                }
            }
        }
    }
}

async fn deliver_frame(frame: Frame, session: &mut Resume, delivery: &Delivery<impl Fn()>) -> Result<(), Failure> {
    match frame.kind {
        wire::STDOUT | wire::STDERR => delivery.output(frame.payload).await?,
        wire::ACK => session.ack_frame(&frame.payload)?,
        wire::EXIT => {
            let message = serde_json::from_slice::<serde_json::Value>(&frame.payload)
                .ok()
                .and_then(|value| value["error"].as_str().map(str::to_owned))
                .unwrap_or_default();
            return Err(Failure::Ended(message));
        }
        wire::ERROR => return Err(Failure::Rejected(frame_text(&frame.payload))),
        _ => return Err(Failure::Rejected(format!("Unexpected terminal frame {}", frame.kind))),
    }
    Ok(())
}

fn frame_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned()
}

async fn run(
    client: Arc<dyn Client>,
    target: Target,
    mut input: mpsc::Receiver<Bytes>,
    mut controls: watch::Receiver<Controls>,
    delivery: Delivery<impl Fn()>,
    retry_delay: fn(usize, bool) -> Duration,
) {
    let Some(transport) = client.terminal_transport() else {
        let _ = delivery.status(Status::Disconnected("This connection does not support terminal attach".into())).await;
        return;
    };
    // The first attach can be as fast as the next layout pass on a local socket.
    // Wait until the pane has measured itself so replay arrives at the right size.
    let label = target.label();
    crate::diag::log("attach", format!("{label} worker started, waiting up to {UNMEASURED_WAIT:?} for a pane size"));
    tokio::select! {
        _ = delivery.events.closed() => return,
        size = controls.wait_for(|current| current.size.is_some()) => {
            let Ok(size) = size else { return };
            crate::diag::log("attach", format!("{label} pane reported size {:?}", size.size));
        }
        () = sleep(UNMEASURED_WAIT) => {
            crate::diag::log(
                "attach",
                format!("{label} no pane size within {UNMEASURED_WAIT:?}: attaching at {DEFAULT_SIZE:?} (default-size fallback)"),
            );
        }
    }
    let mut session = Resume::new();
    let mut retry_budget = RetryBudget::default();
    let mut had_stream = false;
    loop {
        let revision = controls.borrow().reconnect;
        let mut connected_since = None;
        let failing = async {
            crate::diag::log("attach", format!("{label} opening the socket"));
            let socket = timeout(OP_TIMEOUT, target.connect(transport)).await.map_err(|_| {
                crate::diag::log("attach", format!("{label} connect timed out after {OP_TIMEOUT:?}"));
                Failure::Retry("The terminal didn’t answer within 15 seconds".into())
            })??;
            crate::diag::log("attach", format!("{label} socket open"));
            let mut pipe = Pipe::new(socket);
            let current = timeout(OP_TIMEOUT, pipe.handshake(&mut session, &mut controls, &delivery))
                .await
                .map_err(|_| Failure::Retry("The terminal resume handshake timed out".into()))??;
            if had_stream {
                // Cancel an escape sequence or a UTF-8 fragment interrupted by the previous disconnect.
                delivery.output(Bytes::from_static(b"\x18\x1b[0m")).await?;
            }
            while input.try_recv().is_ok() {}
            crate::diag::log("attach", format!("{label} connected (resume handshake done at {current:?})"));
            delivery.status(Status::Connected).await?;
            had_stream = true;
            connected_since = Some(Instant::now());
            pipe.stream(&mut session, &mut input, &mut controls, &delivery, current).await
        };
        let failure = tokio::select! {
            _ = delivery.events.closed() => break,
            failure = failing => match failure { Ok(()) => break, Err(error) => error },
        };
        retry_budget.connection_ended(connected_since.map(|at| at.elapsed()));
        crate::diag::log(
            "attach",
            format!(
                "{label} ended after {:?}: {}",
                connected_since.map(|at| at.elapsed()),
                match &failure {
                    Failure::Closed => "closed".to_owned(),
                    Failure::Retry(m) => format!("will retry: {m}"),
                    Failure::Rejected(m) => format!("rejected: {m}"),
                    Failure::Ended(m) => format!("ended: {m}"),
                    Failure::Stalled => "stalled".to_owned(),
                }
            ),
        );
        let (status, retry_after) = match failure {
            Failure::Closed => break,
            Failure::Retry(message) => (
                Status::Reconnecting(message),
                Some(retry_budget.network_delay(controls.borrow().visible, retry_delay)),
            ),
            Failure::Rejected(message) => (Status::Disconnected(message), None),
            Failure::Ended(message) => (Status::Ended(message), None),
            Failure::Stalled => (Status::Stalled, retry_budget.stall_delay()),
        };
        if delivery.status(status).await.is_err() {
            break;
        }
        let retry = async {
            if let Some(delay) = retry_after {
                sleep(delay).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let manual = async {
            while controls.borrow_and_update().reconnect == revision {
                if controls.changed().await.is_err() {
                    break;
                }
            }
        };
        tokio::select! {
            _ = delivery.events.closed() => break,
            _ = retry => {
                crate::diag::log("attach", format!("{label} retrying"));
            }
            _ = manual => {
                crate::diag::log("attach", format!("{label} reconnect requested"));
                let status = if had_stream { Status::Reconnecting(String::new()) } else { Status::Connecting };
                if delivery.status(status).await.is_err() {
                    break;
                }
                session = Resume::new();
                retry_budget = RetryBudget::default();
            }
        }
    }
}

#[derive(Default)]
struct RetryBudget {
    attempt: usize,
    tried_network: bool,
    stalls: usize,
}

impl RetryBudget {
    fn connection_ended(&mut self, connected_for: Option<Duration>) {
        if connected_for.is_some_and(|duration| duration >= Duration::from_secs(30)) {
            *self = Self::default();
        }
    }

    fn network_delay(&mut self, visible: bool, retry_delay: fn(usize, bool) -> Duration) -> Duration {
        let fast = !self.tried_network && visible;
        let delay = retry_delay(self.attempt, fast);
        self.tried_network = true;
        if !fast {
            self.attempt += 1;
        }
        delay
    }

    fn stall_delay(&mut self) -> Option<Duration> {
        self.stalls += 1;
        (self.stalls < 3).then_some(Duration::from_secs(30))
    }
}

fn retry_delay(attempt: usize, fast: bool) -> Duration {
    let jitter = rand::random::<f64>();
    if fast {
        return Duration::from_secs_f64(1.0 + jitter * 0.25);
    }
    let seconds = [30.0, 60.0, 120.0, 240.0, 270.0][attempt.min(4)];
    Duration::from_secs_f64(seconds * (1.0 + jitter / 9.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_connections_restore_the_stall_retry_budget() {
        let mut budget = RetryBudget::default();
        for _ in 0..5 {
            budget.connection_ended(Some(Duration::from_secs(30)));
            assert!(budget.stall_delay().is_some());
        }
        budget.connection_ended(Some(Duration::from_secs(2)));
        assert!(budget.stall_delay().is_some());
        budget.connection_ended(None);
        assert!(budget.stall_delay().is_none());
    }
}
