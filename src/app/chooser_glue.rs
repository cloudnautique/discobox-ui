//! `State`'s side of the chooser feature (`features/chooser`).

use super::{BoxRef, ChooserRow, State};

impl State {
    pub fn open_chooser(&mut self) {
        let v = crate::view!(self);
        self.chooser.open(&v);
    }

    pub fn close_chooser(&mut self) {
        self.chooser.close();
    }

    /// The chooser's boxes, ranked.
    pub fn chooser_rows(&self) -> Vec<ChooserRow<'_>> {
        self.chooser.rows(&self.view())
    }

    pub fn sync_chooser_selection(&mut self) {
        let v = crate::view!(self);
        self.chooser.sync(&v);
    }

    pub fn chooser_move(&mut self, delta: i32) {
        let v = crate::view!(self);
        self.chooser.move_by(&v, delta);
    }

    /// ↵: open the highlighted box.
    pub fn chooser_choose(&mut self) {
        let mut cx = crate::cx!(self);
        self.chooser.choose(&mut cx);
        self.settle();
    }

    pub fn chooser_pick(&mut self, target: BoxRef) {
        let mut cx = crate::cx!(self);
        self.chooser.pick(&mut cx, target);
        self.settle();
    }
}
