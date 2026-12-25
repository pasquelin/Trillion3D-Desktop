//! The end of the loop of the windows leaves alive a window another owner holds
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/404-fenetre-menu-natif/001-fenetre-menu-natif.md`):
//! winit closes every window of the application as its loop ends, and the close of a window made by
//! code releases it. AppKit holds such windows itself: the glass of a menu, under macOS 27.
//!
//! The test holds one as the frame of a menu does, runs the real loop of the engine
//! (`t3dd_platform::winit_backend`) to its end, then asks a weak reference whether the window still
//! lives. It never touches the window itself afterwards: with the fault, it is freed.
//!
//! **Run only when asked**: its window is never shown, but the loop of winit puts the program in the
//! dock and before the others. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_metal_bridge --test windows_at_exit
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[cfg(target_os = "macos")]
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
#[cfg(target_os = "macos")]
const NAME: &str = "the_end_of_the_loop_frees_no_window_another_owner_holds";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::mem::ManuallyDrop;

    use objc2::MainThreadOnly;
    use objc2::rc::{Weak, autoreleasepool};
    use objc2_app_kit::{NSBackingStoreType, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use t3dd_base::{MonotonicClock, Nanos};
    use t3dd_math::PAIR_PARTS;
    use t3dd_metal_bridge::{closes_release_no_window, main_thread};
    use t3dd_platform::backend::{NativeWindowId, PumpHost, WindowBackend};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{HeaderMoment, NativeWindows, PlatformEvent};

    /// The side of the window, in points.
    const SIDE: f64 = 64.0;

    /// A host that asks the loop to leave at its first turn.
    struct Leaving(MonotonicClock);

    impl PumpHost for Leaving {
        fn on_event(&mut self, _: &PlatformEvent<'_>, _: Nanos) {}

        fn take_requests(&mut self, _: &mut dyn NativeWindows) {}

        fn header_moment(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: HeaderMoment) {
        }

        fn header_pointer(
            &mut self,
            _: &mut dyn NativeWindows,
            _: NativeWindowId,
            _: Option<[f64; PAIR_PARTS]>,
        ) {
        }

        fn header_pressed(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) -> bool {
            false
        }

        fn header_released(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId) {}

        fn header_second(&mut self, _: &mut dyn NativeWindows, _: NativeWindowId, _: bool) -> bool {
            false
        }

        fn displays_notified(&mut self) {}

        fn next_turn_due(&self) -> Option<Nanos> {
            None
        }

        fn now(&self) -> Nanos {
            self.0.now()
        }

        fn leave_asked(&self) -> bool {
            true
        }

        /// As the line of `t3dd_system_ui` does.
        fn leaving(&mut self) {
            if let Ok(main) = main_thread() {
                closes_release_no_window(main);
            }
        }

        fn exiting(&mut self, _: &mut dyn NativeWindows) {}
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let main = main_thread().map_err(|error| error.to_string())?;
        let backend = WinitBackend::behind().map_err(|error| error.to_string())?;
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDE, SIDE));
        // Never dropped: with the fault, the end of the loop frees the window under it.
        let (held, alive) = autoreleasepool(|_| {
            // SAFETY: the window is released by its close, and used no more after the loop but by
            // its weak reference, which reads none once it is freed.
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(main),
                    frame,
                    NSWindowStyleMask::Titled,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            let alive = Weak::from_retained(&window);
            (ManuallyDrop::new(window), alive)
        });
        if !held.isReleasedWhenClosed() {
            return Err("a window made by code is no longer released by its close".to_owned());
        }
        let ran = autoreleasepool(|_| Box::new(backend).run(&mut Leaving(MonotonicClock::start())));
        ran.map_err(|error| error.to_string())?;
        if autoreleasepool(|_| alive.load().is_none()) {
            return Err("the end of the loop freed a window its owner still held".to_owned());
        }
        drop(ManuallyDrop::into_inner(held));
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
one_test_on_main!(NAME, debug_assertions, apple::run);

#[cfg(not(target_os = "macos"))]
fn main() {}
