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
//! as for a window made on a locked screen), the test says "skipped", with the reason, and passes;
//! a window said visible by its last occlusion whose link gives no update fails it.
//! Off the systems of Apple, the binary does nothing.

#[cfg(target_os = "macos")]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    use t3dd_base::NanoDuration;
    use t3dd_gpu::{
        AdapterChoice, BackendOptions, DeviceOptions, DisplayLinkControl, DisplayLinkDesc,
        DisplayLinkSink, FinalPath, FrameRateRange, GpuDevice, GpuError, GpuSurface, GpuSystem,
        MainThreadToken, SurfaceColorSpace, SurfaceDesc, SurfaceTarget, SurfaceWindow,
        TextureFormat,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    /// The name of the one test of the binary.
    const NAME: &str = "display_link_drawable_is_held_when_not_presented";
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

    /// What the test gives: passed, or skipped with its reason.
    enum Outcome {
        Passed,
        Skipped(&'static str),
    }

    /// The result of the test, or the message of its failure.
    type Ran = Result<Outcome, String>;

    /// The window of the surface, lent to the layer.
    struct ShownWindow(Arc<Window>);

    impl HasWindowHandle for ShownWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            self.0.window_handle()
        }
    }

    impl HasDisplayHandle for ShownWindow {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            self.0.display_handle()
        }
    }

    impl SurfaceWindow for ShownWindow {}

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

    /// `Ok` when `holds`, else the failure `what`.
    fn check(holds: bool, what: &str) -> Result<(), String> {
        if holds { Ok(()) } else { Err(what.to_owned()) }
    }

    /// A device of Metal on the adapter `auto` chooses; `None` without an adapter at the floor.
    fn device() -> Result<Option<GpuDevice>, String> {
        let mut system = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
            .and_then(|backend| GpuSystem::new(backend, None))
            .map_err(|error| format!("the adapters of Metal are listed: {error:?}"))?;
        let adapter = match system.choose(AdapterChoice::Auto, false, None) {
            Ok(adapter) => adapter,
            Err(GpuError::NoUsableAdapter { .. }) => return Ok(None),
            Err(error) => return Err(format!("an adapter of Metal is chosen: {error:?}")),
        };
        system
            .open(adapter, &DeviceOptions::default())
            .map(Some)
            .map_err(|error| format!("a device of Metal opens: {error:?}"))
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
                Ok(Outcome::Skipped(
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
        Ok(Outcome::Passed)
    }

    impl OnMain {
        /// Makes the window, the surface, its link and the thread of presentation.
        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Option<Outcome>, String> {
            if event_loop.available_monitors().next().is_none() {
                return Ok(Some(Outcome::Skipped("no screen")));
            }
            let Some(device) = device()? else {
                return Ok(Some(Outcome::Skipped(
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
            let mut surface = device
                .create_surface(
                    SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
                    &SurfaceDesc {
                        name,
                        extent: [size.width, size.height],
                        format: TextureFormat::Bgra8Unorm,
                        color_space: SurfaceColorSpace::Srgb,
                        extended_range: false,
                        opaque: true,
                        wants: FinalPath::Copy,
                        images: None,
                        present_mode: None,
                    },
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
                self.end(event_loop, Ok(Outcome::Passed));
            } else if began.elapsed() > WHOLE {
                self.end(event_loop, Err("the test ends in its time".to_owned()));
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + LOOK));
            }
        }
    }

    /// The options of the standard harness that take a value, as the next argument or after `=`:
    /// those this binary takes and lets be.
    const WITH_A_VALUE: [&str; 3] = ["--test-threads", "--color", "--format"];

    /// Whether the arguments choose the test: a filter of names and those `--skip` leaves out
    /// (`--exact` taken), and the test of no allocation, so none under `--ignored` alone; `--list`
    /// lists it.
    fn chosen() -> Result<(bool, bool), String> {
        let (mut ignored, mut include, mut exact, mut list) = (false, false, false, false);
        let mut filter = None;
        let mut skips = Vec::new();
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            if let Some(skipped) = argument.strip_prefix("--skip=") {
                skips.push(skipped.to_owned());
                continue;
            }
            match argument.as_str() {
                "--ignored" => ignored = true,
                "--include-ignored" => include = true,
                "--exact" => exact = true,
                "--list" => list = true,
                "--nocapture" | "--show-output" | "--quiet" | "-q" => {}
                "--skip" => skips.push(
                    arguments
                        .next()
                        .ok_or_else(|| "`--skip` without its filter".to_owned())?,
                ),
                other if WITH_A_VALUE.contains(&other) => {
                    arguments.next();
                }
                other
                    if WITH_A_VALUE.iter().any(|option| {
                        other
                            .strip_prefix(option)
                            .is_some_and(|rest| rest.starts_with('='))
                    }) => {}
                other if other.starts_with('-') => {
                    return Err(format!("unknown argument `{other}`"));
                }
                other if filter.is_none() => filter = Some(other.to_owned()),
                other => return Err(format!("unknown argument `{other}`")),
            }
        }
        let matches = |filter: &str| {
            if exact {
                NAME == filter
            } else {
                NAME.contains(filter)
            }
        };
        let named =
            filter.as_deref().is_none_or(matches) && !skips.iter().any(|skip| matches(skip));
        Ok((named && (include || !ignored), list))
    }

    /// Runs the test the arguments choose; the code of the process.
    pub(crate) fn run() -> i32 {
        let (takes, list) = match chosen() {
            Ok(chosen) => chosen,
            Err(error) => {
                eprintln!("error: {error}");
                return 1;
            }
        };
        if list {
            if takes {
                println!("{NAME}: test");
            }
            return 0;
        }
        if !takes {
            println!("test result: ok. 0 passed; 0 skipped");
            return 0;
        }
        let event_loop = match EventLoop::new() {
            Ok(event_loop) => event_loop,
            Err(error) => {
                eprintln!("test {NAME} ... FAILED: an event loop: {error}");
                return 1;
            }
        };
        let mut on_main = OnMain {
            device: None,
            window: None,
            link: None,
            presenter: None,
            stop: Arc::new(AtomicBool::new(false)),
            visible: Arc::new(AtomicBool::new(false)),
            began: None,
            ran: None,
        };
        if let Err(error) = event_loop.run_app(&mut on_main) {
            eprintln!("test {NAME} ... FAILED: the event loop: {error}");
            return 1;
        }
        match on_main.ran {
            Some(Ok(Outcome::Passed)) => {
                println!("test {NAME} ... ok");
                println!("test result: ok. 1 passed; 0 skipped");
                0
            }
            Some(Ok(Outcome::Skipped(reason))) => {
                println!("test {NAME} ... skipped: {reason}");
                println!("test result: ok. 0 passed; 1 skipped");
                0
            }
            Some(Err(error)) => {
                eprintln!("test {NAME} ... FAILED: {error}");
                1
            }
            None => {
                eprintln!("test {NAME} ... FAILED: the event loop ended before the test");
                1
            }
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::run());
}
