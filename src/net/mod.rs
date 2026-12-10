//! Reaching Discobox servers the way the `discobox` CLI does: its configuration files, its
//! address grammar, and its transports (local socket, named pipe, HTTPS, iroh).

pub mod config;
pub mod diagnosis;
pub mod endpoint;
pub mod identity;
pub mod iroh;
pub mod paths;
pub mod peerid;
pub mod reachability;
pub mod transport;
