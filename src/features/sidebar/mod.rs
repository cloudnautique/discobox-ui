//! The sidebar's own state: the drag of its resize handle (how wide it may be is `resize`), and the
//! order boxes sort in (`order`).

mod order;
pub(crate) mod resize;

pub use order::natural_cmp;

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
