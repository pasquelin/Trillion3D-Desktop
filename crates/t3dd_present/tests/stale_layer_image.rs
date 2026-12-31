//! `stale_layer_image_is_replaced_once` on the card of Metal and a real window, without the harness
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.7, §12): winit makes its windows on the main thread only, and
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

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// What the programs of tests of a window share: the device of Metal, the name of what they make,
/// and their outputs.
#[cfg(all(debug_assertions, target_os = "macos"))]
mod common;

/// The name of the one test of the binary.
const NAME: &str = "stale_layer_image_is_replaced_once";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use std::sync::Arc;

    use t3dd_base::FrameIndex;
    use t3dd_gpu::conformance::NO_ADAPTER_AT_THE_FLOOR;
    use t3dd_gpu::test_support::window_surface;
    use t3dd_gpu::{GpuDevice, GpuSurface, MainThreadToken, TextureFormat, TextureId};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::run_once_on_main;
    use t3dd_present::test_support::{OutputPresenter, SDR_FORMAT};
    use winit::dpi::PhysicalSize;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::Window;

    use super::NAME;
    use super::common::{output_texture, test_name, watched_metal_device};
    /// The side of the window, in pixels.
    const SIDE: u32 = 160;
    /// What the layer is resized by, on each side, in pixels.
    const GROWTH: u32 = 32;
    /// The format of the images of the layer and of the output, as the thread of presentation
    /// makes them.
    const FORMAT: TextureFormat = SDR_FORMAT;
    /// The images of the layer a turn lets go at most: the first, and its one replacement.
    const LET_GO_IN_A_TURN: u64 = 2;

    /// One image presented as the thread of presentation presents one, then a service point, as
    /// the module serves one.
    fn present(
        surface: &mut GpuSurface,
        device: &GpuDevice,
        frame: u64,
        output: TextureId,
        counters: &OutputPresenter,
    ) -> Option<u64> {
        let presented = counters.present(
            surface,
            device,
            FrameIndex(frame),
            output,
            t3dd_gpu::test_support::TEST_DEVICE_WAIT,
        );
        let _ = t3dd_gpu::conformance::service_point(device);
        presented
    }

    /// The test, on the main thread.
    fn run_on_main(event_loop: &ActiveEventLoop) -> Ran {
        let Some((scheduler, device)) = watched_metal_device()? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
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
            test_name()?,
            before,
            FORMAT,
        )
        .map_err(|error| format!("the surface: {error:?}"))?;
        let counters = OutputPresenter::default();
        let first = output_texture(&device, before, FORMAT)?;
        if present(&mut surface, &device, 1, first, &counters).is_none() {
            return Err("an image fitting its layer is presented".to_owned());
        }
        if counters.stale_images() != 0 {
            return Err("no image let go while the layer fits".to_owned());
        }
        // The layer resized by the system before the thread reads its notice: the chain is not
        // made again yet, and no image of the layer fits the surface any more.
        let after = before.map(|side| side + GROWTH);
        let token = MainThreadToken::new(&device).ok_or("the main thread")?;
        surface
            .resize_layer(after, token)
            .map_err(|error| format!("the layer resized: {error:?}"))?;
        if present(&mut surface, &device, 2, first, &counters).is_some() {
            return Err(
                "no image of a layer resized is presented before its chain is made again"
                    .to_owned(),
            );
        }
        let let_go = counters.stale_images();
        if let_go != LET_GO_IN_A_TURN {
            return Err(format!(
                "the image let go and replaced once in the turn: {let_go} let go"
            ));
        }
        if counters.lost_recreating() != 1 {
            return Err("the image lost while the chain is made again".to_owned());
        }
        // The chain made again at the new size, with an output of that size: presented.
        surface
            .recreate(&device, after)
            .map_err(|error| format!("the chain made again: {error:?}"))?;
        let second = output_texture(&device, surface.extent(), FORMAT)?;
        if present(&mut surface, &device, 3, second, &counters).is_none() {
            return Err("the next image presented once the chain fits the layer".to_owned());
        }
        if counters.stale_images() != LET_GO_IN_A_TURN {
            return Err("nothing let go once the chain fits".to_owned());
        }
        for made in [first, second] {
            let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(made));
        }
        drop(surface);
        drop(window);
        drop(device);
        drop(scheduler);
        Ok(None)
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_once_on_main(true, run_on_main)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
