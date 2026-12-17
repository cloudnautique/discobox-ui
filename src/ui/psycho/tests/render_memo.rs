//! `PsychoUi::render` turns a model into JSON only when the script must draw it again.

use super::*;
use crate::theme::Palette;
use crate::ui::psycho::shell::ShellSidebarModel;
use std::cell::{Cell, RefCell};

/// The demo's sidebar model, made unreadable on demand: its hash stays that of the model.
struct Probe<'a>(&'a ShellSidebarModel, bool);

impl Hash for Probe<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
        self.1.hash(state);
    }
}

impl Serialize for Probe<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.1 { self.0.serialize(serializer) } else { Err(serde::ser::Error::custom("a map key that isn't text")) }
    }
}

thread_local! {
    static MODEL: RefCell<Option<ShellSidebarModel>> = const { RefCell::new(None) };
    static READABLE: Cell<bool> = const { Cell::new(true) };
    static DRAWN: Cell<usize> = const { Cell::new(0) };
}

/// A window that draws only the sidebar, from the model in `MODEL`.
fn probe(s: &State, _: &mut rune::Cx<State>) -> El {
    DRAWN.set(DRAWN.get() + 1);
    MODEL.with_borrow(|m| {
        let model = m.as_ref().expect("a model to draw");
        let render = || s.psycho.render("shellSidebar", &Probe(model, READABLE.get()), &Palette::new(true));
        crate::ui::psycho::with_slots(vec![("side-search".to_owned(), rune::text("Find a task"))], render)
    })
}

/// Draws the window again, as a frame after any change would, and says how many models that
/// turned into JSON.
fn redraw(rt: &mut Runtime<State>, at: f64) -> usize {
    let (before, drawn) = (SERIALISED.get(), DRAWN.get());
    rt.invalidate();
    rt.frame(at);
    assert_eq!(DRAWN.get(), drawn + 1, "the view ran");
    SERIALISED.get() - before
}

fn runtime(readable: bool) -> Runtime<State> {
    let s = demo("demo-ui");
    MODEL.set(Some(crate::ui::psycho::shell::model(&s, false)));
    READABLE.set(readable);
    Runtime::new(s, probe, (320.0, 850.0), Env::new(true, 1.0))
}

#[test]
fn a_second_render_of_an_equal_model_serialises_nothing() {
    let mut rt = runtime(true);
    assert_eq!(redraw(&mut rt, 0.0), 1, "the first render is a miss");
    assert!(rt.a11y_json().contains("Find a task"), "the sidebar is drawn");
    assert_eq!(redraw(&mut rt, 1.0), 0, "an equal model is a hit");
    // A different model is a miss again.
    MODEL.with_borrow_mut(|m| m.as_mut().unwrap().home = !m.as_ref().unwrap().home);
    assert_eq!(redraw(&mut rt, 2.0), 1);
}

#[test]
fn a_model_that_cant_become_json_says_so_every_time() {
    let mut rt = runtime(false);
    for at in 0..3 {
        redraw(&mut rt, f64::from(at));
        let a11y = rt.a11y_json();
        assert!(a11y.contains("The shellSidebar view couldn’t be drawn"), "frame {at}: {a11y}");
        assert!(a11y.contains("its data can’t be read: a map key that isn't text"), "frame {at}");
    }
    // Readable again, it draws.
    READABLE.set(true);
    assert_eq!(redraw(&mut rt, 3.0), 1);
    assert!(rt.a11y_json().contains("Find a task"));
}
