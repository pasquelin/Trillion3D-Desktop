//! When the system holds the text of a bubble, over a double of the desktop.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use t3dd_base::Nanos;
use t3dd_base::test_support::allocations_of;
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    HeaderWindow, HeaderWindows, LogicalKey, NamedKey, NativeWindowId, PlatformEvent, WheelUnit,
    WindowFrame, WindowId,
};

use super::{TipDesk, TipsLine};
use crate::popup::tests::windows;
use crate::settings::Values;
use crate::shell::SystemPart;
use crate::shell::alert::tests::StillWindow;
use crate::state::Shared;
use crate::tip::TipShared;

/// The system of the tests: where the pointer is, and each text given or taken back.
#[derive(Clone, Default)]
struct Double {
    pointer_px: Rc<Cell<Option<[f64; PAIR_PARTS]>>>,
    given: Rc<RefCell<Vec<Option<String>>>>,
    asked: Rc<Cell<usize>>,
    gone: Rc<Cell<bool>>,
    refuses: Rc<Cell<bool>>,
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        (!self.gone.get()).then_some(&StillWindow as &dyn HeaderWindow)
    }
    fn asked(&self, _: WindowId) -> bool {
        false
    }
    fn frame_of(&mut self, _: WindowId) -> Option<WindowFrame> {
        None
    }
}

impl TipDesk for Double {
    fn give(&self, _: &dyn HeaderWindow, text: Option<&str>) -> bool {
        self.given.borrow_mut().push(text.map(str::to_owned));
        !self.refuses.get()
    }
    fn pointer_px(&self, _: &dyn HeaderWindow) -> Option<[f64; PAIR_PARTS]> {
        self.asked.set(self.asked.get() + 1);
        self.pointer_px.get()
    }
}

struct Bench {
    line: TipsLine,
    tips: Arc<TipShared>,
    shared: Arc<Shared>,
    desk: Double,
    window: WindowId,
}

const NATIVE: NativeWindowId = NativeWindowId(1);
const SAVE: Rect = Rect::of([10.0, 10.0, 100.0, 20.0]);
const LOAD: Rect = Rect::of([10.0, 40.0, 100.0, 20.0]);
const ON_SAVE: Option<[f64; PAIR_PARTS]> = Some([50.0, 20.0]);
const ON_LOAD: Option<[f64; PAIR_PARTS]> = Some([50.0, 50.0]);

const PRESS: PlatformEvent<'static> = PlatformEvent::MouseButton {
    window: NATIVE,
    button: 0,
    down: true,
};

const fn wheel(lines: f64) -> PlatformEvent<'static> {
    PlatformEvent::Wheel {
        window: NATIVE,
        delta: [0.0, lines],
        unit: WheelUnit::Lines,
    }
}

const fn key(synthetic: bool) -> PlatformEvent<'static> {
    PlatformEvent::Key {
        window: NATIVE,
        code: None,
        logical: LogicalKey::Named(NamedKey::Escape),
        down: true,
        repeat: false,
        synthetic,
    }
}

impl Bench {
    fn new() -> Self {
        let (client, windows) = windows(1);
        let tips = Arc::<TipShared>::default();
        let shared = Arc::new(Shared::new(client.slots(), Values::default()));
        let desk = Double::default();
        let line = TipsLine::new(
            Arc::clone(&tips),
            Arc::clone(&shared),
            Box::new(desk.clone()),
        );
        Self {
            line,
            tips,
            shared,
            desk,
            window: windows[0],
        }
    }

    /// The pointer at `at`, and one turn: what the system was given.
    fn at(&mut self, at: Option<[f64; PAIR_PARTS]>) -> Vec<Option<String>> {
        self.desk.pointer_px.set(at);
        self.line.serve(&mut self.desk.clone(), Nanos(0));
        self.given()
    }

    fn given(&self) -> Vec<Option<String>> {
        core::mem::take(&mut *self.desk.given.borrow_mut())
    }
}

fn text(said: &str) -> Option<String> {
    Some(said.to_owned())
}

/// Given as the pointer comes on its part, once, and taken back as it leaves; another part takes the one
/// before back first. Faults seen failing: the text left as the pointer leaves; the one of the part
/// before left under the new one.
#[test]
fn system_tip_follows_its_rect() {
    let mut bench = Bench::new();
    assert!(bench.tips.set(bench.window, SAVE, "Save"));
    assert_eq!(bench.at(ON_LOAD), []);
    assert_eq!(bench.at(ON_SAVE), [text("Save")]);
    assert_eq!(bench.at(ON_SAVE), [], "it has it already");
    assert_eq!(bench.at(ON_LOAD), [None]);
    assert_eq!(bench.at(None), [], "taken back once");
    assert_eq!(bench.at(ON_SAVE), [text("Save")]);
    // The same words for another part are another bubble.
    assert!(bench.tips.set(bench.window, LOAD, "Save"));
    assert_eq!(bench.at(ON_LOAD), [None, text("Save")]);
    // Other words for the same part change where they show.
    assert!(bench.tips.set(bench.window, LOAD, "Load"));
    assert_eq!(bench.at(ON_LOAD), [text("Load")]);
    assert!(bench.tips.clear(bench.window));
    assert_eq!(bench.at(ON_LOAD), [None]);
    assert!(!bench.tips.any());
}

/// The view of a window keeps no text of ours once the window is let go, be it closed or given back to the
/// program that lent it. Fault seen failing: the text left on the view.
#[test]
fn system_tip_released_with_its_window() {
    let mut bench = Bench::new();
    let window = bench.window;
    let _ = bench.tips.set(window, SAVE, "Save");
    assert_eq!(bench.at(ON_SAVE), [text("Save")]);
    bench.line.closing(window);
    bench.line.let_go(window, &StillWindow);
    bench.line.closed(window);
    assert_eq!(bench.given(), [None]);
    assert!(!bench.tips.any());
    // One whose window went without a word is let go too.
    let _ = bench.tips.set(window, SAVE, "Save");
    bench.desk.gone.set(true);
    assert_eq!(bench.at(ON_SAVE), []);
    assert!(!bench.tips.any());
}

/// As the bubble the interface draws. Fault seen failing: shown again at the next turn.
#[test]
fn a_press_the_wheel_or_a_key_puts_the_bubble_away_until_the_pointer_leaves() {
    let mut bench = Bench::new();
    let _ = bench.tips.set(bench.window, SAVE, "Save");
    for event in [PRESS, wheel(1.0), key(false)] {
        assert_eq!(bench.at(ON_SAVE), [text("Save")]);
        bench.line.event(Some(bench.window), &event);
        assert_eq!(bench.at(ON_SAVE), [None], "{event:?}");
        assert_eq!(bench.at(ON_SAVE), []);
        // Words that change under it do not bring it back.
        let _ = bench.tips.set(bench.window, SAVE, "Saved");
        let _ = bench.tips.set(bench.window, SAVE, "Save");
        assert_eq!(bench.at(ON_SAVE), []);
        assert_eq!(bench.at(ON_LOAD), []);
    }
    assert_eq!(bench.at(ON_SAVE), [text("Save")]);
    for event in [wheel(0.0), key(true)] {
        bench.line.event(Some(bench.window), &event);
        assert_eq!(bench.at(ON_SAVE), [], "{event:?}");
    }
}

/// With no bubble asked, a turn and an event ask nothing of the system; the same bubble asked at each turn
/// is given once and allocates nothing. Fault seen failing: taken for another at each turn.
#[test]
fn no_bubble_asked_costs_nothing() {
    let mut bench = Bench::new();
    let mut desk = bench.desk.clone();
    let counted = allocations_of!(|| {
        bench.line.event(Some(bench.window), &PRESS);
        bench.line.serve(&mut desk, Nanos(0));
    });
    assert_eq!((counted, bench.desk.asked.get()), (0, 0));
    assert_eq!(bench.line.due(), None);
    let _ = bench.tips.set(bench.window, SAVE, "Save");
    let _ = bench.at(ON_SAVE);
    let counted = allocations_of!(|| {
        assert!(!bench.tips.set(bench.window, SAVE, "Save"));
        bench.line.serve(&mut desk, Nanos(0));
    });
    assert_eq!(counted, 0);
}

/// Fault seen failing: the line ended with the text left on the window.
#[test]
fn the_module_stopped_takes_the_bubbles_back() {
    let mut bench = Bench::new();
    let _ = bench.tips.set(bench.window, SAVE, "Save");
    let _ = bench.at(ON_SAVE);
    bench.shared.stopping.store(true, Ordering::Release);
    assert_eq!(bench.at(ON_SAVE), [None]);
    assert!(bench.line.ended() && !bench.tips.any());
}

/// One the system refuses is asked once by visit of the pointer. Fault seen failing: asked at each turn.
#[test]
fn a_bubble_refused_is_not_asked_for_ever() {
    let mut bench = Bench::new();
    bench.desk.refuses.set(true);
    let _ = bench.tips.set(bench.window, SAVE, "Save");
    assert_eq!(bench.at(ON_SAVE), [text("Save")]);
    assert_eq!(bench.at(ON_SAVE), []);
}
