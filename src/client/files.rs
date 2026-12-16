//! The box Files API is shared by browsing and the transfer worker.

use super::api::server_error_message;
use super::{ClientError, Result};
use crate::net::transport::{RequestBody, Transport};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

pub type Progress = Arc<dyn Fn(u64) + Send + Sync>;
pub type FileFuture<'a> = Pin<Box<dyn Future<Output = Result<FileReply>> + Send + 'a>>;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub version: String,
    /// When it last changed, in epoch seconds: the server's `modifiedAt`, an RFC 3339 date-time.
    #[serde(
        default,
        rename = "modifiedAt",
        deserialize_with = "epoch",
        serialize_with = "rfc3339",
        skip_serializing_if = "Option::is_none"
    )]
    pub modified: Option<f64>,
}

fn epoch<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Option<f64>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.and_then(|s| crate::activity::parse_server_date(&s)))
}

fn rfc3339<S: serde::Serializer>(at: &Option<f64>, s: S) -> std::result::Result<S::Ok, S::Error> {
    let at = at.and_then(|at| chrono::DateTime::from_timestamp(at as i64, 0)).unwrap_or_default();
    s.serialize_str(&at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

impl Entry {
    pub fn directory(&self) -> bool {
        self.kind == "directory"
    }

    pub fn transferable(&self) -> bool {
        matches!(self.kind.as_str(), "file" | "directory")
    }
}

#[derive(Deserialize, Serialize)]
pub struct Listing {
    pub path: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

pub enum FileOp {
    List,
    Stat,
    Mkdir,
    Download { dest: PathBuf, limit: Option<DownloadLimit> },
    ReadPrefix(usize),
    Upload { source: std::fs::File, size: u64, version: Option<String> },
}

pub struct DownloadLimit {
    pub bytes: u64,
    pub cancelled: CancellationToken,
}

impl DownloadLimit {
    pub fn check(&self, bytes: u64) -> Result<()> {
        if self.cancelled.is_cancelled() {
            return Err(ClientError::new("Drag download cancelled."));
        }
        if bytes > self.bytes {
            return Err(ClientError::new("File grew during download. Choose Download… to save it."));
        }
        Ok(())
    }
}

pub async fn cancellable_read<T>(
    cancellation: Option<&CancellationToken>,
    read: impl Future<Output = Result<T>>,
) -> Result<T> {
    match cancellation {
        Some(token) => {
            token.run_until_cancelled(read).await.ok_or_else(|| ClientError::new("Drag download cancelled."))?
        }
        None => read.await,
    }
}

pub enum FileReply {
    Listing(Listing),
    Metadata(Option<Entry>),
    Bytes(u64),
    Prefix { bytes: Vec<u8>, complete: bool },
}

pub async fn request(
    transport: &Transport,
    base: &str,
    path: &str,
    operation: FileOp,
    progress: Progress,
) -> Result<FileReply> {
    let suffix = match operation {
        FileOp::List => "list",
        FileOp::Stat => "stat",
        FileOp::Mkdir => "mkdir",
        _ => "content",
    };
    let method = match operation {
        FileOp::Mkdir => "POST",
        FileOp::Upload { .. } => "PUT",
        _ => "GET",
    };
    let mut pairs = vec![("path", path)];
    if let FileOp::Upload { version, .. } = &operation {
        if let Some(version) = version {
            pairs.extend([("ifExists", "replace"), ("ifVersion", version)]);
        } else {
            pairs.push(("ifExists", "fail"));
        }
    }
    let query: String = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
    let agent = format!("{base}/agent/files/{suffix}?{query}");
    let legacy = format!("/api{base}/files/{suffix}?{query}");
    let cancellation = match &operation {
        FileOp::Download { limit: Some(limit), .. } => Some(&limit.cancelled),
        _ => None,
    };
    let body = request_body(&operation, path, &progress)?;
    let mut response = cancellable_read(cancellation, transport.open_file_body(method, &agent, body.clone())).await?;
    if matches!(response.status(), 404 | 405) {
        let status = response.status();
        let error = cancellable_read(cancellation, read_body(&mut response, 4096)).await?;
        if status == 405 || String::from_utf8_lossy(&error).trim() == "404 page not found" {
            drop(response);
            response = cancellable_read(cancellation, transport.open_file_body(method, &legacy, body)).await?;
        } else if status == 404 && matches!(operation, FileOp::Stat) {
            return Ok(FileReply::Metadata(None));
        } else {
            return Err(api_error(status, &error));
        }
    }
    let status = response.status();
    if status == 404 && matches!(operation, FileOp::Stat) {
        let error = read_body(&mut response, 4096).await?;
        if String::from_utf8_lossy(&error).trim() != "404 page not found" {
            return Ok(FileReply::Metadata(None));
        }
        return Err(api_error(status, &error));
    }
    if !(200..300).contains(&status) {
        return Err(api_error(status, &cancellable_read(cancellation, read_body(&mut response, 4096)).await?));
    }
    match operation {
        FileOp::List => serde_json::from_slice(&read_body(&mut response, 8 << 20).await?)
            .map(FileReply::Listing)
            .map_err(file_error),
        FileOp::Stat => serde_json::from_slice(&read_body(&mut response, 1 << 20).await?)
            .map(|entry| FileReply::Metadata(Some(entry)))
            .map_err(file_error),
        FileOp::ReadPrefix(limit) => read_prefix(&mut response, limit).await,
        FileOp::Download { dest, limit } => {
            if let Some(limit) = &limit {
                limit.check(0)?;
            }
            let mut file =
                tokio::fs::OpenOptions::new().create_new(true).write(true).open(dest).await.map_err(file_error)?;
            let download = async {
                let mut size = 0;
                while let Some(data) =
                    cancellable_read(limit.as_ref().map(|limit| &limit.cancelled), next_chunk(&mut response)).await?
                {
                    size += data.len() as u64;
                    if let Some(limit) = &limit {
                        limit.check(size)?;
                    }
                    file.write_all(&data).await.map_err(file_error)?;
                    progress(data.len() as u64);
                }
                Ok(size)
            };
            let size = match download.await {
                Ok(size) => size,
                Err(error) => {
                    // Finish any queued write before the caller removes the scratch directory.
                    let _ = file.flush().await;
                    return Err(error);
                }
            };
            file.sync_all().await.map_err(file_error)?;
            Ok(FileReply::Bytes(size))
        }
        FileOp::Upload { size, .. } => Ok(FileReply::Bytes(size)),
        FileOp::Mkdir => Ok(FileReply::Bytes(0)),
    }
}

fn request_body(operation: &FileOp, path: &str, progress: &Progress) -> Result<Option<RequestBody>> {
    Ok(match operation {
        FileOp::Mkdir => Some(RequestBody::Json(
            serde_json::to_vec(&serde_json::json!({"path":path,"parents":true})).unwrap().into(),
        )),
        FileOp::Upload { source, size, .. } => Some(RequestBody::File {
            file: Arc::new(Mutex::new(source.try_clone().map_err(file_error)?)),
            size: *size,
            progress: progress.clone(),
            reported: Arc::default(),
        }),
        _ => None,
    })
}

async fn next_chunk(response: &mut crate::net::transport::EventBody) -> Result<Option<bytes::Bytes>> {
    tokio::time::timeout(Duration::from_secs(30), response.chunk())
        .await
        .map_err(|_| ClientError::new("The file transfer timed out"))?
}

async fn read_body(response: &mut crate::net::transport::EventBody, limit: usize) -> Result<Vec<u8>> {
    let mut content = Vec::new();
    while let Some(data) = next_chunk(response).await? {
        if content.len() + data.len() > limit {
            return Err(ClientError::new("The file server’s reply exceeded its size limit"));
        }
        content.extend_from_slice(&data);
    }
    Ok(content)
}

async fn read_prefix(response: &mut crate::net::transport::EventBody, limit: usize) -> Result<FileReply> {
    let mut bytes = Vec::new();
    while let Some(chunk) = next_chunk(response).await? {
        let remaining = limit - bytes.len();
        if chunk.len() > remaining {
            bytes.extend_from_slice(&chunk[..remaining]);
            return Ok(FileReply::Prefix { bytes, complete: false });
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(FileReply::Prefix { bytes, complete: true })
}

fn api_error(status: u16, body: &[u8]) -> ClientError {
    let detail = server_error_message(body);
    let detail = if status == 404 && detail == "404 page not found" {
        "This task, its pool, or its server does not support the Files API.".into()
    } else {
        detail
    };
    // A refusal is about who is asking, and says so in a sentence: no status prefix.
    let refused = matches!(status, 401 | 403);
    let mut error = ClientError::new(if refused { detail } else { format!("HTTP {status}: {detail}") });
    if refused {
        error.kind = super::ErrorKind::Unauthorized;
    }
    error.http_status = Some(status);
    error
}

pub fn file_error(error: impl std::fmt::Display) -> ClientError {
    ClientError::new(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn preview_stops_reading_at_the_byte_cap() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = crate::net::endpoint::Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
        let (complete, client_done) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let lines: Vec<_> =
                BufReader::new(&socket).lines().map(|line| line.unwrap()).take_while(|line| !line.is_empty()).collect();
            assert_eq!(lines[0], "GET /projects/p/sandboxes/b/agent/files/content?path=%2Fa%2Bb HTTP/1.1");
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100000\r\n\r\n0123456789").unwrap();
            // Leave the rest of the response unwritten. The preview must return before EOF.
            let _ = client_done.recv_timeout(Duration::from_secs(10));
        });
        let transport = Transport::new(endpoint, Default::default());
        let reply = crate::net::transport::runtime()
            .block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(5),
                    request(&transport, "/projects/p/sandboxes/b", "/a+b", FileOp::ReadPrefix(5), Arc::new(|_| {})),
                )
                .await
            })
            .unwrap()
            .unwrap();
        assert!(matches!(reply, FileReply::Prefix { bytes, complete: false } if bytes == b"01234"));
        complete.send(()).unwrap();
        server.join().unwrap();
    }
}

#[cfg(test)]
mod transfer_http_tests {
    use super::*;
    use crate::net::endpoint::Endpoint;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn legacy_upload_replays_the_whole_file_and_reports_each_byte_once() {
        use std::sync::atomic::{AtomicU64, Ordering};

        crate::net::transport::runtime();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let transport =
            Transport::new(Endpoint::Http(format!("http://{}", listener.local_addr().unwrap())), Default::default());
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("upload.bin");
        let bytes: Vec<_> = (0..150_000).map(|index| (index % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let total = bytes.len() as u64;
        let progress = Arc::new(AtomicU64::new(0));
        let report = progress.clone();
        let upload = request(
            &transport,
            "/box",
            "/file",
            FileOp::Upload { source: std::fs::File::open(path).unwrap(), size: total, version: None },
            Arc::new(move |delta| {
                report.fetch_add(delta, Ordering::Relaxed);
            }),
        );
        let server = async {
            for (path, status) in
                [("/box/agent/files/content", "405 Method Not Allowed"), ("/api/box/files/content", "200 OK")]
            {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                assert_eq!(line, format!("PUT {path}?path=%2Ffile&ifExists=fail HTTP/1.1\r\n"));
                while line != "\r\n" {
                    line.clear();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                }
                let mut body = vec![0; bytes.len()];
                socket.read_exact(&mut body).await.unwrap();
                assert_eq!(body, bytes);
                let reply = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
        };
        let (reply, ()) =
            tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(upload, server) }).await.unwrap();
        assert!(matches!(reply.unwrap(), FileReply::Bytes(size) if size == total));
        assert_eq!(progress.load(Ordering::Relaxed), total);
    }

    #[tokio::test]
    async fn bounded_download_rejects_overflow_and_cancels_a_stalled_http_read() {
        crate::net::transport::runtime();
        for cancel in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let transport = Transport::new(
                Endpoint::Http(format!("http://{}", listener.local_addr().unwrap())),
                Default::default(),
            );
            let folder = tempfile::tempdir().unwrap();
            let dest = folder.path().join("file.txt");
            let cancelled = CancellationToken::new();
            let (done, wait) = tokio::sync::oneshot::channel();
            let server = async {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                assert_eq!(line, "GET /box/agent/files/content?path=%2Ffile.txt HTTP/1.1\r\n");
                while line != "\r\n" {
                    line.clear();
                    assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                }
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n").await.unwrap();
                if cancel {
                    socket.write_all(b"abc").await.unwrap();
                    // Keep the response open with five bytes still outstanding.
                    wait.await.unwrap();
                } else {
                    socket.write_all(b"abcdefgh").await.unwrap();
                }
            };
            let progress = {
                let token = cancelled.clone();
                Arc::new(move |_| {
                    if cancel {
                        token.cancel();
                    }
                })
            };
            let op = FileOp::Download { dest: dest.clone(), limit: Some(DownloadLimit { bytes: 3, cancelled }) };
            let download = async {
                let result = request(&transport, "/box", "/file.txt", op, progress).await;
                let _ = done.send(());
                result
            };
            let (_, result) =
                tokio::time::timeout(Duration::from_secs(5), async { tokio::join!(server, download) }).await.unwrap();
            let Err(error) = result else { panic!("expected the bounded transfer to abort") };
            let message = if cancel { "cancelled" } else { "grew" };
            assert!(error.message.contains(message), "{}", error.message);
            let written = std::fs::read(dest).unwrap();
            assert!(b"abc".starts_with(&written));
            if cancel {
                assert_eq!(written, b"abc");
            }
        }
    }
}
