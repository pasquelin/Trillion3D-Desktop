//! The window and its loop of events (`winit`, on the main thread, as macOS asks): it opens the
//! window, laid out as an editor (`editor.rs`), composes each image on the processor and gives it
//! to the presenter, follows the size and the density of the window, the mouse and the keys, plays
//! the commands on the world, and closes by its button, by Escape and by Cmd+Q.

use std::fmt::Write as _;
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use raw_window_handle::HasWindowHandle;
use t3dd_metal_bridge::{ApiPath, LayerExtent, MainThreadMarker, main_thread};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NativeKey, PhysicalKey};
use winit::window::{Window, WindowId};

use t3dd_ecs::EntityHandle;
use t3dd_math::Vec3;

use crate::args::{self, Options, Parsed};
use crate::browser::{self, EntityList, Inspector, Value};
use crate::canvas::{Canvas, pixel_count};
use crate::card::{self, Pattern};
use crate::command::{self, Action, Answer, Band, Refusal, Source};
use crate::editor::{self, Columns, Zones};
use crate::history::{Edit, History};
use crate::input;
use crate::overlay::Overlay;
use crate::panel::{Panel, Rect};
use crate::presenter::{self, Presenter, Shown};
use crate::selftest::{Gesture, Next, Order, Seen, SelfTest, Target, WindowOrder};
use crate::snapshot;
use crate::space::{self, Camera, Space};
use crate::status::{Figures, Status};
use crate::swarm::{self, BASE_ENTITIES, EntityValues, Swarm};
use crate::toolbar::{ToolState, Toolbar};

/// The title of the window, before the figures.
const TITLE: &str = "Trillion3D Desktop";

/// The columns shown at the opening: both.
const OPENING_COLUMNS: Columns = Columns {
    list: true,
    right: true,
};

/// The tools of the mouse in the view, as the status bar names them: the one that chooses (a click
/// chooses the entity under it, a drag turns the camera), and the one that moves (a drag along an
/// axis of the entity chosen moves it along that axis; elsewhere, as the one that chooses).
const CHOOSE_TOOL_NAME: &str = "CHOOSE";
const MOVE_TOOL_NAME: &str = "MOVE";

/// The step of a coordinate changed by a key, in metres.
const POSITION_STEP: f32 = 0.5;

/// How far the mouse may move between the press and the release of a click in the view, in
/// pixels, and still be a click rather than a drag.
const CLICK_SLOP_PIXELS: f64 = 4.0;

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
    /// The zones of the window in the image last composed, and those painted in the layer.
    zones: Zones,
    painted_zones: Option<Zones>,
    /// The columns asked.
    columns: Columns,
    /// The bar of tools, the list of the entities, the fiche of the entity chosen, the status bar.
    toolbar: Toolbar,
    list: EntityList,
    inspector: Inspector,
    status: Status,
    /// The entity chosen, if one is.
    chosen: Option<EntityHandle>,
    /// The edits of the world that can be undone and redone.
    history: History,
    /// The entities made by a command: the colour of the next one.
    made: u64,
    /// Where a press of the mouse in the view in space started: a release near it is a click.
    pressed_at: Option<(f64, f64)>,
    /// Whether the tool of the mouse moves the entity chosen (else it chooses).
    moving: bool,
    /// The drag along an axis of the entity chosen under way, if one is.
    axis_drag: Option<AxisDrag>,
    /// The move a drag along an axis made, for the command that records it.
    finished_move: Option<(EntityHandle, Vec3, Vec3)>,
    /// The value of the entity chosen that the keys change.
    editing: Value,
    /// The world being made on a thread of its own, if one is: its entities, and where it comes.
    making: Option<(u64, Receiver<Result<Swarm, String>>)>,
    /// The rate of the screen, which a world numbers its steps at.
    rate_hz: Option<u32>,
    /// The period of the screen of the window, in milliseconds.
    period_ms: f32,
    title: Title,
    /// The panel of commands, in the right column under the fiche.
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
    /// own (the end of millions of entities takes a while). One receive, which never waits. The
    /// entity chosen and the edits belonged to the world before: forgotten.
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
        self.history.clear();
        self.choose(None);
        Ok(())
    }

    /// Chooses `entity`, or none; the fiche says it at once.
    fn choose(&mut self, entity: Option<EntityHandle>) {
        self.chosen = entity;
        self.refresh_inspector();
    }

    /// The fiche reads the entity chosen again in the ECS; an entity gone is no longer chosen.
    fn refresh_inspector(&mut self) {
        let read = self
            .chosen
            .and_then(|entity| self.swarm.read(entity).map(|values| (entity, values)));
        if read.is_none() {
            self.chosen = None;
        }
        self.inspector.update(read, self.editing);
    }

    /// The entity whose cube is under `point` of the view, the nearer of those met, if any.
    fn pick(&mut self, point: (f64, f64)) -> Option<EntityHandle> {
        let ray = space::ray_through(self.space.camera(), self.zones.view(), point);
        let mut nearest: Option<(f32, EntityHandle)> = None;
        let walked = self.swarm.visit(|entity, at, _| {
            if let Some(distance) = space::hit(&ray, at)
                && nearest.is_none_or(|(best, _)| distance < best)
            {
                nearest = Some((distance, entity));
            }
        });
        if let Err(message) = walked {
            eprintln!("p2-apercu: {message}");
        }
        nearest.map(|(_, entity)| entity)
    }

    /// With the tool that moves, the axis of the entity chosen under the mouse pressed at `at`
    /// (`scale` pixels to the point), taken to drag the entity along it; else none.
    fn take_axis(&mut self, at: (f64, f64), scale: f64) -> Option<AxisDrag> {
        let entity = self.chosen.filter(|_| self.moving)?;
        let from = self.swarm.read(entity)?.position.at;
        let view = self.zones.view();
        let (centre, ends) = self.space.scene(view).axis_handles(from)?;
        let axis = space::axis_under(centre, ends, at, scale)?;
        let ray = space::ray_through(self.space.camera(), view, at);
        let grab = space::along_axis(&ray, from, space::AXIS_DIRECTIONS[axis])?;
        Some(AxisDrag {
            entity,
            axis,
            from,
            grab,
        })
    }

    /// The mouse moved to `at` during `drag`: the entity follows it along the axis taken.
    fn follow_axis(&mut self, drag: AxisDrag, at: (f64, f64)) {
        let direction = space::AXIS_DIRECTIONS[drag.axis];
        let ray = space::ray_through(self.space.camera(), self.zones.view(), at);
        if let Some(along) = space::along_axis(&ray, drag.from, direction) {
            self.swarm
                .place(drag.entity, drag.from + direction * (along - drag.grab));
        }
    }

    /// Of the entities whose middle the view shows, the one nearest the eye, and where it is in
    /// the view: no other cube can hide it there. For the self-test.
    fn nearest_in_view(&mut self) -> Option<((f64, f64), EntityHandle)> {
        let view = self.zones.view();
        let scene = self.space.scene(view);
        let eye = self.space.camera().eye();
        let mut nearest: Option<(f32, (f64, f64), EntityHandle)> = None;
        let walked = self.swarm.visit(|entity, at, _| {
            let distance = (at - eye).length();
            if let Some(point) = scene.screen_of(at).filter(|point| view.contains(*point))
                && nearest.is_none_or(|(best, _, _)| distance < best)
            {
                nearest = Some((distance, point, entity));
            }
        });
        walked.ok()?;
        nearest.map(|(_, point, entity)| (point, entity))
    }

    /// Gives the mouse to the bar of tools and to the panel, and to the cross of a flat pattern
    /// over the view: no cross over a button.
    fn follow_cursor(&mut self) {
        self.toolbar.pointer_moved(self.cursor);
        self.panel.pointer_moved(self.cursor);
        let view = self.zones.view();
        let over_view = self
            .cursor
            .filter(|cursor| self.pattern != Pattern::Space && view.contains(*cursor));
        self.overlay.set_cursor(over_view);
    }

    /// The size of the image composed last, in pixels.
    fn composed_size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.frame.width(), self.frame.height())
    }

    /// Writes the figures in the title, the status bar and the panel, reads the entity chosen
    /// again for the fiche, and reads the period of the screen again (the window may have moved to
    /// another screen), once every [`TITLE_PERIOD`]. Off the image: the texts are written in their
    /// reserved rooms.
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
            chosen: self.chosen.map(swarm::number),
            tool: if self.moving {
                MOVE_TOOL_NAME
            } else {
                CHOOSE_TOOL_NAME
            },
        };
        self.status.update(&figures);
        self.panel.update(&figures);
        self.refresh_inspector();
        self.title.since = now;
        self.title.intervals = 0;
        self.title.total = Duration::ZERO;
        self.title.worst = Duration::ZERO;
    }

    /// What the bar of tools shows of the state of the window.
    fn tool_state(&self) -> ToolState {
        let (undo, redo) = self.history.counts();
        ToolState {
            paused: self.swarm.paused(),
            chosen: self.chosen.is_some(),
            undo: undo > 0,
            redo: redo > 0,
            list: self.zones.list.is_some(),
            right: self.zones.right.is_some(),
            moving: self.moving,
        }
    }

    /// Places every zone for an image of `width` by `height` pixels at `scale`: the bar of tools,
    /// the list, the fiche and the panel under it; the mouse follows.
    fn place(&mut self, width: u32, height: u32, scale: f64) {
        let zones = editor::arrange(width, height, scale, self.columns);
        self.zones = zones;
        self.toolbar.place(zones.top, scale);
        self.list
            .place(zones.list.map(|list| zones.below_title(list)), scale);
        let below_fiche = self.inspector_area(scale).and_then(|fiche| {
            let right = zones.below_title(zones.right?);
            let top = fiche.bottom();
            (right.bottom() > top).then_some(Rect {
                y: top,
                height: right.bottom() - top,
                ..right
            })
        });
        self.panel.place(below_fiche, scale);
        self.follow_cursor();
    }

    /// Where the fiche goes: the top of the right column, under its title, if shown.
    fn inspector_area(&self, scale: f64) -> Option<Rect> {
        let right = self.zones.below_title(self.zones.right?);
        Some(Rect {
            height: browser::inspector_height(scale).min(right.height),
            ..right
        })
    }

    /// Paints into the layer the zones that changed: all of them over the pattern drawn again
    /// when the layout or the pattern changed.
    fn paint_layer(&mut self, scale: f64) -> Result<(), String> {
        let zones = self.zones;
        if !self.card_drawn || self.painted_zones != Some(zones) {
            self.card.resize(self.frame_width(), self.frame_height());
            card::draw(&mut self.card, scale, self.pattern);
            editor::paint_frame(&mut self.card, &zones);
            self.panel.layer_redrawn();
            self.band.layer_redrawn();
            self.toolbar.layer_redrawn();
            self.list.layer_redrawn();
            self.inspector.layer_redrawn();
            self.status.layer_redrawn();
            self.card_drawn = true;
            self.painted_zones = Some(zones);
        }
        let state = self.tool_state();
        self.toolbar.paint(&mut self.card, zones.top, scale, state);
        self.panel.paint(&mut self.card, self.swarm.paused());
        self.list
            .paint(&mut self.card, &mut self.swarm, self.chosen)?;
        if let Some(area) = self.inspector_area(scale) {
            self.inspector.paint(&mut self.card, area, scale);
        }
        self.band.paint(&mut self.card, zones.band, scale);
        self.status.paint(&mut self.card, zones.status, scale);
        Ok(())
    }

    /// The size of the surface, in pixels.
    fn frame_width(&self) -> u32 {
        self.presenter.extent().width
    }

    fn frame_height(&self) -> u32 {
        self.presenter.extent().height
    }

    /// Puts `entity` from `from` at `to` (within the box), and keeps the move to undo: the one code
    /// of a move, by a drag or by a key.
    fn move_entity(&mut self, entity: EntityHandle, from: Vec3, to: Vec3) -> Answer {
        if !self.swarm.place(entity, to) {
            return Err(Refusal::Gone);
        }
        let to = self
            .swarm
            .read(entity)
            .map_or(to, |values| values.position.at);
        self.history.record(Edit::Moved(entity, from, to));
        self.refresh_inspector();
        Ok(())
    }

    /// Gives `entity` the colour `steps` places along the palette from its own, and keeps the
    /// change to undo.
    fn recolour_entity(&mut self, entity: EntityHandle, steps: i64) -> Answer {
        let from = self.swarm.read(entity).ok_or(Refusal::Gone)?.tint;
        let to = from.shifted(steps);
        self.swarm.paint(entity, to);
        self.history.record(Edit::Recoloured(entity, from, to));
        self.refresh_inspector();
        Ok(())
    }

    /// Plays an edit of the world asked by a command: makes an entity, removes, moves or colours
    /// again the one chosen, undoes or redoes the last edit. The entity chosen follows; the edit is
    /// kept to undo.
    fn edit(&mut self, action: Action) -> Answer {
        if let Some((making, _)) = &self.making {
            return Err(Refusal::Making(*making));
        }
        let failed = |message: String| {
            eprintln!("p2-apercu: {message}");
            Refusal::Gone
        };
        match action {
            Action::CreateEntity => {
                let values = EntityValues::newborn(self.made);
                self.made += 1;
                let entity = self.swarm.create(&values).map_err(failed)?;
                self.history.record(Edit::Made(values, entity));
                self.choose(Some(entity));
            }
            Action::RemoveEntity => {
                let entity = self.chosen.ok_or(Refusal::NoneChosen)?;
                let values = self
                    .swarm
                    .remove(entity)
                    .map_err(failed)?
                    .ok_or(Refusal::Gone)?;
                self.history.record(Edit::Removed(values, entity));
                self.choose(None);
            }
            Action::Undo => {
                let edit = self.history.undo().ok_or(Refusal::NothingToUndo)?;
                let undone = self.play_back(edit, true).map_err(failed)?;
                self.history.undone(undone);
            }
            Action::Redo => {
                let edit = self.history.redo().ok_or(Refusal::NothingToRedo)?;
                let redone = self.play_back(edit, false).map_err(failed)?;
                self.history.redone(redone);
            }
            Action::MoveEntity => {
                let (entity, from, to) = self.finished_move.take().ok_or(Refusal::NoneChosen)?;
                return self.move_entity(entity, from, to);
            }
            Action::RecolourEntity => {
                let entity = self.chosen.ok_or(Refusal::NoneChosen)?;
                return self.recolour_entity(entity, 1);
            }
            Action::RaiseValue | Action::LowerValue => {
                let entity = self.chosen.ok_or(Refusal::NoneChosen)?;
                let sign = if action == Action::RaiseValue { 1 } else { -1 };
                let Some(axis) = self.editing.axis() else {
                    return self.recolour_entity(entity, sign);
                };
                let from = self.swarm.read(entity).ok_or(Refusal::Gone)?.position.at;
                let step = space::AXIS_DIRECTIONS[axis] * (POSITION_STEP * sign as f32);
                return self.move_entity(entity, from, from + step);
            }
            _ => {}
        }
        Ok(())
    }

    /// Plays `edit` backwards (`undo`) or again: the edit as it now stands (an entity made again
    /// has a new handle). The entity chosen follows what is played.
    fn play_back(&mut self, edit: Edit, undo: bool) -> Result<Edit, String> {
        Ok(match (edit, undo) {
            // Made, then undone; or removed, then redone: the entity goes.
            (Edit::Made(values, entity), true) | (Edit::Removed(values, entity), false) => {
                self.swarm.remove(entity)?;
                if self.chosen == Some(entity) {
                    self.choose(None);
                }
                if undo {
                    Edit::Made(values, entity)
                } else {
                    Edit::Removed(values, entity)
                }
            }
            // Removed, then undone; or made, then redone: the entity comes back, chosen.
            (Edit::Removed(values, old), true) | (Edit::Made(values, old), false) => {
                let entity = self.swarm.create(&values)?;
                self.history.rename(old, entity);
                self.choose(Some(entity));
                if undo {
                    Edit::Removed(values, entity)
                } else {
                    Edit::Made(values, entity)
                }
            }
            (Edit::Moved(entity, from, to), undo) => {
                if !self.swarm.place(entity, if undo { from } else { to }) {
                    return Err("an entity moved is gone".to_owned());
                }
                self.choose(Some(entity));
                Edit::Moved(entity, from, to)
            }
            (Edit::Recoloured(entity, from, to), undo) => {
                if !self.swarm.paint(entity, if undo { from } else { to }) {
                    return Err("an entity coloured again is gone".to_owned());
                }
                self.choose(Some(entity));
                Edit::Recoloured(entity, from, to)
            }
        })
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
            zones: editor::arrange(0, 0, 1.0, OPENING_COLUMNS),
            painted_zones: None,
            columns: OPENING_COLUMNS,
            toolbar: Toolbar::new(),
            list: EntityList::new(),
            inspector: Inspector::new(),
            status: Status::new(),
            chosen: None,
            history: History::new(),
            made: 0,
            pressed_at: None,
            moving: false,
            axis_drag: None,
            finished_move: None,
            editing: Value::default(),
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
            panel: Panel::new(),
            band: Band::new(),
            cursor: None,
            modifiers: ModifiersState::empty(),
            occluded: false,
        })
    }

    /// Composes and presents one image.
    ///
    /// Cost: the zones placed again (a few sums), the layer painted again where something in it
    /// changed, its copy into the image composed, the view or the swarm drawn over it, the
    /// presentation. No allocation, no file, no change of the title but every [`TITLE_PERIOD`].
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
        running.take_made_world()?;
        running.place(extent.width, extent.height, scale);
        running.paint_layer(scale)?;
        running.frame.copy_from(&running.card);
        let view = running.zones.view();
        let view_rect = Rect {
            x: view.left,
            y: view.top,
            width: view.width,
            height: view.height,
        };
        let frame = &mut running.frame;
        if running.pattern == Pattern::Space {
            let chosen_at = running
                .chosen
                .and_then(|entity| running.swarm.read(entity))
                .map(|values| values.position.at);
            let space = &mut running.space;
            running
                .swarm
                .step_and_draw(|swarm| space.draw(frame, view, scale, swarm, chosen_at))?;
        } else {
            running
                .swarm
                .step_and_draw(|swarm| swarm.draw_flat(frame, scale, view_rect))?;
        }
        // What the view shows, for the self-test alone, before anything is drawn over it.
        let fingerprint = (self.self_test.is_some() && running.pattern == Pattern::Space)
            .then(|| space::fingerprint(&running.frame, view));
        // The graph of the times, the square that slides and the cross go over a flat pattern;
        // the view in space keeps to the world (the status bar says the times).
        if running.pattern != Pattern::Space {
            running
                .overlay
                .draw(&mut running.frame, scale, running.period_ms, view_rect);
        }
        let shown = running.presenter.present(running.frame.bytes())?;
        if let Some(test) = self.self_test.as_mut() {
            match shown {
                Shown::Presented => {
                    let surface = running.presenter.extent();
                    let layout = running
                        .zones
                        .check(extent.width, extent.height, scale)
                        .and_then(|()| running.panel.drawn_layout().map_or(Ok(()), |l| l.check()));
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
                        view: fingerprint,
                        list: running.zones.list.is_some(),
                        moving: running.moving,
                        chosen: running.chosen.map(swarm::number),
                        shown: running.inspector.shown(),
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

    /// Plays `action`, whether a key, a button of the panel or a button of the bar of tools asks
    /// it, `source` saying which: one code per action. The band says its command and its answer.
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
                running.columns.right = !running.columns.right;
                Ok(())
            }
            Action::ToggleList => {
                running.columns.list = !running.columns.list;
                Ok(())
            }
            Action::CreateEntity
            | Action::RemoveEntity
            | Action::Undo
            | Action::Redo
            | Action::MoveEntity
            | Action::RecolourEntity
            | Action::RaiseValue
            | Action::LowerValue => running.edit(action),
            Action::ChooseTool | Action::MoveTool => {
                running.moving = action == Action::MoveTool;
                running.axis_drag = None;
                Ok(())
            }
            Action::NextValue => {
                running.editing = running.editing.next();
                running.refresh_inspector();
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
            if let (Some(at), Some(drag)) = (cursor, running.axis_drag) {
                running.follow_axis(drag, at);
            } else if let Some(at) = cursor
                && running.space.dragging()
            {
                let scale = running.window.scale_factor();
                running.space.drag_to(at, scale);
            }
            running.follow_cursor();
        }
    }

    /// The wheel of the mouse, or two fingers on a trackpad, moved by `delta`: over the list, it
    /// scrolls; over the view in space, the camera comes closer (or goes farther).
    fn wheel(&mut self, delta: MouseScrollDelta) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let Some(cursor) = running.cursor else {
            return;
        };
        let lines = match delta {
            MouseScrollDelta::LineDelta(_, lines) => lines,
            MouseScrollDelta::PixelDelta(position) => {
                (position.y / (WHEEL_POINTS_PER_STEP * running.window.scale_factor())) as f32
            }
        };
        if running
            .zones
            .list
            .is_some_and(|list| list.contains(cursor.0, cursor.1))
        {
            let entities = running.swarm.entities();
            running.list.scroll(lines, entities);
        } else if running.pattern == Pattern::Space && running.zones.view().contains(cursor) {
            running.space.camera_mut().approach(lines);
        }
    }

    /// The left button of the mouse went down or up. Down on a button of the bar of tools or of
    /// the panel, it holds it; on a row of the list, it chooses its entity; on the view in space,
    /// it starts a drag that turns the camera, or a click that chooses; on a flat pattern, it
    /// leaves a mark. Up, the drag ends, a click in the view chooses the entity under it, and the
    /// button held plays its action if the mouse is still over it.
    fn left_button(&mut self, event_loop: &ActiveEventLoop, state: ElementState) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        match state {
            ElementState::Pressed => {
                if running.toolbar.hovered().is_some() {
                    running.toolbar.press();
                    return;
                }
                if running.panel.hovered().is_some() {
                    running.panel.press();
                    return;
                }
                let Some(at) = running.cursor else {
                    return;
                };
                if let Some(entity) = running.list.entity_at(at) {
                    running.choose(Some(entity));
                    return;
                }
                if !running.zones.view().contains(at) {
                    return;
                }
                if running.pattern == Pattern::Space {
                    let scale = running.window.scale_factor();
                    running.axis_drag = running.take_axis(at, scale);
                    if running.axis_drag.is_none() {
                        running.space.begin_drag(at);
                        running.pressed_at = Some(at);
                    }
                } else {
                    running.overlay.mark();
                }
            }
            ElementState::Released => {
                running.space.end_drag();
                if let Some(drag) = running.axis_drag.take() {
                    let to = running
                        .swarm
                        .read(drag.entity)
                        .map(|values| values.position.at);
                    if let Some(to) = to.filter(|to| *to != drag.from) {
                        running.finished_move = Some((drag.entity, drag.from, to));
                        self.perform(event_loop, Action::MoveEntity, Source::Mouse);
                    }
                    return;
                }
                if let (Some(from), Some(to)) = (running.pressed_at.take(), running.cursor)
                    && (to.0 - from.0).hypot(to.1 - from.1) <= CLICK_SLOP_PIXELS
                {
                    let picked = running.pick(to);
                    running.choose(picked);
                }
                if let Some(action) = running.toolbar.release() {
                    self.perform(event_loop, action, Source::Tool);
                } else if let Some(action) = running.panel.release() {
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
                let held = self.running.as_ref().and_then(|running| {
                    running
                        .panel
                        .pressed()
                        .or_else(|| running.toolbar.pressed())
                });
                if held != Some(action) {
                    return Err(format!("{action:?} not held once pressed ({held:?} held)"));
                }
                self.left_button(event_loop, ElementState::Released);
                Ok(())
            }
            Gesture::ChooseRow(rank) => {
                let row = self
                    .running
                    .as_ref()
                    .and_then(|running| running.list.row(rank));
                let (point, entity) = row.ok_or_else(|| format!("no row {rank} in the list"))?;
                self.click_entity_at(event_loop, point, entity);
                Ok(())
            }
            Gesture::DragAxis => self.drag_axis(event_loop),
            Gesture::ChooseNearest => {
                let nearest = self.running.as_mut().and_then(Running::nearest_in_view);
                let (point, entity) = nearest.ok_or("no entity in the view")?;
                self.click_entity_at(event_loop, point, entity);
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
                .or_else(|| running.toolbar.middle_of(action))
                .ok_or_else(|| format!("no button {action:?}: neither the panel nor the bar"))?,
            Target::Away | Target::View => running.zones.view().middle(),
        };
        self.cursor_moved(Some(point));
        let hovered = self.running.as_ref().and_then(|running| {
            running
                .panel
                .hovered()
                .or_else(|| running.toolbar.hovered())
        });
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

    /// Presses on the axis x of the entity chosen, two thirds along it, drags along it by half its
    /// length on the screen, releases.
    fn drag_axis(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let handles = self.running.as_mut().and_then(|running| {
            let at = running.swarm.read(running.chosen?)?.position.at;
            running.space.scene(running.zones.view()).axis_handles(at)
        });
        let Some((centre, [Some(end), ..])) = handles else {
            return Err("no axis x of an entity chosen in the view".to_owned());
        };
        let along = (end.0 - centre.0, end.1 - centre.1);
        let (start_x, start_y) = (
            centre.0 + along.0 * 2.0 / 3.0,
            centre.1 + along.1 * 2.0 / 3.0,
        );
        self.cursor_moved(Some((start_x, start_y)));
        self.left_button(event_loop, ElementState::Pressed);
        if self
            .running
            .as_ref()
            .is_none_or(|running| running.axis_drag.is_none())
        {
            return Err("the axis x was not taken".to_owned());
        }
        self.cursor_moved(Some((start_x + along.0 / 2.0, start_y + along.1 / 2.0)));
        self.left_button(event_loop, ElementState::Released);
        Ok(())
    }

    /// Moves the mouse to `point`, presses and releases there, and tells the self-test that the
    /// entity seen there is `entity`.
    fn click_entity_at(
        &mut self,
        event_loop: &ActiveEventLoop,
        point: (f64, f64),
        entity: EntityHandle,
    ) {
        self.cursor_moved(Some(point));
        self.left_button(event_loop, ElementState::Pressed);
        self.left_button(event_loop, ElementState::Released);
        if let Some(test) = self.self_test.as_mut() {
            test.clicked_entity(swarm::number(entity));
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
    /// The mouse of the machine moved, wherever it is: macOS says so even to a window hidden,
    /// which wakes the loop. Nothing to do; the self-test does not count that turn as a spin.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, _: DeviceEvent) {
        if let Some(test) = self.self_test.as_mut() {
            test.woken_by_the_machine();
        }
    }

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
        // The self-test plays the mouse and the keys itself: those of a person at the machine
        // meanwhile would change what it checks.
        let by_hand = matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::CursorMoved { .. }
                | WindowEvent::CursorLeft { .. }
                | WindowEvent::MouseInput { .. }
                | WindowEvent::MouseWheel { .. }
        );
        if by_hand && self.self_test.is_some() {
            return;
        }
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

/// A drag along an axis of the entity chosen: the entity, the axis (its place in
/// [`space::AXIS_DIRECTIONS`]), where the entity was, and where along the axis the mouse took it.
#[derive(Debug, Clone, Copy)]
struct AxisDrag {
    entity: EntityHandle,
    axis: usize,
    from: Vec3,
    grab: f32,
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
