//! Selecting in the new shell's sidebar reaches only the rows it draws (cx:t69).

use super::*;

fn shell() -> State {
    let prefs = Prefs::default();
    connected(vec![demo_host("local", "This Computer")], prefs)
}
