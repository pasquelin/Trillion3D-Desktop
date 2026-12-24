//! A menu of the system opened at a point of a window
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`).
//!
//! The menu is made by the caller; this module places it and lets AppKit follow the pointer in it.
//! Every message is a safe method of `objc2-app-kit`, on the main thread; the view is taken from the
//! handle by the one conversion the surface uses (P169, P170), and no `unsafe` is here.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSMenu, NSScreen};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use raw_window_handle::{RawWindowHandle, WindowHandle};

use crate::BridgeError;
use crate::surface::{appkit_view, view_of};

/// Opens `menu` over `window`, its top left corner at `at_pt` (points from the top left corner of the
/// content), and returns once it is closed: whether a row was chosen. Moved to stay on the screen that
/// holds the point.
///
/// The main thread is held until then, its run loop turning in the mode where AppKit follows a menu.
/// A view without a window opens nothing. Refused: a handle of another kind than AppKit
/// (`gpu.surface.window_kind_unsupported`).
pub fn pop_up_menu(
    window: &WindowHandle<'_>,
    main: MainThreadMarker,
    menu: &NSMenu,
    at_pt: [f64; t3dd_math::PAIR_PARTS],
) -> Result<bool, BridgeError> {
    let RawWindowHandle::AppKit(handle) = window.as_raw() else {
        return Err(BridgeError::WindowKindUnsupported);
    };
    let view = appkit_view(view_of(handle.ns_view, window))?;
    let Some(window) = view.window() else {
        return Ok(false);
    };
    let [x, down] = at_pt;
    let y = if view.isFlipped() {
        down
    } else {
        view.bounds().size.height - down
    };
    let in_window = view.convertPoint_toView(NSPoint::new(x, y), None);
    let mut on_screen = window.convertPointToScreen(in_window);
    // A window may lie over two screens: `window.screen()` is the one that holds most of it.
    let screens = NSScreen::screens(main);
    let under = screens
        .iter()
        .find(|screen| holds(screen.frame(), on_screen));
    if let Some(screen) = under.or_else(|| window.screen()) {
        on_screen = kept_on_screen(on_screen, menu.size(), screen.visibleFrame());
    }
    let in_window = window.convertPointFromScreen(on_screen);
    let at = view.convertPoint_fromView(in_window, None);
    Ok(menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(view)))
}

/// Whether `frame` holds the point `at`; `y` goes up, and the top line of a screen is its own.
fn holds(frame: NSRect, at: NSPoint) -> bool {
    let (left, bottom) = (frame.origin.x, frame.origin.y);
    (left..left + frame.size.width).contains(&at.x)
        && at.y > bottom
        && at.y <= bottom + frame.size.height
}

/// The top left corner of a menu of `size` asked at `corner`, moved so that it stays in `visible`;
/// `y` goes up. A menu larger than the screen starts at its top left corner, and the system scrolls
/// it.
fn kept_on_screen(corner: NSPoint, size: NSSize, visible: NSRect) -> NSPoint {
    let (left, bottom) = (visible.origin.x, visible.origin.y);
    let (right, top) = (left + visible.size.width, bottom + visible.size.height);
    NSPoint::new(
        corner.x.min(right - size.width).max(left),
        corner.y.max(bottom + size.height).min(top),
    )
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{holds, kept_on_screen};

    #[test]
    fn a_point_between_two_screens_is_on_one_alone() {
        let size = NSSize::new(1000.0, 800.0);
        let frames = [(0.0, 0.0), (1000.0, 0.0), (0.0, 800.0)]
            .map(|(x, y)| NSRect::new(NSPoint::new(x, y), size));
        let on = |x: f64, y: f64| frames.map(|frame| holds(frame, NSPoint::new(x, y)));
        assert_eq!(on(999.0, 400.0), [true, false, false]);
        assert_eq!(on(1000.0, 400.0), [false, true, false], "beside");
        assert_eq!(on(10.0, 800.0), [true, false, false], "its top line");
        assert_eq!(on(10.0, 801.0), [false, false, true], "above");
        assert_eq!(on(-1.0, 400.0), [false; 3]);
    }

    #[test]
    fn a_menu_past_an_edge_of_the_screen_is_moved_inside() {
        let visible = NSRect::new(NSPoint::new(-100.0, 50.0), NSSize::new(1000.0, 800.0));
        let size = NSSize::new(200.0, 300.0);
        let kept = |x: f64, y: f64| {
            let corner = kept_on_screen(NSPoint::new(x, y), size, visible);
            (corner.x, corner.y)
        };
        assert_eq!(kept(10.0, 700.0), (10.0, 700.0), "it fits");
        assert_eq!(kept(800.0, 700.0), (700.0, 700.0), "past the right");
        assert_eq!(kept(10.0, 100.0), (10.0, 350.0), "past the bottom");
        assert_eq!(
            kept(-300.0, 900.0),
            (-100.0, 850.0),
            "past the left and the top"
        );
        let tall = kept_on_screen(
            NSPoint::new(10.0, 400.0),
            NSSize::new(200.0, 2000.0),
            visible,
        );
        assert_eq!(tall.y, 850.0, "taller than the screen: from its top");
    }
}
