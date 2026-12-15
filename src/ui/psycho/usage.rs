//! A number a model can hold and still be memoized by hash.

use serde::Serialize;

/// A float that hashes by its bits, so a model holding one can still be memoized by hash.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Number(pub f64);

impl std::hash::Hash for Number {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}
