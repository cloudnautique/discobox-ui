use super::{ConnectError, Event, Session, Status, Target, wire};
use crate::client::{ApiClient, Client};
use crate::net::{endpoint::Endpoint, iroh::IrohOptions};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

const BOX: &str = "/projects/project/sandboxes/box";
const EXEC: &str = "/projects/project/sandboxes/box/agent/execs/exec";
const ATTACH: &str = "/projects/project/sandboxes/box/agent/execs/exec/attach?replay=true";
const RUNNING: &str = r#"{"id":"box","runtime":{"state":"ready","runtimeState":"running"}}"#;
const EXEC_RUNNING: &str = r#"{"id":"exec","tty":true,"status":"running"}"#;
type Socket = WebSocketStream<TcpStream>;

async fn reply(listener: &TcpListener, path: &str, json: &str) {
    let (stream, _) = listener.accept().await.unwrap();
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await.unwrap();
    assert_eq!(line, format!("GET {path} HTTP/1.1\r\n"));
    loop {
        line.clear();
        assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
    }
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
        json.len(),
    );
    stream.get_mut().write_all(response.as_bytes()).await.unwrap();
}

async fn open(listener: &TcpListener) -> Socket {
    reply(listener, BOX, RUNNING).await;
    reply(listener, EXEC, EXEC_RUNNING).await;
    let (stream, _) = listener.accept().await.unwrap();
    tokio_tungstenite::accept_hdr_async(
        stream,
        |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
            assert_eq!(request.uri(), ATTACH);
            assert!(!request.headers().contains_key("sec-websocket-protocol"));
            Ok(response)
        },
    )
    .await
    .unwrap()
}

async fn read(socket: &mut Socket, kind: u8) -> Bytes {
    let message = socket.next().await.unwrap().unwrap();
    let Message::Binary(bytes) = message else { panic!("Expected binary websocket message") };
    let mut decoder = wire::Decoder::default();
    decoder.append(&bytes);
    let frame = decoder.next().unwrap().unwrap();
    assert_eq!(frame.kind, kind);
    assert!(decoder.next().unwrap().is_none());
    frame.payload
}

async fn write(socket: &mut Socket, bytes: Bytes) {
    socket.send(Message::Binary(bytes)).await.unwrap();
}

fn session_ok() -> Bytes {
    wire::encode(wire::SESSION_OK, &[&[0; 8][..], &[1; 16]].concat())
}

fn api(listener: &TcpListener) -> ApiClient {
    crate::net::transport::runtime();
    ApiClient::new(Endpoint::Http(format!("http://{}", listener.local_addr().unwrap())), IrohOptions::default())
}

#[tokio::test]
async fn will_not_attach_to_a_stopped_box_or_a_stale_exec() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = Target::new("project", "box", "exec").unwrap();
    let client = api(&listener);
    let transport = client.terminal_transport().unwrap();

    let server = async {
        reply(&listener, BOX, r#"{"id":"box","runtime":{"runtimeState":"stopped"}}"#).await;
        reply(
            &listener,
            BOX,
            r#"{"id":"box","runtime":{"state":"ready","runtimeState":"running","displayState":"frozen"}}"#,
        )
        .await;
        reply(&listener, BOX, RUNNING).await;
        reply(&listener, EXEC, r#"{"id":"exec","tty":true,"status":"running","observedAt":"2026-12-02T18:00:00Z"}"#)
            .await;
    };
    let check = async {
        for _ in 0..3 {
            assert!(matches!(target.connect(transport).await, Err(ConnectError::Ended(_))));
        }
    };
    timeout(Duration::from_secs(3), async {
        tokio::join!(server, check);
    })
    .await
    .unwrap();
    assert!(Target::new("project", "box", "primary").is_err());
    assert!(Target::new("project", "..", "exec").is_err());
}

/// Step 2 of onboarding sat on "Connecting terminal…" for good: the attach waited for a size that
/// the pane never reported. It waits a moment for one, then attaches at a default size.
#[tokio::test]
async fn attaches_at_a_default_size_when_the_pane_never_reports_one() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (mut session, worker) = Session::with_retry_delay(
        Arc::new(api(&listener)),
        Target::new("project", "box", "exec").unwrap(),
        None,
        true,
        || {},
        |_, _| Duration::ZERO,
    );
    let worker = tokio::spawn(worker);
    let server = async {
        let mut socket = open(&listener).await;
        read(&mut socket, wire::SESSION).await;
        write(&mut socket, session_ok()).await;
        assert_eq!(read(&mut socket, wire::RESIZE).await, br#"{"cols":80,"rows":24}"#[..]);
        read(&mut socket, wire::READY).await;
    };
    let exercise = async {
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Connected))));
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(server, exercise);
    })
    .await
    .expect("never attached without a measured size");
    drop(session);
    worker.await.unwrap();
}

#[tokio::test]
async fn resumes_over_websocket_and_resends_only_unacknowledged_input() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (mut session, worker) = Session::with_retry_delay(
        Arc::new(api(&listener)),
        Target::new("project", "box", "exec").unwrap(),
        None,
        true,
        || {},
        |attempt, fast| {
            assert_eq!((attempt, fast), (0, true));
            Duration::ZERO
        },
    );
    let input = session.input();
    let worker = tokio::spawn(worker);
    assert!(timeout(Duration::from_millis(25), listener.accept()).await.is_err());
    session.resize(91, 36);
    let server = async {
        let mut first = open(&listener).await;
        let hello = read(&mut first, wire::SESSION).await;
        let reply = session_ok();
        write(&mut first, reply.slice(..4)).await;
        write(&mut first, reply.slice(4..)).await;
        assert_eq!(read(&mut first, wire::RESIZE).await, br#"{"cols":91,"rows":36}"#[..]);
        assert!(read(&mut first, wire::READY).await.is_empty());
        write(&mut first, wire::encode(wire::STDOUT, b"first")).await;
        let input = read(&mut first, wire::ACTION).await;
        assert_eq!(&input[..8], &1u64.to_be_bytes());
        assert_eq!(input[8], wire::INPUT);
        assert_eq!(&input[9..], b"typed");
        drop(first);

        let mut second = open(&listener).await;
        let resumed = read(&mut second, wire::SESSION).await;
        assert_eq!(&resumed[..8], &1u64.to_be_bytes());
        assert_eq!(&resumed[8..16], &1u64.to_be_bytes());
        assert_eq!(&resumed[16..48], &hello[16..48]);
        assert_eq!(&resumed[48..], &[1; 16]);
        write(&mut second, session_ok()).await;
        assert_eq!(read(&mut second, wire::ACTION).await, input);
        write(&mut second, wire::encode(wire::ACK, &1u64.to_be_bytes())).await;
        assert_eq!(read(&mut second, wire::RESIZE).await, br#"{"cols":91,"rows":36}"#[..]);
        read(&mut second, wire::READY).await;
        let output = wire::encode(wire::STDOUT, b"second");
        let exit = wire::encode(wire::EXIT, br#"{"status":"exited","exitCode":0}"#);
        write(&mut second, [&output[..], &exit[..]].concat().into()).await;
    };
    let exercise = async {
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Connected))));
        assert!(matches!(session.events.recv().await, Some(Event::Output(bytes)) if bytes == b"first"[..]));
        assert!(input.send(b"typed"));
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Reconnecting(_)))));
        assert!(matches!(session.events.recv().await, Some(Event::Output(bytes)) if bytes == b"\x18\x1b[0m"[..]));
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Connected))));
        assert!(matches!(session.events.recv().await, Some(Event::Output(bytes)) if bytes == b"second"[..]));
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Ended(_)))));
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(server, exercise);
    })
    .await
    .unwrap();
    drop(session);
    worker.await.unwrap();
}

#[tokio::test]
async fn reconnect_now_uses_a_fresh_session_after_the_server_refuses_resume() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (mut session, worker) = Session::new(
        Arc::new(api(&listener)),
        Target::new("project", "box", "exec").unwrap(),
        Some((80, 24)),
        true,
        || {},
    );
    let worker = tokio::spawn(worker);
    let server = async {
        let mut first = open(&listener).await;
        let rejected = read(&mut first, wire::SESSION).await;
        write(&mut first, wire::encode(wire::ERROR, b"host has no session state")).await;
        drop(first);
        let mut second = open(&listener).await;
        let fresh = read(&mut second, wire::SESSION).await;
        assert_ne!(&rejected[16..48], &fresh[16..48]);
        assert_eq!(&fresh[..8], &1u64.to_be_bytes());
        assert_eq!(&fresh[8..16], &0u64.to_be_bytes());
        assert_eq!(&fresh[48..], &[0; 16]);
        write(&mut second, session_ok()).await;
        read(&mut second, wire::RESIZE).await;
        read(&mut second, wire::READY).await;
    };
    let exercise = async {
        assert!(
            matches!(session.events.recv().await, Some(Event::Status(Status::Disconnected(message))) if message == "host has no session state")
        );
        session.reconnect();
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Connecting))));
        assert!(matches!(session.events.recv().await, Some(Event::Status(Status::Connected))));
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(server, exercise);
    })
    .await
    .unwrap();
    drop(session);
    worker.await.unwrap();
}

/// A server whose canonical attach route can't take an upgrade answers it 426 ("Connection
/// header \"\" does not contain Upgrade") while its `/api/` alias attaches, as the CLI does. The
/// terminal said *Terminal disconnected* for good; it goes through the alias instead.
#[tokio::test]
async fn an_attach_the_canonical_route_refuses_with_426_goes_through_the_alias() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = Target::new("project", "box", "exec").unwrap();
    let client = api(&listener);
    let transport = client.terminal_transport().unwrap();
    let server = async {
        reply(&listener, BOX, RUNNING).await;
        reply(&listener, EXEC, EXEC_RUNNING).await;
        let (stream, _) = listener.accept().await.unwrap();
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        assert_eq!(line, format!("GET {ATTACH} HTTP/1.1\r\n"));
        while line != "\r\n" {
            line.clear();
            stream.read_line(&mut line).await.unwrap();
        }
        let body = r#"{"error":"failed to accept WebSocket connection: WebSocket protocol violation: Connection header \"\" does not contain Upgrade"}"#;
        let response = format!(
            "HTTP/1.1 426 Upgrade Required\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.get_mut().write_all(response.as_bytes()).await.unwrap();
        reply(&listener, BOX, RUNNING).await;
        reply(&listener, EXEC, EXEC_RUNNING).await;
        let (stream, _) = listener.accept().await.unwrap();
        tokio_tungstenite::accept_hdr_async(
            stream,
            |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
                assert_eq!(request.uri(), "/api/projects/project/sandboxes/box/execs/exec/attach?replay=true");
                Ok(response)
            },
        )
        .await
        .unwrap()
    };
    let check = async { target.connect(transport).await.map(|_| ()).map_err(|_| "no socket") };
    let (socket, connected) = timeout(Duration::from_secs(5), async { tokio::join!(server, check) }).await.unwrap();
    drop(socket);
    assert_eq!(connected, Ok(()), "the alias attached");
}
