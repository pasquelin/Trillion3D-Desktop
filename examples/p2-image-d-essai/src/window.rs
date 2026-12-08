//! The test pattern shown in a window, under Metal (`docs/design/gpu.md` §3.20; `metal-L1`, the
//! first window on the path `copy`).
//!
//! The main thread runs the loop of the window and serves the host of the modules; it makes the
//! surface and its display link, then lends the surface to a thread of presentation of its own.
//! That thread follows the link: woken by each update, it takes the image of the update (never
//! waiting: with a link, an acquisition never calls the wait of the layer), presents the test
//! pattern into it by a copy, and parks until the next update. A window made small, covered or
//! moved holds no image hostage: the link stops, the thread parks, nothing waits. At the end the
//! surface comes back to the main thread, which ends it, then the device.
//!
//! The times of the images are said at the end: how many were presented, the gaps between two
//! presentations, and the longest wait of an acquisition, while the window is shown, small, and
//! shown again.

use core::time::Duration;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use t3dd_base::{FrameIndex, NanoDuration};
use t3dd_gpu::{
    AccessMask, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FinalPath, FinalStep,
    FrameRateRange, GpuDevice, GpuSurface, Layout, MainThreadToken, OutputLastWrite, StageMask,
    SurfaceColorSpace, SurfaceDesc, SurfaceTarget, SurfaceWindow, TextureFormat, TextureId,
};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId};

use crate::{Extent, Options, Outcome, Session, WindowRun};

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

/// Fixed (format): the millihertz of a hertz.
const MILLIHERTZ: f32 = 1_000.0;

/// The test pattern was copied into the output by a copy: what the copy into an image waits for.
const PATTERN_WRITE: OutputLastWrite = OutputLastWrite {
    layout: Layout::CopyDestination,
    stages: StageMask::COPY,
    accesses: AccessMask::COPY_WRITE,
};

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

/// What the main thread shares with the thread of presentation.
struct Shared {
    /// Raised to end the thread.
    stop: AtomicBool,
    /// The phase the window is in, written by the main thread.
    phase: AtomicUsize,
}

/// The window, the session and the thread of presentation, on the loop of the window.
struct Shown<'o> {
    options: &'o Options,
    /// Where a file being written is made aside.
    backup: PathBuf,
    run: WindowRun,
    session: Option<Session>,
    window: Option<Arc<Window>>,
    /// The control of the display link, set on the main thread, and the proof of it.
    link: Option<(DisplayLinkControl, MainThreadToken)>,
    /// The screen the window was on when the rate of the link was set.
    screen: Option<MonitorHandle>,
    output: Option<TextureId>,
    presenter: Option<JoinHandle<()>>,
    back: Option<Receiver<Returned>>,
    shared: Arc<Shared>,
    began: Option<Instant>,
    extent: Extent,
    rate_hz: f32,
    report: Option<Outcome<WindowReport>>,
}

/// Shows the test pattern in a window as `options` and `run` say, then ends: the times of its
/// images.
pub(crate) fn show(options: &Options, run: WindowRun, backup: PathBuf) -> Outcome<WindowReport> {
    let event_loop = EventLoop::new()?;
    let mut shown = Shown {
        options,
        backup,
        run,
        session: None,
        window: None,
        link: None,
        screen: None,
        output: None,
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
    event_loop.run_app(&mut shown)?;
    shown
        .report
        .unwrap_or_else(|| Err("the window ended before it was shown".into()))
}

impl Shown<'_> {
    /// Opens the session, the window, the test pattern at its size, the surface and its link,
    /// and the thread of presentation, which takes the surface.
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Outcome {
        let mut session = Session::start(self.options, self.backup.clone())?;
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
        let output = session.draw(self.extent, LAYER_FORMAT, self.options.wait())?;
        self.output = Some(output);
        let device = session.device()?;
        let mut surface = device.create_surface(
            SurfaceTarget::Window(Box::new(ShownWindow(Arc::clone(&window)))),
            &SurfaceDesc {
                name: t3dd_collections::intern("p2-image-d-essai")?,
                extent: self.extent,
                format: LAYER_FORMAT,
                color_space: SurfaceColorSpace::Srgb,
                extended_range: false,
                opaque: true,
                wants: FinalPath::Copy,
                images: None,
                present_mode: None,
            },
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
                rate: range_of(self.rate_hz),
            },
            DisplayLinkSink {
                wake: presenter.thread().clone(),
            },
            main,
        )?;
        drop(device);
        lend.send(surface)
            .map_err(|_| "the thread of presentation ended before its surface")?;
        session.serve();
        self.presenter = Some(presenter);
        self.back = Some(back);
        self.session = Some(session);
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
        link.set_rate_range(range_of(rate_hz), *main)?;
        self.screen = screen;
        self.rate_hz = rate_hz;
        Ok(())
    }

    /// Ends the thread of presentation, ends the surface on the main thread, gives the test
    /// pattern back and stops the session: the report.
    fn close(&mut self) -> Outcome<WindowReport> {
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
        let counters = surface.counters();
        let presented_times = surface.presented_times().len();
        // On the main thread: its layer leaves the view, its link ends.
        self.link = None;
        drop(surface);
        let mut session = self.session.take().ok_or("no session")?;
        // The session stops whatever the giving back of the test pattern gave, then its refusal
        // is said.
        let destroyed = self
            .output
            .take()
            .map_or(Ok(()), |output| session.destroy(output));
        let closed_after_stop = session.stop();
        self.window = None;
        destroyed?;
        Ok(WindowReport {
            extent: self.extent,
            rate_hz: self.rate_hz,
            phases,
            expired_acquisitions: counters.expired_acquisitions,
            presented_times,
            first_refusal,
            closed_after_stop,
        })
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
                    // The thread of presentation, the surface and the session end all the same;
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
        if let Some(session) = &mut self.session {
            // A tool serves the host on its own; each present armed the service on its value, so
            // its reserve comes back at the service point the card's progress asks.
            session.serve();
        }
        // The loop of the window wakes for the next service point; the link wakes the thread of
        // presentation, never this one.
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + crate::service_period(),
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
                        last_write: PATTERN_WRITE,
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

/// The rates asked of the link for a screen of `rate_hz`: that rate, preferred.
const fn range_of(rate_hz: f32) -> FrameRateRange {
    FrameRateRange {
        minimum_hz: rate_hz,
        maximum_hz: rate_hz,
        preferred_hz: Some(rate_hz),
    }
}

/// A duration in whole microseconds.
fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
