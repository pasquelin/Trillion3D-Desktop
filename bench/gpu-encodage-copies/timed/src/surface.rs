//! The shape `surface` (README.md of the bench, « Ce que le banc mesure »): a surface of the layer
//! on a window of the screen, its display link waking a thread of presentation, as the engine's
//! own test of the surface on the card makes it (`crates/t3dd_gpu_metal/tests/surface_on_main.rs`):
//! the display link and the view of a window want the main thread, which the program's `main`
//! keeps to the end. The realization of Metal makes no surface off screen (a layer lives in a
//! view), so the turn is that of a window, through the layer alone (`GpuSurface`), so that the
//! same source builds against the crates of both commits (docs/design/gpu.md amendment 44,
//! point (5)).
//!
//! A turn waits for the next update of the display link (not timed), then times, an instant before
//! and one after, the acquisition of the image of that update (`GpuSurface::acquire`, where the
//! realization takes the times of presentation the boundary gives, line 2 (c)) and its present
//! (`GpuSurface::present`, the copy of an output into the image, a small submission of its own,
//! where the realization finds the output by its tables, line 1 (e)). Before it, not timed, the
//! present of the turn before is waited for and a service point played, which gives its
//! background reserve back, as the module's service point does once the card reached it. A lot is R turns; its value is their time, summed, divided by R: ns per turn.
//!
//! Without a screen, without an adapter at the floor, or without an update of the display link
//! within its limit (the screen asleep or locked, the window hidden), the launch stops with the
//! reason: the path is not measured on this machine now.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use serde_json::{Value, json};
use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_collections::intern;
use t3dd_gpu::{
    AccessMask, DeviceOptions, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FinalPath,
    FinalStep, FrameRateRange, GpuDevice, GpuSurface, Layout, MainThreadToken, OutputLastWrite,
    StageMask, SubresourceRange, SurfaceColorSpace, SurfaceDesc, SurfaceTarget, SurfaceWindow,
    SyncCut, TextureFormat, TextureId, TimelinePoint,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::device::{self, Maker};
use crate::setup::{Setup, Shape};

/// The title of the window, and the name of the surface.
const NAME: &str = "bench.gpu_copies.surface";
/// Fixed (format): the format of the surface and of its output, which every API announces.
const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
/// Fixed (structure): one reading of the clock a turn, its acquisition and its present between
/// two instants.
const ONE_READING: u64 = 1;
/// Fixed (structure): the slice the main thread sleeps between two looks at the thread of
/// presentation; it times nothing.
const LOOK: Duration = Duration::from_millis(5);
/// Fixed (structure): the first level and layer, the only ones of the output.
const FIRST_LEVEL: SubresourceRange = SubresourceRange {
    first_mip: 0,
    mips: 1,
    first_layer: 0,
    layers: 1,
};
/// Fixed (format): the final step of the presents: on `copy`, from an output last written as the
/// destination of a copy, its layout changed so before the first turn, and given back so by each
/// present.
const COPIED: FinalStep<'static> = FinalStep::Copy {
    last_write: OutputLastWrite {
        layout: Layout::CopyDestination,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
    },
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

/// What the thread of presentation gives: the values of the lots kept, the lot refused when one
/// was, and what the surface says at the end.
struct Played {
    values: Vec<f64>,
    refused: Option<Value>,
    table: Value,
}

/// The work of the thread of presentation.
struct Presenter {
    device: Arc<GpuDevice>,
    output: TextureId,
    setup: Setup,
    stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    frame: u64,
    last: Option<TimelinePoint>,
}

impl Presenter {
    /// Waits for the next update of the link of `surface`, parked between two looks, at most
    /// the limit of the settings; whether one came.
    fn next_update(&self, surface: &mut GpuSurface) -> bool {
        let until = Instant::now() + Duration::from_millis(self.setup.update_limit_ms);
        loop {
            if surface.link_update().is_some() {
                return true;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || self.stop.load(Ordering::Acquire) {
                return false;
            }
            std::thread::park_timeout(left);
        }
    }

    /// One turn: the update waited for, the present before reached and a service point played,
    /// then the acquisition and the present timed. The inner error refuses the lot (no image at an
    /// update); the outer one stops the launch.
    fn turn(&mut self, surface: &mut GpuSurface) -> Result<Result<u64, String>, String> {
        if !self.next_update(surface) {
            return Err(if self.visible.load(Ordering::Acquire) {
                "no update of the display link while the window is visible: the path \
                 surface-turn is not measured"
                    .to_owned()
            } else {
                "no update of the display link: the window not known visible (hidden, the screen \
                 asleep or locked, or no occlusion received): the path surface-turn is not \
                 measured on this machine now"
                    .to_owned()
            });
        }
        // The present before reached by the card, then a service point: the background reserve
        // of that present given back, as the module's service point gives it once the card
        // reached it. Not timed.
        if let Some(point) = self.last.take() {
            self.device
                .wait_until(point, device::millis(self.setup.wait_limit_ms))
                .map_err(|e| format!("the value of a present: {e}"))?;
        }
        device::serve(&self.device)?;
        self.frame += 1;
        let start = Instant::now();
        let acquired = surface
            .acquire(&self.device, NanoDuration(0))
            .map_err(|e| format!("an acquisition: {e}"))?;
        let Some(image) = acquired else {
            return Ok(Err(format!(
                "no image at the update of turn {}",
                self.frame
            )));
        };
        let ticket = surface
            .present(
                &self.device,
                FrameIndex(self.frame),
                self.output,
                image,
                COPIED,
                None,
            )
            .map_err(|e| format!("a present: {e}"))?;
        let took = start.elapsed();
        self.last = Some(ticket.point);
        Ok(Ok(timed_gpu::nanos(took)))
    }

    /// The first turn, the warm-up, then the lots kept.
    fn lots(&mut self, surface: &mut GpuSurface) -> Result<(Vec<f64>, Option<Value>), String> {
        let (warmup_lots, turns) = (self.setup.warmup_lots, self.setup.turns);
        let all = warmup_lots.saturating_add(self.setup.lots);
        let mut values = Vec::new();
        if let Err(why) = self.turn(surface)? {
            return Ok((values, Some(json!({ "lot": null, "turn": 0, "why": why }))));
        }
        for lot in 0..all {
            let mut sum = 0_u64;
            for turn in 0..turns {
                match self.turn(surface)? {
                    Ok(ns) => sum = sum.saturating_add(ns),
                    Err(why) => {
                        return Ok((
                            values,
                            Some(json!({ "lot": lot, "turn": turn, "why": why })),
                        ));
                    }
                }
            }
            if lot >= warmup_lots {
                values.push(sum as f64 / turns as f64);
            }
        }
        Ok((values, None))
    }

    /// The body of the thread: the lots, then the last present waited for, and what the surface
    /// says.
    fn run(mut self, mut surface: GpuSurface) -> Result<Played, String> {
        let played = self.lots(&mut surface);
        if let Some(point) = self.last {
            self.device
                .wait_until(point, device::millis(self.setup.wait_limit_ms))
                .map_err(|e| format!("the value of the last present: {e}"))?;
        }
        let (values, refused) = played?;
        let table = json!({
            "turns_per_lot": self.setup.turns,
            "extent": surface.extent(),
            "path": format!("{:?}", surface.path()),
            "presented_times_held": surface.presented_times().len(),
            "counters": format!("{:?}", surface.counters()),
            "rate_hz_asked": self.setup.rate_hz,
            "link_latency": self.setup.link_latency,
            "adapter": format!("{:?}", self.device.identity()),
        });
        Ok(Played {
            values,
            refused,
            table,
        })
    }
}

/// The shape on the main thread: its window, the link and the thread of presentation.
struct OnMain {
    setup: Setup,
    device: Option<Arc<GpuDevice>>,
    window: Option<Arc<Window>>,
    link: Option<DisplayLinkControl>,
    presenter: Option<JoinHandle<Result<Played, String>>>,
    stop: Arc<AtomicBool>,
    /// Whether the window is known visible, as its last occlusion said; false until one comes.
    visible: Arc<AtomicBool>,
    ran: Option<Result<Played, String>>,
}

impl OnMain {
    /// Makes the window, the surface, its output, its link and the thread of presentation.
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if event_loop.available_monitors().next().is_none() {
            return Err("no screen: the path surface-turn is not measured on this machine".into());
        }
        let device = device::open(&DeviceOptions::default())?;
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(NAME)
                        .with_inner_size(PhysicalSize::new(self.setup.side, self.setup.side))
                        .with_resizable(false),
                )
                .map_err(|e| format!("a window: {e}"))?,
        );
        let size = window.inner_size();
        let name = intern(NAME).map_err(|e| format!("a name: {e:?}"))?;
        let mut surface = device
            .create_surface(
                SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
                &SurfaceDesc {
                    name,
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
            .map_err(|e| format!("a surface: {e}"))?;
        let output = Maker::new(&device)?.texture(surface.extent(), FORMAT)?;
        device::serve(&device)?;
        let limit = device::millis(self.setup.wait_limit_ms);
        device::run_outside(&device, limit, |pass| {
            pass.cuts(&[SyncCut::Layout {
                texture: output,
                range: FIRST_LEVEL,
                from: Layout::Undefined,
                to: Layout::CopyDestination,
            }]);
            Ok(())
        })?;
        let main = MainThreadToken::new(&device).ok_or("the main thread")?;
        let (lend, lent) = std::sync::mpsc::channel::<GpuSurface>();
        let presenter = Presenter {
            device: Arc::clone(&device),
            output,
            setup: self.setup.clone(),
            stop: Arc::clone(&self.stop),
            visible: Arc::clone(&self.visible),
            frame: 0,
            last: None,
        };
        let thread = std::thread::Builder::new()
            .name("presentation".into())
            .spawn(move || {
                let surface = lent
                    .recv()
                    .map_err(|_| "the surface never came".to_owned())?;
                presenter.run(surface)
            })
            .map_err(|e| format!("the thread of presentation: {e}"))?;
        let rate = self.setup.rate_hz as f32;
        let link = surface
            .display_link(
                &DisplayLinkDesc {
                    latency_frames: self.setup.link_latency,
                    rate: FrameRateRange {
                        minimum_hz: rate,
                        maximum_hz: rate,
                        preferred_hz: Some(rate),
                    },
                },
                DisplayLinkSink {
                    wake: thread.thread().clone(),
                },
                main,
            )
            .map_err(|e| format!("a display link: {e}"))?;
        lend.send(surface)
            .map_err(|_| "the thread of presentation ended early".to_owned())?;
        self.device = Some(device);
        self.window = Some(window);
        self.link = Some(link);
        self.presenter = Some(thread);
        Ok(())
    }

    /// Ends the shape with `ran`: the thread of presentation stopped and joined first.
    fn end(&mut self, event_loop: &ActiveEventLoop, ran: Result<(), String>) {
        self.stop.store(true, Ordering::Release);
        let joined = match self.presenter.take() {
            Some(presenter) => {
                presenter.thread().unpark();
                presenter
                    .join()
                    .unwrap_or_else(|_| Err("the thread of presentation panicked".to_owned()))
            }
            None => Err("no thread of presentation".to_owned()),
        };
        self.link = None;
        self.window = None;
        self.device = None;
        self.ran = Some(ran.and(joined));
        event_loop.exit();
    }
}

impl ApplicationHandler for OnMain {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.presenter.is_some() || self.ran.is_some() {
            return;
        }
        if let Err(e) = self.open(event_loop) {
            self.end(event_loop, Err(e));
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let WindowEvent::Occluded(hidden) = event {
            self.visible.store(!hidden, Ordering::Release);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.ran.is_some() {
            return;
        }
        if self.presenter.as_ref().is_some_and(JoinHandle::is_finished) {
            self.end(event_loop, Ok(()));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + LOOK));
        }
    }
}

/// Plays the shape `surface` with `setup` on the main thread: its path, as the command reads it.
pub fn play(setup: &Setup) -> Result<Value, String> {
    let event_loop = EventLoop::new().map_err(|e| format!("an event loop: {e}"))?;
    let mut on_main = OnMain {
        setup: setup.clone(),
        device: None,
        window: None,
        link: None,
        presenter: None,
        stop: Arc::new(AtomicBool::new(false)),
        visible: Arc::new(AtomicBool::new(false)),
        ran: None,
    };
    event_loop
        .run_app(&mut on_main)
        .map_err(|e| format!("the event loop: {e}"))?;
    let played = on_main
        .ran
        .ok_or("the event loop ended before the turns")??;
    let readings = if played.values.is_empty() {
        Value::Null
    } else {
        json!(ONE_READING)
    };
    Ok(json!({
        "path": Shape::Surface.path(),
        "units_per_lot": setup.turns,
        "values": played.values,
        "readings_per_unit": readings,
        "commands_per_unit": Value::Null,
        "refused": played.refused,
        "table": played.table,
    }))
}
