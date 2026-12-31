//! The windows of the system as the editor holds them, and what a turn of its loop lends it
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md).
//!
//! The loop and the windows are those of `t3dd_platform`: it makes them, changes them and says their
//! events. The editor holds each by a [`SystemWindow`], which reads what the events and the last turn
//! said of it, and keeps what is asked of it until the end of the turn ([`Desk::apply`]): the windows
//! of the system are lent for a turn alone ([`LoopTurn`]), never at an event.
//!
//! Every window other than the main one hears its events by one distributor ([`hear`]): which event
//! plays what is written once there, and the window gives only what receives it ([`Listener`]).
//!
//! At rest it costs a look at each window per turn.

use std::cell::{Cell, Ref, RefCell};
use std::num::{NonZeroU32, NonZeroUsize};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use raw_window_handle::{HandleError, HasWindowHandle, WindowHandle};
use t3dd_base::{MonotonicClock, NanoDuration, Nanos, RawHandle};
use t3dd_controls::widgets::{Event, Mods, WindowButton};
use t3dd_platform::{
    CursorIcon, CursorMode, DisplayInfo, DisplayKey, DisplayTable, HeaderWindow, HeaderWindows,
    KeyModifiers, LogicalKey, LoopWaker, NativeCreated, NativeWindowId, NativeWindows,
    PlatformEvent, SettlingSight, WindowChange, WindowFrame, WindowId, WindowKeepAlive, WindowMode,
    WindowPlace, WindowSpec,
};

use t3dd_system_ui::{ProgramBoxes, SystemUi};

use crate::app::Wake;
use crate::command::{control_key, mods_of};
use crate::input::{self, point_of};
use crate::panes::Grip;

/// Fixed (structure): the displays the editor reads at most.
const DISPLAYS_MOST: NonZeroUsize = match NonZeroUsize::new(64) {
    Some(most) => most,
    None => NonZeroUsize::MIN,
};

/// A size in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PixelSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl PixelSize {
    pub(crate) const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// The size of `points` at `scale` pixels to the point.
    pub(crate) fn of_points((width, height): (f64, f64), scale: f64) -> Self {
        Self::new(
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        )
    }

    /// It, in points of a screen of `scale` pixels to the point.
    pub(crate) fn points(self, scale: f64) -> (f64, f64) {
        (
            f64::from(self.width) / scale,
            f64::from(self.height) / scale,
        )
    }
}

/// A point of the desktop, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PixelPoint {
    pub(crate) x: i32,
    pub(crate) y: i32,
}

impl PixelPoint {
    pub(crate) const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// It, in points of a screen of `scale` pixels to the point.
    pub(crate) fn points(self, scale: f64) -> (f64, f64) {
        (f64::from(self.x) / scale, f64::from(self.y) / scale)
    }
}

/// A screen, as the system says it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Screen {
    pub(crate) key: DisplayKey,
    /// Its top left corner on the desktop.
    pub(crate) position: PixelPoint,
    pub(crate) size: PixelSize,
    pub(crate) scale: f64,
    /// Its images a second; none when the system does not say them.
    pub(crate) rate_hz: Option<f64>,
}

impl Screen {
    fn of(display: &DisplayInfo) -> Self {
        let [x, y] = display.position_px;
        let [width, height] = display.size_px;
        Self {
            key: display.key,
            position: PixelPoint::new(x, y),
            size: PixelSize::new(width, height),
            scale: display.scale,
            rate_hz: display
                .nominal
                .map(|rate| f64::from(rate.num()) / f64::from(rate.den()))
                .filter(|hz| *hz > 0.0),
        }
    }
}

/// What the editor knows of a window: what the events and the last turn said of it.
#[derive(Debug)]
pub(crate) struct Known {
    id: NativeWindowId,
    /// Its name for the boxes of the system over it, never given again.
    box_id: WindowId,
    /// What it was asked with, and the window it was made over.
    asked: WindowSpec,
    parent: Option<NativeWindowId>,
    /// Its title, as last asked.
    title: RefCell<Box<str>>,
    size: Cell<PixelSize>,
    scale: Cell<f64>,
    frame: Cell<Option<WindowFrame>>,
    screen: Cell<Option<Screen>>,
    focused: Cell<bool>,
    visible: Cell<bool>,
    minimized: Cell<bool>,
    /// Whether the system holds it out of sight, covered or behind a locked screen.
    occluded: Cell<bool>,
    sight: Cell<SettlingSight>,
    maximized: Cell<bool>,
    full_screen: Cell<bool>,
    /// The least size of its content, as last asked: the system holds a person to it, not a program.
    least: Cell<Option<[u32; t3dd_math::PAIR_PARTS]>>,
    /// Whether it may be elsewhere, or on another screen, since it was last read.
    moved: Cell<bool>,
    /// Whether an image of it is asked.
    redraw: Cell<bool>,
    /// The cursor the editor last asked, and whether an edge of the window has its own over it.
    cursor: Cell<CursorIcon>,
    edge_cursor: Cell<bool>,
}

impl Known {
    /// The cursor the editor last asked.
    pub(crate) fn cursor(&self) -> CursorIcon {
        self.cursor.get()
    }

    /// Says whether the pointer has the cursor of an edge: that of the editor waits meanwhile.
    pub(crate) fn set_edge_cursor(&self, on: bool) {
        self.edge_cursor.set(on);
    }

    /// Whether the pointer has the cursor of an edge.
    pub(crate) fn has_edge_cursor(&self) -> bool {
        self.edge_cursor.get()
    }

    pub(crate) fn id(&self) -> NativeWindowId {
        self.id
    }

    /// What it was asked with, its parent left out ([`Self::parent`]).
    pub(crate) fn asked(&self) -> &WindowSpec {
        &self.asked
    }

    /// The window it was made over.
    pub(crate) fn parent(&self) -> Option<NativeWindowId> {
        self.parent
    }

    /// Its title, as last asked.
    pub(crate) fn title(&self) -> Ref<'_, str> {
        Ref::map(self.title.borrow(), |title| &**title)
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.visible.get()
    }

    pub(crate) fn has_focus(&self) -> bool {
        self.focused.get()
    }

    pub(crate) fn is_minimized(&self) -> bool {
        self.minimized.get()
    }

    /// Whether it fills the screen, as last read.
    pub(crate) fn fills_screen(&self) -> bool {
        self.full_screen.get()
    }

    /// The size `asked` of its content, never under the least it was given.
    pub(crate) fn size_within(
        &self,
        asked: [u32; t3dd_math::PAIR_PARTS],
    ) -> [u32; t3dd_math::PAIR_PARTS] {
        let [least_width, least_height] = self.least.get().unwrap_or_default();
        let [width, height] = asked;
        [width.max(least_width), height.max(least_height)]
    }

    /// What the module `window` is told of it as it is lent to it.
    pub(crate) fn created(&self) -> NativeCreated {
        let PixelSize { width, height } = self.size.get();
        NativeCreated {
            id: self.id,
            size_px: [width, height],
            position_px: self
                .frame
                .get()
                .map(|frame| frame.outer_px)
                .unwrap_or_default(),
            scale: self.scale.get(),
            minimized: Some(self.minimized.get()),
            own_close: false,
        }
    }

    /// Takes whether the system holds it out of sight: one that comes in sight so draws its image.
    fn see(&self, occluded: bool) {
        if self.occluded.replace(occluded) && !occluded {
            self.redraw.set(true);
        }
    }

    /// The height of the bar the system draws over its content, in pixels: read off its two corners,
    /// never off its size, which may be one just asked.
    fn bar_height(&self) -> Option<u32> {
        let frame = self.frame.get()?;
        let ([_, inner], [_, outer]) = (frame.inner_px, frame.outer_px);
        Some(u32::try_from(inner.saturating_sub(outer)).unwrap_or(0))
    }
}

/// What is asked of a window until the end of the turn.
#[derive(Debug)]
enum Ask {
    Change(WindowChange),
    /// Its boxes of the system, asked by this name of it, go first.
    Close(WindowId),
}

#[derive(Debug)]
struct Shared {
    windows: RefCell<Vec<Rc<Known>>>,
    asks: RefCell<Vec<(NativeWindowId, Ask)>>,
    /// The screens, as last read: at the opening of a window, before one is placed, and once a window
    /// is on one that is not among them.
    screens: RefCell<Vec<Screen>>,
    /// The clock the sight of the windows is waited on: that of an engine leaves with it.
    clock: MonotonicClock,
    /// `window.sight_settle_ms`, as last read.
    settles: Cell<NanoDuration>,
    /// The boxes of the system the editor asks: one count with those of the module `system_ui`.
    boxes: RefCell<ProgramBoxes>,
    /// The windows named so far ([`Known::box_id`]).
    named: Cell<u32>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            windows: RefCell::default(),
            asks: RefCell::default(),
            screens: RefCell::default(),
            clock: MonotonicClock::start(),
            settles: Cell::default(),
            boxes: RefCell::default(),
            named: Cell::default(),
        }
    }
}

/// The windows of the system the editor holds.
#[derive(Clone, Debug, Default)]
pub(crate) struct Desk(Rc<Shared>);

impl Desk {
    /// What `event` says of the window it is of; before the editor hears it.
    pub(crate) fn note(&self, event: &PlatformEvent<'_>) {
        let Some(known) = event.window().and_then(|id| self.known(id)) else {
            return;
        };
        match *event {
            PlatformEvent::Resized {
                size_px: [width, height],
                minimized,
                maximized,
                ..
            } => {
                known.size.set(PixelSize::new(width, height));
                known.minimized.set(minimized.unwrap_or(false));
                if let Some(maximized) = maximized {
                    known.maximized.set(maximized);
                }
                known.moved.set(true);
            }
            PlatformEvent::Maximized { maximized, .. } => known.maximized.set(maximized),
            PlatformEvent::Minimized { minimized, .. } => known.minimized.set(minimized),
            PlatformEvent::ScaleChanged { scale, .. } => {
                known.scale.set(scale);
                known.moved.set(true);
            }
            PlatformEvent::Moved {
                position_px: [x, y],
                ..
            } => {
                // Its inner corner goes with the outer one, until both are read.
                if let Some(mut frame) = known.frame.get() {
                    let [left, top] = frame.outer_px;
                    let [inner_left, inner_top] = frame.inner_px;
                    frame.inner_px = [
                        inner_left.saturating_add(x.saturating_sub(left)),
                        inner_top.saturating_add(y.saturating_sub(top)),
                    ];
                    frame.outer_px = [x, y];
                    known.frame.set(Some(frame));
                }
                known.moved.set(true);
            }
            PlatformEvent::Focus {
                focused, minimized, ..
            } => {
                known.focused.set(focused);
                // As the module takes it: one that has the focus is not, unless the system says so.
                if focused && minimized != Some(true) {
                    known.minimized.set(false);
                }
            }
            PlatformEvent::Occluded {
                occluded,
                minimized,
                ..
            } => {
                known.occluded.set(occluded);
                // One in sight is not minimised, though the system may say so as it opens.
                if let Some(minimized) = minimized {
                    known.minimized.set(minimized && occluded);
                }
            }
            _ => {}
        }
    }

    /// Reads again of the system what no event says: the windows filled the screen or left it, and
    /// where those that moved are. The ones that moved.
    pub(crate) fn refresh(&self, natives: &mut dyn NativeWindows) -> Vec<NativeWindowId> {
        let mut moved = Vec::new();
        for known in self.0.windows.borrow().iter() {
            if let Some(window) = natives.header_window(known.id) {
                known.full_screen.set(window.full_screen());
            }
            if known.moved.take() {
                self.read(known, natives);
                moved.push(known.id);
            }
        }
        moved
    }

    /// Reads the sight of `known`, just shown.
    fn shown(&self, known: &Known, natives: &mut dyn NativeWindows) {
        let again = self.0.clock.now().saturating_add(self.0.settles.get());
        let mut sight = known.sight.get();
        if sight.shown(natives, known.id, again) {
            known.occluded.set(false);
        }
        known.sight.set(sight);
    }

    /// Reads again the sight of the windows shown a moment ago, whose time came: one that comes in
    /// sight so draws its image. `settles` is that moment for the windows shown from now on
    /// (`window.sight_settle_ms`).
    pub(crate) fn settle_sight(&self, natives: &mut dyn NativeWindows, settles: NanoDuration) {
        self.0.settles.set(settles);
        let now = self.0.clock.now();
        for known in self.0.windows.borrow().iter() {
            let mut sight = known.sight.get();
            if !sight.comes_due(now) {
                continue;
            }
            known.sight.set(sight);
            if known.visible.get()
                && let Some(occluded) = natives.occluded(known.id)
            {
                known.see(occluded);
            }
        }
    }

    /// The system just answered whether the window `id` is out of sight: believed, unless it was shown a
    /// moment ago, when the answer is not settled ([`Self::settle_sight`]).
    pub(crate) fn sight_read(&self, id: NativeWindowId, occluded: bool) {
        if let Some(known) = self.known(id)
            && known.visible.get()
            && known.sight.get().due().is_none()
        {
            known.see(occluded);
        }
    }

    /// Brings now the moment the sight of the windows that wait for it is read again.
    #[cfg(test)]
    pub(crate) fn sight_comes_due(&self, natives: &mut dyn NativeWindows) {
        for known in self.0.windows.borrow().iter() {
            let mut sight = known.sight.get();
            if sight.due().is_some() {
                sight.shown(natives, known.id, t3dd_base::Nanos(0));
                known.sight.set(sight);
            }
        }
    }

    /// When the sight of a window is next read again ([`Self::settle_sight`]).
    pub(crate) fn sight_due(&self) -> Option<Instant> {
        let windows = self.0.windows.borrow();
        let due = windows
            .iter()
            .filter_map(|known| known.sight.get().due())
            .min()?;
        self.when(due)
    }

    /// Puts in `out` the windows an image is asked of, their asking taken.
    pub(crate) fn take_redraws(&self, out: &mut Vec<NativeWindowId>) {
        let windows = self.0.windows.borrow();
        out.extend(
            windows
                .iter()
                .filter(|known| known.redraw.take())
                .map(|known| known.id),
        );
    }

    /// Whether an image of a window is asked.
    pub(crate) fn redraws(&self) -> bool {
        self.0
            .windows
            .borrow()
            .iter()
            .any(|known| known.redraw.get())
    }

    /// Does what was asked of the windows, in the order it was asked.
    pub(crate) fn apply(&self, natives: &mut dyn NativeWindows) {
        for (id, ask) in self.0.asks.take() {
            match ask {
                // The edge under the pointer has its cursor: this one comes back after it.
                Ask::Change(WindowChange::CursorIcon(_))
                    if self.known(id).is_some_and(|known| known.has_edge_cursor()) => {}
                Ask::Change(change) => {
                    if let Err(refused) = natives.change(id, &change) {
                        t3dd_base::say_error!("t3dd-editor: a window is not changed: {refused}");
                    }
                    if let Some(known) = self.known(id) {
                        match change {
                            // The size the system gave, which no event says when it kept the one
                            // before.
                            WindowChange::Size(_) => self.read(&known, natives),
                            WindowChange::LeastSize(least) => known.least.set(least),
                            WindowChange::Visible(true) => self.shown(&known, natives),
                            _ => {}
                        }
                    }
                }
                Ask::Close(box_id) => {
                    self.0.boxes.borrow_mut().closing(box_id);
                    natives.destroy(id);
                }
            }
        }
    }

    /// Shows the boxes of the system asked, and takes away those answered; `service`, the module
    /// `system_ui` of the engine served, shows its own by the same count.
    pub(crate) fn serve_boxes(&self, natives: &mut dyn NativeWindows, service: Option<&SystemUi>) {
        let mut windows = BoxWindows {
            desk: self,
            natives,
        };
        let now = self.0.clock.now();
        self.0.boxes.borrow_mut().serve(&mut windows, service, now);
    }

    /// The boxes of the system the editor asks.
    pub(crate) fn boxes(&self) -> Ref<'_, ProgramBoxes> {
        self.0.boxes.borrow()
    }

    /// When a box of the system that could not show yet is tried again ([`Self::serve_boxes`]).
    pub(crate) fn boxes_due(&self) -> Option<Instant> {
        self.when(self.0.boxes.borrow().due()?)
    }

    /// The moment `due` of the clock of the desk, on the clock of the loop.
    fn when(&self, due: Nanos) -> Option<Instant> {
        let ahead = due.saturating_since(self.0.clock.now());
        Instant::now().checked_add(Duration::from_nanos(ahead.0))
    }

    /// A name for one more window.
    fn name(&self) -> WindowId {
        let index = self.0.named.get();
        self.0.named.set(index.wrapping_add(1));
        WindowId::from_raw(RawHandle::new(index, NonZeroU32::MIN))
    }

    /// The windows the editor holds, in the order they were made.
    pub(crate) fn windows(&self) -> Ref<'_, [Rc<Known>]> {
        Ref::map(self.0.windows.borrow(), Vec::as_slice)
    }

    /// The window `created` as `spec` asked it, over `parent`, whose hold is `hold`.
    fn hold(
        &self,
        created: &NativeCreated,
        (spec, parent): (&WindowSpec, Option<NativeWindowId>),
        (hold, natives): (WindowKeepAlive, &mut dyn NativeWindows),
    ) -> SystemWindow {
        let [width, height] = created.size_px;
        let known = Rc::new(Known {
            id: created.id,
            box_id: self.name(),
            asked: spec.clone(),
            parent,
            title: RefCell::new(spec.title.clone()),
            size: Cell::new(PixelSize::new(width, height)),
            scale: Cell::new(created.scale),
            frame: Cell::new(None),
            screen: Cell::new(None),
            focused: Cell::new(false),
            visible: Cell::new(spec.placement.visible),
            minimized: Cell::new(created.minimized.unwrap_or(false)),
            occluded: Cell::new(false),
            sight: Cell::default(),
            maximized: Cell::new(false),
            full_screen: Cell::new(spec.mode != WindowMode::Windowed),
            least: Cell::new(spec.placement.least_size_px),
            moved: Cell::new(false),
            redraw: Cell::new(false),
            cursor: Cell::new(CursorIcon::Default),
            edge_cursor: Cell::new(false),
        });
        self.read_screens(natives);
        self.read(&known, natives);
        if known.visible.get() {
            self.shown(&known, natives);
        }
        self.0.windows.borrow_mut().push(Rc::clone(&known));
        SystemWindow {
            known,
            desk: self.clone(),
            hold,
        }
    }

    pub(crate) fn known(&self, id: NativeWindowId) -> Option<Rc<Known>> {
        self.0
            .windows
            .borrow()
            .iter()
            .find(|known| known.id == id)
            .cloned()
    }

    /// Reads where `known` is, its size, its density and its screen.
    fn read(&self, known: &Known, natives: &mut dyn NativeWindows) {
        known.frame.set(natives.frame_of(known.id));
        if let (Some(frame), Some(bar)) = (known.frame.get(), known.bar_height()) {
            let [width, height] = frame.outer_size_px;
            known
                .size
                .set(PixelSize::new(width, height.saturating_sub(bar)));
        }
        if let Some(window) = natives.header_window(known.id) {
            known.scale.set(window.scale());
        }
        let Some(key) = natives.display_of(known.id) else {
            known.screen.set(None);
            return;
        };
        if self.screen_of(key).is_none() {
            self.read_screens(natives);
        }
        known.screen.set(self.screen_of(key));
    }

    fn screen_of(&self, key: DisplayKey) -> Option<Screen> {
        self.0
            .screens
            .borrow()
            .iter()
            .find(|screen| screen.key == key)
            .copied()
    }

    /// The screen that has the point (`x`, `y`) of the desktop, in points.
    fn screen_at(&self, (x, y): (f64, f64)) -> Option<Screen> {
        let screens = self.0.screens.borrow();
        let holds = |screen: &&Screen| {
            let (left, top) = screen.position.points(screen.scale);
            let (width, height) = screen.size.points(screen.scale);
            (0.0..width).contains(&(x - left)) && (0.0..height).contains(&(y - top))
        };
        screens.iter().find(holds).copied()
    }

    /// Where the point `at` of the desktop is, in points: on its screen, or by its pixels at `scale`
    /// when no screen has it.
    fn place_at(&self, (x, y): (f64, f64), scale: f64) -> WindowPlace {
        let pixels = |(across, down): (f64, f64), scale: f64| {
            [
                (across * scale).round() as i32,
                (down * scale).round() as i32,
            ]
        };
        match self.screen_at((x, y)) {
            Some(screen) => {
                let (left, top) = screen.position.points(screen.scale);
                WindowPlace::OnDisplay {
                    display: screen.key,
                    at_px: pixels((x - left, y - top), screen.scale),
                }
            }
            None => WindowPlace::Desktop(pixels((x, y), scale)),
        }
    }

    /// Reads the screens of the system, and gives each window its own as it is now.
    fn read_screens(&self, natives: &mut dyn NativeWindows) {
        let mut read = DisplayTable::new(DISPLAYS_MOST);
        let _outcome = natives.displays().read(&mut read);
        let mut screens = self.0.screens.borrow_mut();
        screens.clear();
        screens.extend(read.displays().iter().map(Screen::of));
        for known in self.0.windows.borrow().iter() {
            if let Some(kept) = known.screen.get()
                && let Some(now) = screens.iter().find(|screen| screen.key == kept.key)
            {
                known.screen.set(Some(*now));
            }
        }
    }
}

/// The windows of the editor, as the boxes of the system over them know them.
struct BoxWindows<'a> {
    desk: &'a Desk,
    natives: &'a mut dyn NativeWindows,
}

impl HeaderWindows for BoxWindows<'_> {
    fn window(&mut self, id: WindowId) -> Option<&dyn HeaderWindow> {
        let native = {
            let windows = self.desk.windows();
            windows.iter().find(|known| known.box_id == id)?.id
        };
        self.natives.header_window(native)
    }

    /// A box is asked over a window that is made.
    fn asked(&self, _: WindowId) -> bool {
        false
    }
}

/// A window of the system the editor holds: dropped, it closes at the end of the turn.
#[derive(Debug)]
pub(crate) struct SystemWindow {
    known: Rc<Known>,
    desk: Desk,
    hold: WindowKeepAlive,
}

impl SystemWindow {
    pub(crate) fn id(&self) -> NativeWindowId {
        self.known.id
    }

    /// What asks a box of the system over it: the boxes, and its name there.
    pub(crate) fn asks_boxes(&self) -> (Desk, WindowId) {
        (self.desk.clone(), self.known.box_id)
    }

    /// The size of its content.
    pub(crate) fn inner_size(&self) -> PixelSize {
        self.known.size.get()
    }

    pub(crate) fn scale_factor(&self) -> f64 {
        self.known.scale.get()
    }

    /// The top left corner of its content on the desktop, where the system says it.
    pub(crate) fn inner_position(&self) -> Option<PixelPoint> {
        self.known.frame.get().map(|frame| {
            let [x, y] = frame.inner_px;
            PixelPoint::new(x, y)
        })
    }

    /// The top left corner of its frame on the desktop, where the system says it.
    pub(crate) fn outer_position(&self) -> Option<PixelPoint> {
        self.known.frame.get().map(|frame| {
            let [x, y] = frame.outer_px;
            PixelPoint::new(x, y)
        })
    }

    /// The height of the bar the system draws over its content, in pixels.
    pub(crate) fn bar_height(&self) -> Option<u32> {
        self.known.bar_height()
    }

    /// The screen it is on.
    pub(crate) fn screen(&self) -> Option<Screen> {
        self.known.screen.get()
    }

    pub(crate) fn has_focus(&self) -> bool {
        self.known.has_focus()
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.known.visible.get()
    }

    pub(crate) fn is_minimized(&self) -> bool {
        self.known.minimized.get()
    }

    /// Whether the system holds it out of sight: it draws nothing then.
    pub(crate) fn is_occluded(&self) -> bool {
        self.known.occluded.get()
    }

    /// Whether it fills the screen, as the system last said it.
    pub(crate) fn fills_screen(&self) -> bool {
        self.known.fills_screen()
    }

    /// Asks an image of it: the editor hears `PlatformEvent::RedrawRequested` at the next turn,
    /// which comes at once.
    pub(crate) fn request_redraw(&self) {
        self.known.redraw.set(true);
    }

    pub(crate) fn set_title(&self, title: &str) {
        *self.known.title.borrow_mut() = title.into();
        self.ask(WindowChange::Title(title.into()));
    }

    pub(crate) fn set_visible(&self, visible: bool) {
        self.known.visible.set(visible);
        self.ask(WindowChange::Visible(visible));
    }

    pub(crate) fn set_minimized(&self, minimized: bool) {
        self.ask(WindowChange::Minimized(minimized));
    }

    pub(crate) fn set_maximized(&self, maximized: bool) {
        self.known.maximized.set(maximized);
        self.ask(WindowChange::Maximized(maximized));
    }

    /// Does what `button`, drawn in its head by the editor, asks of the window itself: put away, made
    /// as large as its screen or given its size back. Its closing is its owner's.
    pub(crate) fn press_button(&self, button: WindowButton) {
        match button {
            WindowButton::Close => {}
            WindowButton::Minimize => self.set_minimized(true),
            WindowButton::Zoom => self.set_maximized(!self.known.maximized.get()),
        }
    }

    pub(crate) fn set_full_screen(&self, on: bool) {
        self.ask(WindowChange::Mode(if on {
            WindowMode::Borderless { display: None }
        } else {
            WindowMode::Windowed
        }));
    }

    pub(crate) fn set_cursor(&self, icon: CursorIcon) {
        self.known.cursor.set(icon);
        self.ask(WindowChange::CursorIcon(icon));
    }

    /// Holds the pointer in place, hidden, so that the mouse alone is heard; or lets it go.
    pub(crate) fn hold_pointer(&self, on: bool) {
        self.ask(WindowChange::Cursor(if on {
            CursorMode::Locked
        } else {
            CursorMode::Visible
        }));
    }

    pub(crate) fn set_document_edited(&self, edited: bool) {
        self.ask(WindowChange::DocumentEdited(edited));
    }

    /// Brings it to the front with the focus.
    pub(crate) fn focus_window(&self) {
        self.ask(WindowChange::Focus);
    }

    /// Asks its content `size` large: read so at once, and as the system gives it by its event.
    pub(crate) fn resize(&self, size: PixelSize) {
        self.known.size.set(size);
        self.ask(WindowChange::Size([size.width, size.height]));
    }

    /// Puts the top left corner of its frame at `at` on the desktop.
    pub(crate) fn set_outer_position(&self, at: PixelPoint) {
        self.ask(WindowChange::Position([at.x, at.y]));
    }

    /// Where a window opened over it is put for its corner to be at `at`, in points of the desktop.
    pub(crate) fn place_at(&self, at: (f64, f64)) -> WindowPlace {
        self.desk.place_at(at, self.scale_factor())
    }

    /// Puts the top left corner of its frame at `at`, in points of the desktop.
    pub(crate) fn set_place(&self, at: (f64, f64)) {
        self.ask(WindowChange::Place(self.place_at(at)));
    }

    /// The least size of its content, in points.
    pub(crate) fn set_least_size(&self, least: (f64, f64)) {
        let least = PixelSize::of_points(least, self.scale_factor());
        self.ask(WindowChange::LeastSize(Some([least.width, least.height])));
    }

    fn ask(&self, change: WindowChange) {
        self.desk
            .0
            .asks
            .borrow_mut()
            .push((self.known.id, Ask::Change(change)));
    }
}

impl Drop for SystemWindow {
    fn drop(&mut self) {
        let id = self.known.id;
        let shared = &self.desk.0;
        shared.windows.borrow_mut().retain(|known| known.id != id);
        let asked = Ask::Close(self.known.box_id);
        shared.asks.borrow_mut().push((id, asked));
    }
}

impl HasWindowHandle for SystemWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.hold.window_handle()
    }
}

impl HeaderWindow for SystemWindow {
    fn handle(&self) -> Option<WindowHandle<'_>> {
        self.window_handle().ok()
    }

    fn scale(&self) -> f64 {
        self.scale_factor()
    }

    fn full_screen(&self) -> bool {
        self.fills_screen()
    }

    fn maximized(&self) -> bool {
        self.known.maximized.get()
    }

    fn display(&self) -> Option<DisplayKey> {
        self.screen().map(|screen| screen.key)
    }
}

/// What gives the loop a wake from any thread: read at its next turn, which it asks at once.
#[derive(Clone)]
pub(crate) struct WakeSender {
    wakes: Sender<Wake>,
    waker: Arc<dyn LoopWaker>,
}

impl std::fmt::Debug for WakeSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WakeSender").finish_non_exhaustive()
    }
}

impl WakeSender {
    /// What gives the wakes to the loop `waker` wakes, and where it reads them.
    pub(crate) fn new(waker: Arc<dyn LoopWaker>) -> (Self, Receiver<Wake>) {
        let (wakes, read) = channel();
        (Self { wakes, waker }, read)
    }

    /// Gives `wake` to the loop; lost once the loop left, with nothing left to wake.
    pub(crate) fn send(&self, wake: Wake) {
        if self.wakes.send(wake).is_ok() {
            self.waker.wake();
        }
    }
}

/// How the loop waits after a turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pace {
    /// Until an event or a wake.
    Rest,
    /// Until then at the latest.
    Until(Instant),
    /// Not at all: an image is asked after another.
    Again,
}

impl Pace {
    /// This pace, the loop waiting no longer than `at` when there is one.
    pub(crate) fn no_later(self, at: Option<Instant>) -> Self {
        match (self, at) {
            (Self::Rest, Some(at)) => Self::Until(at),
            (Self::Until(until), Some(at)) => Self::Until(until.min(at)),
            (pace, _) => pace,
        }
    }
}

/// What a turn of the loop lends the editor, and what the editor asks of the loop in it.
pub(crate) struct LoopTurn<'a> {
    desk: &'a Desk,
    /// The windows of the system; none at an event.
    natives: RefCell<Option<&'a mut (dyn NativeWindows + 'a)>>,
    pace: Cell<Option<Pace>>,
    leaves: Cell<bool>,
}

impl<'a> LoopTurn<'a> {
    /// A turn that lends the windows of the system.
    pub(crate) fn lending(desk: &'a Desk, natives: &'a mut (dyn NativeWindows + 'a)) -> Self {
        Self {
            natives: RefCell::new(Some(natives)),
            ..Self::at_event(desk)
        }
    }

    /// A turn at an event, where no window is lent.
    pub(crate) fn at_event(desk: &'a Desk) -> Self {
        Self {
            desk,
            natives: RefCell::new(None),
            pace: Cell::new(None),
            leaves: Cell::new(false),
        }
    }

    /// Whether the editor leaves its loop, and how the loop waits, when this turn said it.
    pub(crate) fn end(self) -> (bool, Option<Pace>) {
        (self.leaves.get(), self.pace.get())
    }

    /// Leaves the loop at the end of the turn.
    pub(crate) fn exit(&self) {
        self.leaves.set(true);
    }

    pub(crate) fn wait(&self, pace: Pace) {
        self.pace.set(Some(pace));
    }

    /// Whether it lends the windows of the system: a window can be made now.
    pub(crate) fn makes_windows(&self) -> bool {
        self.natives.borrow().is_some()
    }

    /// Makes the window `spec` asks, over `parent` when it is a child.
    pub(crate) fn create(
        &self,
        spec: &WindowSpec,
        parent: Option<&SystemWindow>,
    ) -> Result<SystemWindow, String> {
        let mut lent = self.natives.borrow_mut();
        let natives = lent
            .as_deref_mut()
            .ok_or("a window of the system: none is made at an event")?;
        // What was asked before, first: where its parent goes, a window that closes.
        self.desk.apply(natives);
        let refused = |error| format!("a window of the system: {error}");
        let parent = parent.map(SystemWindow::id);
        let created = natives.create(spec, parent).map_err(refused)?;
        let hold = natives
            .keep_alive(created.id)
            .ok_or("a window of the system: closed as it opened")?;
        Ok(self.desk.hold(&created, (spec, parent), (hold, natives)))
    }

    /// Does what was asked of `window` now, and reads the size its frame then gives its content:
    /// the size a window hidden opens at, before its events say it.
    pub(crate) fn settle(&self, window: &SystemWindow) {
        let mut lent = self.natives.borrow_mut();
        let Some(natives) = lent.as_deref_mut() else {
            return;
        };
        self.desk.apply(natives);
        self.desk.read(&window.known, natives);
    }

    /// Reads the screens again, before a window is placed among them: no event says that one was
    /// unplugged, moved or given another size.
    pub(crate) fn read_screens(&self) {
        if let Some(natives) = self.natives.borrow_mut().as_deref_mut() {
            self.desk.read_screens(natives);
        }
    }

    /// The screens of the system as they are now, the first of the system first.
    pub(crate) fn screens(&self) -> Vec<Screen> {
        self.read_screens();
        self.desk.0.screens.borrow().clone()
    }
}

/// What a line of the wheel is to a window: how far the wheel scrolls it ([`input::wheel_down`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WheelLine {
    /// The pixels to the point of the window.
    pub(crate) scale: f64,
    /// The points of a smooth scroll that make a line (`editor.wheel.points_per_step`).
    pub(crate) points: f64,
    /// The height of a line, in pixels: a control.
    pub(crate) control: i64,
}

/// What a window other than the main one gives the distributor of its events ([`hear`]): what it
/// keeps of the pointer and of the keys held, and what its controls do of an event.
pub(crate) trait Listener {
    /// The keys held, as the events said them last.
    fn held(&mut self) -> &mut KeyModifiers;
    /// Where the pointer is over its content, in pixels, if it is.
    fn pointer(&mut self) -> Option<(f64, f64)>;
    /// Keeps the pointer moved to `at`, in the pixels of its window: where that is in its content.
    fn moved(&mut self, at: (f64, f64)) -> (f64, f64);
    /// The press of the main button it follows out of its window; none for one that follows none (a
    /// list, a menu), whose pointer is gone as it leaves.
    fn grip(&mut self) -> Option<&mut Grip>;
    /// The pointer is gone: its point forgotten, its controls told, so that nothing stays lit.
    fn gone(&mut self, mods: Mods);
    /// Gives `event` to its controls, and plays what they ask.
    fn give(&mut self, event: Event<'_>);
    /// The keys held for a press at `point`, which may be the second of a double click.
    fn press_mods(&mut self, point: (f32, f32)) -> Mods;
    /// The clock its bars of scrolling read before a press or the wheel, to show from now; none
    /// when it has no such bar.
    fn clock(&mut self) -> Option<Event<'static>>;
    /// Whether a bar still shows a moment after a release.
    fn lingers(&mut self) -> bool;
    /// Its bars are due to hide a moment from now.
    fn scrolled(&mut self);
    /// What a line of the wheel is to it; none when the wheel plays nothing there.
    fn wheel_line(&mut self) -> Option<WheelLine>;
    /// It is no longer the active window.
    fn focus_lost(&mut self);
    /// It is the active window again.
    fn focus_back(&mut self);
    /// The button of the system closes it.
    fn close(&mut self);
    /// The system gave it another size or another density.
    fn resized(&mut self);
    /// The system asks its image.
    fn draw(&mut self);

    /// The key `logical` pressed, of the place `code` on the keyboard: to its controls, by
    /// [`give_key`] unless it reads keys of its own.
    fn key(&mut self, logical: &LogicalKey<'_>, code: Option<u16>);
}

/// Gives the key `logical` to the controls of `to`: its name, or its letter with Command, else the
/// text it types.
pub(crate) fn give_key(to: &mut impl Listener, logical: &LogicalKey<'_>) {
    let held = *to.held();
    let mods = mods_of(held);
    if let Some(key) = control_key(logical, mods) {
        to.give(Event::Key(key, mods));
    } else if let Some(text) = input::typed_by(logical, held) {
        to.give(Event::Text(text));
    }
}

/// Gives `event` of a window other than the main one to what receives it, `to`: **the one writing**
/// of which event plays what (the pointer, the buttons, the wheel, the keys, the text typed, the
/// focus). It allocates nothing.
pub(crate) fn hear(to: &mut impl Listener, event: &PlatformEvent<'_>) {
    let mods = mods_of(*to.held());
    let at = to.pointer().map(point_of);
    match event {
        PlatformEvent::CloseRequested { .. } => to.close(),
        PlatformEvent::Modifiers { held, .. } => *to.held() = *held,
        PlatformEvent::Key {
            logical,
            code,
            down: true,
            synthetic: false,
            ..
        } => to.key(logical, *code),
        PlatformEvent::PointerMoved { position_px, .. } => {
            let point = to.moved(input::cursor_in_image(*position_px));
            to.give(Event::Move(point_of(point), mods));
        }
        // Nothing stays lit under a pointer gone; a drag held goes on out of the window, its last
        // point kept for the release.
        PlatformEvent::PointerLeft { .. } => {
            if to.grip().is_none_or(Grip::left) {
                to.gone(mods);
            }
        }
        PlatformEvent::MouseButton {
            button: input::LEFT_BUTTON,
            down,
            ..
        } => {
            let gone = to.grip().is_some_and(|grip| grip.pressed(*down));
            if let Some(point) = at {
                let press = if *down {
                    Event::Down(point, to.press_mods(point))
                } else {
                    Event::Up(point, mods)
                };
                // The clock first: a bar pressed or dragged shows from now, and hides a moment
                // after the release.
                if let Some(clock) = to.clock() {
                    to.give(clock);
                }
                to.give(press);
                if !*down && to.lingers() {
                    to.scrolled();
                }
            }
            // Released out of the window after a drag: the pointer is gone now.
            if gone {
                to.gone(mods);
            }
        }
        // The second button: what its control does with it (a list open closes, a menu is asked).
        PlatformEvent::MouseButton {
            button: input::RIGHT_BUTTON,
            down: true,
            ..
        } => {
            if let Some(point) = at {
                to.give(Event::Secondary(point, mods));
            }
        }
        PlatformEvent::Wheel {
            delta: [_, down],
            unit,
            ..
        } => {
            if let Some(point) = at
                && let Some(line) = to.wheel_line()
            {
                let WheelLine {
                    scale,
                    points,
                    control,
                } = line;
                let down = input::wheel_down((*down, *unit), (scale, points), control);
                // The clock first: the bar shows from now, and hides a moment after.
                let clock = to.clock();
                if let Some(clock) = clock {
                    to.give(clock);
                }
                to.give(Event::Wheel(point, down));
                if clock.is_some() {
                    to.scrolled();
                }
            }
        }
        PlatformEvent::Resized { .. } | PlatformEvent::ScaleChanged { .. } => to.resized(),
        PlatformEvent::RedrawRequested { .. } => to.draw(),
        // No longer the active window: a press whose release was lost holds no drag, and a pointer
        // that left the window during it is said gone.
        PlatformEvent::Focus { focused: false, .. } => {
            if to.grip().is_some_and(Grip::let_go) {
                to.gone(mods);
            }
            to.focus_lost();
        }
        PlatformEvent::Focus { focused: true, .. } => to.focus_back(),
        _ => {}
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use t3dd_platform::conformance::{NativeLog, NativeOp, ReferenceNatives, one_display};
    use t3dd_platform::{WheelUnit, WindowHeader, WindowPlacement};

    /// A window `size_px` large, at the size the system gives when none.
    fn spec(size_px: [u32; t3dd_math::PAIR_PARTS]) -> WindowSpec {
        WindowSpec {
            title: "".into(),
            size_px: Some(size_px),
            mode: WindowMode::Windowed,
            decorations: true,
            header: WindowHeader::System,
            ime: false,
            placement: WindowPlacement::default(),
        }
    }

    /// The window `spec` asks, made on `desk` in a turn that lends `natives`.
    fn made(desk: &Desk, natives: &mut ReferenceNatives, spec: &WindowSpec) -> SystemWindow {
        match LoopTurn::lending(desk, natives).create(spec, None) {
            Ok(window) => window,
            Err(message) => panic!("{message}"),
        }
    }

    /// A window of the tests, on `desk`.
    pub(crate) fn window(desk: &Desk, natives: &mut ReferenceNatives) -> SystemWindow {
        made(desk, natives, &spec([640, 480]))
    }

    /// A change of size heard before the turn leaves the full screen as last read; the turn that
    /// reads the window again says it moved, with the full screen of now. Fault posed: the flag of
    /// the editor read at the event → the full screen just asked is taken back.
    #[test]
    fn the_full_screen_asked_is_read_with_the_windows_that_moved() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = made(&desk, &mut natives, &spec([640, 480]));
        window.set_full_screen(true);
        desk.apply(&mut natives);
        desk.note(&PlatformEvent::Resized {
            window: window.id(),
            size_px: [1920, 1080],
            minimized: Some(false),
            maximized: None,
        });
        assert_eq!(window.inner_size(), PixelSize::new(1920, 1080));
        assert!(!window.fills_screen(), "not read at an event");
        assert_eq!(desk.refresh(&mut natives), [window.id()]);
        assert!(window.fills_screen());
        assert!(desk.refresh(&mut natives).is_empty(), "told once");
    }

    /// A window the system maximises, or gives back, is read so: the double click on its header then
    /// gives it back. Fault posed: the state told by the system not read.
    #[test]
    fn a_window_the_system_maximises_is_read_maximised() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let made = made(&desk, &mut natives, &spec([640, 480]));
        let window = made.id();
        let sized = |maximized| PlatformEvent::Resized {
            window,
            size_px: [1920, 1080],
            minimized: Some(false),
            maximized,
        };
        let told = |maximized| PlatformEvent::Maximized { window, maximized };
        for (event, maximised) in [
            (sized(Some(true)), true),
            (sized(None), true),
            (told(false), false),
            (told(true), true),
            (sized(Some(false)), false),
        ] {
            desk.note(&event);
            assert_eq!(made.known.maximized.get(), maximised);
        }
    }

    /// The buttons the editor draws in the head of a window ask the system what they say: put
    /// away, filled then given its size back; the one that closes asks it nothing, its owner does.
    /// Fault caught: a button that asks another's change.
    #[test]
    fn a_button_of_the_head_asks_the_system_its_change() {
        let desk = Desk::default();
        let log = NativeLog::default();
        let mut natives = ReferenceNatives::new(log.clone(), vec![one_display()]);
        let window = made(&desk, &mut natives, &spec([640, 480]));
        for (button, change) in [
            (WindowButton::Close, None),
            (WindowButton::Zoom, Some(WindowChange::Maximized(true))),
            (WindowButton::Zoom, Some(WindowChange::Maximized(false))),
            (WindowButton::Minimize, Some(WindowChange::Minimized(true))),
        ] {
            let before = log.ops().len();
            window.press_button(button);
            desk.apply(&mut natives);
            let asked: Vec<_> = change
                .map(|change| NativeOp::Changed(window.id(), change))
                .into_iter()
                .collect();
            let ops = log.ops().into_iter().skip(before).map(|(op, _)| op);
            assert_eq!(ops.collect::<Vec<_>>(), asked, "{button:?}");
        }
    }

    /// A window is minimised as the module `window` takes it: the end of an occlusion or the focus
    /// gives it back, unless the system says it minimised still as it takes the focus. Fault posed:
    /// the focus not read → the palettes put away with it never come back.
    #[test]
    fn a_window_given_back_is_no_longer_minimised() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let made = made(&desk, &mut natives, &spec([640, 480]));
        let window = made.id();
        let occluded = |occluded, minimized| {
            desk.note(&PlatformEvent::Occluded {
                window,
                occluded,
                minimized: Some(minimized),
            });
            made.is_minimized()
        };
        let focus = |focused, minimized| {
            desk.note(&PlatformEvent::Focus {
                window,
                focused,
                minimized,
            });
            made.is_minimized()
        };
        assert!(occluded(true, true));
        assert!(!occluded(false, true), "in sight");
        assert!(occluded(true, true));
        assert!(focus(false, Some(false)), "the focus lost says nothing");
        assert!(focus(true, Some(true)), "the system says it");
        assert!(!focus(true, None));
    }

    /// A window already covered, then minimised, is minimised at once, and given back so: the system says
    /// neither its sight nor its focus then. Fault seen failing: the event not taken → the palettes stay.
    #[test]
    fn a_window_minimised_while_covered_is_read_minimised() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let made = made(&desk, &mut natives, &spec([640, 480]));
        let window = made.id();
        desk.note(&PlatformEvent::Occluded {
            window,
            occluded: true,
            minimized: Some(false),
        });
        assert!(!made.is_minimized());
        for minimized in [true, false] {
            desk.note(&PlatformEvent::Minimized { window, minimized });
            assert_eq!(made.is_minimized(), minimized);
            assert!(made.is_occluded(), "covered still");
        }
    }

    /// The screens are read again before a window is placed among them. Fault posed: those read at
    /// the opening of the window kept → a menu placed on the screen as it was.
    #[test]
    fn a_window_placed_reads_the_screens_of_now() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = made(&desk, &mut natives, &spec([640, 480]));
        let mut smaller = one_display();
        smaller.size_px = [1280, 720];
        natives.set_displays(vec![smaller]);
        LoopTurn::lending(&desk, &mut natives).read_screens();
        let size = window.screen().map(|screen| screen.size);
        assert_eq!(size, Some(PixelSize::new(1280, 720)));
    }

    /// A window asked another size, then settled, has the size its frame gives. Fault posed: the
    /// bar read off the size just asked → a size wrong by the difference.
    #[test]
    fn a_window_settled_has_the_size_of_its_frame() {
        let desk = Desk::default();
        let mut natives = ReferenceNatives::new(NativeLog::default(), vec![one_display()]);
        let window = made(&desk, &mut natives, &spec([640, 480]));
        window.resize(PixelSize::new(320, 200));
        LoopTurn::lending(&desk, &mut natives).settle(&window);
        assert_eq!(window.inner_size(), PixelSize::new(320, 200));
    }

    /// Windows let go close at the end of the turn, in the order they were let go, no hold of the
    /// editor left on them; none is made at an event.
    #[test]
    fn a_child_let_go_before_its_parent_closes_before_it() {
        let desk = Desk::default();
        let log = NativeLog::default();
        let mut natives = ReferenceNatives::new(log.clone(), vec![one_display()]);
        let parent = made(&desk, &mut natives, &spec([640, 480]));
        let child = LoopTurn::lending(&desk, &mut natives).create(&spec([64, 48]), Some(&parent));
        let Ok(child) = child else {
            panic!("the child is made");
        };
        let ids = [child.id(), parent.id()];
        assert!(
            LoopTurn::at_event(&desk)
                .create(&spec([1, 1]), None)
                .is_err()
        );
        drop(child);
        drop(parent);
        desk.apply(&mut natives);
        let closed: Vec<NativeOp> = log
            .ops()
            .into_iter()
            .map(|(op, _)| op)
            .filter(|op| matches!(op, NativeOp::Destroyed(_) | NativeOp::HeldAtDestruction(..)))
            .collect();
        let told = ids.map(|id| [NativeOp::HeldAtDestruction(id, 1), NativeOp::Destroyed(id)]);
        assert_eq!(closed, told.concat());
    }

    /// A window of the editor that only writes down what it is given: `bar` whether it has a bar of
    /// scrolling, `follows` whether it follows a press out of its window.
    struct Told {
        held: KeyModifiers,
        cursor: Option<(f64, f64)>,
        grip: Grip,
        bar: bool,
        follows: bool,
        told: Vec<String>,
    }

    impl Told {
        fn new(bar: bool, follows: bool) -> Self {
            Self {
                held: KeyModifiers::NONE,
                cursor: None,
                grip: Grip::default(),
                bar,
                follows,
                told: Vec::new(),
            }
        }

        /// What `events` told it, in their order.
        fn hears(&mut self, events: &[PlatformEvent<'_>]) -> Vec<String> {
            for event in events {
                hear(self, event);
            }
            std::mem::take(&mut self.told)
        }

        fn tell(&mut self, what: &str) {
            self.told.push(what.to_owned());
        }
    }

    impl Listener for Told {
        fn held(&mut self) -> &mut KeyModifiers {
            &mut self.held
        }

        fn pointer(&mut self) -> Option<(f64, f64)> {
            self.cursor
        }

        fn moved(&mut self, at: (f64, f64)) -> (f64, f64) {
            self.cursor = Some(at);
            at
        }

        fn grip(&mut self) -> Option<&mut Grip> {
            self.follows.then_some(&mut self.grip)
        }

        fn gone(&mut self, _: Mods) {
            self.cursor = None;
            self.tell("gone");
        }

        fn give(&mut self, event: Event<'_>) {
            let what = match event {
                Event::Move(..) => "move".to_owned(),
                Event::Down(_, mods) if mods.double => "double".to_owned(),
                Event::Down(..) => "down".to_owned(),
                Event::Up(..) => "up".to_owned(),
                Event::Secondary(..) => "second".to_owned(),
                Event::Wheel(_, down) => format!("wheel {down}"),
                Event::Tick(_) => "clock".to_owned(),
                Event::Key(key, _) => format!("key {key:?}"),
                Event::Text(text) => format!("text {text}"),
                other => format!("{other:?}"),
            };
            self.told.push(what);
        }

        fn press_mods(&mut self, _: (f32, f32)) -> Mods {
            Mods::NONE.with_double(true)
        }

        fn clock(&mut self) -> Option<Event<'static>> {
            self.bar.then_some(Event::Tick(0))
        }

        fn lingers(&mut self) -> bool {
            self.bar
        }

        fn scrolled(&mut self) {
            self.tell("hides later");
        }

        fn wheel_line(&mut self) -> Option<WheelLine> {
            Some(WheelLine {
                scale: 2.0,
                points: 10.0,
                control: 24,
            })
        }

        fn key(&mut self, logical: &LogicalKey<'_>, _: Option<u16>) {
            give_key(self, logical);
        }

        fn focus_lost(&mut self) {
            self.tell("focus lost");
        }

        fn focus_back(&mut self) {
            self.tell("focus back");
        }

        fn close(&mut self) {
            self.tell("close");
        }

        fn resized(&mut self) {
            self.tell("resized");
        }

        fn draw(&mut self) {
            self.tell("draw");
        }
    }

    /// The window every event of these tests is of.
    const WINDOW: NativeWindowId = NativeWindowId(1);

    const MOVE: PlatformEvent<'_> = PlatformEvent::PointerMoved {
        window: WINDOW,
        position_px: [4.0, 5.0],
    };
    const LEFT: PlatformEvent<'_> = PlatformEvent::PointerLeft { window: WINDOW };

    const fn button(button: u8, down: bool) -> PlatformEvent<'static> {
        PlatformEvent::MouseButton {
            window: WINDOW,
            button,
            down,
        }
    }

    const fn focus(focused: bool) -> PlatformEvent<'static> {
        PlatformEvent::Focus {
            window: WINDOW,
            focused,
            minimized: None,
        }
    }

    const PRESS: PlatformEvent<'_> = button(input::LEFT_BUTTON, true);
    const RELEASE: PlatformEvent<'_> = button(input::LEFT_BUTTON, false);

    /// A press, a release and the wheel play where the pointer is, the clock before them for a
    /// window that has a bar, which hides a moment after. Fault posed: the clock given after the
    /// wheel → the bar never shows.
    #[test]
    fn the_clock_comes_before_a_press_and_the_wheel_where_a_bar_reads_it() {
        let wheel = PlatformEvent::Wheel {
            window: WINDOW,
            delta: [0.0, -3.0],
            unit: WheelUnit::Lines,
        };
        let nowhere = Told::new(true, true).hears(&[PRESS, RELEASE, wheel]);
        assert!(nowhere.is_empty(), "no pointer over it: {nowhere:?}");
        let second = button(input::RIGHT_BUTTON, true);
        let events = [MOVE, PRESS, RELEASE, wheel, second];
        assert_eq!(
            Told::new(true, true).hears(&events),
            [
                "move",
                "clock",
                "double",
                "clock",
                "up",
                "hides later",
                "clock",
                "wheel 72",
                "hides later",
                "second"
            ]
        );
        assert_eq!(
            Told::new(false, true).hears(&events),
            ["move", "double", "up", "wheel 72", "second"],
            "no bar, no clock"
        );
    }

    /// The wheel scrolls every window alike, a list or a menu that floats among them: a notch a line,
    /// two fingers a line each so many points of its screen, their move being in real pixels. Fault
    /// posed: a list given the pixels themselves → it scrolls otherwise than the panel it opened from.
    #[test]
    fn two_fingers_scroll_every_window_by_their_points() {
        let wheel = |down, unit| PlatformEvent::Wheel {
            window: WINDOW,
            delta: [0.0, down],
            unit,
        };
        let events = [
            MOVE,
            wheel(-1.0, WheelUnit::Lines),
            wheel(-20.0, WheelUnit::Pixels),
            wheel(-5.0, WheelUnit::Pixels),
        ];
        for follows in [true, false] {
            assert_eq!(
                Told::new(false, follows).hears(&events),
                ["move", "wheel 24", "wheel 24", "wheel 6"]
            );
        }
    }

    /// A drag held goes on out of a window that follows it: the pointer is said gone at the release,
    /// or as the window lets the focus go; at once for a list or a menu, which follows none. Fault
    /// posed: gone said as it leaves → a slider dragged out of its window lets go.
    #[test]
    fn the_pointer_gone_waits_for_the_release_of_a_drag() {
        let mut window = Told::new(false, true);
        assert_eq!(window.hears(&[MOVE, LEFT]), ["move", "gone"]);
        assert_eq!(window.hears(&[MOVE, PRESS, LEFT]), ["move", "double"]);
        assert_eq!(window.hears(&[RELEASE]), ["up", "gone"]);
        assert_eq!(window.hears(&[MOVE, PRESS, LEFT]), ["move", "double"]);
        assert_eq!(
            window.hears(&[focus(false), focus(true)]),
            ["gone", "focus lost", "focus back"]
        );
        let list = Told::new(false, false).hears(&[MOVE, PRESS, LEFT]);
        assert_eq!(list, ["move", "double", "gone"]);
    }

    /// A key pressed is given by its name, a sign as its text, and with Command as its letter; a key
    /// let go, or one the system makes up as the window takes the focus, plays nothing. Fault posed:
    /// the text typed read with Command held → a shortcut writes its letter in the field.
    #[test]
    fn a_key_is_given_by_its_name_or_as_the_text_it_types() {
        let key = |logical, down, synthetic| PlatformEvent::Key {
            window: WINDOW,
            code: None,
            logical,
            down,
            repeat: false,
            synthetic,
        };
        let enter = LogicalKey::Named(t3dd_platform::NamedKey::Enter);
        let command = PlatformEvent::Modifiers {
            window: WINDOW,
            held: KeyModifiers::SUPER,
        };
        let told = Told::new(false, true).hears(&[
            key(enter, true, false),
            key(LogicalKey::Sign("é"), true, false),
            key(enter, false, false),
            key(enter, true, true),
            command,
            key(LogicalKey::Sign("a"), true, false),
        ]);
        assert_eq!(told, ["key Enter", "text é", "key Letter('a')"]);
    }
}
