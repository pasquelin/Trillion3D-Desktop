//! The main window of the editor presented by the engine, on the device its render draws on
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/359-editeur-affichage/001-editeur-affichage.md).
//!
//! **Two sides.** The module [`MODULE`], in the host of the engine, off the image: it follows the
//! outputs of `present`, deposits the passes of the painted interface on the graph of the main
//! window, and gives that output to the window. [`MainPresenter`], on the main thread: it hands each
//! image composed to the output, the rectangles changed alone.
//!
//! **From one display to the other.** The editor shows its first image by its own presenter
//! ([`crate::presenter`]), before the engine opened its device. Once the output is there, its images
//! are handed to both; the surface of the engine lies under the other, filled before it is seen.
//! Shown once, it takes over and the own presenter ends. When the output goes (the engine stopped,
//! `present` switched off, no card), the own presenter comes back: the editor is never without a
//! display.
//!
//! **The view in space.** The module also gives the window the views of the render and the output they
//! show on; the window opens the view of its pane there ([`crate::view`]) and hands the entities it
//! shows. The module brings them into the world of the engine, whose main track is paused, and has
//! it play one step: the render reads the world at its steps alone. The window shows the view once
//! those entities are on the card, not before; and when the render cannot draw, the module gives the
//! window the reason, for its log.
//!
//! The other windows (lists, bubbles, palettes, settings) keep their own presenter: the editor lends them
//! to the module `window` as drawn by their program (`WindowPlacement::own_surface`), and the engine
//! gives them no output.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arc_swap::ArcSwapOption;
use objc2_quartz_core::CACurrentMediaTime;
use t3dd_base::{EngineError, ErrorCode, ModuleName, MonotonicClock, NS_PER_MS, Nanos, TrackId};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallTicket, Envelope, Grants, LocalSource, Registry,
    ServiceWaker, Status,
};
use t3dd_controls::canvas::Canvas;
use t3dd_ecs::World;
use t3dd_frame::commands::control_codes::NOT_PAUSED;
use t3dd_metal_bridge::{LayerExtent, MainThreadMarker};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleOpener, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, ServiceRequester, StopContext,
};
use t3dd_present::{
    ChangedAreas, Handed, OutputCounters, OutputFollow, OutputRecord, OutputShared, OutputState,
    PaintedLayer, PresentShared, ViewPlace, painted_alone,
};
use t3dd_render_graph::{RenderGraphState, RenderOutputId};
use t3dd_renderer::{HelperBatch, RenderModule, RenderViews};
use t3dd_settings::FactSet;
use t3dd_shader::{ShaderError, ShaderState};

use crate::app::Wake;
use crate::desk::{SystemWindow, WakeSender};
use crate::handoff::PresentTimes;
use crate::presenter::{Changed, Gpu, KeptTimes, Presenter, Sent, layer};
use crate::swarm::Swarm;
use crate::ui::Rect;
use crate::view::{EngineView, ObjectLists, SceneMirror, ShownObject};

/// The module that gives the main window its output.
pub(crate) const MODULE_NAME: ModuleName = ModuleName("editor_display");

/// The module, as the host of the editor lists it.
pub(crate) static MODULE: DisplayModule = DisplayModule;

/// The output of the main window: given by the module, taken by the window. One window of the
/// process is lent to the engine, so one output is here.
static MAIN: MainOutput = MainOutput {
    output: ArcSwapOption::const_empty(),
    view: ArcSwapOption::const_empty(),
    objects: ArcSwapOption::const_empty(),
    undrawn: ArcSwapOption::const_empty(),
    wake: ArcSwapOption::const_empty(),
    view_came: AtomicBool::new(false),
    capture: ArcSwapOption::const_empty(),
};

/// What the module and the window share.
struct MainOutput {
    output: ArcSwapOption<OutputShared>,
    /// Where the window opens the view of its pane.
    view: ArcSwapOption<ViewSource>,
    /// The entities the window shows, until the module takes them.
    objects: ArcSwapOption<Vec<ShownObject>>,
    /// Why the render draws no view, until the window writes it in its log.
    undrawn: ArcSwapOption<Undrawn>,
    /// What wakes the loop of the window.
    wake: ArcSwapOption<WakeSender>,
    /// Raised when the window has an image to compose for the view; lowered by its loop.
    view_came: AtomicBool,
    /// What a capture of the window takes, as the last image was laid out.
    capture: ArcSwapOption<CaptureShape>,
}

/// A part of an image: its corner, then its width and height, in pixels.
pub(crate) type CaptureArea = ([u32; t3dd_gpu::EXTENT_AXES], [u32; t3dd_gpu::EXTENT_AXES]);

/// What a capture of the main window takes: said by its loop, read by the job of
/// `editor.capture`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CaptureShape {
    /// The pane of the scene, its corner then its width and height, in the pixels of the window;
    /// `None` while another document is in front.
    pub(crate) view: Option<CaptureArea>,
    /// The longest side of the image answered (`editor.capture_side_most`).
    pub(crate) side_most: u32,
}

/// Says where the pane of the scene is in the main window, if it is there, and the longest side of
/// a capture: kept only when one of them changed.
pub(crate) fn say_capture(view: Option<Rect>, side_most: u32) {
    let shape = CaptureShape {
        view: view
            .map(area_of)
            .map(|area| ([area.x, area.y], [area.w, area.h])),
        side_most,
    };
    if MAIN.capture.load().as_deref() != Some(&shape) {
        MAIN.capture.store(Some(Arc::new(shape)));
    }
}

/// Says that the main window shows nothing (covered, put away): its last image is older than what
/// the commands did since, and no capture takes it.
pub(crate) fn say_nothing_shown() {
    if MAIN.capture.load().is_some() {
        MAIN.capture.store(None);
    }
}

/// What a capture of the main window takes; `None` while it shows nothing.
pub(crate) fn capture_shape() -> Option<CaptureShape> {
    MAIN.capture.load().as_deref().copied()
}

/// Where the view of the window is opened, and who is asked once its entities changed.
#[derive(Debug)]
struct ViewSource {
    views: RenderViews,
    output: RenderOutputId,
    service: ServiceRequester,
    /// The window waits for an image of its view.
    waits: AtomicBool,
    /// The render holds the entities of the window on the card.
    filled: AtomicBool,
}

/// Why the render draws no view, as the log of the editor says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Undrawn {
    /// What misses, and why.
    pub(crate) why: String,
    /// What to do; empty when nothing says it.
    pub(crate) remedy: &'static str,
}

impl Undrawn {
    /// `what` the render misses, and the code it was refused by; without one no package gave it,
    /// and the `package` of shaders refused last is why.
    fn new(
        (what, refused): (&str, Option<ErrorCode>),
        package: Option<(&Path, ShaderError, &'static str)>,
    ) -> Self {
        let (why, remedy) = match (refused, package) {
            (Some(code), _) => (format!("{what}: {code}"), ""),
            (None, Some((path, error, remedy))) => (format!("{}: {error}", path.display()), remedy),
            (None, None) => (format!("{what}: {}", ShaderError::UnknownRecipe), ""),
        };
        Self { why, remedy }
    }

    /// Why the render of `world` draws no view on `output`, when it is not a matter of time.
    fn of(world: &World, output: RenderOutputId) -> Option<Self> {
        let undrawn = world.resource::<RenderModule>().ok()?.undrawn(output)?;
        let shader = world.resource::<ShaderState>().ok();
        let package = shader.as_ref().and_then(|shader| shader.last_refusal());
        Some(Self::new(undrawn, package))
    }
}

impl MainOutput {
    /// Gives `output` to the window, which is woken when it is another.
    fn give(&self, output: Option<Arc<OutputShared>>) {
        let before = self.output.swap(output.clone());
        if !same(before.as_ref(), output.as_ref())
            && let Some(wake) = self.wake.load().as_ref()
        {
            // A loop already ended wakes for nothing.
            wake.send(Wake::Presentation);
        }
    }

    /// Gives the window where to open its view, when it is elsewhere than before; then wakes it if
    /// it waits for something of the view.
    fn give_view(
        &self,
        source: Option<(RenderViews, RenderOutputId)>,
        filled: bool,
        service: &ServiceRequester,
    ) {
        let held = self.view.load_full();
        let kept = match (&held, &source) {
            (Some(held), Some((views, output))) => {
                held.output == *output && held.views.is_same(views)
            }
            (None, None) => true,
            _ => false,
        };
        // Shown no more, its view closed by another: the processor draws it again.
        let left = held
            .as_ref()
            .is_some_and(|held| held.filled.swap(filled, Ordering::SeqCst) && !filled);
        // SeqCst, as the window's: the wait it says before it looks for an image is seen here, or
        // it sees the image this service follows. Nothing to show before the entities are there.
        let waited = held
            .filter(|_| filled)
            .is_some_and(|held| held.waits.swap(false, Ordering::SeqCst));
        if !kept {
            self.view.store(source.map(|(views, output)| {
                views.follow_images(service.clone());
                Arc::new(ViewSource {
                    views,
                    output,
                    service: service.clone(),
                    waits: AtomicBool::new(false),
                    filled: AtomicBool::new(filled),
                })
            }));
        }
        if waited || left || !kept {
            self.wake_for_view();
        }
    }

    /// Gives the window why its view is not drawn, for its log; `None` once it is again, and a
    /// reason not written yet never is.
    fn say_undrawn(&self, why: Option<Undrawn>) {
        let said = why.is_some();
        self.undrawn.store(why.map(Arc::new));
        if said {
            self.wake_for_view();
        }
    }

    /// Has the window compose an image.
    fn wake_for_view(&self) {
        if let Some(wake) = self.wake.load().as_ref() {
            self.view_came.store(true, Ordering::Release);
            // A loop already ended wakes for nothing.
            wake.send(Wake::Presentation);
        }
    }
}

/// Whether the window has an image to compose for its view, said once.
pub(crate) fn view_came() -> bool {
    MAIN.view_came.swap(false, Ordering::AcqRel)
}

/// Why the engine draws no view, said once each time the reason changes.
pub(crate) fn undrawn_came() -> Option<Arc<Undrawn>> {
    MAIN.undrawn.swap(None)
}

/// Whether `one` and `other` are the same output, or both none.
fn same(one: Option<&Arc<OutputShared>>, other: Option<&Arc<OutputShared>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (None, None) => true,
        _ => false,
    }
}

/// The definition of the module.
pub(crate) struct DisplayModule;

impl ModuleDefinition for DisplayModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        // The render gives it when it starts and takes it back when it stops: the view of the pane
        // opens or goes then.
        declared.reads_fact(t3dd_settings::fact_names::RENDER_WORKING_COLOR_SPACE);
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Display {
            opener: context.opener().clone(),
            clock: context.clock(),
            following: None,
            deposited: None,
            scene: None,
            filled: false,
            undrawn: None,
            step: MainStep {
                commands: context.shared_commands(),
                source: None,
                playing: false,
                owed: false,
                publication: 0,
            },
        }))
    }
}

/// The module running.
struct Display {
    opener: ModuleOpener,
    clock: MonotonicClock,
    /// The life of `present` it follows, and the lease of that follow.
    following: Option<(Arc<PresentShared>, OutputFollow)>,
    /// The output of the graph its passes were deposited on last.
    deposited: Option<RenderOutputId>,
    /// The entities of the window in the world of the engine; none before the first ones.
    scene: Option<SceneMirror>,
    /// The render held them all on the card since the world of the engine shows in a view: those
    /// that come later join an image already shown.
    filled: bool,
    /// Why the render draws no view, as last given to the window.
    undrawn: Option<Undrawn>,
    step: MainStep,
}

/// Asks the service of the module when an answer comes to its source.
struct AnswerCame(ServiceRequester);

impl ServiceWaker for AnswerCame {
    fn wake(&self) {
        self.0.request();
    }
}

/// The steps the main track plays for the render, one at a time.
struct MainStep {
    commands: Arc<Registry>,
    /// Where the answers come; opened at the first step.
    source: Option<LocalSource>,
    /// A step was asked, and is not over.
    playing: bool,
    /// The render has something to read since the last step asked: the world changed, or a complete
    /// publication is asked.
    owed: bool,
    /// The complete publication of the render a step was owed for last, by its number.
    publication: u64,
}

/// Fixed (structure): how soon the module looks again at a step under way, or asks again one refused
/// for a cause that passes: about an image of a fast screen, and only while a step is
/// under way or owed.
const LOOK_AGAIN_AFTER_NS: u64 = 4 * NS_PER_MS;

/// Fixed (format): the command that plays steps of a paused track, and its arguments: one step.
const STEP: (&str, &str) = ("frame.step", "{\"steps\":1}");

impl MainStep {
    /// Reads what was answered, then asks the step owed once none plays.
    fn serve(&mut self, service: &ServiceRequester) {
        if let Some(source) = &mut self.source {
            while let Some(answer) = source.next_answer(&self.commands) {
                if answer.status != Status::Pending {
                    self.playing = false;
                    self.owed |= is_to_play_again(&answer);
                }
            }
        }
        if !self.owed || self.playing {
            return;
        }
        let source = match &mut self.source {
            Some(source) => source,
            none => match self.commands.open_local_source(
                CallOrigin::Local,
                Grants::interface().grant_all(),
                (AuthorKind::Person, 0),
                Box::new(AnswerCame(service.clone())),
            ) {
                Ok(source) => none.insert(source),
                Err(error) => {
                    t3dd_base::say_error!("t3dd-editor: the view in space: {error}");
                    // Tried again with the next change, not before.
                    self.owed = false;
                    return;
                }
            },
        };
        self.owed = false;
        let (name, args) = STEP;
        match source.call(&self.commands, CallRequest::json(name, args)) {
            CallTicket::Ready(answer) if answer.status != Status::Pending => {
                self.owed = is_to_play_again(&answer);
            }
            CallTicket::Ready(_) | CallTicket::Queued(_) => self.playing = true,
        }
    }

    /// Owes one step to the complete publication `asked` by the render, once: its track is paused, and
    /// nothing else brings it. Zero is none.
    fn follow_publication(&mut self, asked: u64) {
        if asked != 0 && asked != self.publication {
            self.publication = asked;
            self.owed = true;
        }
    }

    /// Whether the render has not read the world as it is: a step plays, or is owed. The module looks
    /// again until then: an answer sent on the thread that read the one before wakes nobody.
    fn is_busy(&self) -> bool {
        self.playing || self.owed
    }

    /// Lets its source go.
    fn close(&mut self) {
        if let Some(source) = self.source.take() {
            // Its registry is the one it opened in: nothing is refused.
            let _ = source.close(&self.commands);
        }
    }
}

/// Whether the step of `answer` is to be played again: refused for a cause that passes, another
/// control holding the track. Says any other refusal; nothing for a track that plays already, whose
/// next step shows what changed.
fn is_to_play_again(answer: &Envelope) -> bool {
    let Some(error) = &answer.error else {
        return false;
    };
    if !error.0.retryable && error.code() != NOT_PAUSED {
        t3dd_base::say_error!("t3dd-editor: the view in space: {error}");
    }
    error.0.retryable
}

impl PreparedModule for Display {
    t3dd_module::installs_as_is!();
}

impl RunningModule for Display {
    t3dd_module::trims_nothing!();

    fn facts_changed(
        &mut self,
        _changed: &[&'static str],
        _facts: &FactSet,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.opener.request_service();
    }

    /// Asked by `present` each time an output is added, made anew or let go, and by the render each
    /// time what it holds or can draw changes: nothing at each lot.
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let Some(present) = t3dd_present::present_outputs(ctx.world) else {
            self.following = None;
            self.deposited = None;
            self.filled = false;
            MAIN.give_view(None, false, &self.opener.service_requester());
            MAIN.give(None);
            return;
        };
        if !self
            .following
            .as_ref()
            .is_some_and(|(held, _)| Arc::ptr_eq(held, &present))
        {
            let follow = present.follow_outputs(self.opener.service_requester());
            self.following = Some((Arc::clone(&present), follow));
        }
        // The main window alone has an output: the editor draws in the others by itself (`own_surface`).
        let main = present.outputs().first().cloned();
        // The failure of a record is its last one, kept once the output started again: its state says
        // what it is now.
        let main = main.filter(|record| record.shared.state() != OutputState::Failed);
        let filled = main.filter(|record| self.fills(record, ctx.world));
        let service = self.opener.service_requester();
        let views = t3dd_renderer::render_views(ctx.world)
            .zip(filled.as_ref().and_then(|record| record.graph));
        if let Some(objects) = MAIN.objects.swap(None) {
            self.bring(ctx.world, &objects);
        }
        // First: the step it owes is asked at once.
        self.follow_render(ctx.world, filled.as_ref().and_then(|record| record.graph));
        self.step.serve(&service);
        MAIN.give_view(views, self.filled, &service);
        MAIN.give(filled.map(|record| record.shared));
    }

    fn service_due(&self) -> Option<Nanos> {
        self.step
            .is_busy()
            .then(|| Nanos(self.clock.now().0.saturating_add(LOOK_AGAIN_AFTER_NS)))
    }

    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        MAIN.give_view(None, false, &self.opener.service_requester());
        MAIN.give(None);
        MAIN.objects.store(None);
        MAIN.undrawn.store(None);
        if self.scene.is_some() {
            self.bring(context.world(), &[]);
        }
        self.step.close();
    }
}

impl Display {
    /// Makes `world` hold `objects`, for the next step.
    fn bring(&mut self, world: &mut World, objects: &[ShownObject]) {
        let scene = match &mut self.scene {
            Some(scene) => Ok(scene),
            none => SceneMirror::new(world).map(|scene| none.insert(scene)),
        };
        let followed = scene.and_then(|scene| scene.follow(world, objects));
        self.step.owed |= followed.unwrap_or_else(|error| {
            t3dd_base::say_error!("t3dd-editor: the view in space: {error}");
            // The other objects are there all the same.
            true
        });
    }

    /// Reads what the render of `world` holds of the entities, and why it draws no view.
    fn follow_render(&mut self, world: &World, output: Option<RenderOutputId>) {
        let render = world.resource::<RenderModule>().ok();
        let shown = render.as_ref().and_then(|render| {
            let mut scenes = render.scenes().iter();
            scenes.find(|scene| scene.world == TrackId::MAIN)
        });
        // The scene of the render leaves with its last view: the next one fills again.
        self.filled &= shown.is_some();
        if let Some(scene) = shown {
            self.step.follow_publication(scene.publication_asked);
        }
        // Not at rest first: a world that moves is never still.
        if !self.filled
            && let (Some(scene), Some(render)) = (&self.scene, &render)
        {
            self.filled = render.holds_scene(TrackId::MAIN, scene.objects());
        }
        let undrawn = output.and_then(|output| Undrawn::of(world, output));
        if self.undrawn != undrawn {
            self.undrawn.clone_from(&undrawn);
            MAIN.say_undrawn(undrawn);
        }
    }

    /// Whether the graph of `record` carries the passes of the interface, deposited on it here when
    /// it is a new one; `false` until it is open, or when they are refused.
    fn fills(&mut self, record: &OutputRecord, world: &World) -> bool {
        let Some(graph) = record.graph else {
            return false;
        };
        if self.deposited == Some(graph) {
            return true;
        }
        let Ok(state) = world.resource::<RenderGraphState>() else {
            return false;
        };
        let set = match painted_alone(&record.shared) {
            Ok(set) => set,
            Err(error) => {
                t3dd_base::say_error!("t3dd-editor: the passes of the main window: {error}");
                return false;
            }
        };
        if state.graphs.sink().deposit(graph, set).is_err() {
            // The queue is full, a cause that passes: given again at the next service.
            self.opener.request_service();
            return false;
        }
        self.deposited = Some(graph);
        true
    }
}

/// What presents the main window: the engine once it shows it, the editor itself otherwise.
/// Dropped, it lets the output go.
#[derive(Debug)]
pub(crate) struct MainPresenter {
    /// Its own presenter: until the engine shows the window, and again once it no longer does.
    own: Option<Presenter>,
    engine: Option<EngineScreen>,
    /// The pixels of the largest screen, for an own presenter made again.
    largest_pixels: usize,
    /// The size of the images asked last.
    extent: LayerExtent,
    /// The images presented by those that ended.
    presented_before: u64,
    /// The times kept by the own presenter that ended.
    kept: KeptTimes,
    /// What the engine was sent, added to what the own presenters that ended sent.
    sent: Sent,
    /// The view of the pane of the scene, drawn by the engine.
    view: EngineView,
    lists: ObjectLists,
    /// Where the entities were given last, and the edits of the world then.
    given: Option<(Arc<ViewSource>, u64)>,
}

/// The output of the engine a window hands its images to.
#[derive(Debug)]
struct EngineScreen {
    shared: Arc<OutputShared>,
    layer: PaintedLayer,
    /// The images it had presented when it took over.
    presented_at_first: u64,
    /// Whether the last image composed did not reach it: it is asked again, and the engine shows the
    /// window only once it took it.
    behind: bool,
}

impl EngineScreen {
    /// The painter of `shared`, waking the loop by `wake`; `None` while another holds it.
    fn open(shared: Arc<OutputShared>, wake: WakeSender) -> Option<Self> {
        let waker = Box::new(move || {
            // A loop already ended wakes for nothing.
            wake.send(Wake::Presentation);
        });
        let layer = PaintedLayer::open(&shared, waker)?;
        Some(Self {
            shared,
            layer,
            presented_at_first: 0,
            behind: false,
        })
    }

    /// The images it presented so far.
    fn presented_in_all(&self) -> u64 {
        OutputCounters::read(&self.shared.counters.presented)
    }

    /// Whether it takes an image of `extent` now; when not, the loop is woken once it may.
    fn ready(&self, extent: LayerExtent) -> bool {
        self.layer.target().is_some_and(|target| {
            target.format == t3dd_gpu::TextureFormat::Bgra8Unorm
                && target.extent == [extent.width, extent.height]
        }) && self.layer.ready()
    }

    /// Whether it asks an image though nothing changed: its output holds none yet, or it missed the
    /// last one.
    fn asks(&self, extent: LayerExtent) -> bool {
        (self.behind || self.layer.target().is_some_and(|target| target.fresh))
            && self.ready(extent)
    }

    /// Whether it may show the window alone: an image of its output is on the screen, and it took
    /// the last one composed, which its next refresh shows.
    fn takes_over(&self) -> bool {
        !self.behind && self.layer.shown()
    }

    /// Hands `image`, `changed` since the last one it took: what it sent, or `None` when it could
    /// not take it. No allocation, no wait.
    fn hand(
        &mut self,
        image: &Canvas,
        changed: &Changed,
        view: Option<&ViewPlace>,
    ) -> Option<(usize, Option<usize>)> {
        let mut areas = ChangedAreas::none();
        if changed.is_whole() {
            areas.set_whole();
        }
        for rect in changed.areas() {
            areas.add(area_of(*rect));
        }
        if areas.is_empty() {
            // An image that changed nothing is still paced by the screen: one pixel, sent again.
            areas.add(t3dd_present::Area::new(0, 0, 1, 1));
        }
        let (mut bytes, mut count) = (0, 0);
        let extent = [image.width(), image.height()];
        let handed = self
            .layer
            .hand(extent, &areas, view, &mut |area, row_bytes, rows| {
                count += 1;
                let numbers = (
                    i64::from(area.x),
                    i64::from(area.y),
                    i64::from(area.w),
                    i64::from(area.h),
                );
                bytes += copy_rows(image, numbers, row_bytes, rows);
            });
        (handed == Handed::Taken).then_some((bytes, (!changed.is_whole()).then_some(count)))
    }
}

/// Copies the rows of `area` of `image` into `rows`, one every `row_bytes`: the bytes copied.
fn copy_rows(
    image: &Canvas,
    (x, y, w, h): (i64, i64, i64, i64),
    row_bytes: usize,
    rows: &mut [u8],
) -> usize {
    let mut copied = 0;
    for (line, place) in (y..y + h).zip(rows.chunks_mut(row_bytes.max(1))) {
        image.rows_of((x, line, w, 1), &mut |row| {
            if let Some(place) = place.get_mut(..row.len()) {
                place.copy_from_slice(row);
                copied += row.len();
            }
        });
    }
    copied
}

/// `rect` in the pixels of an output, what lies before its first pixel cut.
pub(crate) fn area_of(rect: Rect) -> t3dd_present::Area {
    let side = |value: i64| u32::try_from(value.max(0)).unwrap_or(u32::MAX);
    let (left, top) = (rect.x.max(0), rect.y.max(0));
    t3dd_present::Area::new(
        side(left),
        side(top),
        side(rect.x.saturating_add(rect.w) - left),
        side(rect.y.saturating_add(rect.h) - top),
    )
}

impl MainPresenter {
    /// The presenter of the main window, shown by `own` until the engine shows it.
    pub(crate) fn new(own: Presenter, largest_pixels: usize, gpu: &Gpu) -> Self {
        MAIN.wake.store(Some(Arc::new(gpu.wake())));
        Self {
            extent: own.extent(),
            own: Some(own),
            engine: None,
            largest_pixels,
            presented_before: 0,
            kept: KeptTimes::default(),
            sent: Sent::default(),
            view: EngineView::default(),
            lists: ObjectLists::default(),
            given: None,
        }
    }

    /// Follows the pane of the scene, `shown` in the pixels of the window, `None` while the engine
    /// is not to draw it, seen from `camera`. Where the engine shows it under the interface; `None`
    /// until it has an image of it, with the entities given: the loop is woken then.
    pub(crate) fn follow_view(
        &mut self,
        shown: Option<Rect>,
        camera: &crate::space::Camera,
    ) -> Option<ViewPlace> {
        let source = MAIN.view.load();
        let source = source.as_ref()?;
        // Its own presenter shows what the processor painted alone.
        let shown = shown.filter(|_| self.own.is_none());
        // SeqCst: said before the image is looked for ([`MainOutput::give_view`]).
        source.waits.store(shown.is_some(), Ordering::SeqCst);
        let pane = shown.map(|view| (source.output, area_of(view)));
        let place = self
            .view
            .follow(&source.views, pane, &camera.into())
            .filter(|_| source.filled.load(Ordering::SeqCst));
        if place.is_some() {
            source.waits.store(false, Ordering::SeqCst);
        }
        place
    }

    /// Lays `aids` over the view the engine draws, once [`Self::follow_view`] opened it.
    pub(crate) fn lay_aids(&mut self, aids: &[HelperBatch]) {
        if let Some(source) = MAIN.view.load().as_ref() {
            self.view.lay(&source.views, aids);
        }
    }

    /// Gives the engine the entities `swarm` shows, when they changed since the last time: `again`
    /// for another world. Allocates nothing once warm.
    pub(crate) fn give_scene(&mut self, swarm: &mut Swarm, again: bool) -> Result<(), String> {
        let source = MAIN.view.load();
        let Some(source) = source.as_ref().filter(|_| self.own.is_none()) else {
            return Ok(());
        };
        let edits = swarm.changes();
        let known = self
            .given
            .as_ref()
            .is_some_and(|(held, seen)| Arc::ptr_eq(held, source) && *seen == edits);
        if known && !again && !swarm.moving() {
            return Ok(());
        }
        let list = self.lists.filled(|objects| {
            swarm.visit(|entity, seen| objects.extend(ShownObject::try_from((entity, &seen))))
        })?;
        MAIN.objects.store(Some(list));
        source.service.request();
        self.given = Some((Arc::clone(source), edits));
        Ok(())
    }

    /// Follows the display of `window`, the main one, never waiting but to end an own presenter: the
    /// output of the engine taken once it is there, the own presenter ended once that output is
    /// shown, made again once it is gone.
    pub(crate) fn follow(
        &mut self,
        gpu: &mut Gpu,
        window: &SystemWindow,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        let output = MAIN.output.load();
        if !same(
            self.engine.as_ref().map(|engine| &engine.shared),
            output.as_ref(),
        ) {
            if let Some(engine) = self.engine.take()
                && self.own.is_none()
            {
                self.presented_before += engine.presented_in_all() - engine.presented_at_first;
                self.own = Some(self.own_again(gpu, window, main)?);
            }
            self.engine = output
                .as_ref()
                .and_then(|output| EngineScreen::open(Arc::clone(output), gpu.wake()));
        }
        if let Some(own) = self.own.as_mut() {
            own.follow(gpu, main)?;
            self.extent = own.extent();
        } else {
            gpu.give_back_retired();
        }
        if let Some(engine) = self.engine.as_mut()
            && engine.takes_over()
            && let Some(own) = self.own.take()
        {
            engine.presented_at_first = engine.presented_in_all();
            self.presented_before += own.times().presented;
            self.sent = self.sent.after(own.sent());
            self.kept.add(own.close_keeping_times(gpu)?);
        }
        Ok(())
    }

    /// An own presenter of `window`, whose first image is whole.
    fn own_again(
        &self,
        gpu: &mut Gpu,
        window: &SystemWindow,
        main: MainThreadMarker,
    ) -> Result<Presenter, String> {
        let size = (self.extent, self.largest_pixels);
        Presenter::new(gpu, window, size, &layer(true), main)
    }

    /// Whether an image is asked though nothing changed: the output of the engine holds none yet,
    /// or the own presenter was just made.
    pub(crate) fn asks_image(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|engine| engine.asks(self.extent))
            || self.own.as_ref().is_some_and(|own| own.sent().images == 0)
    }

    /// Asks the images at `extent` pixels: the surface of the engine follows the window by itself.
    pub(crate) fn resize(
        &mut self,
        gpu: &mut Gpu,
        (extent, screen): (LayerExtent, Option<usize>),
    ) -> Result<(), String> {
        self.extent = extent;
        match self.own.as_mut() {
            Some(own) => own.resize(gpu, (extent, screen)),
            None => Ok(()),
        }
    }

    /// The size of the images asked.
    pub(crate) fn extent(&self) -> LayerExtent {
        self.extent
    }

    /// The size its surface took last.
    #[cfg(feature = "self-test")]
    pub(crate) fn taken(&self) -> LayerExtent {
        if let Some(own) = &self.own {
            return own.taken();
        }
        self.engine
            .as_ref()
            .and_then(|engine| engine.layer.target())
            .map_or(self.extent, |target| LayerExtent {
                width: target.extent[0],
                height: target.extent[1],
            })
    }

    /// Follows the screen of its window, of period `period_ms`: the engine reads it by itself.
    pub(crate) fn follow_screen(
        &mut self,
        period_ms: f32,
        main: MainThreadMarker,
    ) -> Result<(), String> {
        match self.own.as_mut() {
            Some(own) => own.follow_screen(period_ms, main),
            None => Ok(()),
        }
    }

    /// Takes `period_ms` as the period of a screen that gives none.
    pub(crate) fn set_assumed_period_ms(&mut self, period_ms: f32) {
        if let Some(own) = self.own.as_mut() {
            own.set_assumed_period_ms(period_ms);
        }
    }

    /// Whether an image can be handed over now; when not, the loop is woken when it can. The one
    /// that shows the window decides.
    pub(crate) fn ready(&mut self, gpu: &Gpu, paced: bool) -> bool {
        match (self.own.as_mut(), self.engine.as_ref()) {
            (Some(own), _) => own.ready(gpu, paced),
            (None, Some(engine)) => engine.ready(self.extent),
            (None, None) => false,
        }
    }

    /// Hands `image` over, `changed` since the one before, the view of the engine in `view`: whether
    /// the one that shows the window took it.
    pub(crate) fn present_changed(
        &mut self,
        gpu: &mut Gpu,
        (image, changed): (&Canvas, &Changed),
        view: Option<&ViewPlace>,
    ) -> Result<bool, String> {
        if let Some(own) = self.own.as_mut() {
            // Not shown yet, the engine takes each image whole; one it could not take is asked again
            // (`EngineScreen::asks`), so that the window never stays on an older image.
            if let Some(engine) = self.engine.as_mut() {
                engine.behind = !engine.ready(self.extent)
                    || engine.hand(image, &Changed::whole(), None).is_none();
            }
            return own.present_changed(gpu, image, changed);
        }
        let Some((bytes, areas)) = self
            .engine
            .as_mut()
            .and_then(|engine| engine.hand(image, changed, view))
        else {
            return Ok(false);
        };
        self.sent = Sent {
            images: self.sent.images + 1,
            bytes: self.sent.bytes + bytes as u64,
            last_bytes: bytes,
            last_areas: areas,
            last_handed_at: CACurrentMediaTime(),
        };
        Ok(true)
    }

    /// Says to the engine what came before the image presented next: its own presenter measures nothing
    /// of it.
    pub(crate) fn say_lead(&self, lead: t3dd_present::Lead) {
        if let Some(engine) = &self.engine {
            engine.layer.say_lead(lead);
        }
    }

    /// What was sent so far.
    pub(crate) fn sent(&self) -> Sent {
        match &self.own {
            Some(own) => self.sent.after(own.sent()),
            None => self.sent,
        }
    }

    /// What was measured of its presentations: the waits, for the own presenter alone.
    pub(crate) fn times(&self) -> PresentTimes {
        let mut times = self.own.as_ref().map(Presenter::times).unwrap_or_default();
        times.presented += self.presented_before;
        if self.own.is_none()
            && let Some(engine) = &self.engine
        {
            times.presented += engine.presented_in_all() - engine.presented_at_first;
        }
        times
    }

    /// The window closes: the output let go, the own presenter ended, the times it kept.
    pub(crate) fn close_keeping_times(self, gpu: &mut Gpu) -> Result<KeptTimes, String> {
        let Self {
            own,
            engine,
            mut kept,
            mut view,
            ..
        } = self;
        if let Some(source) = MAIN.view.load().as_ref() {
            view.close(&source.views);
        }
        drop(engine);
        if let Some(own) = own {
            kept.add(own.close_keeping_times(gpu)?);
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::own_registry;

    /// The log names the package refused and what to do; without one, the pipeline that misses.
    /// Fault to see failing: the code of the pipeline alone, the package never named.
    #[test]
    fn why_the_view_is_not_drawn_names_the_package() {
        let missing = ("render.visibility", None);
        let alone = Undrawn::new(missing, None);
        let said = ShaderError::UnknownRecipe;
        assert_eq!(alone.why, format!("render.visibility: {said}"));
        assert!(alone.remedy.is_empty());
        let (path, error) = (Path::new("shaders/render"), ShaderError::NoDevice);
        let refused = Undrawn::new(missing, Some((path, error, "sign it again")));
        assert_eq!(refused.why, format!("shaders/render: {error}"));
        assert_eq!(refused.remedy, "sign it again");
    }

    /// Each complete publication the render asks is owed one step, and one only: neither the same read
    /// again nor none owes another. Fault to see failing: a step owed as long as one is asked, played
    /// every few milliseconds at rest.
    #[test]
    fn a_publication_asked_is_owed_one_step() {
        let commands = own_registry(1).unwrap_or_else(|error| panic!("the registry: {error}"));
        let mut step = MainStep {
            commands,
            source: None,
            playing: false,
            owed: false,
            publication: 0,
        };
        let owed = [0, 1, 1, 0, 4, 4].map(|asked| {
            step.follow_publication(asked);
            core::mem::take(&mut step.owed)
        });
        assert_eq!(owed, [false, true, false, false, true, false]);
    }

    /// A rectangle of the interface that begins before the window keeps its part inside. Fault seen
    /// failing: its size kept, its corner moved.
    #[test]
    fn a_rectangle_is_cut_at_the_first_pixel() {
        let rect = Rect {
            x: -4,
            y: 3,
            w: 10,
            h: 5,
        };
        assert_eq!(area_of(rect), t3dd_present::Area::new(0, 3, 6, 5));
        let out = Rect {
            x: -9,
            y: 0,
            w: 5,
            h: 5,
        };
        assert!(area_of(out).is_empty());
    }

    /// The rows go one every step of the ring, the bytes between them untouched. Fault seen failing:
    /// the rows packed.
    #[test]
    fn the_rows_follow_the_step_of_the_ring() {
        let mut image = Canvas::with_capacity(12);
        image.resize_filled(4, 3, [7; 4]);
        let mut rows = vec![0xAA_u8; 32 + 8];
        let copied = copy_rows(&image, (1, 0, 2, 2), 32, &mut rows);
        assert_eq!(copied, 16);
        assert!(rows[8..32].iter().all(|byte| *byte == 0xAA));
        assert!(rows[32..].iter().all(|byte| *byte == 7));
    }
}
