//! The surface of Metal on the real view of winit, without the harness
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md` §3.6, « Où vit la couche, sous AppKit »; §12; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`):
//! winit makes its windows on the main thread only, so this binary's `main` runs the
//! loop and the test.
//!
//! `metal_child_view_hosts_the_layer_on_winit_view`: a window of winit, its background transparent,
//! whose content view winit backs by a layer it gives no content; the surface made on it on the
//! main thread (the frontier of Metal hosts its layer in a child view under the subviews of the
//! view received); moved to a thread of presentation, which reconfigures it `opaque = false` and
//! presents, by a copy, an image whose four corners are transparent, for a few seconds. The test
//! passes when the surface is made on the view of winit, reconfigured, and every image is
//! presented. **What it shows is looked at by hand**: the four corners of the window show what lies
//! behind it; opaque corners stop the lot.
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
const NAME: &str = "metal_child_view_hosts_the_layer_on_winit_view";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use t3dd_base::FrameIndex;
    use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, state_once_left};
    use t3dd_gpu::test_support::{TEST_DEVICE_WAIT, TEST_DEVICE_WAIT_LIMIT, window_surface};
    use t3dd_gpu::{
        BackgroundState, FinalStep, GpuDevice, GpuError, GpuSurface, OutputLastWrite, PassHeader,
        QueueRole, SurfaceDesc, TextureFormat, TextureId,
    };
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WindowTest, WithoutLoop, run_window_test};
    use t3dd_tasks::Scheduler;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow};
    use winit::window::{Window, WindowId};

    use super::NAME;
    use super::common::{output_texture, test_name, watched_metal_device};
    /// The side of the window, in pixels.
    const SIDE: u32 = 320;
    /// The format of the images of the layer.
    const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
    /// The colour of the middle of the image, blue green red alpha: opaque.
    const MIDDLE: [u8; 4] = [0x30, 0x90, 0xF0, 0xFF];
    /// The colour of its corners: transparent.
    const CORNER: [u8; 4] = [0, 0, 0, 0];
    /// The part of a side a corner takes.
    const CORNER_PART: u32 = 4;
    /// How long the image is shown, to be looked at.
    const SHOWN: Duration = Duration::from_secs(8);
    /// The pause between two looks of the loop, and between two asks of a region of the upload ring.
    const BETWEEN: Duration = Duration::from_millis(16);

    /// The test on the main thread.
    struct OnMain {
        window: Option<Arc<Window>>,
        presenter: Option<JoinHandle<Presented>>,
        /// Where the thread of presentation gives its surface back.
        surface_back: Option<Receiver<GpuSurface>>,
        scheduler: Option<Scheduler>,
        ran: Option<Ran>,
    }

    /// The image whose corners are transparent, of `side`, its rows tight.
    fn image(side: u32) -> Vec<u8> {
        let corner = side / CORNER_PART;
        let far = side - corner;
        let mut bytes = Vec::with_capacity(
            usize::try_from(u64::from(side * side) * FORMAT.texel_bytes()).unwrap_or(0),
        );
        for y in 0..side {
            for x in 0..side {
                let in_corner = (x < corner || x >= far) && (y < corner || y >= far);
                bytes.extend_from_slice(if in_corner { &CORNER } else { &MIDDLE });
            }
        }
        bytes
    }

    /// The output of `extent`, the image copied into it, waited for.
    fn output(device: &GpuDevice, extent: [u32; 2]) -> Result<TextureId, String> {
        let texture = output_texture(device, extent, FORMAT)?;
        let give_up = Instant::now() + SHOWN;
        let side = extent[0].min(extent[1]);
        let bytes = image(side);
        // A region of the upload ring opens at a point of service: one served between two
        // refusals, as a host of the modules serves them.
        let mut leased = loop {
            match device.begin_background_region() {
                Ok(leased) => break leased,
                Err(GpuError::UploadRegionBusy { .. }) if Instant::now() < give_up => {
                    let _ = t3dd_gpu::conformance::service_point(device);
                    std::thread::sleep(BETWEEN);
                }
                Err(error) => return Err(format!("a region: {error:?}")),
            }
        };
        let mut pass = device
            .begin_copy(&PassHeader::main(1, leased.pass_region()))
            .map_err(|error| format!("a pass: {error:?}"))?;
        pass.upload_texels(&bytes, texture, [side, side], FORMAT)
            .map_err(|error| format!("the image sent: {error:?}"))?;
        let tape = pass.finish().map_err(|error| format!("{error:?}"))?;
        let submitted = device
            .submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased))
            .map_err(|error| format!("a submission: {error:?}"))?;
        // Queued is no failure: it leaves at a service point.
        let point = match state_once_left(device, submitted, TEST_DEVICE_WAIT_LIMIT) {
            Ok(BackgroundState::Submitted(point)) => point,
            other => return Err(format!("the submission did not leave: {other:?}")),
        };
        device
            .wait_until(point, TEST_DEVICE_WAIT)
            .map_err(|error| format!("the copy: {error:?}"))?;
        Ok(texture)
    }

    /// What the thread of presentation gives back: the images presented. Its surface goes back
    /// apart (`GiveBack`), and ends on the main thread (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.7).
    type Presented = Result<u32, String>;

    /// The surface of the thread of presentation, sent back to the main thread as the guard
    /// drops, a panic included: it never ends on the thread of presentation.
    struct GiveBack {
        surface: Option<GpuSurface>,
        back: Sender<GpuSurface>,
    }

    impl Drop for GiveBack {
        fn drop(&mut self) {
            if let Some(surface) = self.surface.take() {
                // The main thread gone, the surface ends with the process.
                let _ = self.back.send(surface);
            }
        }
    }

    /// The thread of presentation: presents on `surface`, which it gives back through `back`,
    /// whatever happens.
    fn present(
        device: &Arc<GpuDevice>,
        surface: GpuSurface,
        back: Sender<GpuSurface>,
    ) -> Presented {
        let mut guard = GiveBack {
            surface: Some(surface),
            back,
        };
        let surface = guard.surface.as_mut().ok_or("the surface")?;
        present_on(device, surface)
    }

    /// The surface reconfigured `opaque = false`, the image presented until `SHOWN` passed. The
    /// images presented.
    fn present_on(device: &Arc<GpuDevice>, surface: &mut GpuSurface) -> Result<u32, String> {
        let extent = surface.extent();
        let desc = SurfaceDesc {
            opaque: false,
            ..SurfaceDesc::copied(test_name()?, extent, FORMAT)
        };
        surface
            .configure(device, &desc)
            .map_err(|error| format!("reconfigured opaque = false: {error:?}"))?;
        let output = output(device, extent)?;
        let until = Instant::now() + SHOWN;
        let mut presented = 0;
        let mut frame = 0;
        while Instant::now() < until {
            frame += 1;
            let Some(image) = surface
                .acquire(device, t3dd_gpu::test_support::TEST_DEVICE_WAIT)
                .map_err(|error| format!("an acquisition: {error:?}"))?
            else {
                continue;
            };
            surface
                .present(
                    device,
                    FrameIndex(frame),
                    output,
                    image,
                    FinalStep::Copy {
                        last_write: OutputLastWrite::COPY_WRITE,
                    },
                    None,
                )
                .map_err(|error| format!("a presentation: {error:?}"))?;
            presented += 1;
            // The reserve of the presentation comes back at a point of service, as a host of the
            // modules serves them.
            let _ = t3dd_gpu::conformance::service_point(device);
        }
        Ok(presented)
    }

    impl OnMain {
        /// Opens the window and the surface on the main thread, then starts the thread of
        /// presentation; the reason the test is skipped instead, if it is.
        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Option<&'static str>, String> {
            let Some((scheduler, device)) = watched_metal_device()? else {
                return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
            };
            let window = Arc::new(
                event_loop
                    .create_window(
                        Window::default_attributes()
                            .with_title(NAME)
                            .with_transparent(true)
                            .with_inner_size(PhysicalSize::new(SIDE, SIDE)),
                    )
                    .map_err(|error| format!("a window: {error}"))?,
            );
            let size = window.inner_size();
            let surface = window_surface(
                &device,
                Arc::<Window>::clone(&window),
                test_name()?,
                [size.width, size.height],
                FORMAT,
            )
            .map_err(|error| format!("the surface on the view of winit: {error:?}"))?;
            let shared = Arc::clone(&device);
            let (back, surface_back) = channel();
            self.presenter = Some(std::thread::spawn(move || present(&shared, surface, back)));
            self.surface_back = Some(surface_back);
            self.window = Some(window);
            self.scheduler = Some(scheduler);
            Ok(None)
        }
    }

    impl ApplicationHandler for OnMain {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.presenter.is_some() || self.ran.is_some() {
                return;
            }
            let opened = self.open(event_loop);
            if opened != Ok(None) {
                self.ran = Some(opened);
                event_loop.exit();
            }
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            if self.ran.is_some() {
                return;
            }
            if let Some(presenter) = self.presenter.take_if(|presenter| presenter.is_finished()) {
                let ended = presenter
                    .join()
                    .unwrap_or_else(|_| Err("it panicked".to_owned()));
                // The surface ends here, on the main thread, before its window, a panic too.
                drop(
                    self.surface_back
                        .take()
                        .and_then(|back| back.try_recv().ok()),
                );
                self.ran = Some(match ended {
                    Ok(presented) if presented > 0 => {
                        eprintln!("{presented} images presented");
                        Ok(None)
                    }
                    Ok(_) => Err("no image was presented".to_owned()),
                    Err(error) => Err(error),
                });
                // The window goes on the main thread, after its surface went with its thread.
                self.window = None;
                event_loop.exit();
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + BETWEEN));
            }
        }
    }

    impl WindowTest for OnMain {
        fn ran(&mut self) -> Option<Ran> {
            drop(self.scheduler.take());
            self.ran.take()
        }
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_window_test(
            true,
            WithoutLoop::Skips,
            &mut OnMain {
                window: None,
                presenter: None,
                surface_back: None,
                scheduler: None,
                ran: None,
            },
        )
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
