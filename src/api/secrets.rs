//! The computer's stored credentials: listing, making, renewing and deleting them.

use super::{Api, ApiError, Result};
use crate::client::{Operation, Request};
use serde_json::Value;
use zeroize::Zeroizing;

/// A stored credential as the server describes it (never its value).
#[derive(Clone, Debug)]
pub struct Secret {
    raw: Value,
}

impl Secret {
    pub fn id(&self) -> &str {
        self.raw["id"].as_str().unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        self.raw["name"].as_str().unwrap_or_default()
    }

    /// The server's own name for what it is (`github`), when it has one.
    pub fn well_known(&self) -> &str {
        self.raw["wellKnownId"].as_str().unwrap_or_default()
    }

    /// The rest of what the server said, for the parts that read it as it is.
    pub fn json(&self) -> &Value {
        &self.raw
    }

    pub fn into_json(self) -> Value {
        self.raw
    }
}

pub struct Secrets<'a> {
    api: &'a Api,
}

/// The list under `key`. A server that leaves an empty list out is read as empty; an answer that
/// isn't an object, or whose `key` isn't a list, is an error rather than "no secrets".
fn array_of(v: &Value, key: &str) -> Result<Vec<Value>> {
    match v.as_object().map(|o| o.get(key)) {
        Some(None | Some(Value::Null)) => Ok(Vec::new()),
        Some(Some(Value::Array(items))) => Ok(items.clone()),
        _ => Err(ApiError::unreadable("the answer wasn’t a list of secrets")),
    }
}

impl<'a> Secrets<'a> {
    pub(super) fn new(api: &'a Api) -> Secrets<'a> {
        Secrets { api }
    }

    fn request(&self, op: Operation) -> Request {
        Request::new(op).project(self.api.project())
    }

    fn call(&self, request: &Request) -> Result<Vec<u8>> {
        self.api.client().perform(request).map_err(ApiError::of)
    }

    pub fn list(&self) -> Result<Vec<Secret>> {
        let body = self.call(&self.request(Operation::Secrets))?;
        let v: Value = serde_json::from_slice(&body).map_err(|_| ApiError::unreadable("the answer wasn’t readable"))?;
        Ok(array_of(&v, "secrets")?.into_iter().map(|raw| Secret { raw }).collect())
    }

    /// The server's record of secrets it refused.
    pub fn rejections(&self) -> Result<Vec<Value>> {
        let body = self.call(&self.request(Operation::SecretRejections))?;
        let v: Value = serde_json::from_slice(&body).map_err(|_| ApiError::unreadable("the answer wasn’t readable"))?;
        array_of(&v, "secretRejections")
    }

    /// One secret's metadata. An empty answer is `{}`.
    pub fn details(&self, id: &str) -> Result<Value> {
        self.metadata(Operation::CredentialDetails, id, None)
    }

    /// Changes a secret's limits; `payload` names the secret as the person saw it and the new limits.
    /// The answer is the secret's metadata as it is now.
    pub fn update_limits(&self, id: &str, payload: Value) -> Result<Value> {
        self.metadata(Operation::UpdateSecretLimits, id, Some(payload))
    }

    fn metadata(&self, op: Operation, id: &str, payload: Option<Value>) -> Result<Value> {
        let mut request = self.request(op);
        request.secret_id = Some(id.to_owned());
        request.payload = payload;
        let body = self.call(&request)?;
        if body.is_empty() {
            return Ok(serde_json::json!({}));
        }
        crate::client::decode(op, &body).map_err(ApiError::unreadable_error)
    }

    /// The project's secrets, each read as the caller's own row type.
    pub fn rows<T: serde::de::DeserializeOwned>(&self) -> Result<Vec<T>> {
        #[derive(serde::Deserialize)]
        struct Rows<T> {
            secrets: Option<Vec<T>>,
        }
        let body = self.call(&self.request(Operation::Secrets))?;
        let rows: Rows<T> =
            serde_json::from_slice(&body).map_err(|_| ApiError::unreadable("the answer wasn’t readable"))?;
        Ok(rows.secrets.unwrap_or_default())
    }

    /// Makes a secret from its description and value. Returns its id when the server said which.
    pub fn create(&self, description: Value, value: Zeroizing<String>) -> Result<Option<String>> {
        let mut request = self.request(Operation::CreateSecret);
        request.payload = Some(description);
        request.sensitive_value = Some(value);
        let body = self.call(&request)?;
        Ok(serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["id"].as_str().map(str::to_owned)))
    }

    /// Renews a secret's value where it is, so everything bound to it keeps working.
    pub fn rotate(&self, id: &str, description: Value, value: Zeroizing<String>) -> Result<()> {
        let mut request = self.request(Operation::RotateToken);
        request.secret_id = Some(id.to_owned());
        request.payload = Some(description);
        request.sensitive_value = Some(value);
        self.call(&request).map(drop)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let mut request = self.request(Operation::DeleteSecret);
        request.secret_id = Some(id.to_owned());
        self.call(&request).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::array_of;
    use serde_json::json;

    #[test]
    fn a_wrong_shaped_answer_is_an_error_not_an_empty_list() {
        assert_eq!(array_of(&json!({"secrets": [{"id": "a"}]}), "secrets").unwrap().len(), 1);
        assert!(array_of(&json!({"secrets": []}), "secrets").unwrap().is_empty());
        assert!(array_of(&json!({}), "secrets").unwrap().is_empty(), "a left-out empty list is empty");
        assert!(array_of(&json!({"secrets": "nope"}), "secrets").is_err());
        assert!(array_of(&json!({"secret": []}), "secrets").unwrap().is_empty());
        assert!(array_of(&json!([1, 2]), "secrets").is_err());
        assert!(array_of(&json!("x"), "secrets").is_err());
    }
}
