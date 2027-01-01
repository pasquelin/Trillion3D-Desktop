//! The line of the headers whose buttons are drawn, over a window and a clock the tests hold; what
//! the desktop says, out of its words. On every target: no call to a system.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use raw_window_handle::WindowHandle;
use t3dd_base::Nanos;
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    CursorIcon, DisplayKey, HeaderLine, HeaderMoment, HeaderPress, HeaderSide, HeaderWindow,
    HeaderWindows, SystemButtonsRow, WindowButton, WindowEdge, WindowError, WindowId, WindowPart,
    WindowPartWriter, WindowPartZone,
};

use super::caption::{SystemCaption, SystemHabits};
use super::line::DrawnLine;
use crate::desktop::{DesktopChoices, DesktopKey, DesktopSource, DesktopValue};
use crate::settings::{ButtonsDrawnBy, HeaderClick, Values};
use crate::state::{ButtonsPlace, DrawnButtons, InterfaceBecause, Shared, SystemButtonsState};

/// The window of the tests: 640 by 480 points, at a scale of two.
const SCALE: f64 = 2.0;
const SIZE_PX: [u32; PAIR_PARTS] = [1280, 960];

const ROW: SystemButtonsRow = SystemButtonsRow {
    top_pt: 8.0,
    height_pt: 28.0,
    left_pt: 10.0,
};

/// Points of the window, by the default layout `:minimize,maximize,close`.
const MINIMIZE: [f64; PAIR_PARTS] = [555.0, 20.0];
const MAXIMIZE: [f64; PAIR_PARTS] = [585.0, 20.0];
const CLOSE: [f64; PAIR_PARTS] = [615.0, 20.0];
const DRAG: [f64; PAIR_PARTS] = [300.0, 20.0];
/// Fixed (test): how far a press is pulled, past a click, in points; and what it asks then of a window
/// at the corner of the screen.
const PULLED_PT: f64 = 12.0;
const PULLED: [HeaderPress; PAIR_PARTS] = [
    HeaderPress::Taken,
    HeaderPress::DragFrom([(PULLED_PT * SCALE) as i32, 0]),
];
const MENU: [f64; PAIR_PARTS] = [20.0, 20.0];
const CONTENT: [f64; PAIR_PARTS] = [300.0, 200.0];

#[derive(Clone, Default)]
struct Double {
    full_screen: Rc<Cell<bool>>,
    maximized: Rc<Cell<bool>>,
    unfocused: Rc<Cell<bool>>,
    fixed: Rc<Cell<bool>>,
    /// The system does not say whether it has a menu.
    silent: Rc<Cell<bool>>,
    larger_px: Rc<Cell<u32>>,
    /// The button the project takes from the person.
    refused: Rc<Cell<Option<WindowButton>>>,
    dark: Rc<Cell<Option<bool>>>,
    /// How many times it was asked whether it is maximised.
    reads: Rc<Cell<u32>>,
    /// The pointer in it, then its corner, where the system reads them together.
    under_px: Rc<Cell<Option<[[i32; PAIR_PARTS]; PAIR_PARTS]>>>,
}

impl HeaderWindow for Double {
    fn handle(&self) -> Option<WindowHandle<'_>> {
        None
    }
    fn scale(&self) -> f64 {
        SCALE
    }
    fn full_screen(&self) -> bool {
        self.full_screen.get()
    }
    fn maximized(&self) -> bool {
        self.reads.set(self.reads.get() + 1);
        self.maximized.get()
    }
    fn display(&self) -> Option<DisplayKey> {
        None
    }
    fn size_px(&self) -> Option<[u32; PAIR_PARTS]> {
        Some(SIZE_PX.map(|side| side + self.larger_px.get()))
    }
    fn focused(&self) -> bool {
        !self.unfocused.get()
    }
    fn resizable(&self) -> bool {
        !self.fixed.get()
    }
    fn allows(&self, button: WindowButton) -> bool {
        self.refused.get() != Some(button)
    }
    fn dark(&self) -> Option<bool> {
        self.dark.get()
    }
    fn has_menu(&self) -> Option<bool> {
        (!self.silent.get()).then(|| !self.fixed.get())
    }
    fn pointer_and_corner_px(&self) -> Option<[[i32; PAIR_PARTS]; PAIR_PARTS]> {
        self.under_px.get()
    }
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        Some(self)
    }
    fn asked(&self, _: WindowId) -> bool {
        false
    }
}

/// What the system was asked last of its own buttons.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
enum Asked {
    #[default]
    Nothing,
    Draws {
        header_px: u32,
    },
    Leaves {
        maximize_px: Option<Rect>,
    },
}

/// Where the system of the tests draws its buttons, in pixels.
const SYSTEM_PX: Rect = Rect::of([1000.0, 0.0, 276.0, 60.0]);

/// A system that draws its buttons itself, or refuses to.
#[derive(Clone, Default)]
struct System {
    asked: Rc<Cell<Asked>>,
    refuses: Rc<Cell<bool>>,
    /// How many windows were given back, and whether the whole was.
    forgotten: Rc<Cell<u32>>,
    dropped: Rc<Cell<bool>>,
    habits: Rc<Cell<Option<SystemHabits>>>,
}

impl SystemCaption for System {
    fn draw(&mut self, _: WindowId, _: &dyn HeaderWindow, header_px: u32) -> Option<Rect> {
        self.asked.set(Asked::Draws { header_px });
        (!self.refuses.get()).then_some(SYSTEM_PX)
    }
    fn leave(&mut self, _: WindowId, _: &dyn HeaderWindow, maximize_px: Option<Rect>) {
        self.asked.set(Asked::Leaves { maximize_px });
    }
    fn habits(&self, _: &dyn HeaderWindow) -> Option<SystemHabits> {
        self.habits.get()
    }
    fn forget(&mut self, _: WindowId) {
        self.forgotten.set(self.forgotten.get() + 1);
    }
}

impl Drop for System {
    fn drop(&mut self) {
        self.dropped.set(true);
    }
}

/// One window over the line, its header zoned: a menu, then a part that drags.
struct Held {
    line: DrawnLine,
    window: Double,
    id: WindowId,
    shared: Arc<Shared>,
    now: Rc<Cell<u64>>,
    told: Rc<Cell<u32>>,
    asked_desktop: Rc<Cell<u32>>,
}

impl Held {
    fn new() -> Self {
        Self::on(None)
    }

    /// The same, on a system that draws its own buttons.
    fn on(system: Option<System>) -> Self {
        let id = WindowId::parse("0v1").unwrap_or_else(|_| panic!("a window"));
        let shared = Arc::new(Shared::new(1, Values::default()));
        let (now, told, asked_desktop) = <(Rc<Cell<u64>>, Rc<Cell<u32>>, Rc<Cell<u32>>)>::default();
        let (tell, clock, desktop) = (Rc::clone(&told), Rc::clone(&now), Rc::clone(&asked_desktop));
        let mut line = DrawnLine::new(
            Arc::clone(&shared),
            Box::new(move |_| tell.set(tell.get() + 1)),
            Box::new(move || desktop.set(desktop.get() + 1)),
            Box::new(move || Nanos(clock.get() * 1_000_000)),
        );
        if let Some(system) = system {
            line = line.over(Box::new(system));
        }
        let _none = shared.ask_row(id, Some(ROW));
        let slots = core::num::NonZeroUsize::MIN.saturating_add(1);
        let mut writer = WindowPartWriter::new(slots, 4);
        let zone = |part, left, width| WindowPartZone {
            part,
            rect_px: Rect {
                left,
                top: 0.0,
                width,
                height: 88.0,
            },
        };
        let _published = writer.publish(&[
            zone(WindowPart::Drag, 0.0, 1280.0),
            zone(WindowPart::WindowMenu, 0.0, 80.0),
        ]);
        shared.say_parts(id, Arc::clone(writer.cell()));
        let window = Double::default();
        line.moment(id, HeaderMoment::Opened, &window, Nanos(0));
        Self {
            line,
            window,
            id,
            shared,
            now,
            told,
            asked_desktop,
        }
    }

    fn over(&mut self, at_pt: [f64; PAIR_PARTS]) {
        let at = at_pt.map(|part| part * SCALE);
        self.line.pointer(self.id, Some(at), &self.window);
    }

    fn press(&mut self, at_pt: [f64; PAIR_PARTS]) -> HeaderPress {
        self.over(at_pt);
        self.line.pressed(self.id, &self.window)
    }

    /// A press at `at_pt`, then the pointer moved with it past a click: what each asked.
    fn pulls(&mut self, at_pt: [f64; PAIR_PARTS]) -> [HeaderPress; PAIR_PARTS] {
        let pressed = self.press(at_pt);
        let at = [at_pt[0] + PULLED_PT, at_pt[1]].map(|part| part * SCALE);
        [pressed, self.line.pointer(self.id, Some(at), &self.window)]
    }

    fn release(&mut self, at_pt: [f64; PAIR_PARTS]) -> HeaderPress {
        self.over(at_pt);
        self.line.released(self.id, &self.window)
    }

    fn click(&mut self, at_pt: [f64; PAIR_PARTS]) -> HeaderPress {
        assert_eq!(self.press(at_pt), HeaderPress::Taken, "nothing yet");
        self.release(at_pt)
    }

    fn state(&self) -> SystemButtonsState {
        self.shared.state(self.id).unwrap_or_default()
    }

    fn drawn(&self) -> DrawnButtons {
        self.state().drawn.unwrap_or_else(|| panic!("drawn"))
    }

    fn values(&self, change: impl FnOnce(&mut Values)) {
        let mut values = Values::clone(&self.shared.values.load());
        change(&mut values);
        self.shared.values.store(Arc::new(values));
    }

    fn desktop(&self, change: impl FnOnce(&mut DesktopChoices)) {
        let mut choices = DesktopChoices::clone(&self.shared.desktop.choices());
        change(&mut choices);
        self.shared.desktop.say(choices);
    }

    fn changed(&mut self) {
        let changed = HeaderMoment::Changed;
        self.line.moment(self.id, changed, &self.window, Nanos(0));
    }

    fn turn(&mut self) {
        self.line.serve(&mut self.window.clone(), Nanos(0));
    }
}

fn layout(held: &Held) -> String {
    let drawn = held.drawn();
    let side = |side| {
        let on = drawn
            .buttons
            .iter()
            .flatten()
            .filter(|one| one.side == side);
        on.map(|one| one.button.name())
            .collect::<Vec<_>>()
            .join(",")
    };
    format!("{}:{}", side(HeaderSide::Left), side(HeaderSide::Right))
}

/// Fault posed: a button that acts as it goes down → the first look is red; one that acts wherever
/// the pointer comes up → the third.
#[test]
fn a_button_acts_as_it_comes_up_over_itself() {
    let mut held = Held::new();
    assert_eq!(held.click(CLOSE), HeaderPress::Close);
    assert_eq!(held.click(MAXIMIZE), HeaderPress::ToggleMaximized);
    assert_eq!(held.press(CLOSE), HeaderPress::Taken);
    held.over(CONTENT);
    assert_eq!(
        held.drawn().pressed,
        Some(WindowButton::Close),
        "held still"
    );
    assert_eq!(
        held.release(CONTENT),
        HeaderPress::Taken,
        "changed one's mind"
    );
    assert_eq!(held.press(CLOSE), HeaderPress::Taken);
    assert_eq!(held.release(MINIMIZE), HeaderPress::Taken);
    assert_eq!(held.click(MINIMIZE), HeaderPress::Minimize);
    assert_eq!(
        held.drawn().hovered,
        None,
        "the window went from under the pointer"
    );
}

/// Fault posed: the press kept as the focus goes → a release later closes the window.
#[test]
fn a_press_ends_with_the_focus() {
    let mut held = Held::new();
    assert_eq!(held.press(CLOSE), HeaderPress::Taken);
    held.window.unfocused.set(true);
    held.line
        .moment(held.id, HeaderMoment::FocusLost, &held.window, Nanos(0));
    assert!(!held.drawn().focused);
    assert_eq!(held.drawn().pressed, None);
    assert_eq!(held.release(CLOSE), HeaderPress::Taken);
}

/// Hover, press, focus, maximised, dark: each said once, and nothing while nothing changes. Fault
/// posed: the state said at each move → the count is red.
#[test]
fn the_state_to_draw_is_said_when_it_changes() {
    let mut held = Held::new();
    let first = held.told.get();
    assert_eq!(first, 1);
    held.over(DRAG);
    held.over(CONTENT);
    held.turn();
    assert_eq!(held.told.get(), first, "nothing changed");
    held.over(CLOSE);
    held.over([CLOSE[0] + 1.0, CLOSE[1]]);
    assert_eq!(held.told.get(), first + 1);
    assert_eq!(held.drawn().hovered, Some(WindowButton::Close));
    held.line.pointer(held.id, None, &held.window);
    assert_eq!(held.drawn().hovered, None);
    held.window.maximized.set(true);
    held.changed();
    held.desktop(|desktop| desktop.dark = Some(true));
    held.turn();
    assert!(held.drawn().restores);
    assert_eq!(held.drawn().dark, Some(true));
}

/// Fault posed: the choice of the desktop read at the opening alone → the second look is red.
#[test]
fn the_buttons_follow_the_desktop_and_the_setting_wins() {
    let mut held = Held::new();
    assert_eq!(
        held.asked_desktop.get(),
        0,
        "a header of ours is not what asks"
    );
    held.turn();
    held.turn();
    assert_eq!(held.asked_desktop.get(), 1);
    assert_eq!(layout(&held), ":minimize,maximize,close");
    held.desktop(|desktop| {
        let left = vec!["close".to_owned()];
        let right = vec!["minimize".to_owned()];
        desktop.take(
            DesktopKey::Placement,
            Some(&DesktopValue::Ends(left, right)),
        );
        let older = DesktopValue::Text("appmenu:close".to_owned());
        desktop.take(DesktopKey::OlderLayout, Some(&older));
    });
    held.turn();
    assert_eq!(layout(&held), "close:minimize");
    assert_eq!(held.state().rect_pt, None, "on both ends: no one rectangle");
    assert!(held.drawn().group(HeaderSide::Left).is_some());
    held.desktop(|desktop| desktop.take(DesktopKey::Placement, None));
    held.turn();
    assert_eq!(layout(&held), ":close");
    assert!(held.state().rect_pt.is_some());
    held.values(|values| values.buttons.layout = "maximize:close".to_owned());
    held.turn();
    assert_eq!(layout(&held), "maximize:close");
    held.values(|values| values.buttons.layout = ":".to_owned());
    held.turn();
    assert_eq!(held.state().place, ButtonsPlace::NoButtons);
    let id = held.id;
    held.line
        .moment(id, HeaderMoment::Opened, &held.window, Nanos(0));
    assert_eq!(held.asked_desktop.get(), 1, "asked once");
}

/// Fault posed: the edges kept in full screen → a press there resizes it.
#[test]
fn the_edges_resize_a_window_that_has_its_own_size() {
    let mut held = Held::new();
    assert_eq!(
        held.press([1.0, 1.0]),
        HeaderPress::Resize(WindowEdge::NorthWest)
    );
    assert_eq!(held.line.cursor(held.id), Some(CursorIcon::NwseResize));
    assert_eq!(
        held.press([639.0, 200.0]),
        HeaderPress::Resize(WindowEdge::East)
    );
    held.over(CONTENT);
    assert_eq!(held.line.cursor(held.id), None);
    assert_eq!(
        held.line.pressed(held.id, &held.window),
        HeaderPress::Passed
    );
    held.values(|values| values.header.resize_border_pt = 1.0);
    assert_eq!(held.press([3.0, 200.0]), HeaderPress::Passed);
    held.window.maximized.set(true);
    assert_eq!(held.press([0.5, 200.0]), HeaderPress::Passed);
    held.window.maximized.set(false);
    held.window.full_screen.set(true);
    assert_eq!(held.press([0.5, 200.0]), HeaderPress::Passed);
}

/// Fault posed: the place of the pointer kept as the size changes → the button that came there is lit.
#[test]
fn nothing_is_under_a_pointer_that_rests_while_the_size_changes() {
    let mut held = Held::new();
    held.over([639.0, 200.0]);
    assert_eq!(held.line.cursor(held.id), Some(CursorIcon::EwResize));
    held.window.larger_px.set(100);
    held.changed();
    assert_eq!(held.line.cursor(held.id), None);
    held.window.larger_px.set(0);
    held.changed();
    held.over(CLOSE);
    held.changed();
    assert_eq!(held.drawn().hovered, Some(WindowButton::Close), "same size");
    held.window.larger_px.set(100);
    held.changed();
    assert_eq!(held.drawn().hovered, None);
}

/// Under X11 each such question waits for the server. Fault posed: asked at each move → red.
#[test]
fn a_move_of_the_pointer_does_not_ask_whether_the_window_is_maximised() {
    let mut held = Held::new();
    held.over(DRAG);
    let reads = held.window.reads.get();
    held.over(CONTENT);
    held.over(DRAG);
    held.turn();
    assert_eq!(held.window.reads.get(), reads);
    // Asked as it comes to a button: a manager may write it after the size.
    held.window.maximized.set(true);
    held.over(MAXIMIZE);
    assert!(held.drawn().restores);
    assert_eq!(held.window.reads.get(), reads + 1);
}

/// Fault posed: the edges kept on a window of a fixed size → a cursor that promises what the system
/// refuses.
#[test]
fn a_window_of_a_fixed_size_is_neither_resized_nor_maximised() {
    let mut held = Held::new();
    held.window.fixed.set(true);
    held.changed();
    assert_eq!(layout(&held), ":minimize,close");
    assert_eq!(held.press([639.0, 200.0]), HeaderPress::Passed);
    assert_eq!(held.line.cursor(held.id), None);
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    assert_eq!(held.pulls(DRAG), PULLED, "no double click");
}

/// Fault posed: the maximise button maximises in full screen too → red.
#[test]
fn in_full_screen_the_buttons_stay_and_the_second_one_leaves_it() {
    let mut held = Held::new();
    held.window.full_screen.set(true);
    held.changed();
    assert_eq!(held.state().place, ButtonsPlace::FullScreen);
    assert!(held.drawn().restores);
    assert_eq!(held.click(MAXIMIZE), HeaderPress::LeaveFullScreen);
    assert_eq!(held.press(DRAG), HeaderPress::Taken, "it does not move");
}

/// Under X11, the manager that starts to move the window takes the focus. Fault posed: the first press
/// forgotten with the focus → no double click maximises any more.
#[test]
fn a_double_click_outlives_the_focus_the_manager_takes() {
    let mut held = Held::new();
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    held.line
        .moment(held.id, HeaderMoment::FocusLost, &held.window, Nanos(0));
    assert_eq!(held.press(DRAG), HeaderPress::ToggleMaximized);
}

/// Two clicks where the pointer rests, or trembles, never ask the manager to move the window: it would
/// take the pointer, and might keep the second press. Pulled further, the window is dragged once, from
/// the point the press took; let go before, it is not. Fault posed: the drag asked at the press → red.
#[test]
fn only_a_press_pulled_away_drags_the_window() {
    let mut held = Held::new();
    let moves = |held: &mut Held, away_pt: f64| {
        let at = [DRAG[0] + away_pt, DRAG[1]].map(|part| part * SCALE);
        held.line.pointer(held.id, Some(at), &held.window)
    };
    held.line.placed(held.id, [100, 50]);
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    assert_eq!(moves(&mut held, 4.0), HeaderPress::Passed, "a tremor");
    let _let_go = held.release(DRAG);
    assert_eq!(moves(&mut held, PULLED_PT), HeaderPress::Passed, "let go");
    assert_eq!(held.press(DRAG), HeaderPress::ToggleMaximized);
    assert_eq!(moves(&mut held, PULLED_PT), HeaderPress::Passed);
    let _let_go = held.release(DRAG);
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    let from = [100 + (PULLED_PT * SCALE) as i32, 50];
    assert_eq!(moves(&mut held, PULLED_PT), HeaderPress::DragFrom(from));
    assert_eq!(moves(&mut held, 0.0), HeaderPress::Passed, "once");
    assert_eq!(held.press(DRAG), HeaderPress::Taken, "dragged, not clicked");
    // The place of a maximised window is not its own.
    let _let_go = held.release(DRAG);
    held.now.set(held.now.get() + 10_000);
    held.window.maximized.set(true);
    held.changed();
    assert_eq!(held.pulls(DRAG)[1], HeaderPress::Drag);
}

/// A manager moves the window some time after it is asked. The drag begins only once the window is under
/// the point it is held by, wherever the pointer went meanwhile. Fault posed: the drag asked at once →
/// the window stays behind the pointer. One that never moves it is asked the drag all the same.
#[test]
fn a_window_pulled_waits_for_a_late_manager() {
    let mut held = Held::new();
    let from = DRAG.map(|part| (part * SCALE) as i32);
    // The pointer in the window, which is at `left`: the event, then what the server says now.
    let says = |held: &mut Held, away: i32, left: i32| {
        held.window
            .under_px
            .set(Some([[from[0] + away, from[1]], [left, 50]]));
        let at = [from[0] + away, from[1]].map(f64::from);
        held.line.pointer(held.id, Some(at), &held.window)
    };
    let press = |held: &mut Held| {
        held.now.set(held.now.get() + 10_000);
        assert_eq!(held.press(DRAG), HeaderPress::Taken);
    };
    press(&mut held);
    assert_eq!(says(&mut held, 24, 100), HeaderPress::MoveTo([124, 50]));
    // Not moved yet, the pointer further; then moved, the pointer further again.
    assert_eq!(says(&mut held, 40, 100), HeaderPress::MoveTo([140, 50]));
    assert_eq!(says(&mut held, 6, 140), HeaderPress::MoveTo([146, 50]));
    assert_eq!(says(&mut held, 0, 146), HeaderPress::Drag, "under it");
    assert_eq!(says(&mut held, 24, 146), HeaderPress::Passed, "once");
    press(&mut held);
    assert_eq!(says(&mut held, 24, 146), HeaderPress::MoveTo([170, 50]));
    held.now.set(held.now.get() + 401);
    assert_eq!(says(&mut held, 24, 146), HeaderPress::Drag, "never moved");
}

/// The window follows the pointer, which stays at the same place of it. Fault posed: the place of the
/// window not read → one thrown aside, then taken again, is maximised.
#[test]
fn a_window_thrown_aside_between_two_presses_is_moved_again() {
    let mut held = Held::new();
    let goes_to = |held: &mut Held, left: i32| held.line.placed(held.id, [left, 0]);
    goes_to(&mut held, 100);
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    goes_to(&mut held, 300);
    assert_eq!(held.press(DRAG), HeaderPress::Taken);
    goes_to(&mut held, 302);
    assert_eq!(held.press(DRAG), HeaderPress::ToggleMaximized, "a tremor");
}

/// Fault posed: the time between the presses not read → two slow presses maximise.
#[test]
fn a_double_click_does_what_the_person_chose() {
    let mut held = Held::new();
    let twice = |held: &mut Held, apart_ms: u64, away_pt: f64| {
        held.now.set(held.now.get() + 10_000);
        assert_eq!(held.press(DRAG), HeaderPress::Taken);
        held.now.set(held.now.get() + apart_ms);
        held.press([DRAG[0] + away_pt, DRAG[1]])
    };
    assert_eq!(twice(&mut held, 200, 0.0), HeaderPress::ToggleMaximized);
    assert_eq!(twice(&mut held, 600, 0.0), HeaderPress::Taken);
    assert_eq!(twice(&mut held, 200, 20.0), HeaderPress::Taken);
    held.desktop(|desktop| desktop.double_click = Some(HeaderClick::Minimize));
    assert_eq!(twice(&mut held, 200, 0.0), HeaderPress::Minimize);
    held.values(|values| values.header.double_click = HeaderClick::None);
    assert_eq!(twice(&mut held, 200, 0.0), HeaderPress::Taken);
    held.values(|values| values.header.double_click_ms = 1000);
    held.values(|values| values.header.double_click = HeaderClick::Maximize);
    assert_eq!(twice(&mut held, 600, 0.0), HeaderPress::ToggleMaximized);
}

/// Fault posed: the second button passed on over the header → red.
#[test]
fn the_second_button_and_the_menu_part_open_the_menu() {
    let mut held = Held::new();
    let second = |held: &mut Held, at| {
        held.over(at);
        held.line.second_pressed(held.id, &held.window)
    };
    assert_eq!(second(&mut held, DRAG), HeaderPress::WindowMenu);
    assert_eq!(second(&mut held, CONTENT), HeaderPress::Passed);
    assert_eq!(second(&mut held, CLOSE), HeaderPress::Taken);
    assert_eq!(held.press(MENU), HeaderPress::WindowMenu);
    held.desktop(|desktop| desktop.second_click = Some(HeaderClick::None));
    assert_eq!(second(&mut held, DRAG), HeaderPress::Taken);
    held.values(|values| values.header.second_click = HeaderClick::WindowMenu);
    assert_eq!(second(&mut held, DRAG), HeaderPress::WindowMenu);
    let refusal = WindowError::new(
        t3dd_platform::codes::MENU_UNAVAILABLE,
        t3dd_base::message!("none"),
    );
    held.line
        .refused(held.id, HeaderPress::WindowMenu, &refusal);
    assert_eq!(held.shared.press_refused(), Some(refusal.code()));
}

/// The middle button does what the desktop or the setting says on a part that drags, and is the
/// interface's elsewhere. Fault posed: taken while it does nothing → a tab no more closes by it.
#[test]
fn the_middle_button_does_what_the_desktop_says() {
    let mut held = Held::new();
    let middle = |held: &mut Held, at| {
        held.over(at);
        held.line.middle_pressed(held.id, &held.window)
    };
    assert_eq!(middle(&mut held, DRAG), HeaderPress::Passed);
    held.desktop(|desktop| desktop.middle_click = Some(HeaderClick::Lower));
    assert_eq!(middle(&mut held, DRAG), HeaderPress::Lower);
    for elsewhere in [CONTENT, CLOSE, MENU] {
        assert_eq!(middle(&mut held, elsewhere), HeaderPress::Passed);
    }
    held.values(|values| values.header.middle_click = HeaderClick::Minimize);
    assert_eq!(middle(&mut held, DRAG), HeaderPress::Minimize);
}

/// While a list is raised, a press on an edge closes it and resizes nothing; a bubble or a chooser that
/// stays leaves the edges. Fault posed: the surfaces not read → the first look is red.
#[test]
fn an_edge_is_not_pulled_under_a_list() {
    let mut held = Held::new();
    let popups = Arc::new(crate::popup::tests::over(held.id));
    let line = core::mem::replace(&mut held.line, Held::new().line);
    held.line = line.under(Arc::clone(&popups));
    let edge: [f64; PAIR_PARTS] = [2.0, 200.0];
    let resized = HeaderPress::Resize(WindowEdge::West);
    assert_eq!(held.press(edge), resized);
    for (stays_open, passes_pointer, asked) in [
        (false, false, HeaderPress::Passed),
        (true, false, resized),
        (false, true, resized),
    ] {
        popups.raise_alone(held.id, stays_open, passes_pointer);
        assert_eq!(held.press(edge), asked, "{stays_open} {passes_pointer}");
        let cursor = held.line.cursor(held.id);
        assert_eq!(cursor.is_some(), asked == resized);
    }
}

/// An interface written from right to left has its buttons at the other end, in the other order. Fault
/// posed: the ends alone swapped → the order is red.
#[test]
fn the_buttons_change_ends_from_right_to_left() {
    let mut held = Held::new();
    held.values(|values| values.buttons.layout = "minimize:maximize,close".to_owned());
    held.turn();
    assert_eq!(layout(&held), "minimize:maximize,close");
    held.shared.say_right_to_left(true);
    held.turn();
    assert_eq!(layout(&held), "close,maximize:minimize");
}

/// What the project takes from the person has no button, and no click asks it. Fault posed: the right not
/// read by the double click → red.
#[test]
fn a_button_the_project_refuses_is_neither_drawn_nor_asked() {
    let mut held = Held::new();
    held.window.refused.set(Some(WindowButton::Maximize));
    held.changed();
    assert_eq!(layout(&held), ":minimize,close");
    // The way out of a full screen stays.
    held.window.full_screen.set(true);
    held.changed();
    assert_eq!(layout(&held), ":minimize,maximize,close");
    held.window.full_screen.set(false);
    held.changed();
    assert_eq!(held.click(DRAG), HeaderPress::Taken);
    assert_eq!(held.press(DRAG), HeaderPress::Taken, "the second press");
    held.window.refused.set(Some(WindowButton::Close));
    held.changed();
    assert_eq!(layout(&held), ":minimize,maximize");
}

/// The time of a double click and the width of the edges are the system's where it says them, the
/// settings' once the person asks it. Fault posed: the habits read whatever the setting → the last looks
/// are red.
#[test]
fn the_hand_of_the_person_is_read_of_the_system() {
    let system = System::default();
    system.habits.set(Some(SystemHabits {
        double_click_ms: 900,
        border_pt: 12.0,
    }));
    let mut held = Held::on(Some(system));
    let near = |held: &mut Held| held.press([9.0, 200.0]);
    let twice = |held: &mut Held| {
        let _first = held.click(DRAG);
        held.now.set(held.now.get() + 700);
        let second = held.press(DRAG);
        let _up = held.release(DRAG);
        held.now.set(held.now.get() + 5_000);
        second
    };
    assert_eq!(near(&mut held), HeaderPress::Resize(WindowEdge::West));
    assert_eq!(twice(&mut held), HeaderPress::ToggleMaximized);
    held.values(|values| values.header.follow_system = false);
    assert_eq!(near(&mut held), HeaderPress::Passed);
    assert_eq!(twice(&mut held), HeaderPress::Taken);
}

/// A finger acts on a button as it leaves it, and pulls the window after it: put under the finger at each
/// move, never dragged by the system, which follows the mouse alone. Fault posed: the drag of the system
/// asked → red.
#[test]
fn a_finger_presses_a_button_and_pulls_the_window() {
    let mut held = Held::new();
    held.line.by_finger(held.id, true);
    assert_eq!(held.click(CLOSE), HeaderPress::Close);
    held.line.placed(held.id, [100, 50]);
    let [pressed, pulled] = held.pulls(DRAG);
    assert_eq!(pressed, HeaderPress::Taken);
    let gone = (PULLED_PT * SCALE) as i32;
    assert_eq!(pulled, HeaderPress::MoveTo([100 + gone, 50]));
    // There now: the finger is over the point it holds, then goes on.
    let at = |x: f64| Some([(DRAG[0] + x) * SCALE, DRAG[1] * SCALE]);
    // The system did not tell that place yet.
    let moved = held.line.pointer(held.id, at(1.0), &held.window);
    assert_eq!(moved, HeaderPress::MoveTo([102 + gone, 50]));
    let _up = held.line.released(held.id, &held.window);
    let after = held.line.pointer(held.id, at(30.0), &held.window);
    assert_eq!(after, HeaderPress::Passed);
    assert_eq!(held.press([2.0, 200.0]), HeaderPress::Passed, "no edge");
    held.line.by_finger(held.id, false);
}

/// Where the place of the finger and the one of the window are read together, they are the last word: a
/// manager of windows moves one some time after it is asked, and says it later still. Fault posed: the
/// place last told → red.
#[test]
fn a_finger_is_counted_from_where_the_window_is() {
    let mut held = Held::new();
    held.line.by_finger(held.id, true);
    held.line.placed(held.id, [500, 500]);
    let [x, y] = DRAG.map(|part| (part * SCALE) as i32);
    held.window.under_px.set(Some([[x + 6, y], [90, 50]]));
    let [_, pulled] = held.pulls(DRAG);
    assert_eq!(pulled, HeaderPress::MoveTo([96, 50]));
}

/// Light or dark is what the desktop says, else what the system says of the window; the menu of a window
/// is known before a press. Fault posed: the window asked first → the last look is red.
#[test]
fn the_look_and_the_menu_are_read_of_the_window() {
    let mut held = Held::new();
    assert_eq!(held.shared.window_menu(), Some(true));
    assert_eq!(held.drawn().dark, None);
    held.window.dark.set(Some(true));
    held.changed();
    assert_eq!(held.drawn().dark, Some(true));
    held.desktop(|desktop| desktop.dark = Some(false));
    held.changed();
    assert_eq!(held.drawn().dark, Some(false));
    // A system that does not say it (Wayland) leaves it unknown, never said there.
    let mut held = Held::new();
    held.window.silent.set(true);
    held.line
        .moment(held.id, HeaderMoment::Opened, &held.window, Nanos(0));
    assert_eq!(held.shared.window_menu(), None);
}

/// Fault posed: the window kept after its close → its state answers for the next one.
#[test]
fn a_window_closed_is_forgotten_and_a_stop_ends_the_line() {
    let mut stopped = Held::new();
    stopped
        .shared
        .stopping
        .store(true, core::sync::atomic::Ordering::SeqCst);
    stopped.turn();
    let left = stopped.shared.state(stopped.id);
    assert_eq!(left, None, "the system frames it: nothing to draw");
    let mut held = Held::new();
    held.line
        .moment(held.id, HeaderMoment::Closing, &held.window, Nanos(0));
    assert_eq!(held.shared.state(held.id), None);
    assert_eq!(held.press(CLOSE), HeaderPress::Passed);
    assert!(!held.line.ended());
    held.shared
        .stopping
        .store(true, core::sync::atomic::Ordering::SeqCst);
    held.turn();
    assert!(held.line.ended());
}

/// A window without a row has no button, and keeps its edges.
#[test]
fn without_a_row_there_is_no_button() {
    let mut held = Held::new();
    let _before = held.shared.ask_row(held.id, None);
    held.turn();
    assert_eq!(held.state().place, ButtonsPlace::NoButtons);
    assert_eq!(held.state().drawn, None);
    assert_eq!(held.pulls(CLOSE), PULLED);
    assert_eq!(
        held.press([1.0, 200.0]),
        HeaderPress::Resize(WindowEdge::West)
    );
}

/// A move of the pointer over a header allocates nothing. Fault posed: the state said again at each
/// move → red.
#[test]
fn a_move_of_the_pointer_allocates_nothing() {
    let mut held = Held::new();
    held.over(DRAG);
    let counted = allocation_counter::measure(|| {
        held.over(CONTENT);
        held.over(DRAG);
        held.over([1.0, 200.0]);
    });
    assert_eq!(counted.count_total, 0);
}

/// The words of the desktops, and the forms that are none. Fault posed: dark and light swapped → red.
#[test]
fn what_the_desktop_says_is_read_or_left_out() {
    let said = RefCell::new(DesktopChoices::default());
    let take = |key, value: DesktopValue| said.borrow_mut().take(key, Some(&value));
    let text = |text: &str| DesktopValue::Text(text.to_owned());
    for (word, done) in [
        ("toggle-maximize", HeaderClick::Maximize),
        ("toggle-maximize-vertically", HeaderClick::Maximize),
        ("minimize", HeaderClick::Minimize),
        ("lower", HeaderClick::Lower),
        ("menu", HeaderClick::WindowMenu),
        ("toggle-shade", HeaderClick::None),
        ("none", HeaderClick::None),
    ] {
        take(DesktopKey::DoubleClick, text(word));
        assert_eq!(said.borrow().double_click, Some(done), "{word}");
    }
    take(DesktopKey::SecondClick, text("menu"));
    assert_eq!(said.borrow().second_click, Some(HeaderClick::WindowMenu));
    take(DesktopKey::MiddleClick, text("lower"));
    assert_eq!(said.borrow().middle_click, Some(HeaderClick::Lower));
    for (scheme, dark) in [(0, None), (1, Some(true)), (2, Some(false)), (9, None)] {
        take(DesktopKey::Scheme, DesktopValue::Number(scheme));
        assert_eq!(said.borrow().dark, dark, "{scheme}");
    }
    for hide in [true, false] {
        take(DesktopKey::OverlayBars, DesktopValue::Flag(hide));
        assert_eq!(said.borrow().bars_hide, Some(hide));
    }
    take(DesktopKey::Placement, text("close:"));
    assert_eq!(said.borrow().placement, None, "not its form");
    take(DesktopKey::OlderLayout, DesktopValue::Number(1));
    assert_eq!(said.borrow().layout(), None);
    assert_eq!(said.borrow().source, DesktopSource::NotAsked);
    for &key in DesktopKey::ALL {
        let [group, name] = key.names();
        assert_eq!(DesktopKey::of_names(group, name), Some(key));
    }
    assert_eq!(
        DesktopKey::of_names("org.freedesktop.appearance", "contrast"),
        None
    );
}

/// The square of the button of ours that maximises, in pixels, at the places above.
const MAXIMIZE_PX: Rect = Rect::of([1152.0, 20.0, 48.0, 48.0]);

/// The buttons of the system are asked by the setting, seen through the image; each change of the two
/// takes effect at once, both ways, and says why. Faults posed: the image not looked at → the first look
/// is red; the setting read at the opening alone → the fourth; the reason not said → each.
#[test]
fn the_system_draws_its_buttons_where_the_setting_and_the_image_let_it() {
    let system = System::default();
    let mut held = Held::on(Some(system.clone()));
    let ours = Asked::Leaves {
        maximize_px: Some(MAXIMIZE_PX),
    };
    let because = |held: &Held| held.state().interface_because;
    assert_eq!(because(&held), Some(InterfaceBecause::ImageOpaque));
    assert_eq!(system.asked.get(), ours);
    assert!(held.shared.say_lets_through(held.id, true));
    held.turn();
    assert_eq!(system.asked.get(), Asked::Draws { header_px: 72 });
    let said = held.state();
    assert_eq!((said.drawn, said.interface_because), (None, None));
    assert_eq!(said.place, ButtonsPlace::Placed);
    assert_eq!(
        said.rect_px(),
        Some(SYSTEM_PX),
        "what the header keeps clear"
    );
    held.values(|values| values.buttons.drawn_by = ButtonsDrawnBy::Interface);
    held.turn();
    assert_eq!(because(&held), Some(InterfaceBecause::Chosen));
    assert_eq!(layout(&held), ":minimize,maximize,close");
    assert_eq!(system.asked.get(), ours);
    held.values(|values| values.buttons.drawn_by = ButtonsDrawnBy::System);
    held.turn();
    assert_eq!(because(&held), None);
}

/// Faults posed: the system asked in full screen, where it draws none → the first look is red; its
/// refusal taken for buttons drawn → the last.
#[test]
fn the_interface_draws_them_where_the_system_draws_none() {
    let system = System::default();
    let mut held = Held::on(Some(system.clone()));
    let _changed = held.shared.say_lets_through(held.id, true);
    held.window.full_screen.set(true);
    held.changed();
    let because = |held: &Held| held.state().interface_because;
    assert_eq!(because(&held), Some(InterfaceBecause::FullScreen));
    assert_eq!(held.state().place, ButtonsPlace::FullScreen);
    let nowhere = Asked::Leaves { maximize_px: None };
    assert_eq!(system.asked.get(), nowhere, "no place offered there");
    held.window.full_screen.set(false);
    held.changed();
    assert_eq!(because(&held), None);
    system.refuses.set(true);
    held.changed();
    assert_eq!(because(&held), Some(InterfaceBecause::SystemRefused));
    assert_eq!(held.click(CLOSE), HeaderPress::Close);
}

/// The rest of the header is the same under the buttons of the system: its parts, its edges, its menu.
/// Fault posed: the line passing every press where the system draws → red.
#[test]
fn the_header_answers_the_same_under_the_buttons_of_the_system() {
    let mut held = Held::on(Some(System::default()));
    let _changed = held.shared.say_lets_through(held.id, true);
    held.turn();
    assert_eq!(held.pulls(DRAG), PULLED);
    assert_eq!(held.press(MENU), HeaderPress::WindowMenu);
    assert_eq!(held.press(CONTENT), HeaderPress::Passed);
    let edge = HeaderPress::Resize(WindowEdge::West);
    assert_eq!(held.press([2.0, 200.0]), edge);
}

/// A button held as the system takes them over acts no more, and what is held of the system is given
/// back with the window, then with the line. Faults posed: the press kept → the first look is red; the
/// window not given back → the second.
#[test]
fn what_is_held_of_the_system_is_given_back() {
    let system = System::default();
    let mut held = Held::on(Some(system.clone()));
    assert_eq!(held.press(CLOSE), HeaderPress::Taken);
    let _changed = held.shared.say_lets_through(held.id, true);
    held.turn();
    let _changed = held.shared.say_lets_through(held.id, false);
    held.turn();
    assert_eq!(held.release(CLOSE), HeaderPress::Taken);
    let closing = HeaderMoment::Closing;
    held.line.moment(held.id, closing, &held.window, Nanos(0));
    assert_eq!(system.forgotten.get(), 1);
    assert!(!held.shared.lets_through(held.id), "forgotten with it");
    held.shared
        .stopping
        .store(true, core::sync::atomic::Ordering::Release);
    system.dropped.set(false);
    held.turn();
    assert!(system.dropped.get());
}
