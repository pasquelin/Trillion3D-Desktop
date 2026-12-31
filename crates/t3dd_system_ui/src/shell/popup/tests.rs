//! What closes a surface, and what the pool gives back, over a double of the desktop.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use t3dd_base::Nanos;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::allocations_of;
use t3dd_math::Rect;
use t3dd_platform::{
    DisplayInfo, DisplayKey, HdrCaps, HeaderWindow, HeaderWindows, LogicalKey, NamedKey,
    NativeWindowId, PlatformEvent, WheelUnit, WindowClient, WindowFrame, WindowId,
};
use t3dd_settings::FactValue;

use super::desk::{bars_said, screens_of};
use super::{Desk, DesktopSystem, PopupsLine};
use crate::popup::tests::{screens, screens_in_pixels, windows};
use crate::popup::{
    CloseCause, PopupShared, PopupTold, RaisedWindowRequest, Screen, SystemBoxKind,
};
use crate::settings::{PopupSettings, Values};
use crate::shell::SystemPart;
use crate::shell::alert::tests::StillWindow;
use crate::state::Shared;

/// The desktop of the tests: every window at one place, on two screens.
#[derive(Clone, Default)]
struct Double {
    inner_px: Rc<Cell<[i32; 2]>>,
    active: Rc<Cell<bool>>,
    minimised: Rc<Cell<Option<WindowId>>>,
    /// Whether the desktop counts in pixels, as Windows does, and leaves the library of windows show
    /// the surfaces.
    in_pixels: Rc<Cell<bool>>,
    /// The windows adopted.
    adopted: Rc<Cell<usize>>,
}

impl HeaderWindows for Double {
    fn window(&mut self, _: WindowId) -> Option<&dyn HeaderWindow> {
        Some(&StillWindow)
    }
    fn asked(&self, _: WindowId) -> bool {
        false
    }
    fn frame_of(&mut self, _: WindowId) -> Option<WindowFrame> {
        Some(WindowFrame {
            inner_px: self.inner_px.get(),
            outer_px: self.inner_px.get(),
            outer_size_px: [1200, 800],
        })
    }
}

impl DesktopSystem for Double {
    fn unit_px(&self, scale: f64) -> f64 {
        if self.in_pixels.get() { 1.0 } else { scale }
    }
    /// A bar of 60 units at the top of the first screen; nothing said of the others.
    fn work_areas(&self, wholes: &[Rect]) -> Vec<Option<Rect>> {
        let work = |(at, whole): (usize, &Rect)| {
            (at == 0).then(|| {
                let [left, top, width, height] = whole.parts();
                Rect::of([left, top + 60.0, width, height - 60.0])
            })
        };
        wholes.iter().enumerate().map(work).collect()
    }
    fn active(&self) -> bool {
        self.active.get()
    }
    fn bars_hide(&self) -> Option<bool> {
        self.in_pixels.get().then_some(true)
    }
    fn adopt(&self, _: &dyn HeaderWindow) {
        self.adopted.set(self.adopted.get() + 1);
    }
    fn show(&self, _: &dyn HeaderWindow) -> bool {
        !self.in_pixels.get()
    }
}

impl Desk for Double {
    fn system(&self) -> &dyn DesktopSystem {
        self
    }
    fn screens_moved(&self) -> bool {
        false
    }
    fn screens(&mut self) -> Vec<Screen> {
        if self.in_pixels.get() {
            screens_in_pixels()
        } else {
            screens()
        }
    }
    fn shown(&self, window: WindowId) -> bool {
        self.minimised.get() != Some(window)
    }
    fn focused(&self, _: WindowId) -> bool {
        false
    }
    fn publish_appearance(&mut self) {}
}

/// The line over two windows, the first with the focus, and what it told.
struct Bench {
    line: PopupsLine,
    popups: Arc<PopupShared>,
    ui: crate::SystemUi,
    client: WindowClient,
    windows: Vec<WindowId>,
    desk: Double,
    told: Arc<Mutex<Vec<PopupTold>>>,
}

/// What identifies a window for the system: no rule reads it.
const NATIVE: NativeWindowId = NativeWindowId(1);

fn focus(focused: bool) -> PlatformEvent<'static> {
    PlatformEvent::Focus {
        window: NATIVE,
        focused,
        minimized: None,
    }
}

const MOVED: PlatformEvent<'static> = PlatformEvent::Moved {
    window: NATIVE,
    position_px: [0, 0],
};

const POINTED: PlatformEvent<'static> = PlatformEvent::PointerMoved {
    window: NATIVE,
    position_px: [5.0, 5.0],
};

const LEFT: PlatformEvent<'static> = PlatformEvent::PointerLeft { window: NATIVE };

const PRESS: PlatformEvent<'static> = PlatformEvent::MouseButton {
    window: NATIVE,
    button: 0,
    down: true,
};

const WHEEL: PlatformEvent<'static> = PlatformEvent::Wheel {
    window: NATIVE,
    delta: [0.0, 1.0],
    unit: WheelUnit::Lines,
};

/// What macOS tells as two fingers rest on the trackpad.
const STILL_WHEEL: PlatformEvent<'static> = PlatformEvent::Wheel {
    window: NATIVE,
    delta: [0.0, 0.0],
    unit: WheelUnit::Pixels,
};

const ESCAPE: PlatformEvent<'static> = PlatformEvent::Key {
    window: NATIVE,
    code: None,
    logical: LogicalKey::Named(NamedKey::Escape),
    down: true,
    repeat: false,
    synthetic: false,
};

impl Bench {
    fn new(settings: PopupSettings) -> Self {
        Self::on(settings, Double::default())
    }

    fn on(settings: PopupSettings, desk: Double) -> Self {
        let (client, windows) = windows(2);
        let told = Arc::<Mutex<Vec<PopupTold>>>::default();
        let heard = Arc::clone(&told);
        let popups = Arc::new(PopupShared::new(Box::new(move |said| {
            heard.locked().push(said);
        })));
        let values = Values {
            popup: settings,
            ..Values::default()
        };
        let shared = Arc::new(Shared::new(client.slots(), values));
        let ui = crate::popup::tests::served(&client, &shared, &popups);
        let mut line = PopupsLine::new(
            Arc::clone(&popups),
            shared,
            client.clone(),
            Box::new(desk.clone()),
        );
        for &window in &windows {
            line.opened(window);
        }
        let mut bench = Self {
            line,
            popups,
            ui,
            client,
            windows,
            desk,
            told,
        };
        bench.event(0, &focus(true));
        bench.serve(0);
        bench.told.locked().clear();
        bench
    }

    fn serve(&mut self, now: u64) {
        self.line.serve(&mut self.desk.clone(), Nanos(now));
    }

    /// `event` in the window of the interface `at`.
    fn event(&mut self, at: usize, event: &PlatformEvent<'_>) {
        self.line.event(Some(self.windows[at]), event);
    }

    /// Raises a surface over `owner`, changed by `with`: its number and its window.
    fn open(
        &self,
        owner: WindowId,
        with: impl FnOnce(&mut RaisedWindowRequest),
    ) -> (u64, WindowId) {
        let anchor = Rect::of([10.0, 10.0, 20.0, 10.0]);
        let mut request = RaisedWindowRequest::new(owner, anchor, [100, 100]);
        with(&mut request);
        let (id, placed) = self
            .ui
            .open_popup(request)
            .unwrap_or_else(|error| panic!("the surface: {error}"));
        (id, placed.window)
    }

    /// The surfaces closed since the last call, and why.
    fn closed(&self) -> Vec<(u64, CloseCause)> {
        let told = core::mem::take(&mut *self.told.locked());
        told.into_iter()
            .filter_map(|told| match told {
                PopupTold::Closed(id, _, cause) => Some((id, cause)),
                _ => None,
            })
            .collect()
    }
}

/// Fault seen failing: a press in a list closes the list.
#[test]
fn a_press_closes_what_is_not_under_it() {
    let mut bench = Bench::new(PopupSettings::default());
    let owner = bench.windows[0];
    let (colours, _) = bench.open(owner, |request| request.stays_open = true);
    let (list, list_window) = bench.open(owner, |_| {});
    let (inner, inner_window) = bench.open(list_window, |_| {});
    bench.line.event(Some(inner_window), &PRESS);
    assert!(
        bench.closed().is_empty(),
        "the list pressed and the one under it"
    );
    bench.line.event(Some(list_window), &PRESS);
    assert_eq!(bench.closed(), [(inner, CloseCause::ClickOutside)]);
    bench.event(0, &PRESS);
    assert_eq!(bench.closed(), [(list, CloseCause::ClickOutside)]);
    // The same for a press the header of a window took.
    let (list, _) = bench.open(owner, |_| {});
    bench.line.pressed(owner);
    assert_eq!(bench.closed(), [(list, CloseCause::ClickOutside)]);
    assert!(bench.ui.popup(colours).is_some());
}

#[test]
fn escape_closes_the_bubbles_and_the_last_surface() {
    let mut bench = Bench::new(PopupSettings::default());
    let owner = bench.windows[0];
    let (list, list_window) = bench.open(owner, |_| {});
    let (inner, _) = bench.open(list_window, |_| {});
    let (bubble, _) = bench.open(owner, |request| request.passes_pointer = true);
    bench.event(0, &ESCAPE);
    let escape = CloseCause::Escape;
    assert_eq!(bench.closed(), [(inner, escape), (bubble, escape)]);
    bench.event(0, &ESCAPE);
    assert_eq!(bench.closed(), [(list, escape)]);
}

/// Fault seen failing: a wheel that did not turn closes the list.
#[test]
fn the_wheel_closes_a_surface_from_elsewhere_only() {
    for closes in [true, false] {
        let mut bench = Bench::new(PopupSettings {
            close_on_outside_wheel: closes,
            ..PopupSettings::default()
        });
        let (list, window) = bench.open(bench.windows[0], |_| {});
        bench.line.event(Some(window), &WHEEL);
        assert!(bench.closed().is_empty());
        bench.event(0, &STILL_WHEEL);
        assert!(bench.closed().is_empty(), "two fingers that do not move");
        bench.event(0, &WHEEL);
        let expected = [(list, CloseCause::Wheel)];
        assert_eq!(
            bench.closed(),
            expected.get(..usize::from(closes)).unwrap_or(&[])
        );
    }
}

/// Windows may give the wheel to the window that has the focus while the pointer is over its list: the
/// list stays; it closes once the pointer left it. Fault seen failing: the wheel told to the owner
/// closes the list under the pointer.
#[test]
fn the_wheel_over_a_surface_told_to_its_owner_leaves_it() {
    let mut bench = Bench::new(PopupSettings::default());
    let (list, window) = bench.open(bench.windows[0], |_| {});
    bench.line.event(Some(window), &POINTED);
    bench.event(0, &WHEEL);
    assert!(bench.closed().is_empty(), "the pointer is over the list");
    bench.line.event(Some(window), &LEFT);
    bench.event(0, &WHEEL);
    assert_eq!(bench.closed(), [(list, CloseCause::Wheel)]);
}

/// Where the desktop counts in pixels, the place of an owner is read in pixels, whatever its scale.
/// Fault seen failing: its pixels divided by its scale, as points are.
#[test]
fn an_owner_is_read_in_the_unit_of_the_desktop() {
    for in_pixels in [false, true] {
        let desk = Double::default();
        desk.in_pixels.set(in_pixels);
        desk.inner_px.set([300, 400]);
        let bench = Bench::on(PopupSettings::default(), desk);
        let state = bench.popups.state();
        let unit = if in_pixels { 1.0 } else { 2.0 };
        let area = Rect::of([300.0, 400.0, 1200.0, 800.0].map(|part| part / unit));
        assert_eq!(state.owners[0].area, area);
        drop(state);
        let (list, _) = bench.open(bench.windows[0], |_| {});
        let placed = bench.ui.popup(list).map(|placed| placed.rect_px);
        assert_eq!(placed, Some(Rect::of([310.0, 420.0, 100.0, 100.0])));
    }
}

/// The screens are read in the unit of the desktop, with what the system says of their work areas; what
/// it does not say is absent, never guessed. Fault seen failing: the work areas not read.
#[test]
fn the_screens_and_the_bars_are_what_the_system_says() {
    let display = |key, left, side, scale| DisplayInfo {
        key: DisplayKey(key),
        name: None,
        position_px: [left, 0],
        size_px: side,
        scale,
        nominal: None,
        variable_range: None,
        hdr: HdrCaps::default(),
    };
    let displays = [
        display(1, 0, [2000, 1600], 2.0),
        display(2, 2000, [1000, 800], 1.0),
    ];
    let desk = Double::default();
    assert_eq!(bars_said(desk.bars_hide()), FactValue::Absent);
    let points = screens_of(&desk, &displays);
    assert_eq!(points[0].whole, Rect::of([0.0, 0.0, 1000.0, 800.0]));
    assert_eq!(points[0].work, Rect::of([0.0, 60.0, 1000.0, 740.0]));
    desk.in_pixels.set(true);
    assert_eq!(screens_of(&desk, &displays), screens_in_pixels());
    let said = [desk.bars_hide(), Some(false)].map(bars_said);
    let names = ["while_scrolling", "always"].map(|name| FactValue::Text(name.into()));
    assert_eq!(said, names);
}

/// Each window of the surfaces is adopted as it opens, and no window of the program. Fault seen failing:
/// the windows of the surfaces left as the library makes them, which a press activates.
#[test]
fn the_windows_of_the_surfaces_alone_are_adopted() {
    let mut bench = Bench::new(PopupSettings::default());
    assert_eq!(bench.desk.adopted.get(), 0);
    let (_, window) = bench.open(bench.windows[0], |_| {});
    bench.line.opened(window);
    bench.serve(0);
    assert_eq!(bench.desk.adopted.get(), 1);
}

/// The focus that goes from a window to its list is no loss; to another window or program, it is.
/// Fault seen failing: the surfaces closed as soon as a window loses the focus.
#[test]
fn surfaces_close_when_the_focus_leaves_their_owner() {
    let settle = PopupSettings::default().focus_settle().0;
    let mut bench = Bench::new(PopupSettings::default());
    let owner = bench.windows[0];
    let (list, window) = bench.open(owner, |_| {});
    bench.event(0, &focus(false));
    bench.serve(0);
    bench.line.event(Some(window), &focus(true));
    bench.serve(settle);
    assert!(bench.closed().is_empty(), "it took the focus of its owner");
    bench.line.event(Some(window), &focus(false));
    bench.event(1, &focus(true));
    bench.serve(settle);
    assert_eq!(bench.closed(), [(list, CloseCause::OwnerChanged)]);

    let (list, _) = bench.open(bench.windows[1], |_| {});
    bench.event(1, &focus(false));
    bench.serve(0);
    assert!(bench.closed().is_empty());
    assert_eq!(bench.line.due(), Some(Nanos(settle)));
    bench.serve(settle);
    assert!(bench.told.locked().contains(&PopupTold::Active(false)));
    assert_eq!(bench.closed(), [(list, CloseCause::AppDeactivated)]);
}

/// A box of the system takes the focus and gives it back: the program was in use all along. Fault seen
/// failing: its return told as a change.
#[test]
fn a_box_of_the_system_is_no_change_of_the_program_in_use() {
    let settle = PopupSettings::default().focus_settle().0;
    let mut bench = Bench::new(PopupSettings::default());
    let cases: [(bool, &[bool]); 2] = [(true, &[]), (false, &[false, true])];
    for (active, told) in cases {
        bench.desk.active.set(active);
        bench.event(0, &focus(false));
        bench.serve(0);
        bench.serve(settle);
        bench.event(0, &focus(true));
        bench.serve(settle);
        let said = core::mem::take(&mut *bench.told.locked());
        let said = said.iter().filter_map(|said| match said {
            PopupTold::Active(on) => Some(*on),
            _ => None,
        });
        assert_eq!(said.collect::<Vec<_>>(), told);
    }
}

/// A list asked over a window that went before the loop raised it. Fault seen failing: it stays, over
/// nothing.
#[test]
fn a_surface_over_a_window_gone_meanwhile_closes() {
    let mut bench = Bench::new(PopupSettings::default());
    let (list, _) = bench.open(bench.windows[0], |_| {});
    bench.line.closed(bench.windows[0]);
    bench.serve(0);
    assert_eq!(bench.closed(), [(list, CloseCause::OwnerChanged)]);
}

#[test]
fn a_change_of_the_owner_or_a_box_of_the_system_closes_its_surfaces() {
    let mut bench = Bench::new(PopupSettings::default());
    let owner = bench.windows[0];
    let (list, _) = bench.open(owner, |_| {});
    bench.event(0, &MOVED);
    bench.serve(0);
    assert!(bench.closed().is_empty(), "it is where it was");
    bench.desk.inner_px.set([40, 0]);
    bench.event(0, &MOVED);
    bench.serve(0);
    assert_eq!(bench.closed(), [(list, CloseCause::OwnerChanged)]);

    let (list, _) = bench.open(owner, |request| request.stays_open = true);
    bench.ui.box_opened(SystemBoxKind::Files);
    assert_eq!(bench.closed(), [(list, CloseCause::SystemBoxOpened)]);

    // A menu of the right click closes them too, asked over one of them: it goes to the window under
    // it, at the same place of the screen, and waits until they are hidden.
    let (list, over) = bench.open(owner, |_| {});
    let state = bench.popups.state();
    let (under, at_px) = state.under(over, [6.0, 8.0]);
    drop(state);
    assert_eq!(under, owner);
    // The list hangs under its anchor, 10 pixels from the left of its owner, pushed down to 60 by the
    // bar of the system.
    assert_eq!(at_px, [16.0, 68.0]);
    let rows = vec![crate::MenuRow {
        id: 1,
        words: "Copy".into(),
        ..crate::MenuRow::default()
    }];
    let nowhere = Rect::of([6.0, 8.0, 0.0, 0.0]);
    let request = bench.ui.open_context_menu(over, nowhere, rows);
    let request = request.unwrap_or_else(|error| panic!("the menu: {error}"));
    assert!(
        (bench.told.locked()).contains(&PopupTold::BoxOpened(SystemBoxKind::Menu)),
        "said"
    );
    assert_eq!(bench.closed(), [(list, CloseCause::SystemBoxOpened)]);
    let menu = bench.ui.waiting_context_menu();
    assert_eq!(
        menu.map(|menu| (menu.request, menu.window)),
        Some((request, owner))
    );
    let asked = bench.ui.menus.take_asked(|_| false);
    assert_eq!(
        asked.map(|asked| (asked.window, asked.at_px, asked.after_surfaces)),
        Some((owner, at_px, true))
    );

    // A window that goes alone, then one that goes with its owner.
    let (list, window) = bench.open(owner, |_| {});
    bench.line.closed(window);
    bench.serve(0);
    assert_eq!(bench.closed(), [(list, CloseCause::WindowLost)]);
    let (list, window) = bench.open(owner, |_| {});
    bench.line.closed(window);
    bench.line.closed(owner);
    bench.serve(0);
    assert_eq!(bench.closed(), [(list, CloseCause::OwnerChanged)]);
}

/// An alert or a box of files is shown by the main thread, which a menu open holds: it closes the menu.
/// Fault seen failing: the menu left open, and the box behind it.
#[test]
fn a_box_of_the_system_closes_the_menu_of_the_right_click() {
    let bench = Bench::new(PopupSettings::default());
    for kind in [SystemBoxKind::Alert, SystemBoxKind::Files] {
        let request = crate::menu::tests::ask(&bench.ui.menus);
        assert!(bench.ui.menus.take_asked(|_| false).is_some(), "open");
        bench.ui.box_opened(kind);
        assert_eq!(
            bench.ui.context_menu(request),
            Some(crate::ContextMenuState::Dismissed),
            "{kind:?}"
        );
    }
}

/// A menu over a window its box holds would act on it before the answer, and could close it. Faults seen
/// failing: the menu taken over an alert, over a box of files, and over a list the alert had closed; one refused over another window, or
/// once the interface shows the alert itself.
#[test]
fn a_menu_is_refused_over_the_window_a_box_holds() {
    let bench = Bench::new(PopupSettings::default());
    let [held, free] = [bench.windows[0], bench.windows[1]];
    let rooms = Values::default().os_dialog;
    let (_, list) = bench.open(held, |_| {});
    let taken = |window| {
        let rows = vec![crate::menu::tests::row(7, None, crate::MenuRowKind::Action)];
        let menu = bench
            .ui
            .open_context_menu(window, Rect::of([6.0, 8.0, 1.0, 1.0]), rows);
        menu.map(drop).map_err(|refused| refused.code)
    };
    let refused = Err(crate::codes::MENU_WINDOW_HELD);
    let alert = |state| {
        let asked = crate::AlertRequest::default();
        let asked = bench.ui.alerts.ask(Some(held), asked, state, &rooms);
        asked.unwrap_or_else(|error| panic!("the alert: {error}"))
    };
    let absent = alert(crate::AlertState::Absent);
    assert_eq!(taken(held), Ok(()), "the interface shows it");
    assert!(bench.ui.alerts.close(absent));
    let shown = alert(crate::AlertState::Asked);
    assert_eq!([taken(held), taken(free)], [refused, Ok(())], "an alert");
    // The menu asked just before closed the list: its window is hidden, and still speaks of its owner.
    assert!(bench.popups.state().pooled(list));
    assert_eq!(taken(list), refused, "a list closed meanwhile");
    assert_eq!(bench.popups.state().under(list, [6.0, 8.0]).1, [16.0, 68.0]);
    assert!(bench.ui.alerts.close(shown));
    assert_eq!(taken(held), Ok(()), "answered");
    let state = crate::FileDialogState::Asked;
    let asked = crate::FileDialogRequest::default();
    let files = bench.ui.file_dialogs.ask(Some(held), asked, state, &rooms);
    assert!(files.is_ok(), "{files:?}");
    assert_eq!([taken(held), taken(free)], [refused, Ok(())], "files");
}

/// Fault seen failing: a surface raised again left to the library of windows, which gives it the focus.
#[test]
fn a_surface_raised_again_is_shown_by_the_desktop() {
    let mut bench = Bench::new(PopupSettings::default());
    assert!(bench.line.show_raised(&StillWindow));
    // A system on which that library gives no focus leaves it to it.
    bench.desk.in_pixels.set(true);
    assert!(!bench.line.show_raised(&StillWindow));
}

/// The settings of a pool of one window.
fn one_window() -> PopupSettings {
    PopupSettings {
        pool: 1,
        ..PopupSettings::default()
    }
}

/// The interface is told that a window it may still name gave back what drew it. Fault seen failing:
/// what drew it taken back, and nothing said.
#[test]
fn reclaimed_window_is_said_to_the_interface() {
    let mut bench = Bench::new(PopupSettings {
        pool_bytes: 1,
        ..one_window()
    });
    let (list, _) = bench.open(bench.windows[0], |_| {});
    let _ = bench.ui.close_popup(list);
    bench.serve(0);
    let expected = [(list, CloseCause::Command), (list, CloseCause::Reclaimed)];
    assert_eq!(bench.closed(), expected, "past the bytes allowed, at once");
}

/// Fault seen failing: the time counted from the start of the program.
#[test]
fn hidden_pool_releases_its_surface_after_keep() {
    let mut bench = Bench::new(one_window());
    let keep = one_window().keep().0;
    let (list, _) = bench.open(bench.windows[0], |_| {});
    bench.serve(5);
    let _ = bench.ui.close_popup(list);
    bench.serve(10);
    assert_eq!(bench.line.due(), Some(Nanos(10 + keep)));
    bench.serve(9 + keep);
    assert_eq!(bench.closed(), [(list, CloseCause::Command)]);
    bench.serve(10 + keep);
    assert_eq!(bench.closed(), [(list, CloseCause::Reclaimed)]);
    let state = bench.popups.state();
    assert_eq!((state.pool.len(), state.pool_bytes()), (1, 0), "it stays");
}

/// Once the windows of the pool gave back what draws them, a turn asks nothing and allocates nothing.
/// Fault seen failing: a turn asked for ever.
#[test]
fn hidden_pool_costs_no_wake() {
    let mut bench = Bench::new(PopupSettings {
        keep_ms: 0,
        ..PopupSettings::default()
    });
    let (list, _) = bench.open(bench.windows[0], |_| {});
    let _ = bench.ui.close_popup(list);
    bench.serve(0);
    bench.serve(0);
    let places = PopupSettings::default().places();
    assert_eq!(
        bench.popups.state().pool.len(),
        places,
        "made for the next ones"
    );
    let mut desk = bench.desk.clone();
    let counted = allocations_of!(|| {
        for turn in 0..100 {
            bench.line.serve(&mut desk, Nanos(turn));
        }
    });
    assert_eq!((counted, bench.line.due()), (0, None));
    // The two windows of the interface and those of the pool, no other.
    let mut all = Vec::new();
    let _ = bench.client.windows(&mut all);
    assert_eq!(all.len(), places + 2);
}

/// A window of the program closes, minimised or not, and the hidden windows over it with it: the pool
/// is made again over another. Fault seen failing: no window kept until the next surface, `prewarm` on.
#[test]
fn the_pool_is_made_again_when_the_window_under_it_closes() {
    let settings = PopupSettings {
        prewarm: true,
        ..PopupSettings::default()
    };
    let places = settings.places();
    for minimised in [false, true] {
        let mut bench = Bench::new(settings.clone());
        let owner = bench.windows[0];
        if minimised {
            bench.desk.minimised.set(Some(owner));
            bench.event(0, &MOVED);
            bench.serve(0);
        }
        let pool = |bench: &Bench| -> Vec<WindowId> {
            let state = bench.popups.state();
            state.pool.iter().map(|kept| kept.window).collect()
        };
        let first = pool(&bench);
        assert_eq!(first.len(), places);
        // The loop closes the children first, and may close their parent at a later turn.
        for window in first {
            let _ = bench.client.request_destroy(window);
            bench.line.closed(window);
        }
        bench.serve(0);
        bench.line.closed(owner);
        bench.serve(0);
        assert_eq!(pool(&bench).len(), places, "minimised: {minimised}");
    }
}

/// A program that refuses the windows of the pool, as the editor does over its own: they are asked
/// once for each surface raised, and the surface is told closed. Fault seen failing: a window refused
/// asked again at each turn, which wakes the loop for ever.
#[test]
fn a_window_refused_is_not_asked_again_until_the_next_surface() {
    let mut bench = Bench::new(PopupSettings::default());
    let owner = bench.windows[0];
    for _ in 0..2 {
        let (list, _) = bench.open(owner, |_| {});
        let mut asked = 0;
        for _ in 0..10 {
            bench.serve(0);
            let state = bench.popups.state();
            let raised = state.open.iter().map(|open| open.placed.window);
            let kept = state.pool.iter().map(|kept| kept.window);
            let refused: Vec<WindowId> = raised.chain(kept).collect();
            drop(state);
            asked += refused.len();
            for window in refused {
                let _ = bench.client.request_destroy(window);
                bench.line.closed(window);
            }
        }
        assert_eq!(asked, PopupSettings::default().places());
        assert_eq!(bench.closed(), [(list, CloseCause::WindowLost)]);
    }
}
