//! The server's refusals, as sentences a person can read.

/// The reason inside the `{"error": "..."}` envelope every hop answers with.
pub fn server_error_message(body: &[u8]) -> String {
    #[derive(serde::Deserialize)]
    struct Wrapped {
        error: String,
    }
    let message = match serde_json::from_slice::<Wrapped>(body) {
        Ok(w) if !w.error.trim().is_empty() => w.error.trim().to_string(),
        _ => String::from_utf8_lossy(body).trim().to_string(),
    };
    calm_refusal(message)
}

/// What the server says when the caller's own identity isn't allowed to do something, as a
/// sentence a person can read. A box (or a manager) that this sign-in doesn't lead answers
/// `direct parent permission required: … run \`discobox adopt …\``, and a sign-in that lacks a role
/// answers `sandbox role permission required for GET /projects/…`. Both are about who is asking, so
/// the page that shows them says so calmly instead of printing a CLI hint nobody here can run.
pub(super) fn calm_refusal(message: String) -> String {
    calm_refusal_in(message, crate::hosts::own_box_id())
}

/// What a box is told when it asks the server to open itself.
pub const OWN_BOX: &str = "A task can\u{2019}t open itself through the server.";

pub(super) fn calm_refusal_in(message: String, own: Option<&str>) -> String {
    if message.contains("direct parent permission required") && own.is_some_and(|own| message.contains(own)) {
        OWN_BOX.to_owned()
    } else if message.contains("direct parent permission required") {
        "This sign-in doesn\u{2019}t lead this task, so Discobox can\u{2019}t open it from here.".to_owned()
    } else if message.contains("role permission required") {
        "This sign-in isn\u{2019}t allowed to read that here.".to_owned()
    } else {
        message
    }
}
