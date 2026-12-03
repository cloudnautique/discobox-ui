//! The box Files API is shared by browsing and the transfer worker.

use super::api::server_error_message;
use super::{ClientError, Result};
use crate::net::transport::{RequestBody, Transport};
use serde::{Deserialize, Serialize};
use std::io::Seek;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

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
    Download(PathBuf),
    Upload { source: std::fs::File, size: u64, version: Option<String> },
}

pub enum FileReply {
    Listing(Listing),
    Metadata(Option<Entry>),
    Bytes(u64),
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
    let mut response = transport.open_file_body(method, &agent, request_body(&operation, path, &progress)?).await?;
    if matches!(response.status(), 404 | 405) {
        let status = response.status();
        let body = read_body(&mut response, 4096).await?;
        if status == 405 || String::from_utf8_lossy(&body).trim() == "404 page not found" {
            response = transport.open_file_body(method, &legacy, request_body(&operation, path, &progress)?).await?;
        } else if status == 404 && matches!(operation, FileOp::Stat) {
            return Ok(FileReply::Metadata(None));
        } else {
            return Err(api_error(status, &body));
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
        return Err(api_error(status, &read_body(&mut response, 4096).await?));
    }
    match operation {
        FileOp::List => serde_json::from_slice(&read_body(&mut response, 8 << 20).await?)
            .map(FileReply::Listing)
            .map_err(file_error),
        FileOp::Stat => serde_json::from_slice(&read_body(&mut response, 1 << 20).await?)
            .map(|entry| FileReply::Metadata(Some(entry)))
            .map_err(file_error),
        FileOp::Download(dest) => {
            let mut file =
                tokio::fs::OpenOptions::new().create_new(true).write(true).open(dest).await.map_err(file_error)?;
            let mut size = 0;
            while let Some(data) = next_chunk(&mut response).await? {
                file.write_all(&data).await.map_err(file_error)?;
                progress(data.len() as u64);
                size += data.len() as u64;
            }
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
        FileOp::Upload { source, size, .. } => {
            let mut file = source.try_clone().map_err(file_error)?;
            file.rewind().map_err(file_error)?;
            Some(RequestBody::File { file: tokio::fs::File::from_std(file), size: *size, progress: progress.clone() })
        }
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

fn api_error(status: u16, body: &[u8]) -> ClientError {
    let detail = server_error_message(body);
    let detail = if status == 404 && detail == "404 page not found" {
        "This box, its pool, or its server does not support the Files API.".into()
    } else {
        detail
    };
    let mut error = ClientError::new(format!("HTTP {status}: {detail}"));
    error.http_status = Some(status);
    error
}

pub fn file_error(error: impl std::fmt::Display) -> ClientError {
    ClientError::new(error.to_string())
}
