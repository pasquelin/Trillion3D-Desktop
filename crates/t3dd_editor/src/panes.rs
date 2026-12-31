//! The windows of the system the editor opens over its main window (DEC-275): the window of
//! settings, the other windows of the editor (the picker of a colour among them), and the surfaces
//! without a frame that a control opens (a list, a menu).
//! Each is a window of the system with its own surface, presented through the one device of
//! [`Gpu`]: the system draws its frame, its bar of title and its buttons, moves it and ranks it;
//! what it holds, under that bar, is drawn by the
//! same components as the main window, into its own canvas, and presented through the same bridge
//! to Metal. One writing for every sort: [`Pane::open`] with a [`PaneKind`], a place and a size.
//!
//! A pane draws only when what it shows changed ([`Pane::stale`]) and its presenter can take an
//! image ([`Pane::wants_drawing`]); at rest it asks nothing. Its images are presented by its own
//! thread of presentation, by the rule of every window (`presenter.rs`).

use std::num::NonZeroU32;

use t3dd_metal_bridge::{LayerExtent, MainThreadMarker};
use t3dd_platform::{
    ChildRole, ChildWindow, NativeWindowId, WindowHeader, WindowId, WindowMode, WindowPlace,
    WindowPlacement, WindowSpec,
};

use crate::desk::{LoopTurn, PixelSize, SystemWindow};
use crate::presenter::{Gpu, Presenter, ScreenOf, screen_period_ms};
use t3dd_controls::canvas::{Canvas, pixel_count};
use t3dd_controls::widgets::{self, SystemLook};

/// The sort of a window of the system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PaneKind {
    /// A window with the frame of the system, its title, resizable down to its least size in
    /// points (the window of settings, a window of the editor); with none, of a size of its own
    /// that only closes (the picker of a colour): not resized, neither put away nor zoomed.
    /// Its content goes under the bar of the system, its buttons in its head, when `under`: what
    /// the editor read of the system at the opening ([`SystemLook::buttons`]). It is a window as
    /// the main one, which it may lie behind, unless it is `over` the window it opens from: a
    /// palette (the picker of a colour, a panel out of its zone), which the system keeps over it.
    Window {
        title: &'static str,
        least: Option<(f64, f64)>,
        under: bool,
        over: bool,
    },
    /// A surface without a frame put at its place on the screen (a list, a menu, a tooltip), over
    /// the windows. It never becomes the active window: the window that opened it keeps the focus,
    /// its look of the active window, and the keys, which it gives on to the control. It takes the
    /// pointer when `takes_pointer`, else the pointer goes through it (a tooltip). It has no
    /// shadow of the system, whose dark ring would make a second edge around its own; its window
    /// lets what is under it show, and the surface draws its own rounded corners and shadow
    /// (`widgets::Floating`).
    Surface { takes_pointer: bool },
}

impl PaneKind {
    /// Whether its layer is opaque: a window is; a surface that floats is not, its clear pixels
    /// (its corners, the margin of its shadow) showing what lies under it.
    pub(crate) const fn opaque(&self) -> bool {
        matches!(self, Self::Window { .. })
    }
}

/// The spec of a window other than the main one, of `kind`, put at `place`, its content `size` large
/// at `scale` pixels to the point: headed by the system's bar of title, its buttons where the
/// system puts them, dark; where the system puts them in its head (`under`), the bar lets the
/// content under it show, so that the bar and the body are the one ground of the editor, and the
/// system's title is hidden (kept for its list of windows and its reader of the screen):
/// `WindowHead` lays the ground, its height the bar's (read by [`system_look`]), and draws the
/// title centred on the line of the buttons, the same in every such window. A surface has no head,
/// and takes neither the focus nor, when it only shows, the pointer.
fn spec_of(
    kind: PaneKind,
    place: Option<WindowPlace>,
    (size, scale): (PixelSize, f64),
) -> WindowSpec {
    let (title, least, under, role) = match kind {
        PaneKind::Window {
            title,
            least,
            under,
            over,
        } => (title, least, under, over.then_some(ChildRole::Palette)),
        PaneKind::Surface { takes_pointer } => {
            let role = if takes_pointer {
                ChildRole::Menu
            } else {
                ChildRole::Tooltip
            };
            ("", None, false, Some(role))
        }
    };
    let framed = kind.opaque();
    WindowSpec {
        title: title.into(),
        size_px: Some([size.width, size.height]),
        mode: WindowMode::Windowed,
        decorations: framed,
        header: if under {
            WindowHeader::Own
        } else {
            WindowHeader::System
        },
        ime: false,
        placement: WindowPlacement {
            place,
            child: role.map(|role| ChildWindow {
                parent: GIVEN_BESIDE,
                role,
            }),
            least_size_px: least.map(|least| {
                let least = PixelSize::of_points(least, scale);
                [least.width, least.height]
            }),
            resizable: least.is_some(),
            visible: true,
            transparent: !framed,
            active: framed,
            dark: framed.then_some(true),
            own_surface: true,
            own_close: false,
        },
    }
}

/// The parent of a child window in its spec, which names the windows of the module `window` alone:
/// the editor makes its windows itself, and gives their parent beside ([`LoopTurn::create`]).
const GIVEN_BESIDE: WindowId = WindowId::from_raw(t3dd_base::RawHandle::new(0, NonZeroU32::MIN));

/// Fixed (standard): the height, in points, of the bar of title macOS draws over a window with a
/// title and no toolbar (its standard frame since macOS 11, as the system lays a titled window),
/// taken only when the probe of the system reads no height.
const MACOS_TITLE_BAR: f64 = 28.0;

/// What macOS is to the head of a window other than the main one, before anything is read: it
/// puts the buttons of the window in the head, at its start, under its own bar of title,
/// [`MACOS_TITLE_BAR`] high when it cannot be read.
pub(crate) const MACOS_HEAD: SystemLook = SystemLook {
    buttons: true,
    title_bar: MACOS_TITLE_BAR,
};

/// What a system that puts no button in the head of a window is to it: the head draws its own, at
/// its end; the height of its bar, if it draws one, is read.
pub(crate) const OWN_BUTTONS_HEAD: SystemLook = SystemLook {
    buttons: false,
    title_bar: 0.0,
};

/// What the system the editor runs on is to the head of a window, before anything is read: a fact
/// of the platform, which no probe changes (the probe reads a height, never where the buttons
/// are). The branch for another system than macOS is never taken today: this file draws through
/// the bridge to Metal and the window extensions of macOS, so the editor builds for macOS alone; it
/// says what the head is on a system that puts no button in it, once the editor runs there.
const PLATFORM_HEAD: SystemLook = if cfg!(target_os = "macos") {
    MACOS_HEAD
} else {
    OWN_BUTTONS_HEAD
};

/// What the editor reads of the system for the look of its controls, once at the opening and
/// kept: whether the system puts the buttons of a window in its head, a fact of the platform; and
/// the height, in points, of the bar of title the system draws over a window other than the main
/// one, read from a window made hidden with that bar and its content not under it (the difference
/// of its outer and inner heights), then let go ([`system_look_of`]). Off the images: it makes a
/// window.
pub(crate) fn system_look(event_loop: &LoopTurn<'_>) -> SystemLook {
    let kind = PaneKind::Window {
        title: "",
        least: None,
        under: false,
        over: false,
    };
    let mut spec = spec_of(kind, None, (PixelSize::default(), 1.0));
    (spec.size_px, spec.placement.visible) = (None, false);
    let read = event_loop
        .create(&spec, None)
        .ok()
        .and_then(|probe| Some(f64::from(probe.bar_height()?) / probe.scale_factor()));
    system_look_of(PLATFORM_HEAD, read)
}

/// What a system is to the look of the controls, from what its platform is to the head of a window
/// (`platform`) and the height of its bar of title the probe read, in points (`read`): the buttons
/// are where the platform puts them, whatever the probe read; a probe refused, or one that read no
/// height, leaves the height the platform draws by default, so that a system that puts its buttons
/// in the head never has them drawn twice.
pub(crate) fn system_look_of(platform: SystemLook, read: Option<f64>) -> SystemLook {
    SystemLook {
        buttons: platform.buttons,
        title_bar: read
            .filter(|height| height.is_finite() && *height > 0.0)
            .unwrap_or(platform.title_bar),
    }
}

/// Where a pane opens: centred over a window, at a point of a window's content, in pixels, or at
/// a point of the screens, in points (its size in points of that window).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Place<'w> {
    Centred(&'w SystemWindow),
    At(&'w SystemWindow, (i64, i64)),
    Screen(&'w SystemWindow, (f64, f64)),
}

/// A window of the system and what draws into it.
pub(crate) struct Pane {
    /// Before its window: its thread of presentation, and its surface with it, end first.
    presenter: Presenter,
    pub(crate) window: SystemWindow,
    /// The window it is a child of, before which it closes.
    parent: Option<NativeWindowId>,
    /// Whether it is hidden because its parent is put away.
    sight: ChildSight,
    /// What it shows, composed on the processor at the size of its surface.
    pub(crate) canvas: Canvas,
    /// What it shows changed: it is drawn again at the next image it is asked.
    pub(crate) stale: bool,
    /// Where the pointer is over it, in pixels, if it is.
    pub(crate) cursor: Option<(f64, f64)>,
    /// The main button pressed over it, followed out of the window.
    pub(crate) grip: Grip,
    /// The shape of the pointer it was last given.
    pointer: widgets::Cursor,
    /// The screen its window was on last.
    screen: ScreenOf,
    /// Whether its display still works.
    pub(crate) health: Health,
}

/// Whether a window over another shows: put away with it, it draws nothing, and keeps what changed
/// for its return.
#[derive(Clone, Copy, Debug, Default)]
struct ChildSight {
    away: bool,
}

impl ChildSight {
    /// Follows the window it opens from, put `away` or not: whether it shows from now on, when that
    /// changed.
    fn follow(&mut self, away: bool) -> Option<bool> {
        (std::mem::replace(&mut self.away, away) != away).then_some(!away)
    }

    /// Whether it comes back, the window it opens from no longer `away`.
    const fn returns(self, away: bool) -> bool {
        self.away && !away
    }

    /// Whether it draws, `stale` saying that what it shows changed, `minimized` that it is so itself.
    const fn draws(self, stale: bool, minimized: bool) -> bool {
        stale && !self.away && !minimized
    }
}

/// Whether the display of a window other than the main one works: once it failed, the window draws
/// nothing more and is closed alone, the editor and its other windows going on.
#[derive(Debug, Default)]
pub(crate) struct Health {
    failed: bool,
    /// Why it failed, until it is told.
    why: Option<String>,
}

impl Health {
    /// Plays `act`, which the display may fail, unless it failed before: then nothing, `rest`
    /// given back. The first failure is kept to be told ([`Self::take_failure`]).
    fn play<T>(&mut self, rest: T, act: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        if self.failed {
            return Ok(rest);
        }
        let came = act();
        if let Err(why) = &came {
            (self.failed, self.why) = (true, Some(why.clone()));
        }
        came
    }

    /// Why the display failed, told once; none while it works.
    pub(crate) fn take_failure(&mut self) -> Option<String> {
        self.why.take()
    }
}

/// The main button over a window, as its host follows it: whether it went down there and is not
/// up yet, and whether the pointer left the window meanwhile. A drag goes on out of the window, as
/// the system follows it: its last point stays for the release, and the pointer is said gone only
/// once the button is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Grip {
    /// Whether the main button is down.
    held: bool,
    /// Whether the pointer left the window while it was down, and has not moved since.
    left: bool,
}

impl Grip {
    /// The main button went down (`true`) or up: whether the pointer is to be said gone now, it
    /// having left the window while the button was down.
    pub(crate) fn pressed(&mut self, down: bool) -> bool {
        self.held = down;
        !down && std::mem::take(&mut self.left)
    }

    /// The pointer moved, over the window if `inside`, or dragged out of it: back over it, it has
    /// not left; still outside, it is said gone at the release.
    fn moved(&mut self, inside: bool) {
        if inside {
            self.left = false;
        }
    }

    /// The window no longer active: whatever press it followed is over, so that a release lost
    /// on the way leaves no drag held and the pointer leaving puts out what it lit again. Whether
    /// the pointer had left the window during that press: it is to be said gone now.
    pub(crate) fn let_go(&mut self) -> bool {
        self.held = false;
        std::mem::take(&mut self.left)
    }

    /// The pointer left the window: whether it is to be said gone now (the button up), or kept,
    /// its last point waiting for the release.
    pub(crate) fn left(&mut self) -> bool {
        self.left = self.held;
        !self.held
    }
}

impl std::fmt::Debug for Pane {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pane")
            .field("id", &self.window.id())
            .field("stale", &self.stale)
            .finish_non_exhaustive()
    }
}

impl Pane {
    /// Gives its window the pointer `shape` (what its control under the pointer says), when it
    /// changed.
    pub(crate) fn follow_pointer(&mut self, shape: widgets::Cursor) {
        if shape != self.pointer {
            self.pointer = shape;
            self.window.set_cursor(system_pointer(shape));
        }
    }

    /// Opens a window of `kind` at `place`, `size` points large (the size of the content, in
    /// points of the window it opens over). Off the images: it makes a window, a device and a
    /// surface.
    pub(crate) fn open(
        (event_loop, gpu): (&LoopTurn<'_>, &mut Gpu),
        kind: PaneKind,
        place: Place<'_>,
        size: (f64, f64),
        main: MainThreadMarker,
    ) -> Result<Self, String> {
        let over = match place {
            Place::Centred(window) | Place::At(window, _) | Place::Screen(window, _) => window,
        };
        let scale = over.scale_factor();
        let PixelSize { width, height } = PixelSize::of_points(size, scale);
        let physical = PixelSize::new(width.max(1), height.max(1));
        let origin = over.inner_position().unwrap_or_default();
        let inner = over.inner_size();
        let at = match place {
            Place::Centred(_) => {
                // Centred over the window, as every centring is, in wide numbers; a place past
                // the numbers of the system stays at their end.
                let centred = |start: i32, length: u32, size: u32| {
                    let at = t3dd_controls::numbers::centred_in(
                        i64::from(start),
                        i64::from(length),
                        i64::from(size),
                    );
                    i32::try_from(at).unwrap_or(if at < 0 { i32::MIN } else { i32::MAX })
                };
                WindowPlace::Desktop([
                    centred(origin.x, inner.width, physical.width),
                    centred(origin.y, inner.height, physical.height),
                ])
            }
            Place::At(_, (x, y)) => WindowPlace::InParent([
                i32::try_from(x).unwrap_or_default(),
                i32::try_from(y).unwrap_or_default(),
            ]),
            Place::Screen(_, at) => over.place_at(at),
        };
        let spec = spec_of(kind, Some(at), (physical, scale));
        let parent = spec.placement.child.map(|_| over);
        let window = event_loop.create(&spec, parent)?;
        let extent = pane_extent(&window);
        let pixels = pixel_count(extent.width, extent.height);
        let layer = crate::presenter::layer(kind.opaque());
        let presenter = Presenter::new(gpu, &window, (extent, pixels), &layer, main)?;
        Ok(Self {
            screen: ScreenOf::of(&window, gpu.assumed_period_ms),
            window,
            parent: parent.map(SystemWindow::id),
            sight: ChildSight::default(),
            presenter,
            canvas: Canvas::with_capacity(pixels),
            stale: true,
            cursor: None,
            grip: Grip::default(),
            pointer: widgets::Cursor::Default,
            health: Health::default(),
        })
    }

    /// It closes: its window and its surface end, what its presenter holds on the device is let
    /// go.
    pub(crate) fn close(self, gpu: &mut Gpu) -> Result<(), String> {
        self.presenter.close(gpu)
    }

    /// The pointer moved over it, or dragged out of it, to `at`: its point is known again.
    pub(crate) fn pointer_moved(&mut self, at: (f64, f64)) {
        self.cursor = Some(at);
        // Its size is asked of the system only while a drag is out of it.
        if self.grip.left {
            let inside = self.bounds().contains_exact(at);
            self.grip.moved(inside);
        }
    }

    /// What its thread of presentation measured so far.
    pub(crate) fn times(&self) -> crate::handoff::PresentTimes {
        self.presenter.times()
    }

    /// Its identity among the windows of the loop.
    pub(crate) fn id(&self) -> NativeWindowId {
        self.window.id()
    }

    /// Whether it is a child of the window `id`, before which it closes.
    pub(crate) fn hangs_from(&self, id: NativeWindowId) -> bool {
        self.parent == Some(id)
    }

    /// Hides it with its parent, put away (`away`), and shows it again with it: the window to give
    /// the focus back to then, which showing it takes. The system keeps a palette on the screen.
    pub(crate) fn follow_parent(&mut self, away: bool) -> Option<NativeWindowId> {
        let shown = self.sight.follow(away)?;
        self.window.set_visible(shown);
        self.parent.filter(|_| shown)
    }

    /// Whether it comes back, its parent no longer `away`, with something else to show: it is drawn
    /// first, else it would show its old image until the next turn of the loop.
    pub(crate) fn returns_changed(&self, away: bool) -> bool {
        self.stale && self.sight.returns(away) && !self.window.is_minimized()
    }

    /// The whole of its content, in pixels.
    pub(crate) fn bounds(&self) -> crate::ui::Rect {
        crate::surfaces::content_rect(&self.window)
    }

    /// Readies its canvas at the size of the window (its surface follows a change of size); the
    /// caller draws into it, then calls [`Self::present`]. Off the image when the size changed.
    pub(crate) fn begin(&mut self, gpu: &mut Gpu, main: MainThreadMarker) -> Result<(), String> {
        self.follow(gpu, main)?;
        let extent = self.presenter.extent();
        self.canvas.resize(extent.width, extent.height);
        Ok(())
    }

    /// Hands what its canvas holds over to its thread of presentation; it is no longer stale.
    /// When its presenter cannot take it yet, it stays stale, drawn again once it can
    /// ([`Self::wants_drawing`]).
    pub(crate) fn present(&mut self, gpu: &mut Gpu) -> Result<(), String> {
        let (presenter, bytes) = (&mut self.presenter, self.canvas.bytes());
        presenter.set_hidden(!self.window.is_visible());
        let handed = self.health.play(true, || presenter.present(gpu, bytes))?;
        self.stale = !handed;
        Ok(())
    }

    /// Whether it is to be drawn now: what it shows changed, and its presenter can take an image,
    /// the one before taken by the screen (else the loop is woken when it can). Put away or
    /// minimised, it keeps its change for its return, whose event turns the loop.
    pub(crate) fn wants_drawing(&mut self, gpu: &Gpu) -> bool {
        !self.health.failed
            && self.sight.draws(self.stale, self.window.is_minimized())
            && self.presenter.ready(gpu, true)
    }

    /// Follows its thread of presentation, never waiting ([`Presenter::follow`]), at the size its
    /// window has now: asked first, so that a surface lent is made at once at the newest, never at
    /// one already passed. Cost: the size of the window read of the system; off the image when it
    /// changed.
    pub(crate) fn follow(&mut self, gpu: &mut Gpu, main: MainThreadMarker) -> Result<(), String> {
        let (window, presenter) = (&self.window, &mut self.presenter);
        self.health.play((), || {
            let extent = pane_extent(window);
            if extent != presenter.extent() {
                let screen = crate::presenter::screen_pixels(window);
                presenter.resize(gpu, (extent, screen))?;
            }
            presenter.follow(gpu, main)
        })
    }

    /// Takes `period_ms` as the period of a screen that gives none (`editor.present.
    /// assumed_rate_hz` written), and follows its screen with it at once. On the main thread.
    pub(crate) fn follow_assumed(
        &mut self,
        period_ms: f32,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        self.presenter.set_assumed_period_ms(period_ms);
        self.screen.set_assumed(period_ms);
        self.follow_screen(main)
    }

    /// Follows the screen its window is on: its link asked the rate of that screen when it
    /// changed. On the main thread. Cost: the period of the screen read of the system.
    pub(crate) fn follow_screen(&mut self, main: MainThreadMarker) -> Result<(), String> {
        let period_ms = screen_period_ms(&self.window, self.presenter.assumed_period_ms());
        let presenter = &mut self.presenter;
        self.health.play((), || {
            presenter.follow_screen(period_ms, main);
            Ok(())
        })
    }

    /// Its window is back in sight: its link made anew ([`Presenter::renew_link`]).
    pub(crate) fn renew_link(&self, main: MainThreadMarker) {
        self.presenter.renew_link(main);
    }

    /// Follows the screen its window is on, moved or of a density changed: its link made anew
    /// and asked the rate of that screen when the window changed screen; nothing on the same screen. On the main
    /// thread. Cost: the screen of the window asked of the system; its period read only on
    /// another screen.
    pub(crate) fn follow_moved(&mut self, main: MainThreadMarker) -> Result<(), String> {
        match self.screen.changed(&self.window) {
            Some(period_ms) => {
                let presenter = &mut self.presenter;
                self.health.play((), || {
                    presenter.change_screen(period_ms, main);
                    Ok(())
                })
            }
            None => Ok(()),
        }
    }
}

/// The pointer of the system that shows `shape`: the one mapping of every window.
pub(crate) fn system_pointer(shape: widgets::Cursor) -> t3dd_platform::CursorIcon {
    use t3dd_controls::widgets::Cursor;
    use t3dd_platform::CursorIcon;
    match shape {
        Cursor::Default => CursorIcon::Default,
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::ResizeHorizontal => CursorIcon::EwResize,
        Cursor::ColumnResize => CursorIcon::ColResize,
        Cursor::RowResize => CursorIcon::RowResize,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::Grab => CursorIcon::Grab,
    }
}

/// The extent of the layer of a pane at the size of `window`, a pixel at least each way: a
/// pane's layer is never empty, even for a window the system shrinks to nothing.
fn pane_extent(window: &SystemWindow) -> LayerExtent {
    let size = window.inner_size();
    LayerExtent {
        width: size.width.max(1),
        height: size.height.max(1),
    }
}

/// Marks a window `stale`, to be drawn again: whether it was not yet.
pub(crate) fn newly_stale(stale: &mut bool) -> bool {
    !std::mem::replace(stale, true)
}

#[cfg(test)]
mod tests {
    use super::{Grip, Health, newly_stale};

    /// A window that keeps its change until its return asks an image once. Fault posed: asked each
    /// time it is told → the log minimised alone has the main window drawn without end.
    #[test]
    fn a_window_that_waits_to_be_drawn_asks_no_other_image() {
        let mut stale = false;
        assert!(newly_stale(&mut stale));
        assert!(stale);
        assert!(!newly_stale(&mut stale), "kept until it is drawn");
        assert!(stale);
    }

    /// A window put away with the one it opens from, or minimised, draws nothing of what changed, and
    /// is drawn before it shows again. Fault seen failing: drawn while it is away, or shown again with
    /// its old image.
    #[test]
    fn a_child_hidden_or_minimised_draws_nothing_before_its_return() {
        let mut sight = super::ChildSight::default();
        assert!(sight.draws(true, false));
        assert_eq!(sight.follow(true), Some(false), "hidden with its parent");
        assert_eq!(sight.follow(true), None, "told once");
        // What it shows changes meanwhile.
        assert!(!sight.draws(true, false) && !sight.returns(true));
        // Its parent is back: it is drawn before it shows.
        assert!(sight.returns(false));
        assert_eq!(sight.follow(false), Some(true));
        assert!(!sight.returns(false));
        assert!(sight.draws(true, false) && !sight.draws(false, false));
        assert!(!sight.draws(true, true), "minimised by itself");
    }

    /// A window whose display fails is told once, and plays nothing more until it is closed. The
    /// fault: its failure ended the editor, or was told at each turn of the loop.
    #[test]
    fn a_window_that_fails_plays_nothing_more_and_is_told_once() {
        let mut health = Health::default();
        assert_eq!(health.play(0, || Ok(7)), Ok(7));
        assert_eq!(health.take_failure(), None);
        let failed = health.play(0, || Err("the surface is gone".to_owned()));
        assert!(failed.is_err());
        assert_eq!(
            health.take_failure().as_deref(),
            Some("the surface is gone")
        );
        assert_eq!(health.play(3, || panic!("played once failed")), Ok(3));
        assert_eq!(health.take_failure(), None, "told once");
    }

    #[test]
    fn a_drag_held_out_of_a_window_goes_on_and_its_last_point_waits_for_the_release() {
        let mut grip = Grip::default();
        // Not held: the pointer leaving is said gone at once.
        assert!(grip.left(), "free: nothing stays lit");
        // Held: the drag goes on, the pointer said gone only once the button is up.
        grip.pressed(true);
        assert!(!grip.left(), "held: the drag goes on");
        assert!(grip.pressed(false), "up out of the window: gone then");
        // Held, dragged on outside the window, then up there: gone then.
        grip.pressed(true);
        grip.left();
        grip.moved(false);
        assert!(grip.pressed(false), "up after moves outside: gone then");
        // Held, the pointer back in the window before the release: nothing gone.
        grip.pressed(true);
        grip.left();
        grip.moved(true);
        assert!(!grip.pressed(false), "up in the window");
    }

    #[test]
    fn a_window_no_longer_active_lets_go_of_a_press_whose_release_was_lost() {
        let mut grip = Grip::default();
        grip.pressed(true);
        assert!(!grip.let_go(), "the pointer never left: nothing to say");
        assert!(
            grip.left(),
            "the pointer leaving puts out what it lit again"
        );
        // Dragged out of the window, which then loses the focus: the pointer is said gone then,
        // and not again at the next release.
        grip.pressed(true);
        grip.left();
        assert!(grip.let_go(), "gone now");
        assert!(!grip.pressed(false), "nothing left to say");
    }
}
