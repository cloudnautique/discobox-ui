//! Counts for the scheduled reads belonging to a computer in this app session.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReadCounts {
    pub in_flight: u64,
    pub finished: u64,
    pub cancelled: u64,
}

impl ReadCounts {
    pub fn start(&mut self) {
        self.in_flight += 1;
    }

    pub fn finish(&mut self) {
        self.in_flight -= 1;
        self.finished += 1;
    }

    // The result is discarded when its connection generation is retired.
    pub fn retire(&mut self) {
        self.cancelled += std::mem::take(&mut self.in_flight);
    }
}
