//! The desktop as the surfaces read it, whatever the system: the screens and the windows from the service
//! of the windows, the rest from the system ([`DesktopSystem`]).

use t3dd_math::{PAIR_PARTS, Rect};
use t3dd_platform::DisplayInfo;
use t3dd_settings::FactValue;

use super::DesktopSystem;
use crate::popup::Screen;

/// What starts at `at_px` and takes `size_px`, in units of the desktop of `unit_px` pixels each.
pub(super) fn area_of(at_px: [i32; PAIR_PARTS], size_px: [u32; PAIR_PARTS], unit_px: f64) -> Rect {
    let [left, top] = at_px.map(|at| f64::from(at) / unit_px);
    let [width, height] = size_px.map(|side| f64::from(side) / unit_px);
    Rect::of([left, top, width, height])
}

/// The screens `displays`, each with the work area `system` says of it; the whole of one it does not say.
pub(super) fn screens_of(system: &dyn DesktopSystem, displays: &[DisplayInfo]) -> Vec<Screen> {
    let screen_of = |display: &DisplayInfo| {
        let unit_px = system.unit_px(display.scale);
        let whole = area_of(display.position_px, display.size_px, unit_px);
        Screen {
            key: display.key,
            whole,
            work: whole,
            scale: display.scale,
            unit_px,
        }
    };
    let mut screens: Vec<Screen> = displays.iter().map(screen_of).collect();
    let wholes: Vec<Rect> = screens.iter().map(|screen| screen.whole).collect();
    for (screen, work) in screens.iter_mut().zip(system.work_areas(&wholes)) {
        screen.work = work.unwrap_or(screen.whole);
    }
    screens
}

/// Fixed (format): the fact `platform.appearance.scrollbars`, by whether the bars of scrolling `hide`.
pub(super) fn bars_said(hide: Option<bool>) -> FactValue {
    match hide {
        Some(true) => FactValue::Text("while_scrolling".into()),
        Some(false) => FactValue::Text("always".into()),
        None => FactValue::Absent,
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub(crate) use served::SystemDesk;

/// Where the engine raises surfaces.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod served {
    use t3dd_module::FactOutbox;
    use t3dd_platform::{WindowClient, WindowId};
    use t3dd_settings::fact_names;

    use super::{DesktopSystem, Screen, bars_said, screens_of};
    use crate::shell::popup::Desk;

    /// The desktop of the person, over the system `S`.
    pub(crate) struct SystemDesk<S> {
        system: S,
        windows: WindowClient,
        facts: FactOutbox,
        /// The version of the list of the screens last read.
        version: Option<u64>,
        /// Whether the bars of scrolling hide, as last published.
        bars_hide: Option<Option<bool>>,
    }

    impl<S: DesktopSystem> SystemDesk<S> {
        pub(crate) const fn new(system: S, windows: WindowClient, facts: FactOutbox) -> Self {
            Self {
                system,
                windows,
                facts,
                version: None,
                bars_hide: None,
            }
        }
    }

    impl<S: DesktopSystem> Desk for SystemDesk<S> {
        fn system(&self) -> &dyn DesktopSystem {
            &self.system
        }

        fn screens_moved(&self) -> bool {
            self.version != Some(self.windows.displays().version())
        }

        fn screens(&mut self) -> Vec<Screen> {
            let displays = self.windows.displays();
            self.version = Some(displays.version());
            let mut read = Vec::new();
            let _previous = displays.read(&mut read);
            screens_of(&self.system, &read)
        }

        fn shown(&self, window: WindowId) -> bool {
            let view = self.windows.window(window);
            view.is_ok_and(|view| view.visible && !view.minimized)
        }

        fn focused(&self, window: WindowId) -> bool {
            self.windows.window(window).is_ok_and(|view| view.focused)
        }

        fn publish_appearance(&mut self) {
            let hide = self.system.bars_hide();
            if self.bars_hide.replace(hide) == Some(hide) {
                return;
            }
            let name = fact_names::PLATFORM_APPEARANCE_SCROLLBARS;
            // Refused once the life of the module ended: nothing reads it then.
            let _ = self.facts.publish(name, bars_said(hide));
        }
    }
}
