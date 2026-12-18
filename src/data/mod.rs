//! The data layer's shared parts: what every feature that keeps a server resource fresh needs,
//! and nothing about any one resource. The transports (`client`) and the typed calls (`api`) sit
//! beside it; features (`features/*`) use all three and the views use none (docs/ARCHITECTURE.md §8).

pub mod channel;
pub mod poll;

pub use poll::{Every, Poll, Presence, REFUSED_SECONDS};

#[cfg(test)]
mod layers;
