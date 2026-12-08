//! The shape `surface` (README.md of the bench, « Ce que le banc mesure »): a surface of the layer
//! on a window of the screen, its display link waking a thread of presentation, as the engine's
//! own test of the surface on the card makes it (`crates/t3dd_gpu_metal/tests/surface_on_main.rs`):
//! the display link and the view of a window want the main thread, which the program's `main`
//! keeps to the end. The realization of Metal makes no surface off screen (a layer lives in a
//! view), so the turn is that of a window, through the layer alone (`GpuSurface`), so that the
//! same source builds against the crates of both commits (docs/design/gpu.md amendment 44,
//! point (5)).
//!
//! A turn reads the display link until its next update (`GpuSurface::link_update`: under Metal the
//! realization takes there the times of presentation the boundary gives, line 2 (c), and marks the
//! turn read), each call timed, an instant before and one after, the thread asleep between two
//! calls (`park_timeout`) never timed; then, not timed, the present of the turn before is waited
//! for and a service point played, which gives its background reserve back, as the module's service
//! point does once the card reached it; then it times, between two instants, the acquisition of
//! the image of the update (`GpuSurface::acquire`, which takes the times again) and its present
//! (`GpuSurface::present`, the copy of an output into the image, a small submission of its own,
//! where the realization finds the output by its tables, line 1 (e), and the identity of the
//! drawable read once, line 10 (b)). The time of a turn sums those readings: the calls of
//! `link_update` and the interval of the acquisition and the present. A lot is T turns; its value
//! is their time, summed, divided by T: ns per turn; one value sums at most one reading more than
//! the most calls of `link_update` a turn made.
//!
//! Without a screen, without an adapter at the floor, or without an update of the display link
//! within its limit (the screen asleep or locked, the window hidden), the launch stops with the
//! reason: the path is not measured on this machine now.

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::collections::BTreeMap;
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
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

use crate::device::{self, Maker};
use crate::setup::{Setup, Shape};

/// The title of the window, and the name of the surface.
const NAME: &str = "bench.gpu_copies.surface";
/// Fixed (format): the format of the surface and of its output, which every API announces.
const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
/// Fixed (structure): the bound given to an acquisition, none: the image is that of the update
/// the turn found, held by the link, and under Metal the layer bounds its own wait anyway
/// (`GpuSurface::acquire`); the turn never waits there.
const NO_WAIT: NanoDuration = NanoDuration(0);
/// Fixed (structure): the reading of the clock of a turn around its acquisition and its present,
/// added to those of its calls of `link_update`.
const PRESENT_READING: u64 = 1;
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

/// What the thread of presentation gives: its lots, and what the surface says at the end.
struct Played {
    lots: Lots,
    table: Value,
}

/// The lots of the surface as the thread plays them: the values of the lots kept, the most
/// readings of the clock a turn summed, the lot refused when one was.
#[derive(Default)]
struct Lots {
    values: Vec<f64>,
    most_readings: u64,
    refused: Option<Value>,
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
    /// How many turns made each count of calls of `link_update`, every turn of the launch.
    calls_per_turn: BTreeMap<u64, u64>,
}

/// Runs its action when dropped, a panic's unwinding included: the end of the thread of
/// presentation always wakes the loop of the main thread, which then joins it.
struct WakeMain<F: FnMut()>(F);

impl<F: FnMut()> Drop for WakeMain<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Presenter {
    /// Reads the link of `surface` until its next update, parked between two calls, at most the
    /// limit of the settings: whether one came, the time of the calls of `link_update` summed (each
    /// between two instants; the sleep never timed), and how many calls were made.
    fn next_update(&self, surface: &mut GpuSurface) -> (bool, u64, u64) {
        let until = Instant::now() + Duration::from_millis(self.setup.update_limit_ms);
        let (mut ns, mut calls) = (0_u64, 0_u64);
        loop {
            let start = Instant::now();
            let update = surface.link_update();
            let end = Instant::now();
            ns = ns.saturating_add(timed_gpu::nanos(end.duration_since(start)));
            calls = calls.saturating_add(1);
            if update.is_some() {
                return (true, ns, calls);
            }
            let left = until.saturating_duration_since(end);
            if left.is_zero() || self.stop.load(Ordering::Acquire) {
                return (false, ns, calls);
            }
            std::thread::park_timeout(left);
        }
    }

    /// One turn: the link read until its update, each call timed; the present before reached and
    /// a service point played, not timed; then the acquisition and the present timed. Its time and
    /// the readings of the clock it sums. The inner error refuses the lot (no image at an update);
    /// the outer one stops the launch.
    fn turn(&mut self, surface: &mut GpuSurface) -> Result<Result<(u64, u64), String>, String> {
        let (updated, link_ns, calls) = self.next_update(surface);
        *self.calls_per_turn.entry(calls).or_insert(0) += 1;
        if !updated {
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
        if calls > self.setup.most_link_calls {
            // A turn woken more often than the bound (a spurious wake): its lot is refused, so
            // that it never widens the step of every value of the path.
            return Ok(Err(format!(
                "{calls} calls of link_update in turn {}, past the {} a turn may make",
                self.frame + 1,
                self.setup.most_link_calls
            )));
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
            .acquire(&self.device, NO_WAIT)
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
        let took = timed_gpu::nanos(start.elapsed());
        self.last = Some(ticket.point);
        Ok(Ok((
            link_ns.saturating_add(took),
            calls.saturating_add(PRESENT_READING),
        )))
    }

    /// The first turn, the warm-up, then the lots kept.
    fn lots(&mut self, surface: &mut GpuSurface) -> Result<Lots, String> {
        let (warmup_lots, turns) = (self.setup.warmup_lots, self.setup.turns);
        let all = warmup_lots.saturating_add(self.setup.lots);
        let mut out = Lots::default();
        if let Err(why) = self.turn(surface)? {
            out.refused = Some(json!({ "lot": null, "turn": 0, "why": why }));
            return Ok(out);
        }
        for lot in 0..all {
            let (mut sum, mut readings) = (0_u64, 0_u64);
            for turn in 0..turns {
                match self.turn(surface)? {
                    Ok((ns, read)) => {
                        sum = sum.saturating_add(ns);
                        readings = readings.max(read);
                    }
                    Err(why) => {
                        out.refused = Some(json!({ "lot": lot, "turn": turn, "why": why }));
                        return Ok(out);
                    }
                }
            }
            if lot >= warmup_lots {
                out.values.push(sum as f64 / turns as f64);
                out.most_readings = out.most_readings.max(readings);
            }
        }
        Ok(out)
    }

    /// The body of the thread: the lots, then the last present waited for, and what the surface
    /// says.
    fn run(mut self, mut surface: GpuSurface) -> Result<Played, String> {
        let played = self.lots(&mut surface);
        let waited = self.last.map_or(Ok(()), |point| {
            self.device
                .wait_until(point, device::millis(self.setup.wait_limit_ms))
                .map_err(|e| format!("the value of the last present: {e}"))
        });
        // The failure that stopped the lots first; then that of the wait.
        let lots = played?;
        waited?;
        let table = json!({
            "turns_per_lot": self.setup.turns,
            "extent": surface.extent(),
            "path": format!("{:?}", surface.path()),
            "presented_times_held": surface.presented_times().len(),
            "counters": format!("{:?}", surface.counters()),
            "rate_hz_asked": self.setup.rate_hz,
            "link_latency": self.setup.link_latency,
            "most_link_calls": self.setup.most_link_calls,
            "turns_by_calls_of_link_update": self
                .calls_per_turn
                .iter()
                .map(|(calls, turns)| (calls.to_string(), json!(turns)))
                .collect::<serde_json::Map<String, Value>>(),
            "adapter": format!("{:?}", self.device.identity()),
        });
        Ok(Played { lots, table })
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
    /// What wakes the loop of the main thread when the thread of presentation ends.
    proxy: EventLoopProxy<Ended>,
    ran: Option<Result<Played, String>>,
}

/// The event the thread of presentation sends the loop of the main thread at its end.
#[derive(Debug)]
struct Ended;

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
            calls_per_turn: BTreeMap::new(),
        };
        let proxy = self.proxy.clone();
        let thread = std::thread::Builder::new()
            .name("presentation".into())
            .spawn(move || {
                // The loop asleep on `ControlFlow::Wait` is woken to join this thread when it
                // ends, by a return or a panic; a loop already closed needs no wake.
                let _wake = WakeMain(move || {
                    let _ = proxy.send_event(Ended);
                });
                lent.recv()
                    .map_err(|_| "the surface never came".to_owned())
                    .and_then(|surface| presenter.run(surface))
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

impl ApplicationHandler<Ended> for OnMain {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.presenter.is_some() || self.ran.is_some() {
            return;
        }
        event_loop.set_control_flow(ControlFlow::Wait);
        if let Err(e) = self.open(event_loop) {
            self.end(event_loop, Err(e));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Ended) {
        if self.ran.is_none() {
            self.end(event_loop, Ok(()));
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let WindowEvent::Occluded(hidden) = event {
            self.visible.store(!hidden, Ordering::Release);
        }
    }
}

/// Plays the shape `surface` with `setup` on the main thread: its path, as the command reads it.
pub fn play(setup: &Setup) -> Result<Value, String> {
    let event_loop = EventLoop::<Ended>::with_user_event()
        .build()
        .map_err(|e| format!("an event loop: {e}"))?;
    let mut on_main = OnMain {
        proxy: event_loop.create_proxy(),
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
    let Played { lots, table } = on_main
        .ran
        .ok_or("the event loop ended before the turns")??;
    let readings = if lots.values.is_empty() {
        Value::Null
    } else {
        json!(lots.most_readings)
    };
    Ok(json!({
        "path": Shape::Surface.path(),
        "units_per_lot": setup.turns,
        "values": lots.values,
        "readings_per_unit": readings,
        "commands_per_unit": Value::Null,
        "refused": lots.refused,
        "table": table,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guard runs its action when the thread that holds it panics: the loop of the main
    /// thread is woken, then joins the thread and says its panic.
    #[test]
    fn a_thread_that_panics_still_wakes_the_main_loop() {
        let (woken, wakes) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let _wake = WakeMain(move || {
                let _ = woken.send(());
            });
            panic!("a fault of the thread of presentation");
        });
        assert!(thread.join().is_err());
        assert!(wakes.try_recv().is_ok());
    }
}
