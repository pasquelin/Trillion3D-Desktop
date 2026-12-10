//! The surface of Metal on the real view of winit, without the harness
//! (`docs/design/presentation.md` §3.6, « Où vit la couche, sous AppKit »; §12; `gpu.md` amendment
//! 10 line 213): winit makes its windows on the main thread only, so this binary's `main` runs the
//! loop and the test.
//!
//! `metal_child_view_hosts_the_layer_on_winit_view`: a window of winit, its background transparent,
//! whose content view winit backs by a layer it gives no content; the surface made on it on the
//! main thread (the frontier of Metal hosts its layer in a child view under the subviews of the
//! view received); moved to a thread of presentation, which reconfigures it `opaque = false` and
//! presents, by a copy, an image whose four corners are transparent, for a few seconds. The test
//! passes when the surface is made on the view of winit, reconfigured, and every image is
//! presented. **What it shows is looked at by hand** (`gpu.md` amendment 10 line 213): the four
//! corners of the window show what lies behind it; opaque corners stop the lot.
//!
//! It opens a window: it runs only when asked, by `T3DD_WINDOW_LOOP_TESTS=1`, on a machine with a
//! screen and an adapter of Metal at the floor; otherwise it says « skipped » and passes. Off the
//! systems of Apple, the binary does nothing.

#[cfg(target_os = "macos")]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::thread::JoinHandle;
    use std::time::Instant;

    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
    };
    use t3dd_base::{FrameIndex, NanoDuration};
    use t3dd_gpu::{
        AccessMask, AdapterChoice, BackendOptions, BackgroundSubmit, BufferTexels, DeviceOptions,
        FinalPath, FinalStep, GpuDevice, GpuError, GpuSurface, GpuSystem, Layout, MemoryKind,
        OutputLastWrite, PassHeader, QueueRole, StageMask, SurfaceColorSpace, SurfaceDesc,
        SurfaceTarget, SurfaceWindow, TextureCopy, TextureDesc, TextureFormat, TextureId,
        TextureRegion, TextureUsage,
    };
    use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig};
    use t3dd_topology::test_support::one_level_machine;
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    /// The name of the one test of the binary.
    const NAME: &str = "metal_child_view_hosts_the_layer_on_winit_view";
    /// The variable that asks the tests that open a window.
    const ASKED_BY: &str = "T3DD_WINDOW_LOOP_TESTS";
    /// The side of the window, in pixels.
    const SIDE: u32 = 320;
    /// The format of the images of the layer.
    const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
    /// The bytes of a texel.
    const TEXEL: u32 = 4;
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
    /// How long a wait of the card may take.
    const WAIT: NanoDuration = NanoDuration(2_000_000_000);
    /// The cores of the machine of the scheduler of the watcher.
    const CORES: u16 = 4;
    /// What the copy into the output leaves it in.
    const COPIED: OutputLastWrite = OutputLastWrite {
        layout: Layout::CopyDestination,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
    };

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
        Passed(u32),
        Skipped(&'static str),
    }

    /// The test on the main thread.
    struct OnMain {
        window: Option<Arc<Window>>,
        presenter: Option<JoinHandle<Presented>>,
        /// Where the thread of presentation gives its surface back.
        surface_back: Option<Receiver<GpuSurface>>,
        scheduler: Option<Scheduler>,
        ran: Option<Result<Outcome, String>>,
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

    /// The image whose corners are transparent, of `side`, its rows tight.
    fn image(side: u32) -> Vec<u8> {
        let corner = side / CORNER_PART;
        let far = side - corner;
        let mut bytes = Vec::with_capacity((side * side * TEXEL) as usize);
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
        let texture = device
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
            .map_err(|error| format!("the output: {error:?}"))?;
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
        let mut written = Ok(());
        let range = pass
            .upload(bytes.len(), &mut |out| written = out.write(0, &bytes))
            .map_err(|error| format!("an upload: {error:?}"))?;
        written.map_err(|error| format!("the image written: {error:?}"))?;
        pass.copy_texture(&TextureCopy::BufferToTexture {
            from: BufferTexels {
                range,
                row_bytes: side * TEXEL,
            },
            to: TextureRegion::corner(texture),
            extent: [side, side],
        });
        let tape = pass.finish().map_err(|error| format!("{error:?}"))?;
        let point = match device
            .submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased))
            .map_err(|error| format!("a submission: {error:?}"))?
        {
            BackgroundSubmit::Submitted(point) => point,
            BackgroundSubmit::Queued(_) => return Err("a submission queued".to_owned()),
        };
        device
            .wait_until(point, WAIT)
            .map_err(|error| format!("the copy: {error:?}"))?;
        Ok(texture)
    }

    /// What the thread of presentation gives back: the images presented. Its surface goes back
    /// apart (`GiveBack`), and ends on the main thread (`docs/design/presentation.md` §3.7).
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
            name: t3dd_collections::intern("present.test").map_err(|error| format!("{error:?}"))?,
            extent,
            format: FORMAT,
            color_space: SurfaceColorSpace::Srgb,
            extended_range: false,
            opaque: false,
            wants: FinalPath::Copy,
            images: None,
            present_mode: None,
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
                .acquire(device, WAIT)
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
                    FinalStep::Copy { last_write: COPIED },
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
        /// presentation.
        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Option<Outcome>, String> {
            // The scheduler first, the device after: on any early return the device, whose
            // watcher runs on the scheduler, goes before it.
            let scheduler = Scheduler::start_with(
                &SchedulerConfig::for_tests(1, 1),
                &one_level_machine(CORES),
                Box::new(NativeThreads),
            )
            .map_err(|error| format!("a scheduler: {error}"))?;
            let Some(device) = device()? else {
                return Ok(Some(Outcome::Skipped("no adapter of Metal at the floor")));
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
                            .with_transparent(true)
                            .with_inner_size(PhysicalSize::new(SIDE, SIDE)),
                    )
                    .map_err(|error| format!("a window: {error}"))?,
            );
            let size = window.inner_size();
            let surface = device
                .create_surface(
                    SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
                    &SurfaceDesc {
                        name: t3dd_collections::intern("present.test")
                            .map_err(|error| format!("{error:?}"))?,
                        extent: [size.width, size.height],
                        format: FORMAT,
                        color_space: SurfaceColorSpace::Srgb,
                        extended_range: false,
                        opaque: true,
                        wants: FinalPath::Copy,
                        images: None,
                        present_mode: None,
                    },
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
            match self.open(event_loop) {
                Ok(None) => {}
                Ok(Some(outcome)) => {
                    self.ran = Some(Ok(outcome));
                    event_loop.exit();
                }
                Err(error) => {
                    self.ran = Some(Err(error));
                    event_loop.exit();
                }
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
                    Ok(presented) if presented > 0 => Ok(Outcome::Passed(presented)),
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
        let mut on_main = OnMain {
            window: None,
            presenter: None,
            surface_back: None,
            scheduler: None,
            ran: None,
        };
        if let Err(error) = event_loop.run_app(&mut on_main) {
            eprintln!("test {NAME} ... FAILED: the event loop: {error}");
            return 1;
        }
        drop(on_main.scheduler.take());
        match on_main.ran {
            Some(Ok(Outcome::Passed(presented))) => {
                println!("test {NAME} ... ok ({presented} images presented)");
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
