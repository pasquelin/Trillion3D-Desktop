//! What Windows says of the desktop to the surfaces, and what it does to their windows, through the
//! boundary crate (`t3dd_win32_bridge`). Main thread only, no `unsafe`.

use raw_window_handle::HasWindowHandle as _;
use t3dd_math::Rect;
use t3dd_platform::{HeaderWindow, WindowKeepAlive};
use t3dd_win32_bridge::{adopt_raised, program_in_use, put_raised_over, work_area};
use windows::UI::ViewManagement::UISettings;

use super::DesktopSystem;

/// Fixed (format): Windows counts the desktop in pixels, whatever the scale of a screen.
const UNIT_PX: f64 = 1.0;

/// The desktop of Windows, counted in pixels.
pub(crate) struct Win32Desktop;

impl DesktopSystem for Win32Desktop {
    fn unit_px(&self, _scale: f64) -> f64 {
        UNIT_PX
    }

    fn work_areas(&self, wholes: &[Rect]) -> Vec<Option<Rect>> {
        let work = |whole: &Rect| work_area(whole.centre());
        wholes.iter().map(work).collect()
    }

    fn active(&self) -> bool {
        program_in_use()
    }

    /// Read anew each time: at the start, then as the person comes back to the program.
    fn bars_hide(&self) -> Option<bool> {
        UISettings::new().ok()?.AutoHideScrollBars().ok()
    }

    fn adopt(&self, window: &dyn HeaderWindow) {
        if let Some(handle) = window.handle() {
            // Refused, a press in it takes the focus, which the line gives back.
            let _adopted = adopt_raised(&handle);
        }
    }

    fn put_over(&self, window: &dyn HeaderWindow, over: &WindowKeepAlive) -> bool {
        let (Some(window), Ok(over)) = (window.handle(), over.window_handle()) else {
            return false;
        };
        put_raised_over(&window, &over)
    }

    /// `winit` shows it: a window made without the focus is never given it as it shows.
    fn show(&self, window: &dyn HeaderWindow) -> bool {
        self.adopt(window);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows says, read of the machine itself. Fault seen failing: the work area asked at a point
    /// out of the screen.
    #[test]
    fn windows_says_its_bars_and_its_work_area() {
        assert!(Win32Desktop.bars_hide().is_some());
        let first = Rect::of([0.0, 0.0, 2.0, 2.0]);
        let far = Rect::of([-1.0e6, -1.0e6, 2.0, 2.0]);
        let [work, none] = Win32Desktop.work_areas(&[first, far])[..] else {
            panic!("one for each screen");
        };
        assert!(work.is_some_and(|work| work.width > 0.0 && work.height > 0.0));
        assert_eq!(none, None);
    }
}
