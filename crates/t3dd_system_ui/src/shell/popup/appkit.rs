//! The desktop as the surfaces read it, over AppKit: the work areas of the screens, whether the program
//! is in use, and the bars of scrolling the person chose. Main thread only, no `unsafe`.

use objc2_app_kit::{NSApplication, NSScreen, NSScroller, NSScrollerStyle};
use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_metal_bridge::{main_thread, show_without_focus};
use t3dd_module::FactOutbox;
use t3dd_platform::{DisplayInfo, HeaderWindow, WindowClient, WindowId};
use t3dd_settings::{FactValue, fact_names};

use super::Desk;
use crate::popup::Screen;

/// Fixed (math): how far two readings of the corner of one screen may be, in points: a scale that is
/// not whole rounds it to a pixel.
const SAME_SCREEN_PT: f64 = 1.0;

/// The desktop of the person.
pub(crate) struct AppKitDesk {
    windows: WindowClient,
    facts: FactOutbox,
    /// The version of the list of the screens last read.
    version: Option<u64>,
    /// The bars of scrolling last published.
    bars: Option<NSScrollerStyle>,
}

impl AppKitDesk {
    pub(crate) const fn new(windows: WindowClient, facts: FactOutbox) -> Self {
        Self {
            windows,
            facts,
            version: None,
            bars: None,
        }
    }
}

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

/// The screen `display`, its work area read in `areas`; the whole of it for one AppKit does not give.
fn screen_of(display: &DisplayInfo, areas: &[[Rect; PAIR_PARTS]]) -> Screen {
    let scale = display.scale;
    let [left, top] = display.position_px.map(|at| f64::from(at) / scale);
    let [width, height] = display.size_px.map(|side| f64::from(side) / scale);
    let whole = Rect::of([left, top, width, height]);
    let work = areas.iter().find_map(|&[frame, work]| {
        let near = (frame.left - left).abs() <= SAME_SCREEN_PT
            && (frame.top - top).abs() <= SAME_SCREEN_PT;
        near.then_some(work)
    });
    Screen {
        key: display.key,
        whole,
        work: work.unwrap_or(whole),
        scale,
    }
}

impl Desk for AppKitDesk {
    fn screens_moved(&self) -> bool {
        self.version != Some(self.windows.displays().version())
    }

    fn screens(&mut self) -> Vec<Screen> {
        let displays = self.windows.displays();
        self.version = Some(displays.version());
        let mut read = Vec::new();
        let _previous = displays.read(&mut read);
        let areas = areas();
        read.iter()
            .map(|display| screen_of(display, &areas))
            .collect()
    }

    fn shown(&self, window: WindowId) -> bool {
        let view = self.windows.window(window);
        view.is_ok_and(|view| view.visible && !view.minimized)
    }

    fn focused(&self, window: WindowId) -> bool {
        self.windows.window(window).is_ok_and(|view| view.focused)
    }

    fn active(&self) -> bool {
        main_thread().is_ok_and(|main| NSApplication::sharedApplication(main).isActive())
    }

    fn show(&self, window: &dyn HeaderWindow) -> bool {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return false;
        };
        show_without_focus(&handle, main).unwrap_or(false)
    }

    fn publish_appearance(&mut self) {
        let Ok(main) = main_thread() else {
            return;
        };
        let bars = NSScroller::preferredScrollerStyle(main);
        if self.bars.replace(bars) == Some(bars) {
            return;
        }
        let name = if bars == NSScrollerStyle::Overlay {
            "while_scrolling"
        } else {
            "always"
        };
        // Refused once the life of the module ended: nothing reads it then.
        let _ = self.facts.publish(
            fact_names::PLATFORM_APPEARANCE_SCROLLBARS,
            FactValue::Text(name.into()),
        );
    }
}
