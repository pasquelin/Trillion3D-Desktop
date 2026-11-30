//! The window and its loop of events (`winit`, on the main thread, as macOS asks): it opens the
//! window, composes each image on the processor and gives it to the presenter, follows the size
//! and the density of the window, the mouse and the keys, and closes by its button, by Escape and
//! by Cmd+Q.

use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{ApiPath, LayerExtent, MainThreadMarker, main_thread};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::args::{self, Options, Parsed};
use crate::canvas::{Canvas, pixel_count};
use crate::card::{self, Pattern};
use crate::overlay::Overlay;
use crate::presenter::{self, Presenter, Shown};
use crate::snapshot;
use crate::swarm::Swarm;

/// The title of the window, before the figures.
const TITLE: &str = "Trillion3D Desktop";

/// How often the figures of the title are written: twice a second, never at every image.
const TITLE_PERIOD: Duration = Duration::from_millis(500);

/// The room reserved for the title, in bytes: written again in place, never grown.
const TITLE_BYTES: usize = 256;

/// The period of the screen assumed until the screen gives its own (60 images a second), in
/// milliseconds: it only sets the scale of the graph.
const ASSUMED_PERIOD_MS: f32 = 1000.0 / 60.0;

/// Fixed (unit): millihertz in a hertz, and milliseconds in a second.
const MILLI: f32 = 1000.0;

/// Runs the preview: reads the command line, opens the window, runs its loop until it closes.
pub(crate) fn run() -> ExitCode {
    let options = match args::parse(std::env::args_os().skip(1)) {
        Ok(Parsed::Run(options)) => options,
        Ok(Parsed::Help) => {
            println!("{}", args::usage());
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("p2-apercu: {message}");
            return ExitCode::FAILURE;
        }
    };
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("p2-apercu: the loop of events: {error}");
            return ExitCode::FAILURE;
        }
    };
    // Never waiting for an event: the wait is the surface's, for its next image.
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new(options);
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("p2-apercu: the loop of events: {error}");
        return ExitCode::FAILURE;
    }
    app.exit_code()
}

/// The counts of the images, for the title and the line written at the end.
#[derive(Debug, Default)]
struct Stats {
    /// Images presented.
    presented: u64,
    /// Images skipped, the GPU still reading what they would reuse.
    in_flight: u64,
    /// Images skipped, the surface giving none.
    no_image: u64,
    /// When the first image was presented.
    first: Option<Instant>,
    /// When the last image was presented.
    last: Option<Instant>,
    /// The sum of the times between two images presented.
    total: Duration,
    /// The longest time between two images presented.
    worst: Duration,
}

impl Stats {
    /// Counts what became of one image, at `now`; gives the time since the image presented
    /// before, for an image presented after another.
    fn count(&mut self, shown: Shown, now: Instant) -> Option<Duration> {
        match shown {
            Shown::Presented => {
                self.presented += 1;
                let interval = self.last.map(|last| now - last);
                if let Some(interval) = interval {
                    self.total += interval;
                    self.worst = self.worst.max(interval);
                }
                self.first.get_or_insert(now);
                self.last = Some(now);
                interval
            }
            Shown::InFlight => {
                self.in_flight += 1;
                None
            }
            Shown::NoImage => {
                self.no_image += 1;
                None
            }
        }
    }

    /// The mean time between two images presented.
    fn mean(&self) -> Duration {
        match u32::try_from(self.presented.saturating_sub(1)) {
            Ok(intervals) if intervals > 0 => self.total / intervals,
            _ => Duration::ZERO,
        }
    }

    /// The time from the first image presented to the last.
    fn span(&self) -> Duration {
        match (self.first, self.last) {
            (Some(first), Some(last)) => last - first,
            _ => Duration::ZERO,
        }
    }
}

/// The figures of the title, written again every [`TITLE_PERIOD`].
#[derive(Debug)]
struct Title {
    /// When they were last written.
    since: Instant,
    /// The images presented then.
    presented: u64,
    /// The text, its room reserved once.
    text: String,
}

/// The open window and what draws into it. The presenter is first, so that the surface ends
/// before the window it is attached to.
struct Running {
    presenter: Presenter,
    window: Window,
    adapter_name: String,
    /// The pattern shown.
    pattern: Pattern,
    /// The pattern, drawn once per size of the image and per pattern.
    card: Canvas,
    /// Whether the card is drawn at the size of the surface.
    card_drawn: bool,
    /// The image composed at each image: the card, then the live elements over it.
    frame: Canvas,
    overlay: Overlay,
    /// The world of the swarm, one step per image.
    swarm: Swarm,
    /// The period of the screen of the window, in milliseconds.
    period_ms: f32,
    title: Title,
    modifiers: ModifiersState,
}

impl Running {
    /// Writes the figures in the title, and reads the period of the screen again (the window may
    /// have moved to another screen), once every [`TITLE_PERIOD`]. Off the image: the title is
    /// written in its reserved room, the system copies it.
    fn update_title(&mut self, stats: &Stats, now: Instant) {
        let elapsed = now - self.title.since;
        if elapsed < TITLE_PERIOD {
            return;
        }
        self.period_ms = screen_period_ms(&self.window);
        let images = stats.presented - self.title.presented;
        let seconds = elapsed.as_secs_f64();
        let extent = self.presenter.extent();
        self.title.text.clear();
        let _ = write!(
            self.title.text,
            "{TITLE} | {} | {}x{} | {:.1} images/s | {:.2} ms",
            self.adapter_name,
            extent.width,
            extent.height,
            images as f64 / seconds,
            if images > 0 {
                seconds * f64::from(MILLI) / images as f64
            } else {
                0.0
            },
        );
        self.window.set_title(&self.title.text);
        self.title.since = now;
        self.title.presented = stats.presented;
    }
}

/// The preview.
struct App {
    options: Options,
    running: Option<Running>,
    stats: Stats,
    /// When the preview closes by itself, for `--seconds`.
    deadline: Option<Instant>,
    /// The first failure, which ends the preview.
    failure: Option<String>,
    /// Whether the end was written already.
    finished: bool,
}

impl App {
    fn new(options: Options) -> Self {
        Self {
            options,
            running: None,
            stats: Stats::default(),
            deadline: None,
            failure: None,
            finished: false,
        }
    }

    fn exit_code(&self) -> ExitCode {
        if self.failure.is_some() {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }

    /// Ends the preview on `message`.
    fn fail(&mut self, event_loop: &ActiveEventLoop, message: String) {
        eprintln!("p2-apercu: {message}");
        self.failure.get_or_insert(message);
        event_loop.exit();
    }

    /// Opens the window, the device and the surface.
    fn start(&mut self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        let main = main_marker()?;
        let attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(
                self.options.width_points,
                self.options.height_points,
            ))
            .with_resizable(true);
        let window = event_loop
            .create_window(attributes)
            .map_err(|error| format!("the window: {error}"))?;
        let adapter = presenter::choose_adapter()?;
        let opened = presenter::open_device(&adapter)?;
        let extent = extent_of(window.inner_size())
            .ok_or_else(|| "the window opened without a size".to_owned())?;
        // The upload ring and the images hold an image of the largest screen without being made
        // again.
        let largest_pixels = event_loop
            .available_monitors()
            .map(|monitor| {
                let size = monitor.size();
                pixel_count(size.width, size.height)
            })
            .max()
            .unwrap_or_default()
            .max(pixel_count(extent.width, extent.height));
        let handle = window
            .window_handle()
            .map_err(|error| format!("the handle of the window: {error}"))?;
        let presenter = Presenter::new(opened, &handle, extent, largest_pixels, main)?;
        let period_ms = screen_period_ms(&window);
        let rate_hz = window
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .map(|millihertz| (millihertz as f32 / MILLI).round() as u32);
        let swarm = Swarm::new(rate_hz)?;
        Ok(Running {
            presenter,
            window,
            adapter_name: adapter.name,
            pattern: self.options.pattern,
            card: Canvas::with_capacity(largest_pixels),
            card_drawn: false,
            frame: Canvas::with_capacity(largest_pixels),
            overlay: Overlay::new(),
            swarm,
            period_ms,
            title: Title {
                since: Instant::now(),
                presented: 0,
                text: String::with_capacity(TITLE_BYTES),
            },
            modifiers: ModifiersState::empty(),
        })
    }

    /// Composes and presents one image.
    ///
    /// Cost: the copy of the pattern into the image composed, the live elements drawn over it,
    /// the presentation. No allocation, no file, no change of the title but every
    /// [`TITLE_PERIOD`].
    fn draw(&mut self) -> Result<(), String> {
        let Some(running) = self.running.as_mut() else {
            return Ok(());
        };
        // A window shrunk to nothing (minimized) shows nothing.
        let Some(extent) = extent_of(running.window.inner_size()) else {
            return Ok(());
        };
        if extent != running.presenter.extent() {
            running.presenter.resize(extent, main_marker()?)?;
            running.card_drawn = false;
        }
        let scale = running.window.scale_factor();
        if !running.card_drawn {
            let extent = running.presenter.extent();
            running.card.resize(extent.width, extent.height);
            card::draw(&mut running.card, scale, running.pattern);
            running.card_drawn = true;
        }
        running.frame.copy_from(&running.card);
        running.swarm.step_and_draw(&mut running.frame, scale)?;
        running
            .overlay
            .draw(&mut running.frame, scale, running.period_ms);
        let shown = running.presenter.present(running.frame.bytes())?;
        let now = Instant::now();
        if let Some(interval) = self.stats.count(shown, now) {
            running
                .overlay
                .record_time((interval.as_secs_f64() * f64::from(MILLI)) as f32);
        }
        running.update_title(&self.stats, now);
        Ok(())
    }

    /// A key pressed: Escape or Cmd+Q closes, Space changes the pattern.
    fn key(&mut self, event_loop: &ActiveEventLoop, logical: &Key, physical: PhysicalKey) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let command = running.modifiers.super_key();
        if *logical == Key::Named(NamedKey::Escape)
            || (command && physical == PhysicalKey::Code(KeyCode::KeyQ))
        {
            event_loop.exit();
        } else if *logical == Key::Named(NamedKey::Space) {
            running.pattern = running.pattern.next();
            running.card_drawn = false;
        }
    }

    /// Writes the end: the snapshot, then the line of the counts; ends the surface, then the
    /// window. Once.
    fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let Some(running) = self.running.take() else {
            return;
        };
        if let Some(path) = &self.options.snapshot {
            match snapshot::write(&running.frame, path) {
                Ok(()) => println!("p2-apercu: snapshot written to {}", path.display()),
                Err(message) => {
                    eprintln!("p2-apercu: {message}");
                    self.failure.get_or_insert(message);
                }
            }
        }
        let extent = running.presenter.extent();
        let span = self.stats.span().as_secs_f64();
        let per_second = if span > 0.0 {
            self.stats.presented.saturating_sub(1) as f64 / span
        } else {
            0.0
        };
        println!(
            "p2-apercu: {} images presented in {span:.2} s ({per_second:.1} per second); \
             frame time mean {:.2} ms, worst {:.2} ms; screen period {:.2} ms; \
             image {}x{} pixels; adapter {}; {}; \
             skipped {} (GPU still reading), {} (no image from the surface)",
            self.stats.presented,
            millis(self.stats.mean()),
            millis(self.stats.worst),
            running.period_ms,
            extent.width,
            extent.height,
            running.adapter_name,
            api_name(running.presenter.api()),
            self.stats.in_flight,
            self.stats.no_image,
        );
        drop(running);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() || self.finished {
            return;
        }
        match self.start(event_loop) {
            Ok(running) => {
                self.deadline = self
                    .options
                    .seconds
                    .map(|seconds| Instant::now() + Duration::from_secs_f64(seconds));
                self.running = Some(running);
            }
            Err(message) => self.fail(event_loop, message),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(modifiers) => {
                if let Some(running) = self.running.as_mut() {
                    running.modifiers = modifiers.state();
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Pressed,
                        logical_key,
                        physical_key,
                        ..
                    },
                ..
            } => self.key(event_loop, &logical_key, physical_key),
            // The position is in pixels of the window, which are the pixels of the image.
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.overlay.set_cursor(Some((position.x, position.y)));
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.overlay.set_cursor(None);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(running) = self.running.as_mut() {
                    running.overlay.mark();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(message) = self.draw() {
                    self.fail(event_loop, message);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            event_loop.exit();
            return;
        }
        if let Some(running) = &self.running {
            running.window.request_redraw();
        }
    }

    /// Also reached by Cmd+Q from the menu of the application, after which the system ends the
    /// process: the end is written here.
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.finish();
    }
}

/// The size of the images for a window of `size` pixels, if not empty.
fn extent_of(size: PhysicalSize<u32>) -> Option<LayerExtent> {
    (size.width > 0 && size.height > 0).then_some(LayerExtent {
        width: size.width,
        height: size.height,
    })
}

/// The period of the screen of `window`, in milliseconds, as the system gives its rate; else
/// [`ASSUMED_PERIOD_MS`].
fn screen_period_ms(window: &Window) -> f32 {
    window
        .current_monitor()
        .and_then(|monitor| monitor.refresh_rate_millihertz())
        .filter(|millihertz| *millihertz > 0)
        .map_or(ASSUMED_PERIOD_MS, |millihertz| {
            MILLI * MILLI / millihertz as f32
        })
}

/// The marker of the main thread, where the loop of events runs.
fn main_marker() -> Result<MainThreadMarker, String> {
    main_thread().map_err(|error| format!("the main thread: {error}"))
}

/// A duration, in milliseconds.
fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * f64::from(MILLI)
}

/// The name of a path of Metal.
fn api_name(api: ApiPath) -> &'static str {
    match api {
        ApiPath::Metal3 => "Metal 3",
        ApiPath::Metal4 => "Metal 4",
    }
}
