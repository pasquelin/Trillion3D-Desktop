//! `stale_layer_image_is_replaced_once` on the card of Metal and a real window, without the harness
//! (`docs/design/presentation.md` §3.7, §12): winit makes its windows on the main thread only, and
//! the size of a layer is set there, so this binary's `main` runs the loop and the test.
//!
//! A surface of the path `copy` made on a window of winit presents its output once; then its layer
//! is resized on the main thread, the chain not made again yet, as a resize of the system comes
//! before the thread of presentation reads its notice: every image the layer gives then no longer
//! fits the surface. `present_output` lets the first go (`gpu.surface.image_stale`), replaces it
//! once in the same turn, lets the replacement go too, and counts the image lost `Recreating`:
//! two images let go, never a third. The chain made again at the new size, with an output of that
//! size, the next image is presented. Faults seen failing: no replacement (one image let go); a
//! second replacement (three).
//!
//! It opens a window: it runs only when asked, by `T3DD_WINDOW_LOOP_TESTS=1`, on a machine with a
//! screen and an adapter of Metal at the floor; otherwise it says « skipped » and passes. Off the
//! systems of Apple, the binary does nothing.

#[cfg(target_os = "macos")]
mod apple {
    use std::sync::Arc;

    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    use t3dd_base::{FrameIndex, NanoDuration};
    use t3dd_gpu::{
        AdapterChoice, BackendOptions, DeviceOptions, FinalPath, GpuDevice, GpuError, GpuSurface,
        GpuSystem, MainThreadToken, MemoryKind, SurfaceColorSpace, SurfaceDesc, SurfaceTarget,
        SurfaceWindow, TextureDesc, TextureFormat, TextureId, TextureUsage,
    };
    use t3dd_present::thread::present_output;
    use t3dd_present::{LostReason, OutputCounters};
    use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::one_level_machine;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    /// The name of the one test of the binary.
    const NAME: &str = "stale_layer_image_is_replaced_once";
    /// The variable that asks the tests that open a window.
    const ASKED_BY: &str = "T3DD_WINDOW_LOOP_TESTS";
    /// The side of the window, in pixels.
    const SIDE: u32 = 160;
    /// What the layer is resized by, on each side, in pixels.
    const GROWTH: u32 = 32;
    /// The format of the images of the layer and of the output, as the thread of presentation
    /// makes them.
    const FORMAT: TextureFormat = t3dd_present::thread::SDR_FORMAT;
    /// How long an acquisition may wait (Metal bounds it by its layer).
    const WAIT: NanoDuration = NanoDuration(2_000_000_000);
    /// The cores of the machine of the scheduler of the watcher.
    const CORES: u16 = 4;
    /// The images of the layer a turn lets go at most: the first, and its one replacement.
    const LET_GO_IN_A_TURN: u64 = 2;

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

    /// What the test gives.
    enum Outcome {
        Passed,
        Skipped(&'static str),
    }

    /// The test on the main thread.
    struct OnMain {
        ran: Option<Result<Outcome, String>>,
    }

    /// `Ok` when `holds`, else the failure `what`.
    fn check(holds: bool, what: &str) -> Result<(), String> {
        if holds { Ok(()) } else { Err(what.to_owned()) }
    }

    /// A device of Metal; `None` without an adapter at the floor.
    fn device() -> Result<Option<GpuDevice>, String> {
        let mut system = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
            .and_then(|backend| GpuSystem::new(backend, None))
            .map_err(|error| format!("the adapters of Metal: {error:?}"))?;
        let adapter = match system.choose(AdapterChoice::Auto, false, None) {
            Ok(adapter) => adapter,
            Err(GpuError::NoUsableAdapter { .. }) => return Ok(None),
            Err(error) => return Err(format!("an adapter: {error:?}")),
        };
        system
            .open(adapter, &DeviceOptions::default())
            .map(Some)
            .map_err(|error| format!("a device: {error:?}"))
    }

    /// An output of `extent`, as the thread of presentation makes it.
    fn output(device: &GpuDevice, extent: [u32; 2]) -> Result<TextureId, String> {
        device
            .create_texture(
                &TextureDesc {
                    width: extent[0],
                    height: extent[1],
                    mips: 1,
                    layers: 1,
                    samples: 1,
                    format: FORMAT,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    kind: MemoryKind::Device,
                    account: t3dd_alloc::declare_account("present.test")
                        .map_err(|error| format!("{error}"))?,
                    name: t3dd_collections::intern("present.test")
                        .map_err(|error| format!("{error:?}"))?,
                },
                None,
            )
            .map_err(|error| format!("an output: {error:?}"))
    }

    /// One image presented by `present_output`, then a service point, as the module serves one.
    fn present(
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: u64,
        output: TextureId,
        counters: &OutputCounters,
    ) -> Option<u64> {
        let presented = present_output(surface, device, FrameIndex(frame), output, WAIT, counters);
        let _ = t3dd_gpu::conformance::service_point(device);
        presented
    }

    /// The test, on the main thread.
    fn run_on_main(event_loop: &ActiveEventLoop) -> Result<Outcome, String> {
        // The scheduler first, the device after: on any early return the device, whose watcher
        // runs on the scheduler, goes before it.
        let scheduler = Scheduler::start_with(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(CORES),
            Box::new(NativeThreads),
        )
        .map_err(|error| format!("a scheduler: {error}"))?;
        let Some(device) = device()? else {
            return Ok(Outcome::Skipped("no adapter of Metal at the floor"));
        };
        let device = Arc::new(device);
        device
            .start_watch_on(&scheduler)
            .map_err(|error| format!("the watcher: {error:?}"))?;
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(NAME)
                        .with_inner_size(PhysicalSize::new(SIDE, SIDE)),
                )
                .map_err(|error| format!("a window: {error}"))?,
        );
        let size = window.inner_size();
        let before = [size.width, size.height];
        let mut surface = device
            .create_surface(
                SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
                &SurfaceDesc {
                    name: t3dd_collections::intern("present.test")
                        .map_err(|error| format!("{error:?}"))?,
                    extent: before,
                    format: FORMAT,
                    color_space: SurfaceColorSpace::Srgb,
                    extended_range: false,
                    opaque: true,
                    wants: FinalPath::Copy,
                    images: None,
                    present_mode: None,
                },
            )
            .map_err(|error| format!("the surface: {error:?}"))?;
        let counters = OutputCounters::default();
        let first = output(&device, before)?;
        check(
            present(&mut surface, &device, 1, first, &counters).is_some(),
            "an image fitting its layer is presented",
        )?;
        check(
            OutputCounters::read(&counters.stale_images) == 0,
            "no image let go while the layer fits",
        )?;
        // The layer resized by the system before the thread reads its notice: the chain is not
        // made again yet, and no image of the layer fits the surface any more.
        let after = before.map(|side| side + GROWTH);
        let token = MainThreadToken::new(&device).ok_or("the main thread")?;
        surface
            .resize_layer(after, token)
            .map_err(|error| format!("the layer resized: {error:?}"))?;
        check(
            present(&mut surface, &device, 2, first, &counters).is_none(),
            "no image of a layer resized is presented before its chain is made again",
        )?;
        let let_go = OutputCounters::read(&counters.stale_images);
        check(
            let_go == LET_GO_IN_A_TURN,
            &format!("the image let go and replaced once in the turn: {let_go} let go"),
        )?;
        check(
            counters.lost(LostReason::Recreating) == 1,
            "the image lost while the chain is made again",
        )?;
        // The chain made again at the new size, with an output of that size: presented.
        surface
            .recreate(&device, after)
            .map_err(|error| format!("the chain made again: {error:?}"))?;
        let second = output(&device, surface.extent())?;
        check(
            present(&mut surface, &device, 3, second, &counters).is_some(),
            "the next image presented once the chain fits the layer",
        )?;
        check(
            OutputCounters::read(&counters.stale_images) == LET_GO_IN_A_TURN,
            "nothing let go once the chain fits",
        )?;
        for made in [first, second] {
            let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(made));
        }
        drop(surface);
        drop(window);
        drop(device);
        drop(scheduler);
        Ok(Outcome::Passed)
    }

    impl ApplicationHandler for OnMain {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.ran.is_none() {
                self.ran = Some(run_on_main(event_loop));
                event_loop.exit();
            }
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    /// Runs the test; the code of the process.
    pub(crate) fn run() -> i32 {
        if std::env::args().any(|argument| argument == "--list") {
            println!("{NAME}: test");
            return 0;
        }
        if std::env::var(ASKED_BY).as_deref() != Ok("1") {
            println!("test {NAME} ... skipped: it opens a window; {ASKED_BY}=1 asks it");
            println!("test result: ok. 0 passed; 1 skipped");
            return 0;
        }
        let event_loop = match EventLoop::new() {
            Ok(event_loop) => event_loop,
            Err(error) => {
                println!("test {NAME} ... skipped: no loop of windows here ({error})");
                return 0;
            }
        };
        let mut on_main = OnMain { ran: None };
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
                eprintln!("test {NAME} ... FAILED: the loop ended before the test");
                1
            }
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::run());
}
