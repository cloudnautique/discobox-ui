//! Which step of connecting failed, in words a person can send back: the key store, the route,
//! enrollment or sign-in, or the server saying no. Shown by Settings › Diagnostics, the
//! connection banner and Test Connection.

use super::endpoint::Endpoint;
use crate::client::{ClientError, ErrorKind};

/// The step of connecting that went wrong, in the order they happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// Reading the desktop key from the OS secure store (the Keychain on a Mac, which the Swift
    /// app shares).
    KeyRead,
    /// Creating the desktop key: the lock, writing it to the store, confirming it was kept.
    KeyCreate,
    /// Importing the CLI's key (`iroh/id_ed25519`) into an empty store.
    KeyImport,
    /// Reaching the server: socket, named pipe, HTTPS or iroh, and trusting its certificate.
    Route,
    /// The server was reached but doesn't know this computer's key, or the sign-in failed.
    Enrollment,
    /// The server answered and said no.
    Refused,
    /// Anything else.
    Other,
}

impl Step {
    pub fn title(self) -> &'static str {
        match self {
            Step::KeyRead => "Key store: reading the key",
            Step::KeyCreate => "Key store: creating the key",
            Step::KeyImport => "Key store: importing the CLI key",
            Step::Route => "Route: reaching the server",
            Step::Enrollment => "Enrollment or sign-in",
            Step::Refused => "The server refused the request",
            Step::Other => "Something else",
        }
    }

    /// Of an error: what it was tagged with, else what its kind and status say.
    pub fn of(error: &ClientError) -> Step {
        if let Some(step) = error.step {
            return step;
        }
        match (error.kind, error.http_status) {
            (ErrorKind::Transport | ErrorKind::Certificate, _) => Step::Route,
            (_, Some(401)) | (ErrorKind::Unauthorized, None) => Step::Enrollment,
            (_, Some(_)) => Step::Refused,
            _ => Step::Other,
        }
    }
}

/// How the address is reached, for the line "Route tried".
pub fn route(address: &str) -> String {
    match Endpoint::parse(address) {
        Ok(Endpoint::Unix(path)) => format!("local socket {}", path.display()),
        Ok(Endpoint::Npipe(name)) => format!("named pipe {name}"),
        Ok(Endpoint::Http(url)) if url.starts_with("http://") => format!("HTTP {url}"),
        Ok(Endpoint::Http(url)) => format!("HTTPS {url}"),
        Ok(Endpoint::Iroh { peer, addrs }) => {
            let direct = if addrs.is_empty() {
                "via relay".to_owned()
            } else {
                format!("direct {}", addrs.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))
            };
            format!("iroh to peer {} ({direct})", peer.short())
        }
        Ok(Endpoint::Named { name, .. }) => format!("iroh, by the name {name}"),
        Err(why) => format!("{address} ({why})"),
    }
}

/// The text to read, and to send back when something fails.
pub fn report(address: &str, error: &ClientError) -> String {
    let status = error.http_status.map(|s| format!("\nHTTP status: {s}")).unwrap_or_default();
    format!(
        "Step that failed: {}\nRoute tried: {}\nError: {}{status}",
        Step::of(error).title(),
        route(address),
        error.message
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(kind: ErrorKind, status: Option<u16>) -> ClientError {
        ClientError { message: "boom".into(), kind, http_status: status, step: None }
    }

    #[test]
    fn each_failure_names_its_step() {
        assert_eq!(Step::of(&err(ErrorKind::Transport, None)), Step::Route);
        assert_eq!(Step::of(&err(ErrorKind::Certificate, None)), Step::Route);
        assert_eq!(Step::of(&err(ErrorKind::Unauthorized, Some(401))), Step::Enrollment);
        assert_eq!(Step::of(&err(ErrorKind::Unauthorized, Some(403))), Step::Refused);
        assert_eq!(Step::of(&err(ErrorKind::Other, Some(500))), Step::Refused);
        assert_eq!(Step::of(&err(ErrorKind::Other, None)), Step::Other);
        for step in [Step::KeyRead, Step::KeyCreate, Step::KeyImport, Step::Enrollment] {
            let tagged = ClientError { step: Some(step), ..err(ErrorKind::Other, None) };
            assert_eq!(Step::of(&tagged), step, "a tagged step wins over the kind");
        }
    }

    #[test]
    fn the_route_says_how_the_address_was_reached() {
        assert_eq!(route("unix:///run/discobox/server.sock"), "local socket /run/discobox/server.sock");
        assert_eq!(route("https://lab.example.com:8443"), "HTTPS https://lab.example.com:8443");
        assert!(route("npipe:///discobox").starts_with("named pipe "));
        assert!(route("not an address").contains("not an address"));
    }

    #[test]
    fn the_report_has_the_step_the_route_and_the_error() {
        let text = report("https://lab.example.com", &err(ErrorKind::Transport, None));
        assert_eq!(
            text,
            "Step that failed: Route: reaching the server\nRoute tried: HTTPS https://lab.example.com\nError: boom"
        );
        let text = report("https://lab.example.com", &err(ErrorKind::Unauthorized, Some(403)));
        assert!(text.contains("The server refused the request") && text.ends_with("HTTP status: 403"));
    }
}
