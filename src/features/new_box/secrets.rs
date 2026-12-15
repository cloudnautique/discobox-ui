//! The launch credentials a person adds to a new box, and the payload they become.

use super::NewBox;
use crate::client::{ClientError, Result};
use rune::TextEdit;
use serde_json::{Value, json};
use std::collections::HashSet;

pub struct SecretDraft {
    pub(crate) id: u64,
    pub(crate) environment: TextEdit,
    pub(crate) host: TextEdit,
    pub(crate) token: TextEdit,
}

impl NewBox {
    pub fn add_secret(&mut self) {
        if self.secrets.len() < 16 && !self.creating {
            self.next_secret += 1;
            self.secrets.push(SecretDraft {
                id: self.next_secret,
                environment: TextEdit::new(""),
                host: TextEdit::new(""),
                token: TextEdit::new(""),
            });
        }
    }
    pub fn secret_payload(&self) -> Result<Option<Value>> {
        if self.secrets.is_empty() {
            return Ok(None);
        }
        let mut names = HashSet::new();
        let mut secrets = Vec::new();
        for (index, draft) in self.secrets.iter().enumerate() {
            let name = draft.environment.text.trim();
            let host = draft.host.text.trim().to_ascii_lowercase();
            let token = &draft.token.text;
            let label = format!("Credential {}", index + 1);
            if name.len() > 128
                || !name.as_bytes().first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
                || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err(ClientError::new(format!(
                    "{label}: enter an environment variable such as OBOT_MCP_TOKEN."
                )));
            }
            if !names.insert(name) {
                return Err(ClientError::new("Each credential needs a different environment variable."));
            }
            if host.len() > 253
                || !host.split('.').all(|part| {
                    part.len() <= 63
                        && part.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                        && part.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
                        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
            {
                return Err(ClientError::new(format!(
                    "{label}: enter a destination hostname, without https://, a port, or a path."
                )));
            }
            if token.trim().is_empty() || token.contains('\0') || token.len() > 16_384 {
                return Err(ClientError::new(format!("{label}: enter a token of at most 16 KB.")));
            }
            secrets.push(json!({"env": name, "host": host, "value": token}));
        }
        let payload = json!({"secrets": secrets});
        if payload.to_string().len() > 65_536 {
            return Err(ClientError::new("The launch credentials are too large. Keep the total below 64 KB."));
        }
        Ok(Some(payload))
    }
}
