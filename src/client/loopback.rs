//! A loopback server for tests that need the real client on the wire: it records what it is sent.

use crate::net::endpoint::Endpoint;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

/// What a loopback server was sent: "METHOD path" per request.
type Seen = Arc<Mutex<Vec<String>>>;

/// Serves `body` for every GET and `{}` for every POST, and records "METHOD path".
pub(crate) fn serve(body: Value) -> (Endpoint, Seen) {
    let (endpoint, seen, _) = serve_with_bodies(body);
    (endpoint, seen)
}

/// As [`serve`], and records each request's body too (empty for none), in the same order.
pub(crate) fn serve_with_bodies(body: Value) -> (Endpoint, Seen, Arc<Mutex<Vec<Vec<u8>>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let (log, sent) = (seen.clone(), bodies.clone());
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            let (body, log, sent) = (body.to_string(), log.clone(), sent.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(socket);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        return;
                    }
                    let mut parts = line.split_whitespace();
                    let (method, path) = (parts.next().unwrap_or("").to_owned(), parts.next().unwrap_or("").to_owned());
                    let mut length = 0usize;
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                            break;
                        }
                        if let Some((k, v)) = header.split_once(':')
                            && k.eq_ignore_ascii_case("content-length")
                        {
                            length = v.trim().parse().unwrap_or(0);
                        }
                    }
                    let mut request_body = vec![0; length];
                    let _ = reader.read_exact(&mut request_body);
                    let mut log = log.lock().unwrap();
                    log.push(format!("{method} {path}"));
                    sent.lock().unwrap().push(request_body);
                    drop(log);
                    let reply = if method == "GET" { body.clone() } else { "{}".to_owned() };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                        reply.len()
                    );
                    if reader.get_mut().write_all(head.as_bytes()).is_err()
                        || reader.get_mut().write_all(reply.as_bytes()).is_err()
                    {
                        return;
                    }
                }
            });
        }
    });
    (endpoint, seen, bodies)
}

/// Answers every request once with `status` and `body` as a text/event-stream, then drops the
/// connection: a `watch` stream that plays its frames and ends. Records "METHOD path".
pub(crate) fn serve_stream(status: u16, body: String) -> (Endpoint, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = line.split_whitespace();
            log.lock().unwrap().push(format!("{} {}", parts.next().unwrap_or(""), parts.next().unwrap_or("")));
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
            }
            let kind = if status == 200 { "text/event-stream" } else { "application/json" };
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Type: {kind}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = reader.get_mut().write_all(head.as_bytes());
            let _ = reader.get_mut().write_all(body.as_bytes());
        }
    });
    (endpoint, seen)
}
