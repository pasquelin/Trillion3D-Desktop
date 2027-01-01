//! The one host of what a control opens over the content (a list, a menu): a window
//! of the system without a frame, over the windows, never drawn in the window that opens it. Every
//! control is hosted the same way: the host asks the control its [`widgets::Surface`], places it
//! by [`widgets::Surface::place`] within the screen the opening window is on (it may pass the
//! edges of that window), shows its window there, and hides it when the control gives none. The
//! window is made once and kept: opened again, it is moved and sized, not made again.
//!
//! Its events are given to the control in its own pixels, and it is drawn at (0, 0) of its own
//! canvas, by whoever owns it ([`Owner`]): the host knows windows, not controls. A submenu opened
//! from a line of a list is a second host of the same sort, the window of the system of its own
//! level (`widgets::Level::Sub`), hung at the right of the list where the first one placed it.

use t3dd_metal_bridge::MainThreadMarker;
use t3dd_platform::NativeWindowId;

use crate::desk::{LoopTurn, PixelPoint, PixelSize, SystemWindow};
use crate::panes::{Pane, PaneKind, Place};
use crate::presenter::Gpu;
use crate::ui::Rect;
use t3dd_controls::canvas::Canvas;
use t3dd_controls::widgets;

/// Whose control a surface is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    /// The open list of a line of the window of settings.
    Settings,
    /// A list of a panel of the main window, by its place in the controls.
    List(u8),
    /// The list of the models of the panel of generation.
    Model,
    /// The list of the files of a field of a file of a panel, by its place in the controls.
    Asset(u8),
    /// The list of an item of a bar of tools over the view.
    Tools(crate::view_tools::Bar),
    /// The list of the categories of the panel of things to place.
    Shelves,
    /// A menu of the bar of a collection (its order, or « ⋯ »), by its place in the controls.
    Bar(u8),
    /// A menu of filters of the bar of the log.
    LogBar,
    /// The menu of the chooser of the project.
    Project,
    /// The menu of a right click on a row of the tree of the scene.
    SceneMenu,
    /// The menu of a right click on the icon of a panel on its rail, or on its head.
    PanelMenu,
    /// The menu of a right click on a project of the window of the projects.
    ProjectLine,
    /// The menu of the tabs of the documents that do not fit in their band.
    Tabs,
    /// The menu of the tabs of the projects that do not fit in theirs.
    ProjectTabs,
    /// The flyout of a face of the status bar, by its place.
    Status(u8),
    /// The bubble of help of the control under the pointer, in a host of its own.
    Tip,
}

impl Owner {
    /// Whether a control of a panel opens it: a panel in a window of its own opens it from that
    /// window; so does the menu of a panel, asked from its head there. The view's bars, the
    /// header, the tabs, the status bar and the window of settings are never in such a window.
    pub(crate) fn in_panel(self) -> bool {
        matches!(
            self,
            Self::List(_)
                | Self::Model
                | Self::Asset(_)
                | Self::Shelves
                | Self::Bar(_)
                | Self::LogBar
                | Self::SceneMenu
                | Self::PanelMenu
        )
    }

    /// Whether its list has a bar of scrolling, which reads the clock to hide a moment after a
    /// scroll: the list of the models and the flyouts of the status bar. The others are not
    /// given the clock before a press or the wheel: nothing of them reads it there.
    pub(crate) fn has_bar(self) -> bool {
        matches!(self, Self::Model | Self::Status(_))
    }

    /// Whether it is the menu of a button (of a bar of tools, of the bar of the log, of a bar of
    /// a collection, of the overflow of the tabs, of the chooser of the project): it hears where
    /// the pointer is over its window.
    pub(crate) fn of_button(self) -> bool {
        matches!(
            self,
            Self::Tools(_)
                | Self::LogBar
                | Self::Bar(_)
                | Self::Tabs
                | Self::ProjectTabs
                | Self::Project
        )
    }
}

/// A surface shown: whose it is, the window it opened from, and where it lies, in the pixels of
/// that window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shown {
    owner: Owner,
    opener: NativeWindowId,
    placed: Rect,
    /// The content of the window that opened it, in its pixels.
    within: Rect,
    /// What it hangs from, in the pixels of that window: the control that opened it.
    anchor: Rect,
}

/// What the surface shown was placed for: whose it is, the window that opened it, where that
/// window lies on the screen and its size, the surface its control gave, and the margins of its
/// shadow. While none of it changes, the screen is not read again nor the surface placed again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Followed {
    owner: Owner,
    opener: NativeWindowId,
    origin: (i32, i32),
    size: (u32, u32),
    surface: widgets::Surface,
    margins: (i64, i64, i64, i64),
}

/// The host of the surfaces of one sort: its window of the system, made at the first opening and
/// kept, and what it shows now.
#[derive(Debug, Default)]
pub(crate) struct SurfaceHost {
    pane: Option<(Pane, PaneKind)>,
    shown: Option<Shown>,
    /// What the surface shown was placed for.
    followed: Option<Followed>,
    /// The size the surface was last drawn at, in pixels: its window's, which the system may
    /// round to its points; its events are read at that size.
    drawn: Option<(i64, i64)>,
    /// The margins its window holds around the surface for its shadow, in pixels (left, top, right,
    /// bottom): none unless its window lets what is under it show (`widgets::Floating`).
    margins: (i64, i64, i64, i64),
    /// The surface drawn alone, before it is laid in its window with its shadow.
    content: Canvas,
    /// Its shadow, kept while the surface keeps its size.
    shadow: widgets::Shadow,
}

/// What places a window kept for a surface: its size, then the place of its top left corner on
/// the screen, in pixels; and shows it.
trait Frame {
    fn size_to(&self, width: u32, height: u32);
    fn top_left_at(&self, x: i32, y: i32);
    /// Shows it: the system of the Mac makes the window it shows the active one.
    fn show(&self);
}

/// The focus of a window of the editor.
trait Focus {
    fn focused(&self) -> bool;
    fn take_focus(&self);
}

impl Frame for SystemWindow {
    fn size_to(&self, width: u32, height: u32) {
        self.resize(PixelSize::new(width, height));
    }

    fn top_left_at(&self, x: i32, y: i32) {
        self.set_outer_position(PixelPoint::new(x, y));
    }

    fn show(&self) {
        self.set_visible(true);
    }
}

impl Focus for SystemWindow {
    fn focused(&self) -> bool {
        self.has_focus()
    }

    fn take_focus(&self) {
        self.focus_window();
    }
}

/// Shows the kept window `frame` of a surface over `opener` without its taking the focus: the
/// system makes a window it shows the active one, and the focus goes back at once, in the same
/// turn of the loop, to the window that opened it if it had it, which so keeps its look of the
/// active window (its three buttons in colour) and the keys. A window that had not the focus is
/// given none.
fn show_over(frame: &impl Frame, opener: &impl Focus) {
    let had = opener.focused();
    frame.show();
    if had {
        opener.take_focus();
    }
}

/// Puts the kept window `frame` at `placed`, in the pixels of the content of the window that
/// opened it, whose top left lies at `origin` on the screen. Sized first, then placed: a system
/// whose windows keep their bottom edge when they are sized (the one of the Mac) would otherwise
/// move its top by the difference of heights from the surface shown before, and a menu would hang
/// lower or higher than its button by that much.
fn move_to(frame: &impl Frame, origin: (i32, i32), placed: Rect) {
    frame.size_to(
        u32::try_from(placed.w.max(1)).unwrap_or(1),
        u32::try_from(placed.h.max(1)).unwrap_or(1),
    );
    frame.top_left_at(
        origin.0 + i32::try_from(placed.x).unwrap_or_default(),
        origin.1 + i32::try_from(placed.y).unwrap_or_default(),
    );
}

impl SurfaceHost {
    /// Follows what is asked now: `asked`, the owner and the surface its control gives over
    /// `opener` (none: nothing open). Shows the window at its place when it opens or moves, hides
    /// it when nothing is asked. Off the images: the window is made at the first opening.
    pub(crate) fn follow(
        &mut self,
        (event_loop, gpu, main): (&LoopTurn<'_>, &mut Gpu, MainThreadMarker),
        (opener, floating): (&SystemWindow, &widgets::Floating),
        asked: Option<(Owner, widgets::Surface)>,
    ) -> Result<(), String> {
        let Some((owner, surface)) = asked else {
            self.hide();
            return Ok(());
        };
        let origin = opener.inner_position().unwrap_or_default();
        let size = opener.inner_size();
        let followed = Followed {
            owner,
            opener: opener.id(),
            origin: (origin.x, origin.y),
            size: (size.width, size.height),
            surface,
            margins: floating.margins(),
        };
        if !self.follows_again(&followed) {
            return Ok(());
        }
        event_loop.read_screens();
        let placed = surface.place(work_area(opener, origin));
        // Its window holds the surface and the margins of its shadow around it.
        self.margins = followed.margins;
        let (left, top, right, bottom) = self.margins;
        let window = Rect::new(
            placed.x - left,
            placed.y - top,
            placed.w + left + right,
            placed.h + top + bottom,
        );
        let shown = Shown {
            owner,
            opener: opener.id(),
            placed,
            within: Rect::new(0, 0, i64::from(size.width), i64::from(size.height)),
            anchor: surface.anchor,
        };
        if self.shown == Some(shown) {
            self.followed = Some(followed);
            return Ok(());
        }
        let kind = PaneKind::Surface {
            takes_pointer: !surface.pointer_through,
        };
        // Another sort of window (one the pointer goes through, or not), or a child of another
        // window, is made again; the same is moved and sized.
        if self
            .pane
            .as_ref()
            .is_some_and(|(pane, made)| *made != kind || !pane.hangs_from(opener.id()))
            && let Some((pane, _)) = self.pane.take()
        {
            pane.close(gpu)?;
        }
        match self.pane.as_mut() {
            Some((pane, _)) => {
                move_to(&pane.window, (origin.x, origin.y), window);
                show_over(&pane.window, opener);
                pane.stale = true;
            }
            None => {
                let scale = opener.scale_factor();
                let pane = Pane::open(
                    (event_loop, gpu),
                    kind,
                    Place::At(opener, (window.x, window.y)),
                    (window.w as f64 / scale, window.h as f64 / scale),
                    main,
                )?;
                self.pane = Some((pane, kind));
            }
        }
        self.show(shown);
        self.followed = Some(followed);
        Ok(())
    }

    /// Whether `followed` asks the surface to be placed again: something shown was placed for
    /// anything else, or nothing is shown.
    fn follows_again(&self, followed: &Followed) -> bool {
        self.shown.is_none() || self.followed.as_ref() != Some(followed)
    }

    /// Shows `shown` in its window: the size the surface before was drawn at is its own, never
    /// the one an event over this one is read at before it is drawn.
    fn show(&mut self, shown: Shown) {
        self.shown = Some(shown);
        self.drawn = None;
    }

    /// Hides the window: nothing is open.
    pub(crate) fn hide(&mut self) {
        self.followed = None;
        if self.shown.take().is_some()
            && let Some((pane, _)) = self.pane.as_mut()
        {
            pane.window.set_visible(false);
            pane.cursor = None;
        }
    }

    /// Whose control is open, if one is.
    pub(crate) fn owner(&self) -> Option<Owner> {
        self.shown.map(|shown| shown.owner)
    }

    /// The window the surface shown was opened from, if one is shown.
    pub(crate) fn opener(&self) -> Option<NativeWindowId> {
        self.shown.map(|shown| shown.opener)
    }

    /// The control the surface shown hangs from, in the pixels of the window `opener`, if it was
    /// opened from that window.
    pub(crate) fn anchor_in(&self, opener: NativeWindowId) -> Option<Rect> {
        self.shown
            .filter(|shown| shown.opener == opener)
            .map(|shown| shown.anchor)
    }

    /// Where the surface shown lies, in the pixels of the window that opened it, if one is shown:
    /// what a submenu opened from it hangs from.
    pub(crate) fn placed(&self) -> Option<Rect> {
        self.shown.map(|shown| shown.placed)
    }

    /// `rect`, in the pixels of the window that opened the surface, in those of its own window; none
    /// while none is shown.
    pub(crate) fn within(&self, rect: Rect) -> Option<Rect> {
        let placed = self.placed()?;
        let (left, top, ..) = self.margins;
        Some(Rect {
            x: rect.x - placed.x + left,
            y: rect.y - placed.y + top,
            ..rect
        })
    }

    /// The window of the surface shown, if one is.
    pub(crate) fn id(&self) -> Option<NativeWindowId> {
        self.shown
            .and_then(|_| self.pane.as_ref().map(|(pane, _)| pane.id()))
    }

    /// Whether the surface shown passes an edge of the window that opened it.
    #[cfg(feature = "self-test")]
    pub(crate) fn passes(&self) -> bool {
        self.shown.is_some_and(|shown| {
            let (placed, within) = (shown.placed, shown.within);
            placed.x < within.x
                || placed.y < within.y
                || placed.right() > within.right()
                || placed.bottom() > within.bottom()
        })
    }

    /// Whether the window of the surface shown has the focus.
    pub(crate) fn has_focus(&self) -> bool {
        self.shown.is_some()
            && self
                .pane
                .as_ref()
                .is_some_and(|(pane, _)| pane.window.has_focus())
    }

    /// The size the surface shown was given, in pixels.
    pub(crate) fn size(&self) -> (i64, i64) {
        self.shown.map_or((0, 0), |shown| {
            self.drawn.unwrap_or((shown.placed.w, shown.placed.h))
        })
    }

    /// Where the pointer is over the surface shown, in its pixels, if it is over it.
    pub(crate) fn pointer(&self) -> Option<(f64, f64)> {
        self.shown?;
        self.pane.as_ref().and_then(|(pane, _)| pane.cursor)
    }

    /// Its window, if it made one, shown or not.
    pub(crate) fn pane(&self) -> Option<&Pane> {
        self.pane.as_ref().map(|(pane, _)| pane)
    }

    /// The window of the surface shown, to hear the pointer over it.
    pub(crate) fn pane_mut(&mut self) -> Option<&mut Pane> {
        self.shown?;
        self.pane.as_mut().map(|(pane, _)| pane)
    }

    /// Asks the surface shown to be drawn again at the next image.
    pub(crate) fn touch(&mut self) {
        if let Some(pane) = self.pane_mut() {
            pane.stale = true;
        }
    }

    /// Asks the system to draw the surface shown, when it changed and its presenter can take an
    /// image (else the loop is woken when it can).
    pub(crate) fn request(&mut self, gpu: &Gpu) {
        if let (Some(_), Some((pane, _))) = (self.shown, self.pane.as_mut())
            && pane.wants_drawing(gpu)
        {
            pane.window.request_redraw();
        }
    }

    /// Draws the surface shown with `draw` (into a canvas, at (0, 0), at its size) and presents
    /// it, laid in its window as `look` says (`widgets::floating`).
    pub(crate) fn draw(
        &mut self,
        (gpu, main, look): (&mut Gpu, MainThreadMarker, &widgets::Look),
        draw: impl FnOnce(&mut Canvas, (i64, i64)),
    ) -> Result<(), String> {
        let (Some(shown), Some((pane, _))) = (self.shown, self.pane.as_mut()) else {
            return Ok(());
        };
        pane.begin(gpu, main)?;
        // Drawn once, at the call the surface makes.
        let mut draw = Some(draw);
        // At the size of the canvas, the window's, less the margins of its shadow: the content
        // fills it whole, never a band of it left undrawn when the system rounded the window to
        // its points. A bubble of help casts the shadow of its own corners.
        self.drawn = Some(widgets::floating(
            (&mut pane.canvas, &mut self.content, &mut self.shadow),
            (look, shown.owner == Owner::Tip),
            &mut |canvas, size| {
                if let Some(draw) = draw.take() {
                    draw(canvas, size);
                }
            },
        ));
        pane.present(gpu)
    }

    /// The pointer moved over the window of the surface shown, to `at` in the pixels of that
    /// window (none: it left it): kept, and given in the pixels of the surface, past the margins
    /// of its shadow.
    pub(crate) fn pointer_at(&mut self, at: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let (left, top, ..) = self.margins;
        let within = at.map(|(x, y)| (x - left as f64, y - top as f64));
        if let Some(pane) = self.pane_mut() {
            pane.cursor = within;
        }
        within
    }

    /// What the surface shows, for a snapshot, if one is shown.
    pub(crate) fn canvas(&self) -> Option<&Canvas> {
        self.shown?;
        self.pane.as_ref().map(|(pane, _)| &pane.canvas)
    }

    /// Ends its window before `opener`, the window that closes, when it is a child of it.
    pub(crate) fn close_before(
        &mut self,
        opener: NativeWindowId,
        gpu: &mut Gpu,
    ) -> Result<(), String> {
        match &self.pane {
            Some((pane, _)) if pane.hangs_from(opener) => self.close(gpu),
            _ => Ok(()),
        }
    }

    /// Ends its window; what its presenter holds on the device is let go.
    pub(crate) fn close(&mut self, gpu: &mut Gpu) -> Result<(), String> {
        self.shown = None;
        match self.pane.take() {
            Some((pane, _)) => pane.close(gpu),
            None => Ok(()),
        }
    }
}

/// The screen `window` is on, in the pixels of its content (whose top left is `origin` on the
/// screens): where a surface it opens may lie. Its whole window when the system names no screen.
pub(crate) fn work_area(window: &SystemWindow, origin: PixelPoint) -> Rect {
    match window.screen() {
        Some(screen) => {
            let (at, size) = (screen.position, screen.size);
            Rect::new(
                i64::from(at.x) - i64::from(origin.x),
                i64::from(at.y) - i64::from(origin.y),
                i64::from(size.width),
                i64::from(size.height),
            )
        }
        None => content_rect(window),
    }
}

/// The whole content of `window`, in its pixels: the rectangle a canvas the size of the window
/// covers.
pub(crate) fn content_rect(window: &SystemWindow) -> Rect {
    let size = window.inner_size();
    Rect::new(0, 0, i64::from(size.width), i64::from(size.height))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{
        Focus, Followed, Frame, NativeWindowId, Owner, Shown, SurfaceHost, move_to, show_over,
    };

    use crate::ui::Rect;

    /// The wheel over each sort of surface gives the clock only to the lists with a bar: one pass
    /// of the clock for each of those two, none for a menu.
    #[test]
    fn only_a_list_with_a_bar_is_given_the_clock_before_the_wheel_or_a_press() {
        let owners = [
            Owner::Settings,
            Owner::List(0),
            Owner::Model,
            Owner::Asset(0),
            Owner::Shelves,
            Owner::Bar(0),
            Owner::LogBar,
            Owner::Project,
            Owner::SceneMenu,
            Owner::PanelMenu,
            Owner::Tabs,
            Owner::ProjectTabs,
            Owner::ProjectLine,
            Owner::Status(0),
            Owner::Tip,
        ];
        let passes = owners.into_iter().filter(|owner| owner.has_bar()).count();
        assert_eq!(passes, 2, "the models and a flyout of the status bar");
        assert!(Owner::Model.has_bar() && Owner::Status(1).has_bar());
    }

    /// A kept window given another surface reads its events at that surface's size until it is
    /// drawn, never at the size the one before was drawn at.
    #[test]
    fn a_kept_window_reads_another_surface_at_its_own_size_before_it_is_drawn() {
        let mut host = SurfaceHost::default();
        let shown = |placed: Rect| Shown {
            owner: Owner::List(0),
            opener: NativeWindowId(1),
            placed,
            within: Rect::new(0, 0, 800, 600),
            anchor: Rect::new(0, 0, 10, 10),
        };
        host.show(shown(Rect::new(0, 0, 200, 400)));
        host.drawn = Some((200, 400));
        host.show(shown(Rect::new(0, 0, 120, 90)));
        assert_eq!(host.size(), (120, 90));
    }

    /// A surface shown and asked again for the same (its owner, its opener where it was, the same
    /// surface) is not placed again: the screen is not read at each turn of the loop. Anything
    /// that moved, or nothing shown, places it.
    #[test]
    fn a_surface_asked_again_for_the_same_is_not_placed_again() {
        use t3dd_controls::widgets::{Event, Mods, Select};
        let (text, look) = (crate::test_kit::text(1.0), crate::test_kit::look(1.0));
        let mut host = SurfaceHost::default();
        // A list opened by a click on its field: the surface its control gives.
        let anchor = Rect::new(40, 60, 100, look.control);
        let options = (&["Un", "Deux"][..], 0);
        let mut select = Select::default();
        for event in [Event::Down, Event::Up] {
            let _ = select.event_field(event((50.0, 70.0), Mods::NONE), anchor, options);
        }
        let Some(surface) = select.surface((&text, &look), options) else {
            panic!("the list open");
        };
        let followed = Followed {
            owner: Owner::List(0),
            opener: NativeWindowId(1),
            origin: (100, 200),
            size: (800, 600),
            surface,
            margins: (0, 0, 0, 0),
        };
        assert!(host.follows_again(&followed), "nothing shown yet");
        host.show(Shown {
            owner: followed.owner,
            opener: followed.opener,
            placed: Rect::new(40, 84, 200, 300),
            within: Rect::new(0, 0, 800, 600),
            anchor,
        });
        host.followed = Some(followed);
        assert!(!host.follows_again(&followed), "the same: nothing to do");
        let moved = Followed {
            origin: (120, 200),
            ..followed
        };
        assert!(host.follows_again(&moved), "its opener moved");
        let other = Followed {
            owner: Owner::List(1),
            ..followed
        };
        assert!(host.follows_again(&other), "another control");
        host.hide();
        assert!(host.follows_again(&followed), "hidden: shown again");
    }

    #[test]
    fn the_lists_and_menus_of_the_controls_of_a_panel_hang_from_its_window_and_no_other() {
        let of_panels = [
            Owner::List(0),
            Owner::Model,
            Owner::Asset(2),
            Owner::Shelves,
            Owner::Bar(1),
            Owner::LogBar,
            Owner::SceneMenu,
            Owner::PanelMenu,
        ];
        assert!(of_panels.into_iter().all(Owner::in_panel));
        let elsewhere = [
            Owner::Settings,
            Owner::Tools(crate::view_tools::Bar::ALL[0]),
            Owner::Project,
            Owner::Tabs,
            Owner::ProjectTabs,
            Owner::ProjectLine,
            Owner::Status(0),
            Owner::Tip,
        ];
        assert!(!elsewhere.into_iter().any(Owner::in_panel));
    }

    /// A window of a system that keeps the bottom edge of a window it sizes, as the Mac does: its
    /// top left and its size on the screen, in pixels.
    struct BottomKept {
        top_left: Cell<(i32, i32)>,
        size: Cell<(u32, u32)>,
    }

    /// The windows of a system that makes the window it shows the active one, as the Mac does:
    /// which has the focus (0: none, 1: the window that opens, 2: the surface).
    struct Keyed<'k> {
        at: &'k Cell<u8>,
        this: u8,
    }

    impl Frame for Keyed<'_> {
        fn size_to(&self, _: u32, _: u32) {}

        fn top_left_at(&self, _: i32, _: i32) {}

        fn show(&self) {
            self.at.set(self.this);
        }
    }

    impl Focus for Keyed<'_> {
        fn focused(&self) -> bool {
            self.at.get() == self.this
        }

        fn take_focus(&self) {
            self.at.set(self.this);
        }
    }

    #[test]
    fn a_surface_shown_never_keeps_the_focus_of_the_window_that_opened_it() {
        let key = Cell::new(1);
        let (opener, surface) = (Keyed { at: &key, this: 1 }, Keyed { at: &key, this: 2 });
        show_over(&surface, &opener);
        assert_eq!(key.get(), 1, "the window that opened it keeps the focus");
        // Opened over a window without the focus (another window of the editor, or another
        // application in front): none is given to it.
        key.set(0);
        show_over(&surface, &opener);
        assert!(
            !opener.focused(),
            "no focus given to a window that had not it"
        );
    }

    impl Frame for BottomKept {
        fn size_to(&self, width: u32, height: u32) {
            let (x, y) = self.top_left.get();
            let bottom = y + i32::try_from(self.size.get().1).unwrap_or_default();
            self.size.set((width, height));
            self.top_left
                .set((x, bottom - i32::try_from(height).unwrap_or_default()));
        }

        fn top_left_at(&self, x: i32, y: i32) {
            self.top_left.set((x, y));
        }

        fn show(&self) {}
    }

    /// A menu and a submenu each lie in a window that holds the margins of their shadow around
    /// them: the pointer over the middle of a line, in the pixels of that window, falls on that
    /// line of the surface, at 1 and 2 pixels a point.
    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn a_click_on_a_line_of_a_menu_or_a_submenu_falls_on_that_line_past_the_margin_of_the_shadow() {
        let lines = &crate::shell::project_lines(
            crate::labels::Language::French,
            "sample-project",
            (&[], std::path::Path::new("")),
        );
        for scale in [1.0, 2.0] {
            let look = crate::test_kit::look(scale);
            let mut menu = t3dd_controls::widgets::Menu::default();
            menu.open_under(Rect::new(0, 0, 200, 40), None);
            let size = (400, 600);
            // The host of a menu, then the one of a submenu: the same margins, its own window.
            for mut host in [super::SurfaceHost::default(), super::SurfaceHost::default()] {
                host.margins = look.floating.margins();
                let (left, top, ..) = host.margins;
                assert!(left > 0 && top > 0, "a margin for the shadow at {scale}");
                for index in 0..lines.len() {
                    let Some(row) = menu.line_rect(
                        &look,
                        &t3dd_controls::widgets::Entries(lines),
                        (size, index),
                    ) else {
                        continue;
                    };
                    let in_window = (
                        (row.x + row.w / 2 + left) as f64,
                        (row.y + row.h / 2 + top) as f64,
                    );
                    let Some((x, y)) = host.pointer_at(Some(in_window)) else {
                        panic!("the pointer over the window");
                    };
                    let found = menu.line_at(
                        &look,
                        &t3dd_controls::widgets::Entries(lines),
                        (size, (x as f32, y as f32)),
                    );
                    assert_eq!(
                        found.map(|(at, _)| at),
                        menu.line_at(
                            &look,
                            &t3dd_controls::widgets::Entries(lines),
                            (size, row.middle())
                        )
                        .map(|(at, _)| at),
                        "the line {index} at {scale}"
                    );
                    assert_eq!((x as i64, y as i64), (row.x + row.w / 2, row.y + row.h / 2));
                }
            }
        }
    }

    /// The line of a menu a bubble of the system hangs from, in the pixels of the window of the menu.
    /// Fault seen failing: the margin of its shadow forgotten.
    #[test]
    fn a_line_of_a_menu_is_found_in_its_own_window() {
        let line = Rect::new(210, 330, 180, 20);
        let mut host = super::SurfaceHost::default();
        assert_eq!(host.within(line), None, "none shown");
        host.shown = Some(super::Shown {
            owner: Owner::SceneMenu,
            opener: NativeWindowId(1),
            placed: Rect::new(200, 300, 200, 100),
            within: Rect::new(0, 0, 1000, 800),
            anchor: line,
        });
        host.margins = (16, 8, 16, 24);
        assert_eq!(host.within(line), Some(Rect::new(26, 38, 180, 20)));
    }

    #[test]
    fn a_kept_window_hangs_each_menu_at_its_place_whatever_the_height_of_the_one_before() {
        // A window of the editor whose content starts at (200, 150) on a screen of 2 pixels a
        // point; a tall menu shown first, then a short one under another button.
        let window = BottomKept {
            top_left: Cell::new((0, 0)),
            size: Cell::new((1, 1)),
        };
        let origin = (200, 150);
        let tall = Rect::new(300, 200, 400, 900);
        move_to(&window, origin, tall);
        assert_eq!(window.top_left.get(), (500, 350));
        let short = Rect::new(600, 200, 300, 160);
        move_to(&window, origin, short);
        assert_eq!(window.top_left.get(), (800, 350), "right under its button");
        assert_eq!(window.size.get(), (300, 160));
        let taller = Rect::new(40, 260, 300, 480);
        move_to(&window, origin, taller);
        assert_eq!(window.top_left.get(), (240, 410));
    }
}
