use super::{ApiClient, ClientError, Operation, Request, Result, server_error_message, valid_id};
use crate::net::transport::Response;
use bytes::Bytes;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;
use zeroize::Zeroizing;

const WAIT: Duration = Duration::from_secs(25);

impl ApiClient {
    pub(super) async fn credential(&self, request: &Request) -> Result<Vec<u8>> {
        let project = valid_id(request.project_id.as_deref(), "project")?;
        let secret = valid_id(request.secret_id.as_deref(), "credential")?;
        let path = format!("/projects/{project}/secrets/{secret}");
        match request.operation {
            Operation::CredentialDetails => Ok(self.credential_call("GET", &path, None).await?.body),
            Operation::DeleteSecret => Ok(self.credential_call("DELETE", &path, None).await?.body),
            Operation::UpdateSecretLimits => {
                let payload =
                    request.payload.as_ref().ok_or_else(|| ClientError::new("Invalid credential limit update"))?;
                let current = self.credential_metadata(&path).await?;
                if current["id"] != secret || current != payload["expectedSecret"] {
                    return Err(ClientError::new(
                        "This credential changed elsewhere; reopen its details before saving.",
                    ));
                }
                let changes = &payload["limits"];
                validate_limits(&current, changes)?;
                self.credential_call("PUT", &path, Some(changes)).await.map_err(|error| {
                    if error.http_status.is_some() {
                        error
                    } else {
                        ClientError::new("Shared limits may have changed; reload before retrying.")
                    }
                })?;
                let updated = self.credential_metadata(&path).await.map_err(|_| {
                    ClientError::new("Shared limits may have changed, but verification failed; reopen the credential details before retrying.")
                })?;
                if updated["id"] != secret || !retained(changes, &updated) {
                    return Err(ClientError::new(
                        "Discobox did not confirm the saved limits; reopen the credential details before retrying.",
                    ));
                }
                serde_json::to_vec(&updated).map_err(json_error)
            }
            Operation::RotateToken => {
                let value = request
                    .sensitive_value
                    .as_ref()
                    .map(|value| value.as_str())
                    .filter(|value| !value.trim().is_empty() && value.len() <= 65536 && !value.contains('\0'))
                    .ok_or_else(|| ClientError::new("Enter a replacement token of at most 64 KiB."))?;
                let expires_at = request
                    .payload
                    .as_ref()
                    .and_then(|p| p["expiresAt"].as_str())
                    .map(crate::credentials::expiry)
                    .transpose()
                    .map_err(ClientError::new)?;
                #[derive(Serialize)]
                #[serde(rename_all = "camelCase")]
                struct Rotation<'a> {
                    value: &'a str,
                    via: &'static str,
                    #[serde(skip_serializing_if = "Option::is_none")]
                    expires_at: Option<String>,
                }
                let body = Rotation { value, via: "entered", expires_at };
                let mut encoded = Zeroizing::new(Vec::with_capacity(value.len() * 6 + 256));
                serde_json::to_writer(&mut *encoded, &body).map_err(json_error)?;
                let response = self
                    .transport
                    .request_bytes("POST", &format!("{path}/refresh"), Some(Bytes::from_owner(encoded)), WAIT)
                    .await
                    .map_err(|_| {
                        ClientError::new("Token rotation could not be confirmed; check the credential before retrying.")
                    })?;
                if !(200..300).contains(&response.status) {
                    return Err(ClientError {
                        http_status: Some(response.status),
                        ..ClientError::new(format!("Token rotation was refused (HTTP {}).", response.status))
                    });
                }
                let confirmed: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
                let kind = request.payload.as_ref().and_then(|p| p["type"].as_str()).unwrap_or("token");
                if confirmed["id"] != secret || confirmed["type"] != kind {
                    return Err(ClientError::new(
                        "The server did not confirm the rotated credential; check it before retrying.",
                    ));
                }
                Ok(b"{}".to_vec())
            }
            _ => Err(ClientError::new("Unknown credentials operation")),
        }
    }

    async fn credential_metadata(&self, path: &str) -> Result<Value> {
        serde_json::from_slice(&self.credential_call("GET", path, None).await?.body).map_err(json_error)
    }

    async fn credential_call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Response> {
        let body = body.map(serde_json::to_vec).transpose().map_err(json_error)?;
        let response = self.transport.request(method, path, body, WAIT).await?;
        if (200..300).contains(&response.status) {
            Ok(response)
        } else {
            let message = server_error_message(&response.body);
            let mut error =
                ClientError::new(if message.is_empty() { format!("HTTP {}", response.status) } else { message });
            error.http_status = Some(response.status);
            Err(error)
        }
    }
}

fn validate_limits(current: &Value, changes: &Value) -> Result<()> {
    let fields = changes
        .as_object()
        .filter(|fields| !fields.is_empty())
        .ok_or_else(|| ClientError::new("No credential limits to update."))?;
    let limit = crate::credentials::limit_field(current)
        .ok_or_else(|| ClientError::new("This server does not report editable lifetime limits."))?;
    for (key, value) in fields {
        let valid = if key == limit {
            value.as_i64().is_some_and(|v| v >= 0)
        } else if limit == "maxGrantTTLSeconds" && key == "host" {
            value.is_string()
        } else if limit == "maxBindingTTLSeconds" && key == "routes" {
            value.is_array() && crate::credentials::display_routes(value).is_ok()
        } else {
            false
        };
        if !valid {
            return Err(ClientError::new("Unsupported shared credential change."));
        }
    }
    Ok(())
}

fn retained(changes: &Value, verified: &Value) -> bool {
    changes.as_object().into_iter().flatten().all(|(key, expected)| match key.as_str() {
        "host" => {
            expected.as_str().unwrap_or("").trim().eq_ignore_ascii_case(verified[key].as_str().unwrap_or("").trim())
        }
        "routes" => {
            let normalize = |value| {
                crate::credentials::display_routes(value).and_then(|text| crate::credentials::parse_routes(&text))
            };
            matches!((normalize(expected), normalize(&verified[key])), (Ok(expected), Ok(saved)) if expected == saved)
        }
        _ => verified[key] == *expected,
    })
}

fn json_error(error: serde_json::Error) -> ClientError {
    ClientError::new(format!("Couldn’t read credential metadata: {error}"))
}
