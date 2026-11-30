//! The window and its loop of events (`winit`, on the main thread, as macOS asks): it opens the
//! window, composes each image on the processor and gives it to the presenter, follows the size
//! and the density of the window, the mouse and the keys, and closes by its button, by Escape and
//! by Cmd+Q.

use std::fmt::Write as _;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{ApiPath, LayerExtent, MainThreadMarker, main_thread};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NativeKey, PhysicalKey};
use winit::window::{Window, WindowId};

use crate::args::{self, Options, Parsed};
use crate::banner::{self, Banner, Figures};
use crate::canvas::{Canvas, pixel_count};
use crate::card::{self, Pattern};
use crate::command::{self, Action, Answer, Band, Refusal, Source};
use crate::input;
use crate::overlay::Overlay;
use crate::panel::Panel;
use crate::presenter::{self, Presenter, Shown};
use crate::selftest::{Gesture, Next, Order, Seen, SelfTest, Target, WindowOrder};
use crate::snapshot;
use crate::space::{self, Camera, Space, Viewport};
use crate::swarm::{BASE_ENTITIES, Swarm};

/// The title of the window, before the figures.
const TITLE: &str = "Trillion3D Desktop";

/// The name the status banner starts with.
const BANNER_NAME: &str = "TRILLION3D DESKTOP";

/// How often the figures of the title are written: twice a second, never at every image.
const TITLE_PERIOD: Duration = Duration::from_millis(500);

/// The room reserved for the title, in bytes: written again in place, never grown.
const TITLE_BYTES: usize = 256;

/// The period of the screen assumed until the screen gives its own (60 images a second), in
/// milliseconds: it only sets the scale of the graph.
const ASSUMED_PERIOD_MS: f32 = 1000.0 / 60.0;

/// The factor between two numbers of entities, at a key.
const ENTITY_FACTOR: u64 = 10;

/// The most entities a key asks for: four million. On the machine of measure (M2 Max, under a load
/// of 75), a world of that size is made in about a second off the image, its step takes 7 ms on one
/// thread and the drawing of its squares by the processor 23 ms: about 31 images a second. Ten times
/// more would show three images a second.
const MAX_ENTITIES: u64 = 4_000_000;

/// The move of the wheel of a trackpad, in points, that counts as one step of the camera closer.
const WHEEL_POINTS_PER_STEP: f64 = 40.0;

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
    latest: Option<Instant>,
    /// When the last image was presented, unless the window was hidden since: the start of the
    /// next time between two images.
    last: Option<Instant>,
    /// The times between two images presented, counted.
    intervals: u64,
    /// The sum of the times between two images presented.
    total: Duration,
    /// The longest time between two images presented.
    worst: Duration,
}

impl Stats {
    /// Counts what became of one image, at `now`; gives the time since the image presented
    /// before, for an image presented after another, the window shown in between.
    fn count(&mut self, shown: Shown, now: Instant) -> Option<Duration> {
        match shown {
            Shown::Presented => {
                self.presented += 1;
                let interval = self.last.map(|last| now - last);
                if let Some(interval) = interval {
                    self.intervals += 1;
                    self.total += interval;
                    self.worst = self.worst.max(interval);
                }
                self.first.get_or_insert(now);
                self.latest = Some(now);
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

    /// Nothing is shown for a while: the next image presented starts the times again, the time
    /// hidden is not the time of an image.
    fn pause(&mut self) {
        self.last = None;
    }

    /// The mean time between two images presented.
    fn mean(&self) -> Duration {
        match u32::try_from(self.intervals) {
            Ok(intervals) if intervals > 0 => self.total / intervals,
            _ => Duration::ZERO,
        }
    }

    /// The images presented per second, the window shown.
    fn per_second(&self) -> f64 {
        let seconds = self.total.as_secs_f64();
        if seconds > 0.0 {
            self.intervals as f64 / seconds
        } else {
            0.0
        }
    }

    /// The time from the first image presented to the last.
    fn span(&self) -> Duration {
        match (self.first, self.latest) {
            (Some(first), Some(latest)) => latest - first,
            _ => Duration::ZERO,
        }
    }
}

/// The figures of the title, written again every [`TITLE_PERIOD`].
#[derive(Debug)]
struct Title {
    /// When they were last written.
    since: Instant,
    /// The times between two images presented since then: their count, their sum, the longest.
    intervals: u32,
    total: Duration,
    worst: Duration,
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
    /// The view in space: its camera, the drag of the mouse that turns it, its buffer of depth.
    space: Space,
    /// Where the view goes in the image last composed: the part under the banner that the panel
    /// and the band leave.
    viewport: Viewport,
    /// The world being made on a thread of its own, if one is: its entities, and where it comes.
    making: Option<(u64, Receiver<Result<Swarm, String>>)>,
    /// The rate of the screen, which a world numbers its steps at.
    rate_hz: Option<u32>,
    /// The period of the screen of the window, in milliseconds.
    period_ms: f32,
    title: Title,
    /// The status banner at the top of the image.
    banner: Banner,
    /// The panel of commands, on the right side of the image.
    panel: Panel,
    /// The band at the bottom of the image: the last command played and its answer.
    band: Band,
    /// The mouse, in pixels of the image, if over the window.
    cursor: Option<(f64, f64)>,
    modifiers: ModifiersState,
    /// Whether the system says the window cannot be seen (minimized, hidden, covered).
    occluded: bool,
}

impl Running {
    /// Whether the window shows anything: seen, not minimized, not of size zero. When it does
    /// not, nothing is composed nor presented, and the loop sleeps.
    fn showing(&self) -> bool {
        let size = self.window.inner_size();
        !self.occluded
            && size.width > 0
            && size.height > 0
            && self.window.is_minimized() != Some(true)
            && self.window.is_visible() != Some(false)
    }

    /// Starts making a world of the entities of this one, times `times`, divided by `divided`,
    /// between [`BASE_ENTITIES`] and [`MAX_ENTITIES`], on a thread of its own: off the image, never
    /// during one. One at a time; the same number, refused.
    fn make_world(&mut self, times: u64, divided: u64) -> Answer {
        if let Some((making, _)) = &self.making {
            return Err(Refusal::Making(*making));
        }
        let current = self.swarm.entities();
        let entities = (current.saturating_mul(times) / divided).clamp(BASE_ENTITIES, MAX_ENTITIES);
        if entities == current {
            return Err(if times > divided {
                Refusal::Most(current)
            } else {
                Refusal::Fewest(current)
            });
        }
        let (sender, receiver) = sync_channel(1);
        let rate_hz = self.rate_hz;
        let started = std::thread::Builder::new()
            .name("swarm-maker".to_owned())
            .spawn(move || {
                let _ = sender.send(Swarm::new(entities, rate_hz));
            });
        match started {
            Ok(_) => self.making = Some((entities, receiver)),
            Err(error) => eprintln!("p2-apercu: a world of {entities} entities: {error}"),
        }
        Ok(())
    }

    /// Takes the world made, if it is ready, in place of this one, which ends on a thread of its
    /// own (the end of millions of entities takes a while). One receive, which never waits.
    fn take_made_world(&mut self) -> Result<(), String> {
        let Some((_, receiver)) = &self.making else {
            return Ok(());
        };
        let made = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("the maker of a world stopped".to_owned()),
            Ok(made) => made,
        };
        self.making = None;
        let mut made = made?;
        if self.swarm.paused() {
            made.toggle_pause();
        }
        let before = std::mem::replace(&mut self.swarm, made);
        let ended = std::thread::Builder::new()
            .name("swarm-ender".to_owned())
            .spawn(move || drop(before));
        if let Err(error) = ended {
            eprintln!("p2-apercu: the end of a world: {error}");
        }
        Ok(())
    }

    /// Gives the mouse to the panel, and to the cross and the marks where the panel does not
    /// cover the image: no cross over a button, no mark under the panel.
    fn follow_cursor(&mut self) {
        self.panel.pointer_moved(self.cursor);
        let over_image = self.cursor.filter(|cursor| !self.panel.covers(*cursor));
        self.overlay.set_cursor(over_image);
    }

    /// The size of the image composed last, in pixels.
    fn composed_size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.frame.width(), self.frame.height())
    }

    /// Writes the figures in the title, and reads the period of the screen again (the window may
    /// have moved to another screen), once every [`TITLE_PERIOD`]. Off the image: the title is
    /// written in its reserved room, the system copies it.
    fn update_title(&mut self, now: Instant) {
        let elapsed = now - self.title.since;
        if elapsed < TITLE_PERIOD {
            return;
        }
        self.period_ms = screen_period_ms(&self.window);
        let seconds = self.title.total.as_secs_f64();
        let (per_second, mean_ms) = if self.title.intervals > 0 && seconds > 0.0 {
            let images = f64::from(self.title.intervals);
            (images / seconds, seconds * f64::from(MILLI) / images)
        } else {
            (0.0, 0.0)
        };
        let (world_ms, drawing_ms) = self.swarm.take_times_ms();
        let panel_ms = self.panel.take_time_ms();
        let extent = self.presenter.extent();
        self.title.text.clear();
        let _ = write!(
            self.title.text,
            "{TITLE} | {} | {}x{} | {per_second:.1} images/s | {mean_ms:.2} ms",
            self.adapter_name, extent.width, extent.height,
        );
        self.window.set_title(&self.title.text);
        let figures = Figures {
            adapter: &self.adapter_name,
            api: api_name(self.presenter.api()),
            width: extent.width,
            height: extent.height,
            per_second,
            mean_ms,
            worst_ms: millis(self.title.worst),
            entities: self.swarm.entities(),
            making: self.making.as_ref().map(|(entities, _)| *entities),
            world_ms,
            drawing_ms,
            panel_ms,
            paused: self.swarm.paused(),
        };
        self.banner.update(BANNER_NAME, &figures);
        self.panel.update(&figures);
        self.title.since = now;
        self.title.intervals = 0;
        self.title.total = Duration::ZERO;
        self.title.worst = Duration::ZERO;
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
    /// The self-test, when asked.
    self_test: Option<SelfTest>,
    /// Whether the self-test passed.
    self_test_passed: bool,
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
            self_test: None,
            self_test_passed: false,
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
        let swarm = Swarm::new(self.options.entities, rate_hz)?;
        Ok(Running {
            presenter,
            window,
            adapter_name: adapter.name,
            pattern: self.options.pattern,
            card: Canvas::with_capacity(largest_pixels),
            card_drawn: false,
            frame: Canvas::with_capacity(largest_pixels),
            overlay: Overlay::new(),
            space: Space::new(largest_pixels),
            viewport: Viewport {
                left: 0,
                top: 0,
                width: 0,
                height: 0,
            },
            swarm,
            making: None,
            rate_hz,
            period_ms,
            title: Title {
                since: Instant::now(),
                intervals: 0,
                total: Duration::ZERO,
                worst: Duration::ZERO,
                text: String::with_capacity(TITLE_BYTES),
            },
            banner: Banner::new(BANNER_NAME),
            panel: Panel::new(),
            band: Band::new(),
            cursor: None,
            modifiers: ModifiersState::empty(),
            occluded: false,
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
        // A window hidden, minimized or shrunk to nothing shows nothing: nothing is composed.
        if !running.showing() {
            return Ok(());
        }
        let window_size = running.window.inner_size();
        let Some(extent) = extent_of(window_size) else {
            return Ok(());
        };
        if extent != running.presenter.extent() {
            running.presenter.resize(extent, main_marker()?)?;
            running.card_drawn = false;
        }
        let scale = running.window.scale_factor();
        // The panel under the banner, down to the band at the bottom; the mouse follows it.
        let (width, height) = (extent.width, extent.height);
        let free_height = command::above_band(height, scale);
        running.panel.place(
            width,
            height,
            scale,
            banner::height_px(scale) + 1,
            free_height,
        );
        running.follow_cursor();
        // The panel and the band are painted in the layer of the pattern, which is drawn again
        // when the panel leaves a place.
        if !running.card_drawn || running.panel.layer_outdated() {
            running.card.resize(width, height);
            card::draw(&mut running.card, scale, running.pattern);
            running.panel.layer_redrawn();
            running.band.layer_redrawn();
            running.card_drawn = true;
        }
        running
            .panel
            .paint(&mut running.card, running.swarm.paused());
        running.band.paint(&mut running.card, scale);
        running.frame.copy_from(&running.card);
        running.take_made_world()?;
        // What lives keeps to the part of the image the panel and the band leave; the view in
        // space, to that part under the banner.
        let free = (running.panel.free_width(width), free_height);
        let banner_bottom = banner::height_px(scale) + 1;
        let viewport = Viewport {
            left: 0,
            top: banner_bottom,
            width: free.0,
            height: free_height - banner_bottom,
        };
        running.viewport = viewport;
        let frame = &mut running.frame;
        if running.pattern == Pattern::Space {
            let space = &mut running.space;
            running
                .swarm
                .step_and_draw(|swarm| space.draw(frame, viewport, scale, swarm))?;
        } else {
            running
                .swarm
                .step_and_draw(|swarm| swarm.draw_flat(frame, scale, free))?;
        }
        // What the view shows, for the self-test alone, before anything is drawn over it.
        let view = (self.self_test.is_some() && running.pattern == Pattern::Space)
            .then(|| space::fingerprint(&running.frame, viewport));
        running
            .overlay
            .draw(&mut running.frame, scale, running.period_ms, free);
        running.banner.draw(&mut running.frame, scale);
        let shown = running.presenter.present(running.frame.bytes())?;
        if let Some(test) = self.self_test.as_mut() {
            match shown {
                Shown::Presented => {
                    let surface = running.presenter.extent();
                    let layout = running.panel.drawn_layout().map_or(Ok(()), |layout| {
                        // Above the band: nothing of the panel under it.
                        let above = u32::try_from(free_height).unwrap_or_default();
                        layout.check(width, above, scale)
                    });
                    let look = test
                        .watched()
                        .and_then(|action| running.panel.look_in(&running.frame, action));
                    test.presented(&Seen {
                        composed: running.composed_size(),
                        surface: PhysicalSize::new(surface.width, surface.height),
                        window: window_size,
                        showing: running.showing(),
                        entities: running.swarm.entities(),
                        making: running.making.is_some(),
                        paused: running.swarm.paused(),
                        steps: running.swarm.steps(),
                        pattern: running.pattern,
                        panel: running.panel.drawn(),
                        layout,
                        look,
                        cross: running.overlay.has_cursor(),
                        last: running.band.last(),
                        marks: running.overlay.marks(),
                        view,
                    });
                }
                Shown::NoImage => test.missed(),
                Shown::InFlight => {}
            }
        }
        let now = Instant::now();
        if let Some(interval) = self.stats.count(shown, now) {
            running
                .overlay
                .record_time((interval.as_secs_f64() * f64::from(MILLI)) as f32);
            running.title.intervals += 1;
            running.title.total += interval;
            running.title.worst = running.title.worst.max(interval);
        }
        running.update_title(now);
        Ok(())
    }

    /// Plays `action`, whether a key or a button of the panel asks it, `source` saying which: one
    /// code per action. The band says its command and its answer.
    fn perform(&mut self, event_loop: &ActiveEventLoop, action: Action, source: Source) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let answer = match action {
            Action::Quit => {
                if let Some(test) = self.self_test.as_mut() {
                    test.quit_asked();
                }
                event_loop.exit();
                Ok(())
            }
            Action::NextPattern => {
                running.pattern = running.pattern.next();
                running.card_drawn = false;
                Ok(())
            }
            Action::MoreEntities => running.make_world(ENTITY_FACTOR, 1),
            Action::FewerEntities => running.make_world(1, ENTITY_FACTOR),
            Action::TogglePause => {
                running.swarm.toggle_pause();
                Ok(())
            }
            Action::TogglePanel => {
                running.panel.toggle_shown();
                running.follow_cursor();
                Ok(())
            }
            Action::ResetCamera => {
                *running.space.camera_mut() = Camera::START;
                Ok(())
            }
            // The same turn as a drag of the mouse to the left, to the right, down, up.
            Action::TurnLeft => turn_camera(&mut running.space, 1.0, 0.0),
            Action::TurnRight => turn_camera(&mut running.space, -1.0, 0.0),
            Action::TiltUp => turn_camera(&mut running.space, 0.0, 1.0),
            Action::TiltDown => turn_camera(&mut running.space, 0.0, -1.0),
            Action::Closer => {
                running.space.camera_mut().approach(1.0);
                Ok(())
            }
            Action::Farther => {
                running.space.camera_mut().approach(-1.0);
                Ok(())
            }
        };
        running.band.record(action, source, answer);
    }

    /// A key pressed: the command that has it plays (see the table of `command.rs`).
    fn key(&mut self, event_loop: &ActiveEventLoop, logical: &Key, physical: PhysicalKey) {
        let Some(running) = self.running.as_ref() else {
            return;
        };
        if let Some(action) = command::key_action(logical, physical, running.modifiers) {
            self.perform(event_loop, action, Source::Key);
        }
    }

    /// The mouse moved to `cursor`, in pixels of the image, or left the window (`None`). During
    /// a drag in the view in space, the camera turns.
    fn cursor_moved(&mut self, cursor: Option<(f64, f64)>) {
        if let Some(running) = self.running.as_mut() {
            running.cursor = cursor;
            if let Some(at) = cursor
                && running.space.dragging()
            {
                let scale = running.window.scale_factor();
                running.space.drag_to(at, scale);
            }
            running.follow_cursor();
        }
    }

    /// The wheel of the mouse, or two fingers on a trackpad, moved by `delta`: over the view in
    /// space, the camera comes closer (or goes farther).
    fn wheel(&mut self, delta: MouseScrollDelta) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let over_view = running.cursor.is_some_and(|cursor| {
            !running.panel.covers(cursor) && running.viewport.contains(cursor)
        });
        if running.pattern != Pattern::Space || !over_view {
            return;
        }
        let steps = match delta {
            MouseScrollDelta::LineDelta(_, lines) => lines,
            MouseScrollDelta::PixelDelta(position) => {
                (position.y / (WHEEL_POINTS_PER_STEP * running.window.scale_factor())) as f32
            }
        };
        running.space.camera_mut().approach(steps);
    }

    /// The left button of the mouse went down or up. Down on the panel, it holds the button
    /// under it; down on the view in space, it starts a drag that turns the camera; down
    /// elsewhere, it leaves a mark. Up, the drag ends, and the button held plays its action if
    /// the mouse is still over it.
    fn left_button(&mut self, event_loop: &ActiveEventLoop, state: ElementState) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        match state {
            ElementState::Pressed => {
                if running.panel.press() {
                    return;
                }
                match (running.pattern, running.cursor) {
                    (Pattern::Space, Some(at)) if running.viewport.contains(at) => {
                        running.space.begin_drag(at);
                    }
                    (Pattern::Space, _) => {}
                    _ => running.overlay.mark(),
                }
            }
            ElementState::Released => {
                running.space.end_drag();
                if let Some(action) = running.panel.release() {
                    self.perform(event_loop, action, Source::Button);
                }
            }
        }
    }

    /// Draws at once, and ends the preview on a failure.
    fn draw_or_fail(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(message) = self.draw() {
            self.fail(event_loop, message);
        }
    }

    /// A turn of the self-test, if one runs: its order given to the window, its end, or its
    /// failure. Gives the instant it waits for, if any.
    fn self_test_turn(&mut self, event_loop: &ActiveEventLoop, now: Instant) -> Option<Instant> {
        // Passed or failed, the test says it once; the loop then ends.
        if self.self_test_passed || self.failure.is_some() {
            return None;
        }
        let (Some(test), Some(running)) = (self.self_test.as_mut(), self.running.as_ref()) else {
            return None;
        };
        match test.next(now, running.showing()) {
            Next::Apply(Order::Entities(entities)) => {
                if let Some(running) = self.running.as_mut() {
                    let current = running.swarm.entities();
                    if let Err(refusal) = running.make_world(entities, current) {
                        self.fail(event_loop, format!("self-test: {refusal:?}"));
                    }
                }
                None
            }
            Next::Apply(Order::Gesture(gesture)) => {
                if let Err(reason) = self.play_as_a_person(event_loop, gesture)
                    && let Some(test) = self.self_test.as_mut()
                {
                    test.report(reason);
                }
                None
            }
            Next::Apply(Order::Window(order)) => {
                apply(&running.window, order);
                None
            }
            Next::WaitUntil(until) => Some(until),
            Next::Passed => {
                self.conclude_self_test(event_loop);
                None
            }
            Next::Failed(reason) => {
                let (step, steps) = test.progress();
                self.fail(
                    event_loop,
                    format!("self-test failed at step {} of {steps}: {reason}", step + 1),
                );
                None
            }
        }
    }

    /// Plays an order of the self-test for the mouse or the keys through the very functions the
    /// events call, with the positions and the clicks given; checks on the way that the button
    /// pointed at is under the mouse, and held once pressed.
    fn play_as_a_person(
        &mut self,
        event_loop: &ActiveEventLoop,
        gesture: Gesture,
    ) -> Result<(), String> {
        match gesture {
            Gesture::Point(target) => self.point_at(target),
            Gesture::Press => {
                self.left_button(event_loop, ElementState::Pressed);
                Ok(())
            }
            Gesture::Release => {
                self.left_button(event_loop, ElementState::Released);
                Ok(())
            }
            Gesture::Drag(across, down) => {
                self.point_at(Target::View)?;
                self.left_button(event_loop, ElementState::Pressed);
                let start = self.running.as_ref().and_then(|running| running.cursor);
                if let Some((x, y)) = start {
                    self.cursor_moved(Some((x + across, y + down)));
                }
                self.left_button(event_loop, ElementState::Released);
                Ok(())
            }
            Gesture::Wheel(lines) => {
                self.point_at(Target::View)?;
                self.wheel(MouseScrollDelta::LineDelta(0.0, lines));
                Ok(())
            }
            Gesture::Click(action) => {
                self.point_at(Target::Button(action))?;
                self.left_button(event_loop, ElementState::Pressed);
                let held = self
                    .running
                    .as_ref()
                    .and_then(|running| running.panel.pressed());
                if held != Some(action) {
                    return Err(format!("{action:?} not held once pressed ({held:?} held)"));
                }
                self.left_button(event_loop, ElementState::Released);
                Ok(())
            }
            // By its place on the keyboard, as the keys of the panel and of the pause are read.
            Gesture::Key(code, _) => {
                self.key(
                    event_loop,
                    &Key::Unidentified(NativeKey::Unidentified),
                    PhysicalKey::Code(code),
                );
                Ok(())
            }
        }
    }

    /// Moves the mouse to `target`, as the event of a move would; checks the button under it.
    fn point_at(&mut self, target: Target) -> Result<(), String> {
        let Some(running) = self.running.as_ref() else {
            return Ok(());
        };
        let point = match target {
            Target::Button(action) => running
                .panel
                .middle_of(action)
                .ok_or_else(|| format!("no button {action:?}: the panel is not drawn"))?,
            Target::Away => {
                let free = running.panel.free_width(running.frame.width());
                (free as f64 / 2.0, f64::from(running.frame.height()) / 2.0)
            }
            Target::View => running.viewport.middle(),
        };
        self.cursor_moved(Some(point));
        let hovered = self
            .running
            .as_ref()
            .and_then(|running| running.panel.hovered());
        let expected = match target {
            Target::Button(action) => Some(action),
            Target::Away | Target::View => None,
        };
        if hovered == expected {
            Ok(())
        } else {
            Err(format!("{expected:?} not under the mouse ({hovered:?} is)"))
        }
    }

    /// The self-test played all its steps: it passes if the image is back at its starting size.
    /// Once; the loop then ends.
    fn conclude_self_test(&mut self, event_loop: &ActiveEventLoop) {
        if self.self_test_passed || self.failure.is_some() {
            return;
        }
        let (Some(test), Some(running)) = (self.self_test.as_ref(), self.running.as_ref()) else {
            return;
        };
        match test.check_end(running.composed_size()) {
            Ok(()) => {
                let (steps, _) = test.progress();
                println!(
                    "p2-apercu: self-test passed: {steps} steps, {} sizes shown and checked \
                     image by image, minimized and restored, hidden and shown, ten times the \
                     entities and back, every button of the panel clicked and its effect seen, the \
                     band saying each command and a refusal, a click released off its button \
                     doing nothing, the camera of the 3D view turned by a key and by a drag, \
                     brought closer by the wheel, taken farther by a key and put back, the view \
                     changing each time and coming back, back to {}x{} pixels, closed by its button",
                    test.sizes_reached(),
                    test.start_size().width,
                    test.start_size().height,
                );
                self.self_test_passed = true;
                event_loop.exit();
            }
            Err(reason) => self.fail(event_loop, format!("self-test: {reason}")),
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
        if self.self_test.is_some() && !self.self_test_passed && self.failure.is_none() {
            let message = "self-test: ended before its last step".to_owned();
            eprintln!("p2-apercu: {message}");
            self.failure = Some(message);
        }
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
        let (world_ms, drawing_ms) = running.swarm.mean_times_ms();
        let panel_ms = running.panel.mean_time_ms();
        let span = self.stats.span().as_secs_f64();
        let per_second = self.stats.per_second();
        println!(
            "p2-apercu: {} images presented in {span:.2} s ({per_second:.1} per second); \
             frame time mean {:.2} ms, worst {:.2} ms; screen period {:.2} ms; \
             image {}x{} pixels; adapter {}; {}; \
             skipped {} (GPU still reading), {} (no image from the surface); \
             {} entities, world step {world_ms:.2} ms, drawing {drawing_ms:.2} ms, \
             panel {panel_ms:.3} ms",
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
            running.swarm.entities(),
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
                let now = Instant::now();
                self.deadline = self
                    .options
                    .seconds
                    .map(|seconds| now + Duration::from_secs_f64(seconds));
                if self.options.self_test {
                    let size = running.window.inner_size();
                    let scale = running.window.scale_factor();
                    let entities = running.swarm.entities();
                    self.self_test =
                        Some(SelfTest::new(size, scale, entities, running.pattern, now));
                }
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
                self.cursor_moved(Some(input::cursor_in_image(position)));
            }
            WindowEvent::CursorLeft { .. } => self.cursor_moved(None),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.left_button(event_loop, state),
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            WindowEvent::RedrawRequested => self.draw_or_fail(event_loop),
            // Drawn at once at the new size: while the system resizes the window by hand, it
            // shows the image of the right size, never the one before stretched.
            WindowEvent::Resized(_) => self.draw_or_fail(event_loop),
            WindowEvent::ScaleFactorChanged { .. } => {
                if let Some(running) = self.running.as_mut() {
                    running.card_drawn = false;
                }
            }
            WindowEvent::Occluded(occluded) => {
                if let Some(running) = self.running.as_mut() {
                    running.occluded = occluded;
                }
            }
            _ => {}
        }
    }

    /// Shown, the loop turns without waiting, an image per turn (the surface paces it). Hidden,
    /// minimized or of size zero, it sleeps until an event, the end asked by `--seconds`, or the
    /// next instant of the self-test: it never spins with nothing to show.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            event_loop.exit();
            return;
        }
        let wake = self.self_test_turn(event_loop, now);
        let Some(running) = &self.running else {
            return;
        };
        if running.showing() {
            event_loop.set_control_flow(ControlFlow::Poll);
            running.window.request_redraw();
        } else {
            self.stats.pause();
            let until = match (wake, self.deadline) {
                (Some(wake), Some(deadline)) => Some(wake.min(deadline)),
                (wake, deadline) => wake.or(deadline),
            };
            event_loop.set_control_flow(until.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        }
    }

    /// Also reached by Cmd+Q from the menu of the application, after which the system ends the
    /// process: the end is written here.
    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        // The last step of the self-test is the button that quits: once it played, the test
        // concludes here.
        if self.self_test.as_ref().is_some_and(SelfTest::done) {
            self.conclude_self_test(event_loop);
        }
        self.finish();
    }
}

/// Turns the camera of `space` by `across` and `up` key presses: the one code of the keys that
/// turn it.
fn turn_camera(space: &mut Space, across: f32, up: f32) -> Answer {
    space.camera_mut().turn_by_keys(across, up);
    Ok(())
}

/// Gives `order` to `window`, through the window library, as a person would by hand.
fn apply(window: &Window, order: WindowOrder) {
    match order {
        // The size given back, when the system gives one at once, comes again as an event.
        WindowOrder::Resize(size) => {
            let _ = window.request_inner_size(size);
        }
        WindowOrder::Minimize(minimized) => window.set_minimized(minimized),
        WindowOrder::Show(visible) => window.set_visible(visible),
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
