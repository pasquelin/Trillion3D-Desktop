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
//! screen and an adapter of Metal at the floor; otherwise it is said ignored, with the reason,
//! and passes. Off the systems of Apple, or without the debug assertions (the barrier of the aids
//! of the tests it runs on), the binary says the test ignored, and passes.

use std::process::ExitCode;

/// How a test ends, from the aids of the tests of `t3dd_platform`, where its test runs.
#[cfg(all(debug_assertions, target_os = "macos"))]
use t3dd_platform::test_support::outcome;

/// How a test ends, the same file included by path, where its test cannot run and those aids do
/// not exist.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
#[expect(
    dead_code,
    reason = "where the test cannot run, it is only said ignored: nothing passes nor is checked"
)]
#[path = "../../t3dd_platform/src/test_support/outcome.rs"]
mod outcome;

/// The runner of the test programs without the harness, shared by them.
#[path = "../../t3dd_platform/tests/common/main_thread_runner.rs"]
mod main_thread_runner;

/// The `main` of a program of one test of a window, shared by such programs.
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "stale_layer_image_is_replaced_once";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use std::sync::Arc;

    use t3dd_base::{FrameIndex, NanoDuration};
    use t3dd_gpu::conformance::open_auto_device;
    use t3dd_gpu::test_support::{watched_device, window_surface};
    use t3dd_gpu::{
        DeviceOptions, GpuDevice, GpuSurface, MainThreadToken, MemoryKind, TextureDesc,
        TextureFormat, TextureId, TextureUsage,
    };
    use t3dd_platform::test_support::outcome::{Outcome, Ran, check};
    use t3dd_platform::test_support::run_once_on_main;
    use t3dd_present::test_support::{OutputPresenter, SDR_FORMAT};
    use t3dd_tasks::SchedulerConfig;
    use t3dd_topology::test_support::one_level_machine;
    use winit::dpi::PhysicalSize;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::Window;

    use super::NAME;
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
    fn run_on_main(event_loop: &ActiveEventLoop) -> Ran {
        let Some((scheduler, device)) = watched_device(
            &SchedulerConfig::for_tests(1, 1),
            &one_level_machine(CORES),
            &|| open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default()),
        )
        .map_err(|error| error.to_string())?
        else {
            return Ok(Outcome::Skipped("no adapter of Metal at the floor"));
        };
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
        let mut surface = window_surface(
            &device,
            Arc::<Window>::clone(&window),
            t3dd_collections::intern("present.test").map_err(|error| format!("{error:?}"))?,
            before,
            FORMAT,
        )
        .map_err(|error| format!("the surface: {error:?}"))?;
        let counters = OutputPresenter::default();
        let first = output(&device, before)?;
        check(
            present(&mut surface, &device, 1, first, &counters).is_some(),
            || "an image fitting its layer is presented".to_owned(),
        )?;
        check(counters.stale_images() == 0, || {
            "no image let go while the layer fits".to_owned()
        })?;
        // The layer resized by the system before the thread reads its notice: the chain is not
        // made again yet, and no image of the layer fits the surface any more.
        let after = before.map(|side| side + GROWTH);
        let token = MainThreadToken::new(&device).ok_or("the main thread")?;
        surface
            .resize_layer(after, token)
            .map_err(|error| format!("the layer resized: {error:?}"))?;
        check(
            present(&mut surface, &device, 2, first, &counters).is_none(),
            || "no image of a layer resized is presented before its chain is made again".to_owned(),
        )?;
        let let_go = counters.stale_images();
        check(let_go == LET_GO_IN_A_TURN, || {
            format!("the image let go and replaced once in the turn: {let_go} let go")
        })?;
        check(counters.lost_recreating() == 1, || {
            "the image lost while the chain is made again".to_owned()
        })?;
        // The chain made again at the new size, with an output of that size: presented.
        surface
            .recreate(&device, after)
            .map_err(|error| format!("the chain made again: {error:?}"))?;
        let second = output(&device, surface.extent())?;
        check(
            present(&mut surface, &device, 3, second, &counters).is_some(),
            || "the next image presented once the chain fits the layer".to_owned(),
        )?;
        check(counters.stale_images() == LET_GO_IN_A_TURN, || {
            "nothing let go once the chain fits".to_owned()
        })?;
        for made in [first, second] {
            let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(made));
        }
        drop(surface);
        drop(window);
        drop(device);
        drop(scheduler);
        Ok(Outcome::Passed)
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_once_on_main(true, run_on_main)
    }
}

/// Runs the one test of the binary on the main thread; the code of the process.
fn main() -> ExitCode {
    one_test_on_main::run_one_test_on_main(NAME, RAN)
}

/// The body of the test, through the harness of a test of a window.
#[cfg(all(debug_assertions, target_os = "macos"))]
const RAN: Option<fn() -> outcome::Ran> = Some(apple::run);

/// None where the test cannot run: it is said ignored, with the reason.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
const RAN: Option<fn() -> outcome::Ran> = None;
