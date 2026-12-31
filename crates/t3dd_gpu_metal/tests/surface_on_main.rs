//! The test of the surface of Metal through the layer, on the main thread, without the harness: the
//! display link and the view of a window want the main thread, and the standard harness runs each
//! test on a thread of its own, so this binary's `main` runs on the main thread of the process,
//! makes a window with `winit` and runs the test.
//!
//! `display_link_drawable_is_held_when_not_presented` (F21, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): a surface made by the
//! layer on a window, its display link waking a thread of presentation; an image for an update,
//! acquired and let go without a presentation, is held by its surface and given again by the next
//! acquisition, without waiting; then, update after update, each image acquired and never
//! presented is held and acquired again, and none leaks: every update comes and every acquisition
//! finds its image; an update no image was acquired for is counted (`link_replaced`). Fault seen failing: the image given
//! back at its acquisition, the acquisition finds none.
//!
//! Without a screen or an adapter at the floor, or without an update of the display link while the
//! window is not known visible (hidden by a screen asleep or locked, or no occlusion received yet,
//! as for a window made on a locked screen), the test is said ignored, with the reason, and passes;
//! a window said visible by its last occlusion whose link gives no update fails it.
//! Unlike the three other tests of a window, a machine where no loop of windows can be made fails
//! it: the systems of Apple always give one to the main thread, so its absence is a fault of the
//! run, never a machine without a screen.
//! Off the systems of Apple, or without the debug assertions (the barrier of the aids of the tests
//! it checks its facts with), the binary says the test ignored, and passes.

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "display_link_drawable_is_held_when_not_presented";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use t3dd_base::NanoDuration;
    use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, open_auto_device};
    use t3dd_gpu::test_support::window_surface;
    use t3dd_gpu::{
        DeviceOptions, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FrameRateRange,
        GpuDevice, GpuSurface, MainThreadToken, TextureFormat,
    };
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{
        WindowTest, WithoutLoop, run_window_test, skipped_without_screen,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow};
    use winit::window::{Window, WindowId};

    use super::NAME;
    /// The side of the window, in pixels.
    const SIDE: u32 = 64;
    /// The updates whose image is acquired and never presented, past the images of any layer.
    const ROUNDS: u64 = 12;
    /// The updates read in a row with no acquisition: the second replaces the first.
    const UNUSED_UPDATES: u64 = 2;
    /// How long the first update may take before the test says the display link gives none.
    const FIRST_UPDATE: Duration = Duration::from_secs(2);
    /// How long each later update may take: past it, an image leaked.
    const NEXT_UPDATE: Duration = Duration::from_secs(2);
    /// The slice the main thread sleeps between two looks at the thread of presentation.
    const LOOK: Duration = Duration::from_millis(5);
    /// The latency of the display link, in images.
    const LATENCY: u8 = 2;
    /// The rate asked of the display link, in hertz.
    const RATE_HZ: f32 = 60.0;

    /// The test on the main thread: its window, the link and the thread of presentation.
    struct OnMain {
        device: Option<Arc<GpuDevice>>,
        window: Option<Arc<Window>>,
        link: Option<DisplayLinkControl>,
        presenter: Option<JoinHandle<Ran>>,
        stop: Arc<AtomicBool>,
        /// Whether the window is known visible, as its last occlusion said; false until one
        /// comes: the thread of presentation reads it when no update comes.
        visible: Arc<AtomicBool>,
        began: Option<Instant>,
        ran: Option<Ran>,
    }

    /// Waits for the next update of the link of `surface`, parked between two looks, at most
    /// `bound`; whether one came.
    fn next_update(surface: &mut GpuSurface, bound: Duration, stop: &AtomicBool) -> bool {
        let until = Instant::now() + bound;
        loop {
            if surface.link_update().is_some() {
                return true;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || stop.load(Ordering::Acquire) {
                return false;
            }
            std::thread::park_timeout(left);
        }
    }

    /// The body of the thread of presentation, on `surface` of `device`; `visible` says whether the
    /// window is known visible.
    fn present_thread(
        device: &GpuDevice,
        mut surface: GpuSurface,
        stop: &AtomicBool,
        visible: &AtomicBool,
    ) -> Ran {
        let now = NanoDuration(0);
        if !next_update(&mut surface, FIRST_UPDATE, stop) {
            return if visible.load(Ordering::Acquire) {
                Err("no update of the display link while the window is visible".to_owned())
            } else {
                Ok(Some(
                    "no update of the display link: the window not known visible (hidden, the \
                     screen asleep or locked, or no occlusion received)",
                ))
            };
        }
        let first = surface
            .acquire(device, now)
            .map_err(|error| format!("an acquisition: {error:?}"))?;
        if first.is_none() {
            return Err("an image is acquired for the update".to_owned());
        }
        // Let go without a presentation: held by its surface, given again without waiting.
        drop(first);
        let again = surface
            .acquire(device, now)
            .map_err(|error| format!("an acquisition: {error:?}"))?;
        if again.is_none() {
            return Err("the image let go is held by its surface and acquired again".to_owned());
        }
        drop(again);
        for round in 0..ROUNDS {
            if !next_update(&mut surface, NEXT_UPDATE, stop) {
                return Err(format!(
                    "update {round} comes: no image of the layer leaked"
                ));
            }
            let image = surface
                .acquire(device, now)
                .map_err(|error| format!("an acquisition: {error:?}"))?;
            if image.is_none() {
                return Err(format!("the image of update {round}"));
            }
        }
        // An image held takes the update it is acquired for; an update read, then replaced by the
        // next with no acquisition between them, is counted.
        let replaced = surface.counters().link_replaced;
        for unused in 0..UNUSED_UPDATES {
            if !next_update(&mut surface, NEXT_UPDATE, stop) {
                return Err(format!("update {unused} without an acquisition comes"));
            }
        }
        let counters = surface.counters();
        if counters.link_replaced <= replaced {
            return Err("an update no image was acquired for is counted".to_owned());
        }
        if counters.missed_acquisitions != 0 {
            return Err("every acquisition finds its image".to_owned());
        }
        Ok(None)
    }

    impl OnMain {
        /// Makes the window, the surface, its link and the thread of presentation; the reason the
        /// test is skipped instead, if it is.
        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Option<&'static str>, String> {
            if let Some(no_screen) = skipped_without_screen(event_loop) {
                return Ok(Some(no_screen));
            }
            let Some(device) =
                open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default())
                    .map_err(|error| format!("a device of Metal: {error:?}"))?
            else {
                return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
            };
            let device = Arc::new(device);
            let window = Arc::new(
                event_loop
                    .create_window(
                        Window::default_attributes()
                            .with_title(NAME)
                            .with_inner_size(PhysicalSize::new(SIDE, SIDE))
                            .with_resizable(false),
                    )
                    .map_err(|error| format!("a window: {error}"))?,
            );
            let size = window.inner_size();
            let name = t3dd_collections::intern(NAME).map_err(|error| format!("{error:?}"))?;
            let mut surface = window_surface(
                &device,
                Arc::<Window>::clone(&window),
                name,
                [size.width, size.height],
                TextureFormat::Bgra8Unorm,
            )
            .map_err(|error| format!("a surface: {error:?}"))?;
            let main = MainThreadToken::new(&device).ok_or("the main thread")?;
            let (lend, lent) = std::sync::mpsc::channel::<GpuSurface>();
            let shared = Arc::clone(&device);
            let stop = Arc::clone(&self.stop);
            let visible = Arc::clone(&self.visible);
            let presenter = std::thread::Builder::new()
                .name("presentation".into())
                .spawn(move || {
                    let surface = lent
                        .recv()
                        .map_err(|_| "the surface never came".to_owned())?;
                    present_thread(&shared, surface, &stop, &visible)
                })
                .map_err(|error| format!("the thread of presentation: {error}"))?;
            let link = surface
                .display_link(
                    &DisplayLinkDesc {
                        latency_frames: LATENCY,
                        rate: FrameRateRange::exactly(RATE_HZ),
                    },
                    DisplayLinkSink {
                        wake: presenter.thread().clone(),
                    },
                    main,
                )
                .map_err(|error| format!("a display link: {error:?}"))?;
            lend.send(surface)
                .map_err(|_| "the thread of presentation ended early".to_owned())?;
            self.device = Some(device);
            self.window = Some(window);
            self.link = Some(link);
            self.presenter = Some(presenter);
            self.began = Some(Instant::now());
            Ok(None)
        }

        /// Ends the test with `ran`: the thread of presentation stopped and joined first.
        fn end(&mut self, event_loop: &ActiveEventLoop, ran: Ran) {
            self.stop.store(true, Ordering::Release);
            let ran = match self.presenter.take() {
                Some(presenter) => {
                    presenter.thread().unpark();
                    let joined = presenter
                        .join()
                        .unwrap_or_else(|_| Err("the thread of presentation panicked".to_owned()));
                    ran.and(joined)
                }
                None => ran,
            };
            self.link = None;
            self.window = None;
            self.device = None;
            self.ran = Some(ran);
            event_loop.exit();
        }
    }

    impl ApplicationHandler for OnMain {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.began.is_some() || self.ran.is_some() {
                return;
            }
            let opened = self.open(event_loop);
            if opened != Ok(None) {
                self.end(event_loop, opened);
            }
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if let WindowEvent::Occluded(hidden) = event {
                self.visible.store(!hidden, Ordering::Release);
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            let Some(began) = self.began else {
                return;
            };
            if self.ran.is_some() {
                return;
            }
            if self.presenter.as_ref().is_some_and(JoinHandle::is_finished) {
                self.end(event_loop, Ok(None));
            } else if began.elapsed() > t3dd_base::test_support::TEST_RUN_LIMIT {
                self.end(event_loop, Err("the test ends in its time".to_owned()));
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + LOOK));
            }
        }
    }

    impl WindowTest for OnMain {
        fn ran(&mut self) -> Option<Ran> {
            self.ran.take()
        }
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_window_test(
            false,
            WithoutLoop::Fails,
            &mut OnMain {
                device: None,
                window: None,
                link: None,
                presenter: None,
                stop: Arc::new(AtomicBool::new(false)),
                visible: Arc::new(AtomicBool::new(false)),
                began: None,
                ran: None,
            },
        )
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
