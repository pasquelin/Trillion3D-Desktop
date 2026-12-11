//! `stale_layer_image_is_replaced_once` on the card of Metal and a real window, without the harness
//! (`docs/design/presentation.md` §3.7, §12): winit makes its windows on the main thread only, and
//! the size of a layer is set there, so this binary's `main` runs the loop and the test.
//!
//! A surface of the path `copy` made on a window of winit presents its output once; then its layer
//! is resized on the main thread, the chain not made again yet, as a resize of the system comes
//! before the thread of presentation reads its notice: every image the layer gives then no longer
//! fits the surface. The presentation of an output lets the first go (`gpu.surface.image_stale`),
//! replaces it once in the same turn, lets the replacement go too, and counts the image lost
//! `Recreating`: two images let go, never a third. The chain made again at the new size, with an output of that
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
    use t3dd_gpu::conformance::open_auto_device;
    use t3dd_gpu::{
        DeviceOptions, FinalPath, GpuDevice, GpuSurface, MainThreadToken, MemoryKind,
        SurfaceColorSpace, SurfaceDesc, SurfaceTarget, SurfaceWindow, TextureDesc, TextureFormat,
        TextureId, TextureUsage,
    };
    use t3dd_platform::test_support::{
        WindowTestOutcome, WindowTestResult, check, run_once_on_main,
    };
    use t3dd_present::test_support::{OutputPresenter, SDR_FORMAT};
    use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::one_level_machine;
    use winit::dpi::PhysicalSize;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::Window;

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
    const FORMAT: TextureFormat = SDR_FORMAT;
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

    /// One image presented as the thread of presentation presents one, then a service point, as
    /// the module serves one.
    fn present(
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: u64,
        output: TextureId,
        counters: &OutputPresenter,
    ) -> Option<u64> {
        let presented = counters.present(surface, device, FrameIndex(frame), output, WAIT);
        let _ = t3dd_gpu::conformance::service_point(device);
        presented
    }

    /// The test, on the main thread.
    fn run_on_main(event_loop: &ActiveEventLoop) -> WindowTestResult {
        // The scheduler first, the device after: on any early return the device, whose watcher
        // runs on the scheduler, goes before it.
        let scheduler = Scheduler::start_with(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(CORES),
            Box::new(NativeThreads),
        )
        .map_err(|error| format!("a scheduler: {error}"))?;
        let Some(device) =
            open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default())
                .map_err(|error| format!("a device of Metal: {error:?}"))?
        else {
            return Ok(WindowTestOutcome::Skipped(
                "no adapter of Metal at the floor",
            ));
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
        let counters = OutputPresenter::default();
        let first = output(&device, before)?;
        check(
            present(&mut surface, &device, 1, first, &counters).is_some(),
            "an image fitting its layer is presented",
        )?;
        check(
            counters.stale_images() == 0,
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
        let let_go = counters.stale_images();
        check(
            let_go == LET_GO_IN_A_TURN,
            &format!("the image let go and replaced once in the turn: {let_go} let go"),
        )?;
        check(
            counters.lost_recreating() == 1,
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
            counters.stale_images() == LET_GO_IN_A_TURN,
            "nothing let go once the chain fits",
        )?;
        for made in [first, second] {
            let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(made));
        }
        drop(surface);
        drop(window);
        drop(device);
        drop(scheduler);
        Ok(WindowTestOutcome::Passed(None))
    }

    /// Runs the test; the code of the process.
    pub(crate) fn run() -> i32 {
        run_once_on_main(NAME, Some(ASKED_BY), run_on_main)
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::run());
}
