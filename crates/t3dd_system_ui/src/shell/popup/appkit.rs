//! What AppKit says of the desktop to the surfaces: the work areas of the screens, whether the program is
//! in use, and the bars of scrolling the person chose. Main thread only, no `unsafe`.

use objc2_app_kit::{NSApplication, NSScreen, NSScroller, NSScrollerStyle};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_metal_bridge::{main_thread, show_without_focus};
use t3dd_platform::HeaderWindow;

use super::DesktopSystem;

/// Fixed (math): how far two readings of the corner of one screen may be, in points: a scale that is
/// not whole rounds it to a pixel.
const SAME_SCREEN_PT: f64 = 1.0;

/// The desktop of macOS, counted in points.
pub(crate) struct AppKitDesktop;

/// The rectangle of the frame and the one of the work area of each screen, in points from the top left
/// corner of the first: AppKit counts from its bottom left corner.
fn areas() -> Vec<[Rect; PAIR_PARTS]> {
    let Ok(main) = main_thread() else {
        return Vec::new();
    };
    let screens = NSScreen::screens(main);
    let mut height = None;
    screens
        .to_vec()
        .into_iter()
        .map(|screen| {
            let whole = screen.frame();
            let height = *height.get_or_insert(whole.size.height);
            [whole, screen.visibleFrame()].map(|area| {
                let (at, size) = (area.origin, area.size);
                let top = height - at.y - size.height;
                Rect::of([at.x, top, size.width, size.height])
            })
        })
        .collect()
}

impl DesktopSystem for AppKitDesktop {
    fn unit_px(&self, scale: f64) -> f64 {
        scale
    }

    fn work_areas(&self, wholes: &[Rect]) -> Vec<Option<Rect>> {
        let areas = areas();
        let work = |whole: &Rect| {
            areas.iter().find_map(|&[frame, work]| {
                let near = (frame.left - whole.left).abs() <= SAME_SCREEN_PT
                    && (frame.top - whole.top).abs() <= SAME_SCREEN_PT;
                near.then_some(work)
            })
        };
        wholes.iter().map(work).collect()
    }

    fn active(&self) -> bool {
        main_thread().is_ok_and(|main| NSApplication::sharedApplication(main).isActive())
    }

    fn bars_hide(&self) -> Option<bool> {
        let style = NSScroller::preferredScrollerStyle(main_thread().ok()?);
        Some(style == NSScrollerStyle::Overlay)
    }

    fn show(&self, window: &dyn HeaderWindow) -> bool {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return false;
        };
        show_without_focus(&handle, main).unwrap_or(false)
    }
}
