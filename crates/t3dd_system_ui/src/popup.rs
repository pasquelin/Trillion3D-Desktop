//! The surfaces of the interface raised over a window of its own: a list, a chooser of colours, a
//! bubble. Each is a window without a frame, taken from one pool for the whole program and given back
//! hidden, so that raising the next one makes no window.
//!
//! A surface is asked from any thread and placed at once, from what the main thread last read of the
//! windows and of the screens. A length of the desktop is in the unit the system counts it in: the
//! point under macOS, where screens of different scales share no pixel, and the pixel under Windows and
//! X11.
//! Each window and each screen says how many of its pixels one unit is.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, Nanos};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::{
    ChildRole, ChildWindow, DisplayKey, RaisedAlign, RaisedRules, RaisedSide, SurfaceState,
    WindowChange, WindowClient, WindowHeader, WindowId, WindowMode, WindowPlace, WindowPlacement,
    WindowRaise, WindowSpec, place_raised,
};

use crate::codes;
use crate::settings::PopupSettings;
use crate::state::SystemUi;

/// A surface to raise.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RaisedWindowRequest {
    /// The window it is raised over: one of the interface, or another raised surface (a list opened by
    /// a list), which closes it as it closes.
    pub owner: WindowId,
    /// What it is raised beside, in pixels of the owner, from the top left corner of its inner area.
    pub anchor_px: Rect,
    /// The side of the anchor asked.
    pub side: RaisedSide,
    /// The edges it shares with the anchor along that side.
    pub align: RaisedAlign,
    /// Whether it goes to the other side when it has no room on the one asked.
    pub may_flip: bool,
    /// Whether it is moved to stay whole in the work area of its screen.
    pub may_slide: bool,
    /// Its size, in pixels of the owner; the answer gives it in those of its screen.
    pub size_px: [u32; PAIR_PARTS],
    /// Whether the pointer goes through it to what is under it: a bubble.
    pub passes_pointer: bool,
    /// Whether it stays when the person presses, turns the wheel or works elsewhere: a chooser of
    /// colours. Escape, a change of its owner and a box of the system still close it.
    pub stays_open: bool,
}

impl RaisedWindowRequest {
    /// A list of `size_px` under `anchor_px` in `owner`, kept whole on its screen.
    pub const fn new(owner: WindowId, anchor_px: Rect, size_px: [u32; PAIR_PARTS]) -> Self {
        Self {
            owner,
            anchor_px,
            side: RaisedSide::Below,
            align: RaisedAlign::Start,
            may_flip: true,
            may_slide: true,
            size_px,
            passes_pointer: false,
            stays_open: false,
        }
    }

    /// Refuses an anchor that is no rectangle, or a surface without a size.
    fn checked(&self) -> Result<(), EngineError> {
        let anchor = self.anchor_px;
        let is_rect = anchor.parts().iter().all(|part| part.is_finite())
            && anchor.width >= 0.0
            && anchor.height >= 0.0;
        if is_rect && self.size_px.iter().all(|&side| side > 0) {
            return Ok(());
        }
        Err(EngineError::new(
            codes::POPUP_INVALID,
            t3dd_base::message!("the anchor or the size of the surface is not one";
                hint = "give anchor_px as left, top, width, height, and size_px above zero"),
        ))
    }
}

/// Where a raised surface is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RaisedWindowPlaced {
    /// Its window, which the interface draws in.
    pub window: WindowId,
    /// Its rectangle on the desktop, in the pixels of its screen, as `window.list` writes a place.
    pub rect_px: Rect,
    /// The side of its anchor it is on.
    pub side: RaisedSide,
    /// Its screen.
    pub display: DisplayKey,
    /// The scale of that screen: the interface draws at this one, never at the one of the owner.
    pub scale: f64,
}

/// Why a raised surface closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloseCause {
    /// The key Escape.
    Escape,
    /// A press elsewhere, in a window of ours.
    ClickOutside,
    /// The person went to another program.
    AppDeactivated,
    /// Its owner moved, changed size, was minimised or closed, or another window took the focus.
    OwnerChanged,
    /// The wheel turned elsewhere.
    Wheel,
    /// An alert, a box of files or a menu of the system was asked.
    SystemBoxOpened,
    /// A command, the interface, or the module as it stops.
    Command,
    /// It had closed already; its window, hidden for long, gave back what drew it.
    Reclaimed,
    /// Its window went away.
    WindowLost,
}

impl CloseCause {
    /// Fixed (structure): every cause, in the order of its number in the event.
    pub const ALL: [Self; 9] = [
        Self::Escape,
        Self::ClickOutside,
        Self::AppDeactivated,
        Self::OwnerChanged,
        Self::Wheel,
        Self::SystemBoxOpened,
        Self::Command,
        Self::Reclaimed,
        Self::WindowLost,
    ];

    /// Fixed (format): its number in the event `system_ui.popup.closed`.
    pub const fn word(self) -> u64 {
        self as u64
    }
}

/// What the system shows over the windows, which closes the surfaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SystemBoxKind {
    Alert,
    Files,
    /// A menu of the right click, or that of the application over a window.
    Menu,
}

impl SystemBoxKind {
    /// Fixed (format): its number in the event `system_ui.os_box_opened`.
    pub(crate) const fn word(self) -> u64 {
        self as u64
    }
}

/// What is told of the surfaces.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum PopupTold {
    /// Raised.
    Opened(u64, WindowId),
    /// Placed otherwise.
    Moved(u64, WindowId),
    /// Closed.
    Closed(u64, WindowId, CloseCause),
    /// The program took the focus, or lost it.
    #[cfg_attr(
        not(any(target_os = "macos", target_os = "linux", windows, test)),
        expect(dead_code, reason = "no line of the main thread serves there yet")
    )]
    Active(bool),
    /// A box or a menu of the system was asked.
    BoxOpened(SystemBoxKind),
}

/// A window a surface may be raised over, as the main thread last read it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Owner {
    pub(crate) window: WindowId,
    /// From the corner of its inner area on the desktop, the size of its frame, in units of the desktop.
    pub(crate) area: Rect,
    pub(crate) scale: f64,
    /// How many of its pixels one unit of the desktop is.
    pub(crate) unit_px: f64,
}

/// A screen, in units of the desktop.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Screen {
    pub(crate) key: DisplayKey,
    pub(crate) whole: Rect,
    /// What the bars of the system leave.
    pub(crate) work: Rect,
    pub(crate) scale: f64,
    /// How many of its pixels one unit of the desktop is.
    pub(crate) unit_px: f64,
}

impl Screen {
    /// The square of the distance from `at` to the screen; zero inside.
    fn far_from(&self, [x, y]: [f64; PAIR_PARTS]) -> f64 {
        let past = |at: f64, start: f64, end: f64| (start - at).max(at - end).max(0.0);
        let across = past(x, self.whole.left, self.whole.right());
        let down = past(y, self.whole.top, self.whole.bottom());
        across * across + down * down
    }
}

/// A surface raised.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Popup {
    pub(crate) id: u64,
    pub(crate) request: RaisedWindowRequest,
    pub(crate) placed: RaisedWindowPlaced,
    /// Its rectangle, in units of the desktop.
    area: Rect,
    /// How many of its pixels one unit of the desktop is.
    unit_px: f64,
    /// Its window went away.
    lost: bool,
}

/// A hidden window of the pool.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Pooled {
    pub(crate) window: WindowId,
    /// The last surface it was; none before the first.
    popup: Option<u64>,
    /// Where that surface was: a box or a menu asked over it goes there.
    was: Option<Closed>,
    pub(crate) size_px: [u32; PAIR_PARTS],
    /// Whether the interface may still hold what draws it.
    pub(crate) drawn: bool,
    /// When the main thread first saw it hidden.
    hidden_at: Option<Nanos>,
    /// Whether the loop has yet to be asked to hide it.
    to_hide: bool,
}

/// Where a surface was when it closed.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Closed {
    /// The window of the interface under it.
    root: WindowId,
    /// Its own window, as it was then.
    at: Owner,
}

/// Fixed (format): the bytes of a pixel of a surface drawn in eight bits.
const PIXEL_BYTES: u64 = 4;
/// Fixed (structure): the most images a window holds to be drawn without waiting.
const IMAGES_HELD: u64 = 3;

/// What the images of a window of `size_px` take, estimated.
const fn image_bytes([width, height]: [u32; PAIR_PARTS]) -> u64 {
    width as u64 * height as u64 * PIXEL_BYTES * IMAGES_HELD
}

/// The surfaces, the pool, and what the main thread last read.
#[derive(Debug, Default)]
pub(crate) struct Popups {
    pub(crate) owners: Vec<Owner>,
    pub(crate) screens: Vec<Screen>,
    /// The surfaces raised, the oldest first: one is always after its owner.
    pub(crate) open: Vec<Popup>,
    /// The hidden windows, the one hidden first at the start.
    pub(crate) pool: Vec<Pooled>,
    /// The windows made while the pool was in use whole.
    pub(crate) beyond_pool: u64,
    last: u64,
    ended: bool,
}

/// The window under every surface of `raised`, the oldest first, that `window` is raised over.
fn owner_of<'a>(raised: impl DoubleEndedIterator<Item = &'a Popup>, window: WindowId) -> WindowId {
    // Each step goes to an older surface: one pass is enough.
    raised.rev().fold(
        window,
        |at, one| {
            if one.is(at) { one.request.owner } else { at }
        },
    )
}

impl Popups {
    /// Where `window` is: one of the interface, or a raised one.
    fn owner(&self, window: WindowId) -> Option<Owner> {
        let raised = self.open.iter().find(|open| open.is(window));
        raised.map(Popup::as_owner).or_else(|| {
            let mut owners = self.owners.iter();
            owners.find(|owner| owner.window == window).copied()
        })
    }

    /// Where the hidden window `window` was, as its surface closed.
    fn was(&self, window: WindowId) -> Option<Closed> {
        self.pool.iter().find(|kept| kept.window == window)?.was
    }

    /// The window of the interface under every surface `window` is raised over, or was as it closed;
    /// itself for any other.
    pub(crate) fn root(&self, window: WindowId) -> WindowId {
        if let Some(was) = self.was(window) {
            return was.root;
        }
        owner_of(self.open.iter(), window)
    }

    /// The window under every surface `window` is raised over, and the point `at_px` of `window` in it:
    /// where a menu opens, since the surface closes as it comes.
    pub(crate) fn under(
        &self,
        window: WindowId,
        at_px: [f64; PAIR_PARTS],
    ) -> (WindowId, [f64; PAIR_PARTS]) {
        let root = self.root(window);
        if root == window {
            return (window, at_px);
        }
        let was = self.was(window).map(|was| was.at);
        let over = was.or_else(|| self.owner(window));
        let (Some(over), Some(below)) = (over, self.owner(root)) else {
            return (root, at_px);
        };
        let [x, y] = at_px.map(|at| at / over.unit_px);
        let at_px = [
            over.area.left + x - below.area.left,
            over.area.top + y - below.area.top,
        ]
        .map(|at| at * below.unit_px);
        (root, at_px)
    }

    /// Whether `window` is a hidden window of the pool.
    pub(crate) fn pooled(&self, window: WindowId) -> bool {
        self.pool.iter().any(|kept| kept.window == window)
    }

    /// Where `request` goes: its rectangle in units of the desktop, its side, its screen. None before the main
    /// thread read its owner and the screens.
    fn place(&self, request: &RaisedWindowRequest) -> Option<(Rect, RaisedSide, Screen)> {
        let owner = self.owner(request.owner)?;
        let anchor = request.anchor_px.parts().map(|part| part / owner.unit_px);
        let [left, top, width, height] = anchor;
        let (left, top) = (owner.area.left + left, owner.area.top + top);
        let anchor = Rect::of([left, top, width, height]);
        let centre = anchor.centre();
        // The one the anchor is on; the nearest for an anchor whose window goes past the screens.
        let far = |screen: &Screen| screen.far_from(centre);
        let nearest = |one: &&Screen, other: &&Screen| far(one).total_cmp(&far(other));
        let screen = *self.screens.iter().min_by(nearest)?;
        // Whole pixels of its screen: the window has no others. The same size to the eye.
        let size = request.size_px.map(|side| {
            let side_px = f64::from(side) / owner.scale * screen.scale;
            side_px.round().max(1.0) / screen.unit_px
        });
        let rules = RaisedRules {
            side: request.side,
            align: request.align,
            may_flip: request.may_flip,
            may_slide: request.may_slide,
        };
        let (area, side) = place_raised(anchor, size, rules, screen.work);
        Some((area, side, screen))
    }

    /// How many bytes the hidden windows still drawn hold, estimated.
    pub(crate) fn pool_bytes(&self) -> u64 {
        let drawn = self.pool.iter().filter(|kept| kept.drawn);
        drawn.map(|kept| image_bytes(kept.size_px)).sum()
    }
}

impl Popup {
    /// Its window, as another surface is raised over it.
    fn as_owner(&self) -> Owner {
        Owner {
            window: self.placed.window,
            area: self.area,
            scale: self.placed.scale,
            unit_px: self.unit_px,
        }
    }

    /// Whether its window went away.
    #[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
    pub(crate) const fn lost(&self) -> bool {
        self.lost
    }

    fn is(&self, window: WindowId) -> bool {
        self.placed.window == window && !self.lost
    }
}

/// Where a window goes: from the corner of its screen, in its pixels.
fn place_on(area: &Rect, screen: &Screen) -> WindowPlace {
    let from = |at: f64, start: f64| ((at - start) * screen.unit_px).round() as i32;
    WindowPlace::OnDisplay {
        display: screen.key,
        at_px: [
            from(area.left, screen.whole.left),
            from(area.top, screen.whole.top),
        ],
    }
}

/// The size of `area` in whole pixels, one unit of the desktop being `unit_px` of them.
fn size_on(area: &Rect, unit_px: f64) -> [u32; PAIR_PARTS] {
    [area.width, area.height].map(|side| (side * unit_px).round() as u32)
}

/// What is told of a surface at `area` of `screen`, on `side` of its anchor, in `window`.
fn placed_on(
    window: WindowId,
    area: &Rect,
    side: RaisedSide,
    screen: &Screen,
) -> RaisedWindowPlaced {
    RaisedWindowPlaced {
        window,
        rect_px: Rect::of(area.parts().map(|part| part * screen.unit_px)),
        side,
        display: screen.key,
        scale: screen.scale,
    }
}

/// What the interface, the commands and the main thread share of the surfaces.
pub(crate) struct PopupShared {
    state: Mutex<Popups>,
    /// The main thread has something to look at.
    changed: AtomicBool,
    /// The pool may lack windows: a surface was raised, a window to raise them over came or went, or
    /// a setting changed. Never set by a window the pool still counts, or one refused would be asked
    /// for ever.
    short: AtomicBool,
    /// A surface is raised: the presses and the keys count.
    any_open: AtomicBool,
    /// One of them goes as the person presses elsewhere: a list.
    any_light: AtomicBool,
    tell: Box<dyn Fn(PopupTold) + Send + Sync>,
}

impl core::fmt::Debug for PopupShared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PopupShared").finish_non_exhaustive()
    }
}

impl PopupShared {
    /// Nothing raised yet; `tell` is called for each event, never while the state is held.
    pub(crate) fn new(tell: Box<dyn Fn(PopupTold) + Send + Sync>) -> Self {
        Self {
            state: Mutex::default(),
            changed: AtomicBool::new(true),
            short: AtomicBool::new(false),
            any_open: AtomicBool::new(false),
            any_light: AtomicBool::new(false),
            tell,
        }
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, Popups> {
        self.state.locked()
    }

    pub(crate) fn tell(&self, told: PopupTold) {
        (self.tell)(told);
    }

    /// Whether a surface is raised: one load.
    pub(crate) fn any_open(&self) -> bool {
        self.any_open.load(Ordering::Acquire)
    }

    /// Whether a surface that goes at the next press elsewhere is raised: that press is for it alone, not
    /// for the edge of the window under it. One load.
    #[cfg(any(target_os = "linux", windows, test))]
    pub(crate) fn any_light(&self) -> bool {
        self.any_light.load(Ordering::Acquire)
    }

    /// The main thread looks at its next turn.
    pub(crate) fn note_changed(&self) {
        self.changed.store(true, Ordering::Release);
    }

    /// The main thread makes the windows the pool lacks at its next turn, once.
    pub(crate) fn note_short(&self) {
        self.short.store(true, Ordering::Release);
        self.note_changed();
    }

    /// Whether something changed since the last look: one load while nothing did.
    #[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
    pub(crate) fn take_changed(&self) -> bool {
        self.changed.load(Ordering::Acquire) && self.changed.swap(false, Ordering::AcqRel)
    }

    /// Whether the pool may lack windows, asked once: read before the settings it is filled by, or a
    /// setting changed meanwhile is missed.
    #[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
    pub(crate) fn take_short(&self) -> bool {
        self.short.swap(false, Ordering::AcqRel)
    }

    /// Writes whether a surface is raised, and asks the main thread to look.
    fn noted(&self, state: &Popups) {
        self.any_open
            .store(!state.open.is_empty(), Ordering::Release);
        let light = |open: &Popup| !open.request.stays_open && !open.request.passes_pointer;
        let any_light = state.open.iter().any(light);
        self.any_light.store(any_light, Ordering::Release);
        self.note_changed();
    }

    /// Raises `request` in a window of the pool, or in a new one.
    fn open(
        &self,
        windows: &WindowClient,
        settings: &PopupSettings,
        request: RaisedWindowRequest,
    ) -> Result<(u64, RaisedWindowPlaced), EngineError> {
        let mut state = self.state();
        if state.ended {
            return Err(switched_off());
        }
        let (area, side, screen) = state.place(&request).ok_or_else(owner_not_ready)?;
        let raise = WindowRaise {
            over: request.owner,
            passes_pointer: request.passes_pointer,
            size_px: size_on(&area, screen.unit_px),
            place: place_on(&area, &screen),
        };
        let window = loop {
            // The one hidden last: what draws it is the likeliest to be there still.
            let Some(kept) = state.pool.last() else {
                let window = windows
                    .request_create(&spec(&raise, true))
                    .map_err(|error| error.0)?;
                if state.open.len() >= settings.places() {
                    state.beyond_pool += 1;
                }
                break window;
            };
            let window = kept.window;
            match windows.request_raise(window, raise) {
                Err(refused) if refused.0.retryable => return Err(refused.0),
                raised => {
                    let _ = state.pool.pop();
                    // A refusal otherwise: that window is gone, and the next one is tried.
                    if raised.is_ok() {
                        break window;
                    }
                }
            }
        };
        let placed = placed_on(window, &area, side, &screen);
        state.last += 1;
        let id = state.last;
        state.open.push(Popup {
            id,
            request,
            placed,
            area,
            unit_px: screen.unit_px,
            lost: false,
        });
        self.noted(&state);
        self.note_short();
        drop(state);
        self.tell(PopupTold::Opened(id, window));
        Ok((id, placed))
    }

    /// Places the surface `id` again beside `anchor_px`, at `size_px`, each kept when absent: where it
    /// is now, and where it was. The surfaces raised over it close when it moves.
    fn set(
        &self,
        windows: &WindowClient,
        settings: &PopupSettings,
        id: u64,
        anchor_px: Option<Rect>,
        size_px: Option<[u32; PAIR_PARTS]>,
    ) -> Result<[RaisedWindowPlaced; PAIR_PARTS], EngineError> {
        let mut state = self.state();
        let at = state.open.iter().position(|open| open.id == id);
        let kept = at.and_then(|at| state.open.get(at).copied());
        let kept = kept.ok_or_else(unknown_popup)?;
        let mut request = kept.request;
        request.anchor_px = anchor_px.unwrap_or(request.anchor_px);
        request.size_px = size_px.unwrap_or(request.size_px);
        request.checked()?;
        let (area, side, screen) = state.place(&request).ok_or_else(owner_not_ready)?;
        let placed = placed_on(kept.placed.window, &area, side, &screen);
        if placed != kept.placed {
            windows
                .request_changes(placed.window, &placement(&area, &screen))
                .map_err(|error| error.0)?;
        }
        if let Some(open) = at.and_then(|at| state.open.get_mut(at)) {
            *open = Popup {
                request,
                placed,
                area,
                unit_px: screen.unit_px,
                ..kept
            };
        }
        drop(state);
        if placed != kept.placed {
            self.close_where(windows, settings, |open| {
                (open.request.owner == placed.window).then_some(CloseCause::OwnerChanged)
            });
            self.tell(PopupTold::Moved(id, placed.window));
        }
        Ok([placed, kept.placed])
    }

    /// Closes each surface `cause` gives a cause for, and those raised over it: how many.
    pub(crate) fn close_where(
        &self,
        windows: &WindowClient,
        settings: &PopupSettings,
        mut cause: impl FnMut(&Popup) -> Option<CloseCause>,
    ) -> usize {
        if !self.any_open() {
            return 0;
        }
        let mut closed: Vec<(Popup, CloseCause)> = Vec::new();
        let mut state = self.state();
        state.open.retain(|open| {
            let owner = closed
                .iter()
                .find(|(closed, _)| closed.placed.window == open.request.owner);
            let why = cause(open).or_else(|| owner.map(|&(_, why)| why));
            if let Some(why) = why {
                closed.push((*open, why));
            }
            why.is_none()
        });
        // The last raised first: a window destroyed past the pool takes along those over it, hidden
        // ones comprised, so the first to go must be over no other.
        for (popup, _) in closed.iter().rev() {
            if !popup.lost {
                // Those under it may close with it.
                let under = owner_of(closed.iter().map(|(one, _)| one), popup.request.owner);
                let was = Closed {
                    root: state.root(under),
                    at: popup.as_owner(),
                };
                state.pool.push(Pooled {
                    window: popup.placed.window,
                    popup: Some(popup.id),
                    was: Some(was),
                    size_px: size_on(&popup.area, popup.unit_px),
                    drawn: true,
                    hidden_at: None,
                    to_hide: true,
                });
            }
        }
        if closed.is_empty() {
            return 0;
        }
        state.settle(windows, settings);
        self.noted(&state);
        drop(state);
        for (popup, why) in &closed {
            self.tell(PopupTold::Closed(popup.id, popup.placed.window, *why));
        }
        closed.len()
    }
}

/// The part of the main thread.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl PopupShared {
    /// Places every surface again after the screens changed.
    pub(crate) fn place_again(&self, windows: &WindowClient, settings: &PopupSettings) {
        let ids: Vec<u64> = self.state().open.iter().map(|open| open.id).collect();
        for id in ids {
            // One that closed meanwhile, or a queue full: it stays where it is.
            let _ = self.set(windows, settings, id, None, None);
        }
    }

    /// Asks the size and the place of the raised surface `window` again: the system changed its scale.
    pub(crate) fn hold_place(&self, windows: &WindowClient, window: WindowId) {
        let state = self.state();
        let open = state.open.iter().find(|open| open.is(window));
        let screen = open.and_then(|open| {
            let of = |screen: &&Screen| screen.key == open.placed.display;
            state.screens.iter().find(of)
        });
        if let (Some(open), Some(screen)) = (open, screen) {
            // Refused by a full queue, it keeps the size the system gave it.
            let _ = windows.request_changes(window, &placement(&open.area, screen));
        }
    }

    /// The window `window` is gone.
    pub(crate) fn lost(&self, window: WindowId) {
        let mut state = self.state();
        if !state.raised(window) && !state.pooled(window) {
            // A window of the program, or one the pool let go: the hidden ones over it went before it.
            self.note_short();
        }
        state.owners.retain(|owner| owner.window != window);
        state.pool.retain(|kept| kept.window != window);
        for open in &mut state.open {
            open.lost |= open.placed.window == window;
        }
        self.note_changed();
    }

    /// Follows the pool: hides what waits for it, makes the windows it lacks when `short`, and takes
    /// back what draws those hidden for long or past the bytes allowed. Whether something waits for
    /// another turn.
    pub(crate) fn keep_pool(
        &self,
        windows: &WindowClient,
        settings: &PopupSettings,
        short: bool,
        now: Nanos,
    ) -> bool {
        let mut reclaimed = Vec::new();
        let mut state = self.state();
        let mut waits = state.settle(windows, settings);
        if short {
            state.fill(windows, settings);
        }
        let most = state.bytes_most(settings);
        let mut held = state.pool_bytes();
        for kept in state.pool.iter_mut().filter(|kept| kept.drawn) {
            let hidden_at = *kept.hidden_at.get_or_insert(now);
            if held <= most && now < hidden_at.saturating_add(settings.keep()) {
                continue;
            }
            match windows.request_changes(kept.window, &[WindowChange::Surface(false)]) {
                Err(refused) if refused.0.retryable => waits = true,
                _ => {
                    kept.drawn = false;
                    held = held.saturating_sub(image_bytes(kept.size_px));
                    reclaimed.extend(kept.popup.map(|popup| (popup, kept.window)));
                }
            }
        }
        drop(state);
        for (popup, window) in reclaimed {
            self.tell(PopupTold::Closed(popup, window, CloseCause::Reclaimed));
        }
        waits
    }

    /// Lets every window go, as the module stops: whether all are asked to.
    pub(crate) fn end(&self, windows: &WindowClient) -> bool {
        let mut state = self.state();
        state.ended = true;
        state
            .pool
            .retain(|kept| !gone(windows.request_destroy(kept.window)));
        state.pool.is_empty()
    }
}

/// Whether a request needs no other try: it was taken, or its window is gone.
fn gone(asked: Result<(), t3dd_platform::WindowError>) -> bool {
    asked.map_or_else(|refused| !refused.0.retryable, |()| true)
}

impl Popups {
    /// Asks what the pool has yet to ask: the windows past its size destroyed, the others hidden.
    /// Whether some wait, the queue of the loop full.
    fn settle(&mut self, windows: &WindowClient, settings: &PopupSettings) -> bool {
        let mut past = self.pool.len().saturating_sub(settings.places());
        let mut waits = false;
        self.pool.retain_mut(|kept| {
            if past > 0 {
                past -= 1;
                if gone(windows.request_destroy(kept.window)) {
                    return false;
                }
                waits = true;
            } else if kept.to_hide {
                let hide = [WindowChange::Visible(false)];
                kept.to_hide = !gone(windows.request_changes(kept.window, &hide));
                waits |= kept.to_hide;
            }
            true
        });
        waits
    }
}

/// What the main thread asks of the pool and of the surfaces.
#[cfg(any(target_os = "macos", target_os = "linux", windows, test))]
impl Popups {
    /// Whether `window` is a raised surface.
    pub(crate) fn raised(&self, window: WindowId) -> bool {
        self.open.iter().any(|open| open.is(window))
    }

    /// The most bytes the hidden windows may hold: the setting; or, at zero, the images of windows of
    /// half the largest screen, one for each place of the pool.
    fn bytes_most(&self, settings: &PopupSettings) -> u64 {
        if settings.pool_bytes > 0 {
            return settings.pool_bytes;
        }
        let bytes = |screen: &Screen| image_bytes(size_on(&screen.whole, screen.unit_px)) >> 1;
        let largest = self.screens.iter().map(bytes).max().unwrap_or(0);
        largest.saturating_mul(u64::from(settings.pool))
    }

    /// When a hidden window gives back what draws it; none when none does.
    pub(crate) fn due(&self, settings: &PopupSettings) -> Option<Nanos> {
        let drawn = self.pool.iter().filter(|kept| kept.drawn);
        drawn
            .filter_map(|kept| kept.hidden_at)
            .min()
            .map(|at| at.saturating_add(settings.keep()))
    }

    /// Asks the hidden windows the pool lacks, once it served or when it is made ahead: the first
    /// surface and the first window of the program note it short again.
    fn fill(&mut self, windows: &WindowClient, settings: &PopupSettings) {
        if self.last == 0 && !settings.prewarm {
            return;
        }
        let Some(owner) = self.owners.first().copied() else {
            return;
        };
        while self.open.len() + self.pool.len() < settings.places() {
            let raise = WindowRaise {
                over: owner.window,
                passes_pointer: false,
                size_px: [1; PAIR_PARTS],
                place: WindowPlace::InParent([0; PAIR_PARTS]),
            };
            // A table of windows full, or a busy loop: asked again the next time it is noted short.
            let Ok(window) = windows.request_create(&spec(&raise, false)) else {
                break;
            };
            let hidden = Pooled {
                window,
                popup: None,
                was: None,
                size_px: raise.size_px,
                drawn: false,
                hidden_at: None,
                to_hide: false,
            };
            self.pool.insert(0, hidden);
        }
    }
}

/// The changes that put a surface at `area` of `screen`.
fn placement(area: &Rect, screen: &Screen) -> [WindowChange; PAIR_PARTS] {
    [
        WindowChange::Size(size_on(area, screen.unit_px)),
        WindowChange::Place(place_on(area, screen)),
    ]
}

/// A window of the pool raised as `raise` says, `visible` or not.
fn spec(raise: &WindowRaise, visible: bool) -> WindowSpec {
    WindowSpec {
        title: "".into(),
        size_px: Some(raise.size_px),
        mode: WindowMode::Windowed,
        decorations: false,
        header: WindowHeader::System,
        ime: false,
        placement: WindowPlacement {
            place: Some(raise.place),
            child: Some(ChildWindow {
                parent: raise.over,
                role: if raise.passes_pointer {
                    ChildRole::Tooltip
                } else {
                    ChildRole::Menu
                },
            }),
            resizable: false,
            visible,
            transparent: true,
            active: false,
            ..WindowPlacement::default()
        },
    }
}

/// The refusal of a surface that is not raised.
pub(crate) fn unknown_popup() -> EngineError {
    EngineError::new(
        codes::POPUP_UNKNOWN,
        t3dd_base::message!("no surface of this number is raised";
            hint = "system_ui.popup.list gives those that are"),
    )
}

/// The refusal of an owner the main thread has not read yet, or that shows nothing.
fn owner_not_ready() -> EngineError {
    let mut refused = EngineError::new(
        codes::POPUP_OWNER_NOT_SHOWN,
        t3dd_base::message!("the owner of the surface is not on the screen";
            hint = "show it, or retry after the next turn of the loop"),
    );
    refused.retryable = true;
    refused
}

/// The refusal of a surface where none is raised: `inside_window`, the system puts no window over
/// another where it is asked ([`SystemUi::popup_inside_window`]); else the engine raises none there yet.
fn not_raised(inside_window: bool) -> EngineError {
    let said = if inside_window {
        t3dd_base::message!("this system lets no window be put over another where it is asked";
            hint = "draw the list inside its window, which it never goes past")
    } else {
        t3dd_base::message!("the engine raises no window over another on this system yet";
            hint = "set the value by its field or its command")
    };
    EngineError::new(codes::UNAVAILABLE, said)
}

fn switched_off() -> EngineError {
    EngineError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("the module system_ui was switched off"),
    )
}

impl SystemUi {
    /// Raises a surface over a window and answers at once: its number, and where it is. The interface
    /// draws in its window, at the scale the answer gives.
    ///
    /// It closes by Escape, a press or the wheel elsewhere, a change of its owner, a box of the system,
    /// or as the person goes to another program; the event `system_ui.popup.closed` says why.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.popup.invalid`; `system_ui.popup.owner_not_shown`
    /// (`retryable`); the refusals of `WindowClient::request_create`.
    pub fn open_popup(
        &self,
        request: RaisedWindowRequest,
    ) -> Result<(u64, RaisedWindowPlaced), EngineError> {
        self.checked_popup(&request)?;
        let values = self.shared.values.load();
        self.popups.open(&self.windows, &values.popup, request)
    }

    /// The checks of [`SystemUi::open_popup`], nothing raised.
    pub(crate) fn checked_popup(&self, request: &RaisedWindowRequest) -> Result<(), EngineError> {
        request.checked()?;
        self.popups_served()?;
        if self.popups.state().owner(request.owner).is_some() {
            return Ok(());
        }
        // A window that is gone is said so.
        self.known(request.owner)?;
        Err(owner_not_ready())
    }

    /// Whether this system raises surfaces, and the module runs.
    fn popups_served(&self) -> Result<(), EngineError> {
        if !self.popup_available() {
            return Err(not_raised(self.popup_inside_window()));
        }
        self.running()
    }

    /// Places the raised surface `id` again: beside another anchor, or at another size, each kept when
    /// absent. Where it is now, then where it was.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.popup.unknown`; `system_ui.popup.invalid`;
    /// `system_ui.popup.owner_not_shown`; the refusals of `WindowClient::request_changes`.
    pub fn set_popup(
        &self,
        id: u64,
        anchor_px: Option<Rect>,
        size_px: Option<[u32; PAIR_PARTS]>,
    ) -> Result<[RaisedWindowPlaced; PAIR_PARTS], EngineError> {
        self.popups_served()?;
        let values = self.shared.values.load();
        self.popups
            .set(&self.windows, &values.popup, id, anchor_px, size_px)
    }

    /// Closes the raised surface `id`, and those raised over it.
    ///
    /// # Errors
    ///
    /// `system_ui.popup.unknown`: it is closed already, or never was.
    pub fn close_popup(&self, id: u64) -> Result<(), EngineError> {
        let closed = self.close_popups(|open| (open.id == id).then_some(CloseCause::Command));
        (closed > 0).then_some(()).ok_or_else(unknown_popup)
    }

    /// Where the raised surface `id` is; none once it closed.
    pub fn popup(&self, id: u64) -> Option<RaisedWindowPlaced> {
        let state = self.popups.state();
        let open = state.open.iter().find(|open| open.id == id)?;
        Some(open.placed)
    }

    /// Whether something holds what draws `window`: its image, and the thread that presents it.
    pub(crate) fn surface_held(&self, window: WindowId) -> bool {
        let view = self.windows.window(window);
        view.is_ok_and(|view| !matches!(view.surface, SurfaceState::None | SurfaceState::Revoked))
    }

    /// How many hidden windows of `popups` still hold a surface.
    pub(crate) fn surfaces_held(&self, popups: &Popups) -> u32 {
        let held = popups
            .pool
            .iter()
            .filter(|kept| self.surface_held(kept.window));
        t3dd_base::saturated_u32(held.count())
    }

    /// Closes the surfaces before `kind` comes over them: whether there was one. A box closes the menu
    /// of the right click too, which holds the main thread that shows the box; a menu that comes
    /// closes the one before by itself.
    pub(crate) fn box_opened(&self, kind: SystemBoxKind) -> bool {
        if kind != SystemBoxKind::Menu {
            self.menus.dismiss_waiting();
        }
        let closed = self.close_popups(|_| Some(CloseCause::SystemBoxOpened));
        self.popups.tell(PopupTold::BoxOpened(kind));
        closed > 0
    }

    fn close_popups(&self, cause: impl FnMut(&Popup) -> Option<CloseCause>) -> usize {
        let values = self.shared.values.load();
        self.popups.close_where(&self.windows, &values.popup, cause)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::num::NonZeroUsize;
    use std::sync::Arc;

    use t3dd_base::test_support::allocations_of;

    use super::*;

    /// The refusal says what the help says for that system. Fault this test is made to see: the advice
    /// of Wayland given on a system not served.
    #[test]
    fn a_surface_not_raised_says_what_to_do_there() {
        for (inside_window, to_do) in [(true, "inside its window"), (false, "its command")] {
            let refused = not_raised(inside_window);
            assert_eq!(refused.code, codes::UNAVAILABLE);
            let hint = refused.message.template().hint.unwrap_or_default();
            assert!(hint.contains(to_do), "{hint}");
        }
    }

    /// The windows of a test, which no loop serves: `count` of them asked.
    pub(crate) fn windows(count: usize) -> (WindowClient, Vec<WindowId>) {
        let sized = |of: usize| NonZeroUsize::new(of).unwrap_or(NonZeroUsize::MIN);
        let client =
            t3dd_platform::conformance::test_client(sized(16), sized(64), sized(2), sized(64));
        let ids = (0..count)
            .map(|_| {
                let spec = WindowSpec {
                    title: "".into(),
                    size_px: None,
                    mode: WindowMode::Windowed,
                    decorations: true,
                    header: WindowHeader::System,
                    ime: false,
                    placement: WindowPlacement::default(),
                };
                client
                    .request_create(&spec)
                    .unwrap_or_else(|error| panic!("a window: {error:?}"))
            })
            .collect();
        (client, ids)
    }

    /// Two screens side by side: 1000 by 800 points at the scale of two, a bar of 30 at its top; then
    /// one at the scale of one.
    pub(crate) fn screens() -> Vec<Screen> {
        let second = Rect::of([1000.0, 0.0, 1000.0, 800.0]);
        vec![
            Screen {
                key: DisplayKey(1),
                whole: Rect::of([0.0, 0.0, 1000.0, 800.0]),
                work: Rect::of([0.0, 30.0, 1000.0, 770.0]),
                scale: 2.0,
                unit_px: 2.0,
            },
            Screen {
                key: DisplayKey(2),
                whole: second,
                work: second,
                scale: 1.0,
                unit_px: 1.0,
            },
        ]
    }

    /// The same two screens where the desktop counts in pixels, as Windows does: 2000 by 1600 pixels at
    /// the scale of two, a bar of 60 at its top; then 1000 by 800 at the scale of one, at its right.
    pub(crate) fn screens_in_pixels() -> Vec<Screen> {
        let second = Rect::of([2000.0, 0.0, 1000.0, 800.0]);
        vec![
            Screen {
                key: DisplayKey(1),
                whole: Rect::of([0.0, 0.0, 2000.0, 1600.0]),
                work: Rect::of([0.0, 60.0, 2000.0, 1540.0]),
                scale: 2.0,
                unit_px: 1.0,
            },
            Screen {
                key: DisplayKey(2),
                whole: second,
                work: second,
                scale: 1.0,
                unit_px: 1.0,
            },
        ]
    }

    /// The surfaces over `owner`, whose inner area is at 900, 100 on the first screen, and wide enough
    /// to go over both.
    pub(crate) fn over(owner: WindowId) -> PopupShared {
        let shared = PopupShared::new(Box::new(|_| {}));
        {
            let mut state = shared.state();
            state.screens = screens();
            state.owners.push(Owner {
                window: owner,
                area: Rect::of([900.0, 100.0, 600.0, 400.0]),
                scale: 2.0,
                unit_px: 2.0,
            });
        }
        shared
    }

    impl PopupShared {
        /// One surface alone is raised over `owner`, which goes at the next press elsewhere or stays.
        pub(crate) fn raise_alone(&self, owner: WindowId, stays_open: bool, passes_pointer: bool) {
            let area = Rect::of([0.0, 0.0, 1.0, 1.0]);
            let mut state = self.state();
            state.open = vec![Popup {
                id: 1,
                request: RaisedWindowRequest {
                    stays_open,
                    passes_pointer,
                    ..RaisedWindowRequest::new(owner, area, [1, 1])
                },
                placed: placed_on(owner, &area, RaisedSide::Below, &screens()[0]),
                area,
                unit_px: 1.0,
                lost: false,
            }];
            self.noted(&state);
        }
    }

    /// The same over a desktop counted in pixels: the inner area of `owner` is at 1800, 200.
    fn over_in_pixels(owner: WindowId) -> PopupShared {
        let shared = over(owner);
        {
            let mut state = shared.state();
            state.screens = screens_in_pixels();
            state.owners = vec![Owner {
                window: owner,
                area: Rect::of([1800.0, 200.0, 1200.0, 800.0]),
                scale: 2.0,
                unit_px: 1.0,
            }];
        }
        shared
    }

    /// The service of a system served, over `popups`.
    pub(crate) fn served(
        client: &WindowClient,
        shared: &Arc<crate::state::Shared>,
        popups: &Arc<PopupShared>,
    ) -> SystemUi {
        SystemUi {
            shared: Arc::clone(shared),
            menus: Arc::new(crate::menu::MenuShared::new(
                8,
                Box::new(|_| {}),
                Box::new(|_| {}),
            )),
            alerts: Arc::new(crate::alert::AlertShared::new(Box::new(|_, _| {}))),
            file_dialogs: Arc::new(crate::file_dialog::FileDialogShared::new(Box::new(
                |_, _| {},
            ))),
            notifications: Arc::new(crate::notification::NotificationShared::new(
                None,
                Box::new(|_, _| {}),
                Box::new(|_| {}),
                Box::new(|| {}),
            )),
            popups: Arc::clone(popups),
            tips: Arc::default(),
            windows: client.clone(),
            available: true,
        }
    }

    fn opened(
        shared: &PopupShared,
        client: &WindowClient,
        request: RaisedWindowRequest,
    ) -> (u64, RaisedWindowPlaced) {
        shared
            .open(client, &PopupSettings::default(), request)
            .unwrap_or_else(|error| panic!("the surface: {error}"))
    }

    /// A list opened over a window that spans two screens takes the scale of the one its button is on,
    /// and keeps its size to the eye. Fault seen failing: the scale of the owner taken.
    #[test]
    fn popup_takes_the_scale_of_its_display() {
        let (client, ids) = windows(1);
        let shared = over(ids[0]);
        let near = Rect::of([20.0, 40.0, 100.0, 20.0]);
        let (_, placed) = opened(
            &shared,
            &client,
            RaisedWindowRequest::new(ids[0], near, [100, 200]),
        );
        assert_eq!((placed.display, placed.scale), (DisplayKey(1), 2.0));
        assert_eq!(placed.rect_px, Rect::of([1820.0, 260.0, 100.0, 200.0]));
        let far = Rect::of([400.0, 40.0, 100.0, 20.0]);
        let (_, placed) = opened(
            &shared,
            &client,
            RaisedWindowRequest::new(ids[0], far, [100, 200]),
        );
        assert_eq!((placed.display, placed.scale), (DisplayKey(2), 1.0));
        assert_eq!(placed.rect_px, Rect::of([1100.0, 130.0, 50.0, 100.0]));
    }

    /// The same where the desktop counts in pixels: the list keeps its size to the eye, one opened by a
    /// list too, and its place is asked from the corner of its screen. Faults seen failing: the pixels of
    /// the desktop taken for points; the scale of a closed list taken for its unit.
    #[test]
    fn popup_takes_the_scale_of_its_display_on_a_desktop_in_pixels() {
        let (client, ids) = windows(1);
        let shared = over_in_pixels(ids[0]);
        let near = Rect::of([20.0, 40.0, 100.0, 20.0]);
        let list = RaisedWindowRequest::new(ids[0], near, [100, 200]);
        let (_, first) = opened(&shared, &client, list);
        assert_eq!((first.display, first.scale), (DisplayKey(1), 2.0));
        assert_eq!(first.rect_px, Rect::of([1820.0, 260.0, 100.0, 200.0]));
        let far = Rect::of([400.0, 40.0, 100.0, 20.0]);
        let list = RaisedWindowRequest::new(ids[0], far, [100, 200]);
        let (_, placed) = opened(&shared, &client, list);
        assert_eq!((placed.display, placed.scale), (DisplayKey(2), 1.0));
        assert_eq!(placed.rect_px, Rect::of([2200.0, 260.0, 50.0, 100.0]));
        let inner = Rect::of([0.0, 10.0, 50.0, 10.0]);
        let list = RaisedWindowRequest::new(placed.window, inner, [30, 40]);
        let (_, inner) = opened(&shared, &client, list);
        assert_eq!(inner.rect_px, Rect::of([2200.0, 280.0, 30.0, 40.0]));
        let state = shared.state();
        let (root, at_px) = state.under(inner.window, [5.0, 6.0]);
        assert_eq!((root, at_px), (ids[0], [405.0, 86.0]));
        let second = state.screens[1];
        assert_eq!(
            place_on(&inner.rect_px, &second),
            WindowPlace::OnDisplay {
                display: DisplayKey(2),
                at_px: [200, 280],
            }
        );
        drop(state);
        // Closed, it still says where it was, for a menu asked over it.
        let every = |_: &Popup| Some(CloseCause::Command);
        assert_eq!(
            shared.close_where(&client, &PopupSettings::default(), every),
            3
        );
        let under = shared.state().under(first.window, [5.0, 6.0]);
        assert_eq!(under, (ids[0], [25.0, 66.0]));
    }

    /// Fault seen failing: a window made at each opening.
    #[test]
    fn popup_from_pool_allocates_nothing() {
        let (client, ids) = windows(1);
        let shared = over(ids[0]);
        let settings = PopupSettings::default();
        let anchor = Rect::of([20.0, 40.0, 100.0, 20.0]);
        let list = RaisedWindowRequest::new(ids[0], anchor, [100, 200]);
        let (_, first) = opened(&shared, &client, list);
        let _ = shared.close_where(&client, &settings, |_| Some(CloseCause::Command));
        let mut again = None;
        let counted = allocations_of!(|| {
            again = shared.open(&client, &settings, list).ok();
        });
        assert_eq!(counted, 0);
        assert_eq!(
            again.map(|(id, placed)| (id, placed.window)),
            Some((2, first.window))
        );
    }

    /// An anchor past every screen, its window half out of the second one. Fault seen failing: the list
    /// on the first screen.
    #[test]
    fn a_surface_beside_an_anchor_off_the_screens_takes_the_nearest() {
        let (client, ids) = windows(1);
        let shared = over(ids[0]);
        let below = Rect::of([600.0, 1460.0, 100.0, 40.0]);
        let list = RaisedWindowRequest::new(ids[0], below, [100, 200]);
        let (_, placed) = opened(&shared, &client, list);
        assert_eq!(placed.display, DisplayKey(2));
        assert_eq!(placed.rect_px, Rect::of([1200.0, 700.0, 50.0, 100.0]));
    }

    /// The window that goes past the pool is the one of the innermost list: that of its parent would take
    /// it along. Fault seen failing: the windows given back in the order they were raised.
    #[test]
    fn the_pool_keeps_the_parent_of_the_window_that_goes() {
        let (client, ids) = windows(1);
        let shared = over(ids[0]);
        let settings = PopupSettings {
            pool: 1,
            ..PopupSettings::default()
        };
        let list = RaisedWindowRequest::new(ids[0], Rect::of([0.0; 4]), [10, 10]);
        let (_, first) = opened(&shared, &client, list);
        let inner = RaisedWindowRequest {
            owner: first.window,
            ..list
        };
        let _ = opened(&shared, &client, inner);
        let _ = shared.close_where(&client, &settings, |_| Some(CloseCause::Command));
        assert!(shared.state().pooled(first.window));
    }

    /// Past the pool a window is made, counted, and destroyed as its surface closes.
    #[test]
    fn a_window_past_the_pool_goes_as_its_surface_closes() {
        let (client, ids) = windows(1);
        let shared = over(ids[0]);
        let settings = PopupSettings {
            pool: 1,
            ..PopupSettings::default()
        };
        let list = RaisedWindowRequest::new(ids[0], Rect::of([0.0; 4]), [10, 10]);
        for _ in 0..2 {
            shared
                .open(&client, &settings, list)
                .unwrap_or_else(|error| panic!("the surface: {error}"));
        }
        assert_eq!(shared.state().beyond_pool, 1);
        assert_eq!(
            shared.close_where(&client, &settings, |_| Some(CloseCause::Command)),
            2
        );
        assert_eq!(shared.state().pool.len(), 1);
    }
}
