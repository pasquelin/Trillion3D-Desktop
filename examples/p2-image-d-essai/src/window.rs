//! The test pattern shown in a window, under Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/012-gpu-suite-la-surface-ne-peut-pas-survivr.md` §3.20; `metal-L1`, the
//! first window on the path `copy`).
//!
//! The main thread runs the loop of the window; the conductor of the engine runs on a thread of
//! its own, and the module of the example draws the test pattern at the size of the window and
//! lends it. The main thread makes the surface and its display link, then lends the surface to a
//! thread of presentation of its own.
//! That thread follows the link: woken by each update, it takes the image of the update (never
//! waiting: with a link, an acquisition never calls the wait of the layer), presents the test
//! pattern into it by a copy, and parks until the next update. A window made small, covered or
//! moved holds no image hostage: the link stops, the thread parks, nothing waits. At the end the
//! surface comes back to the main thread, which ends it, then gives the test pattern back to the
//! module, which stops the engine.
//!
//! The times of the images are said at the end: how many were presented, the gaps between two
//! presentations, and the longest wait of an acquisition, while the window is shown, small, and
//! shown again.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_gpu::{
    DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FinalStep, FrameRateRange, GpuDevice,
    GpuSurface, MainThreadToken, OutputLastWrite, SurfaceDesc, SurfaceTarget, SurfaceWindow,
    TextureFormat, TextureId,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId};

use crate::{
    Extent, MODULES, Options, Outcome, Then, Told, WindowRun, ask_stop, closed_within,
    hear_until_over, run_engine,
};

/// Fixed (standard): the format of the images of the layer, the one of a standard range a layer
/// of Metal takes, and so of the test pattern copied into them.
const LAYER_FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

/// Fixed (standard): the images in flight the display link keeps, the deepest a link of Metal
/// admits, read from the boundary, so that a late image is never shown late by more than one
/// period.
const LINK_LATENCY_FRAMES: u8 = {
    let [.., deepest] = t3dd_metal_bridge::APPLE_LINK_LATENCY_FRAMES;
    deepest
};

/// Fixed (structure): the waits of the module before it lends the test pattern beside those of
/// its leases (one per attempt, `--lease-attempts`), each within the wait of the options: the
/// opening of the device, then the card reaching the drawing.
const WAITS_BESIDE_LEASES: u32 = 2;

/// Fixed (format): the millihertz of a hertz.
const MILLIHERTZ: f32 = 1_000.0;

/// Fixed (structure): the phases of a run, in their order.
const PHASES: [&str; 3] = ["shown", "made small", "shown again"];
/// Fixed (structure): the place of the phase of the window shown in [`PHASES`], the first.
const SHOWN: usize = 0;
/// Fixed (structure): the place of the phase of the window made small in [`PHASES`].
const MADE_SMALL: usize = 1;
/// Fixed (structure): the place of the phase of the window shown again in [`PHASES`], the last.
const SHOWN_AGAIN: usize = 2;

/// The window a surface owns, for as long as the surface lives.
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

/// What the thread of presentation measured, by phase.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PhaseTimes {
    /// The images presented.
    pub(crate) presented: u64,
    /// The longest gap between two presentations, in microseconds.
    pub(crate) longest_gap_us: u64,
    /// The sum of the gaps, in microseconds, for their mean.
    pub(crate) gaps_us: u64,
    /// The gaps summed.
    pub(crate) gaps: u64,
    /// The longest wait of an acquisition, in microseconds.
    pub(crate) longest_acquire_us: u64,
    /// The presentations refused, the image held.
    pub(crate) refused: u64,
}

/// What a window run says at its end.
#[derive(Debug)]
pub(crate) struct WindowReport {
    /// The size of the images, in pixels.
    pub(crate) extent: Extent,
    /// The rate the link was asked last, in hertz: the one of the screen of the window.
    pub(crate) rate_hz: f32,
    /// The times of each phase.
    pub(crate) phases: [PhaseTimes; PHASES.len()],
    /// The acquisitions of the layer that waited past its bound.
    pub(crate) expired_acquisitions: u64,
    /// The times of presentation the surface gave.
    pub(crate) presented_times: usize,
    /// The first refusal of a presentation, if any.
    pub(crate) first_refusal: Option<String>,
    /// Whether the device was closed once the host stopped.
    pub(crate) closed_after_stop: bool,
}

impl WindowReport {
    /// The report, one line per phase.
    pub(crate) fn lines(&self) -> String {
        let mut text = format!(
            "window of {}x{} pixels, display link at {} Hz, {} times of presentation, {} \
             acquisitions past the bound of the layer; the device closed after the stop: {}",
            self.extent[0],
            self.extent[1],
            self.rate_hz,
            self.presented_times,
            self.expired_acquisitions,
            self.closed_after_stop
        );
        for (name, phase) in PHASES.iter().zip(&self.phases) {
            let mean = phase.gaps_us.checked_div(phase.gaps).unwrap_or(0);
            text.push_str(&format!(
                "\n  {name}: {} images, gap between two {mean} us on average, {} us at most; \
                 longest acquisition {} us; {} refused",
                phase.presented, phase.longest_gap_us, phase.longest_acquire_us, phase.refused
            ));
        }
        if let Some(refusal) = &self.first_refusal {
            text.push_str(&format!("\n  first refusal: {refusal}"));
        }
        text
    }
}

/// What the thread of presentation gives back at its end: the surface, to end on the main thread.
type Returned = (GpuSurface, [PhaseTimes; PHASES.len()], Option<String>);

/// What the end of the presentation says: the acquisitions past the bound of the layer, the
/// times of presentation, the times of each phase and the first refusal.
type Presented = (u64, usize, [PhaseTimes; PHASES.len()], Option<String>);

/// What the main thread shares with the thread of presentation.
struct Shared {
    /// Raised to end the thread.
    stop: AtomicBool,
    /// The phase the window is in, written by the main thread.
    phase: AtomicUsize,
}

/// The engine on a thread of its own: its thread, which says whether the engine stopped well;
/// what tells its module the window is done; what the module says.
struct EngineAway {
    thread: JoinHandle<Result<(), String>>,
    done: Sender<()>,
    told: Receiver<Told>,
}

/// The window, the engine and the thread of presentation, on the loop of the window.
struct Shown<'o> {
    options: &'o Options,
    /// The arguments the engine is launched with.
    launch: Vec<String>,
    run: WindowRun,
    engine: Option<EngineAway>,
    /// The device of the module `gpu`, as the module of the example lent it.
    device: std::sync::Weak<GpuDevice>,
    window: Option<Arc<Window>>,
    /// The control of the display link, set on the main thread, and the proof of it.
    link: Option<(DisplayLinkControl, MainThreadToken)>,
    /// The screen the window was on when the rate of the link was set.
    screen: Option<MonitorHandle>,
    presenter: Option<JoinHandle<()>>,
    back: Option<Receiver<Returned>>,
    shared: Arc<Shared>,
    began: Option<Instant>,
    extent: Extent,
    rate_hz: f32,
    report: Option<Outcome<WindowReport>>,
}

/// Shows the test pattern in a window as `options` and `run` say, the engine launched with the
/// arguments `launch` first, then ends: the times of its images.
pub(crate) fn show(
    options: &Options,
    run: WindowRun,
    launch: Vec<String>,
) -> Outcome<WindowReport> {
    let event_loop = EventLoop::new()?;
    let mut shown = Shown {
        options,
        launch,
        run,
        engine: None,
        device: std::sync::Weak::new(),
        window: None,
        link: None,
        screen: None,
        presenter: None,
        back: None,
        shared: Arc::new(Shared {
            stop: AtomicBool::new(false),
            phase: AtomicUsize::new(SHOWN),
        }),
        began: None,
        extent: options.size,
        rate_hz: run.fallback_rate_hz as f32,
        report: None,
    };
    let ran = event_loop.run_app(&mut shown);
    // The loop ended without the close of the window (the program quit, or the loop refused):
    // the presentation, the surface and the engine end all the same.
    if shown.engine.is_some() {
        let closed = shown.close();
        shown.report.get_or_insert(closed);
    }
    ran?;
    shown
        .report
        .unwrap_or_else(|| Err("the window ended before it was shown".into()))
}

impl Shown<'_> {
    /// Starts the engine on a thread of its own, its module asked the test pattern of `extent`
    /// to lend: the test pattern lent, and the device it is on.
    fn start_engine(&mut self, extent: Extent) -> Outcome<(Arc<GpuDevice>, TextureId)> {
        let (told, hear) = channel();
        let (done, back) = channel();
        let order = self.options.order(
            extent,
            LAYER_FORMAT,
            Then::Lend(back, Some(done.clone())),
            told,
        );
        let arguments = self.options.engine_arguments(self.launch.clone());
        let thread = std::thread::Builder::new()
            .name("p2-engine".into())
            .spawn(move || run_engine(arguments, MODULES, order))?;
        let engine = self.engine.insert(EngineAway {
            thread,
            done,
            told: hear,
        });
        // The engine starts, then its module waits for the device, for each lease and for the
        // card: within the wait of each.
        let waits = self
            .options
            .lease_attempts
            .saturating_add(WAITS_BESIDE_LEASES);
        let deadline = Instant::now() + self.options.wait().saturating_mul(waits);
        // The registry of the engine, which the module gives once prepared: no test pattern lent
        // within the waits, the stop is asked through it before the thread of the engine is
        // waited for, so that the loop of the window is not held until the module gives up.
        let mut commands = None;
        let mut heard = loop {
            match engine
                .told
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(Told::Commands(registry)) => commands = Some(registry),
                heard => break heard,
            }
        };
        // Cut, every sender is gone: the module ended, the engine with it, nothing to ask.
        if matches!(heard, Err(RecvTimeoutError::Timeout)) {
            // The registry not given yet, it is waited for one wait more; a word of the module
            // coming meanwhile is heard as if in time.
            let late = Instant::now() + self.options.wait();
            while commands.is_none() {
                match engine
                    .told
                    .recv_timeout(late.saturating_duration_since(Instant::now()))
                {
                    Ok(Told::Commands(registry)) => commands = Some(registry),
                    Ok(word) => {
                        heard = Ok(word);
                        break;
                    }
                    Err(_) => break,
                }
            }
            if heard.is_err()
                && let Some(registry) = &commands
            {
                ask_stop(registry);
            }
        }
        drop(commands);
        match heard {
            Ok(Told::Drawn(device, image)) => {
                let held = device
                    .upgrade()
                    .ok_or("the device closed before the test pattern was shown")?;
                self.device = device;
                Ok((held, image))
            }
            Ok(Told::Failed(why)) => Err(why.into()),
            // The engine ended, or is ended now: what it said, when it said why.
            Ok(Told::Exported(..) | Told::Over(_) | Told::Commands(_)) | Err(_) => {
                match self.end_engine() {
                    Err(why) => Err(why),
                    Ok(_) => Err("the module of the example lent no test pattern".into()),
                }
            }
        }
    }

    /// Opens the window, the engine and the test pattern at its size, the surface and its link,
    /// and the thread of presentation, which takes the surface.
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Outcome {
        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title("p2-image-d-essai")
                    .with_inner_size(PhysicalSize::new(
                        self.options.size[0],
                        self.options.size[1],
                    ))
                    .with_resizable(false),
            )?,
        );
        let size = window.inner_size();
        self.extent = [size.width, size.height];
        self.screen = window.current_monitor();
        self.rate_hz = rate_of(self.screen.as_ref(), self.run.fallback_rate_hz);
        let (device, output) = self.start_engine(self.extent)?;
        let mut surface = device.create_surface(
            SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
            &SurfaceDesc::copied(
                t3dd_collections::intern("p2-image-d-essai")?,
                self.extent,
                LAYER_FORMAT,
            ),
        )?;
        let (give_back, back) = channel();
        let (lend, lent) = channel::<GpuSurface>();
        let shared = Arc::clone(&self.shared);
        let weak = Arc::downgrade(&device);
        let presenter = std::thread::Builder::new()
            .name("p2-presentation".into())
            .spawn(move || present_by_the_link(&lent, &give_back, &weak, output, &shared))?;
        let main = MainThreadToken::new(&device).ok_or("the window is made on the main thread")?;
        // The link lives with the surface; its rate follows the screen of the window.
        let link = surface.display_link(
            &DisplayLinkDesc {
                latency_frames: LINK_LATENCY_FRAMES,
                rate: FrameRateRange::exactly(self.rate_hz),
            },
            DisplayLinkSink {
                wake: presenter.thread().clone(),
            },
            main,
        )?;
        drop(device);
        lend.send(surface)
            .map_err(|_| "the thread of presentation ended before its surface")?;
        self.presenter = Some(presenter);
        self.back = Some(back);
        self.window = Some(window);
        self.link = Some((link, main));
        self.began = Some(Instant::now());
        Ok(())
    }

    /// The window moved to another screen: the link is set to its rate, preferred, on the main
    /// thread. Nothing when the screen is the same, or the link already ended.
    fn follow_the_screen(&mut self) -> Outcome {
        let (Some(window), Some((link, main))) = (&self.window, &self.link) else {
            return Ok(());
        };
        let screen = window.current_monitor();
        if screen == self.screen {
            return Ok(());
        }
        let rate_hz = rate_of(screen.as_ref(), self.run.fallback_rate_hz);
        link.set_rate_range(FrameRateRange::exactly(rate_hz), *main)?;
        self.screen = screen;
        self.rate_hz = rate_hz;
        Ok(())
    }

    /// Ends the thread of presentation and the surface on the main thread, then gives the test
    /// pattern back to the module, which stops the engine; once its thread ended, the report.
    fn close(&mut self) -> Outcome<WindowReport> {
        let presented = self.end_presentation();
        let ended = self.end_engine();
        self.window = None;
        let (counters, presented_times, phases, first_refusal) = presented?;
        let closed_after_stop = ended?;
        Ok(WindowReport {
            extent: self.extent,
            rate_hz: self.rate_hz,
            phases,
            expired_acquisitions: counters,
            presented_times,
            first_refusal,
            closed_after_stop,
        })
    }

    /// Ends the thread of presentation, then its surface, on the main thread: the acquisitions
    /// past the bound of the layer, the times of presentation, the times of each phase and the
    /// first refusal.
    fn end_presentation(&mut self) -> Outcome<Presented> {
        self.shared.stop.store(true, Ordering::Release);
        let presenter = self.presenter.take().ok_or("no thread of presentation")?;
        presenter.thread().unpark();
        let joined = presenter.join();
        let (surface, phases, first_refusal) = self
            .back
            .take()
            .ok_or("no way back")?
            .recv()
            .map_err(|_| "the thread of presentation gave no surface back")?;
        joined.map_err(|_| "the thread of presentation stopped on a panic")?;
        let expired = surface.counters().expired_acquisitions;
        let presented_times = surface.presented_times().len();
        // On the main thread: its layer leaves the view, its link ends.
        self.link = None;
        drop(surface);
        Ok((expired, presented_times, phases, first_refusal))
    }

    /// Tells the module the test pattern is no longer shown, which gives it back and stops the
    /// engine, then waits for the thread of the engine: whether the device was closed once the
    /// engine stopped.
    fn end_engine(&mut self) -> Outcome<bool> {
        let engine = self.engine.take().ok_or("no engine")?;
        // The module gone already, nobody hears: it stopped the engine itself.
        let _ = engine.done.send(());
        let stopped = engine
            .thread
            .join()
            .map_err(|_| "the thread of the engine stopped on a panic")?;
        let mut failure = None;
        let device = &mut self.device;
        hear_until_over(&engine.told, self.options.wait(), |word| match word {
            Told::Failed(why) => {
                failure.get_or_insert(why);
            }
            Told::Over(over) => *device = over,
            Told::Drawn(..) | Told::Exported(..) | Told::Commands(_) => {}
        });
        stopped?;
        if let Some(why) = failure {
            return Err(why.into());
        }
        Ok(closed_within(
            &self.device,
            self.options.wait(),
            self.options.look_pause(),
        ))
    }

    /// The next instant the window changes, in milliseconds since it was first shown, after
    /// `elapsed`: when it is made small, shown again, or the end.
    fn next_change(&self, elapsed: u64) -> u64 {
        let end = self.run.shown_ms;
        self.run
            .minimize_at_ms
            .into_iter()
            .flat_map(|at| [at, at.saturating_add(self.run.minimized_ms)])
            .filter(|&at| at > elapsed)
            .fold(end, u64::min)
    }

    /// The phase of the run at `elapsed` milliseconds.
    fn phase_at(&self, elapsed: u64) -> usize {
        match self.run.minimize_at_ms {
            Some(at) if elapsed >= at.saturating_add(self.run.minimized_ms) => SHOWN_AGAIN,
            Some(at) if elapsed >= at => MADE_SMALL,
            _ => SHOWN,
        }
    }
}

impl ApplicationHandler for Shown<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.began.is_some() || self.report.is_some() {
            return;
        }
        if let Err(error) = self.open(event_loop) {
            // An engine started already is stopped, and waited for; the first error is said.
            if self.engine.is_some() {
                let _ended = self.end_engine();
            }
            self.report = Some(Err(error));
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.began.is_none() || self.report.is_some() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.report = Some(self.close());
                event_loop.exit();
            }
            // A move or a change of scale may put the window on another screen.
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if let Err(error) = self.follow_the_screen() {
                    // The thread of presentation, the surface and the engine end all the same;
                    // the first error is the one said.
                    let _closed = self.close();
                    self.report = Some(Err(error));
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(began) = self.began else {
            return;
        };
        if self.report.is_some() {
            return;
        }
        let elapsed = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
        if elapsed >= self.run.shown_ms {
            self.report = Some(self.close());
            event_loop.exit();
            return;
        }
        let phase = self.phase_at(elapsed);
        let before = self.shared.phase.swap(phase, Ordering::AcqRel);
        if phase != before
            && let Some(window) = &self.window
        {
            window.set_minimized(phase == MADE_SMALL);
        }
        // The loop of the window wakes for the next change of phase or the end; the link wakes
        // the thread of presentation, never this one, and the conductor serves the modules.
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            began + Duration::from_millis(self.next_change(elapsed)),
        ));
    }
}

/// The thread of presentation: takes the surface lent, then, until it is told to stop, at each
/// update of the link takes its image and presents the test pattern `output` into it, the device
/// held for that step alone; gives the surface back with what it measured.
fn present_by_the_link(
    lent: &Receiver<GpuSurface>,
    give_back: &Sender<Returned>,
    device: &std::sync::Weak<GpuDevice>,
    output: TextureId,
    shared: &Shared,
) {
    let Ok(mut surface) = lent.recv() else {
        return;
    };
    let mut phases = [PhaseTimes::default(); PHASES.len()];
    let mut first_refusal = None;
    let mut last = None::<Instant>;
    let mut frame = 0_u64;
    let mut seen_phase = None;
    while !shared.stop.load(Ordering::Acquire) {
        if surface.link_update().is_some() {
            let Some(device) = device.upgrade() else {
                break;
            };
            let phase = shared.phase.load(Ordering::Acquire).min(PHASES.len() - 1);
            // A gap is measured within a phase only: the window made small shows none.
            if seen_phase.replace(phase) != Some(phase) {
                last = None;
            }
            let times = &mut phases[phase];
            let asked = Instant::now();
            let acquired = surface.acquire(&device, NanoDuration(0));
            let waited = micros(asked.elapsed());
            times.longest_acquire_us = times.longest_acquire_us.max(waited);
            if let Ok(Some(image)) = acquired {
                frame += 1;
                let presented = surface.present(
                    &device,
                    FrameIndex(frame),
                    output,
                    image,
                    FinalStep::Copy {
                        last_write: OutputLastWrite::COPY_WRITE,
                    },
                    None,
                );
                match presented {
                    Ok(_) => {
                        let now = Instant::now();
                        if let Some(before) = last.replace(now) {
                            let gap = micros(now - before);
                            times.longest_gap_us = times.longest_gap_us.max(gap);
                            times.gaps_us += gap;
                            times.gaps += 1;
                        }
                        times.presented += 1;
                    }
                    Err(error) => {
                        times.refused += 1;
                        first_refusal.get_or_insert_with(|| error.to_string());
                    }
                }
            }
        }
        // Woken by the next update of the link, or by the end; a wake without one costs a turn.
        std::thread::park();
    }
    let _ = give_back.send((surface, phases, first_refusal));
}

/// The rate of `screen`, in hertz; `fallback_hz` (`--fallback-rate-hz`) when it gives none.
fn rate_of(screen: Option<&MonitorHandle>, fallback_hz: u32) -> f32 {
    screen
        .and_then(MonitorHandle::refresh_rate_millihertz)
        .map_or(fallback_hz as f32, |millihertz| {
            millihertz as f32 / MILLIHERTZ
        })
}

/// A duration in whole microseconds.
fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
