//! The sidebar's own state: the drag of its resize handle (how wide it may be is `resize`).
//! `rows` says which managers it draws, and `order` how they sort. It reads the computers through
//! a `View`; nothing here changes them. Tasks have their own page (`features::taskboard`).

mod order;
pub(crate) mod resize;
mod rows;

pub use order::natural_cmp;
#[cfg(test)]
pub(crate) use rows::LISTED;
pub use rows::Listing;

#[derive(Default)]
pub struct Sidebar {
    /// The width at the start of a drag of the resize handle.
    resize_origin: Option<f32>,
}

impl Sidebar {
    pub fn resize_origin(&self) -> Option<f32> {
        self.resize_origin
    }

    pub fn set_resize_origin(&mut self, origin: Option<f32>) {
        self.resize_origin = origin;
    }
}
