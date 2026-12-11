//! The test of the surface of Metal through the layer, on the main thread, without the harness
//! (`docs/design/gpu.md` amendment 27 line 5): the display link and the view of a window want the
//! main thread, and the standard harness runs each test on a thread of its own, so this binary's
//! `main` runs on the main thread of the process, makes a window with `winit` and runs the test.
//!
//! `display_link_drawable_is_held_when_not_presented` (F21, amendment 3): a surface made by the
//! layer on a window, its display link waking a thread of presentation; the image of an update,
//! acquired and let go without a presentation, is held by its surface and given again by the next
//! acquisition, without waiting; then, update after update, each image acquired and never
//! presented is let go at the time of the next update (counted `link_replaced`), and none leaks:
//! every update comes and every acquisition finds its image. Fault seen failing: the image given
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

/// The name of the one test of the binary.
const NAME: &str = "display_link_drawable_is_held_when_not_presented";

use std::process::ExitCode;

use libtest_mimic::{Arguments, Completion, Failed, Trial};

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use t3dd_base::NanoDuration;
    use t3dd_gpu::conformance::open_auto_device;
    use t3dd_gpu::test_support::window_surface;
    use t3dd_gpu::{
        DeviceOptions, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FrameRateRange,
        GpuDevice, GpuSurface, MainThreadToken, TextureFormat,
    };
    use t3dd_platform::test_support::{
        WindowTest, WindowTestOutcome, WindowTestResult, WindowTestRun, WithoutLoop, check,
        run_window_test,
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
    /// How long the first update may take before the test says the display link gives none.
    const FIRST_UPDATE: Duration = Duration::from_secs(2);
    /// How long each later update may take: past it, an image leaked.
    const NEXT_UPDATE: Duration = Duration::from_secs(2);
    /// How long the whole test may take on the main thread.
    const WHOLE: Duration = Duration::from_secs(30);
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
        presenter: Option<JoinHandle<WindowTestResult>>,
        stop: Arc<AtomicBool>,
        /// Whether the window is known visible, as its last occlusion said; false until one
        /// comes: the thread of presentation reads it when no update comes.
        visible: Arc<AtomicBool>,
        began: Option<Instant>,
        ran: Option<WindowTestResult>,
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
    ) -> WindowTestResult {
        let now = NanoDuration(0);
        if !next_update(&mut surface, FIRST_UPDATE, stop) {
            return if visible.load(Ordering::Acquire) {
                Err("no update of the display link while the window is visible".to_owned())
            } else {
                Ok(WindowTestOutcome::Skipped(
                    "no update of the display link: the window not known visible (hidden, the \
                     screen asleep or locked, or no occlusion received)",
                ))
            };
        }
        let first = surface
            .acquire(device, now)
            .map_err(|error| format!("an acquisition: {error:?}"))?;
        check(first.is_some(), "the image of the update is acquired")?;
        // Let go without a presentation: held by its surface, given again without waiting.
        drop(first);
        let again = surface
            .acquire(device, now)
            .map_err(|error| format!("an acquisition: {error:?}"))?;
        check(
            again.is_some(),
            "the image let go is held by its surface and acquired again",
        )?;
        drop(again);
        let replaced = surface.counters().link_replaced;
        for round in 0..ROUNDS {
            check(
                next_update(&mut surface, NEXT_UPDATE, stop),
                &format!("update {round} comes: no image of the layer leaked"),
            )?;
            let image = surface
                .acquire(device, now)
                .map_err(|error| format!("an acquisition: {error:?}"))?;
            check(image.is_some(), &format!("the image of update {round}"))?;
        }
        let counters = surface.counters();
        check(
            counters.link_replaced > replaced,
            "an image held is let go at the time of the next update",
        )?;
        check(
            counters.missed_acquisitions == 0,
            "every acquisition finds its image",
        )?;
        Ok(WindowTestOutcome::Passed(None))
    }

    impl OnMain {
        /// Makes the window, the surface, its link and the thread of presentation.
        fn open(
            &mut self,
            event_loop: &ActiveEventLoop,
        ) -> Result<Option<WindowTestOutcome>, String> {
            if event_loop.available_monitors().next().is_none() {
                return Ok(Some(WindowTestOutcome::Skipped("no screen")));
            }
            let Some(device) =
                open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default())
                    .map_err(|error| format!("a device of Metal: {error:?}"))?
            else {
                return Ok(Some(WindowTestOutcome::Skipped(
                    "no adapter of this machine meets the floor",
                )));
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
                        rate: FrameRateRange {
                            minimum_hz: RATE_HZ,
                            maximum_hz: RATE_HZ,
                            preferred_hz: Some(RATE_HZ),
                        },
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
        fn end(&mut self, event_loop: &ActiveEventLoop, ran: WindowTestResult) {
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
            match self.open(event_loop) {
                Ok(None) => {}
                Ok(Some(outcome)) => self.end(event_loop, Ok(outcome)),
                Err(error) => self.end(event_loop, Err(error)),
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
                self.end(event_loop, Ok(WindowTestOutcome::Passed(None)));
            } else if began.elapsed() > WHOLE {
                self.end(event_loop, Err("the test ends in its time".to_owned()));
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + LOOK));
            }
        }
    }

    impl WindowTest for OnMain {
        fn ran(&mut self) -> Option<WindowTestResult> {
            self.ran.take()
        }
    }

    /// Runs the test.
    pub(crate) fn run() -> WindowTestRun {
        run_window_test(
            None,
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

/// Reads the arguments with `libtest-mimic` and runs the one test of the binary on the main thread
/// (one thread of tests, the one that calls, whatever `--test-threads` says); the code of the
/// process.
fn main() -> ExitCode {
    let mut arguments = Arguments::from_args();
    arguments.test_threads = Some(1);
    libtest_mimic::run(&arguments, vec![Trial::ignorable_test(NAME, ran)]).exit_code()
}

/// How the test ran, through the harness of a test of a window.
#[cfg(all(debug_assertions, target_os = "macos"))]
fn ran() -> Result<Completion, Failed> {
    apple::run()
        .map(|skipped| skipped.map_or(Completion::Completed, Completion::ignored_with))
        .map_err(Failed::from)
}

/// Where the test cannot run: said ignored, with the reason.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
fn ran() -> Result<Completion, Failed> {
    Ok(Completion::ignored_with(
        "it runs only on the systems of Apple, with the debug assertions",
    ))
}
