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
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use arc_swap::ArcSwapOption;
use objc2_quartz_core::CACurrentMediaTime;
use t3dd_base::{EngineError, ErrorCode, ModuleName, MonotonicClock, Nanos, RawHandle, TrackId};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallTicket, CommandError, Envelope, Grants, LocalSource,
    Registry, ServiceWaker, Status,
};
use t3dd_controls::canvas::Canvas;
use t3dd_ecs::World;
use t3dd_frame::commands::StepResult;
use t3dd_frame::commands::control_codes::{CONTROL_SUPERSEDED, NOT_PAUSED};
use t3dd_gpu::TextureId;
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
use t3dd_renderer::{HelperBatch, RenderModule, RenderViews, ViewOutputId};
use t3dd_settings::FactSet;
use t3dd_shader::{ShaderError, ShaderState};

use crate::app::Wake;
use crate::ask_again::AskAgain;
use crate::desk::{SystemWindow, WakeSender};
use crate::handoff::PresentTimes;
use crate::labels::{Label, Language};
use crate::presenter::{Changed, Gpu, KeptTimes, Presenter, Sent, layer};
use crate::settings::EngineHostSettings;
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
    scene_given: AtomicU64::new(0),
    scene_read: AtomicU64::new(0),
    capture_asked: AtomicU64::new(0),
    capture_given: ArcSwapOption::const_empty(),
    ask_again_ms: AtomicU32::new(EngineHostSettings::ASK_AGAIN_MS_DEFAULT),
    step_look_ms: AtomicU32::new(EngineHostSettings::STEP_LOOK_MS_DEFAULT),
};

/// What the module and the window share.
struct MainOutput {
    output: ArcSwapOption<OutputShared>,
    /// Where the window opens the view of its pane.
    view: ArcSwapOption<ViewSource>,
    /// The entities the window shows, until the module takes them.
    objects: ArcSwapOption<Vec<ShownObject>>,
    /// Why the render draws no view, as long as it does not.
    undrawn: ArcSwapOption<Undrawn>,
    /// What wakes the loop of the window.
    wake: ArcSwapOption<WakeSender>,
    /// Raised when the window has an image to compose for the view; lowered by its loop.
    view_came: AtomicBool,
    /// What a capture of the window takes, as the last image was laid out.
    capture: ArcSwapOption<CaptureShape>,
    /// The times the window gave its entities.
    scene_given: AtomicU64,
    /// The last of them the render holds and draws.
    scene_read: AtomicU64,
    /// The images asked by the captures, each by its number.
    capture_asked: AtomicU64,
    /// The image composed for the last one.
    capture_given: ArcSwapOption<ComposedImage>,
    /// How long the module waits before it asks again what it was refused
    /// (`editor.engine_host.ask_again_ms`).
    ask_again_ms: AtomicU32,
    /// How soon it looks again at a step under way, or asks again one another control kept from
    /// the track: only while a step is under way or owed (`editor.engine_host.step_look_ms`).
    step_look_ms: AtomicU32,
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
    /// How long the last change is waited for, in milliseconds (`editor.capture_wait_ms`).
    pub(crate) wait_ms: u32,
}

/// An image the window composed for a capture, and handed to the engine.
#[derive(Clone, Copy, Debug)]
struct ComposedImage {
    /// The last capture that asked it.
    asked: u64,
    /// Its number among the images painted for the window.
    number: u64,
    output: CapturedOutput,
    /// The entities the window had given, when the engine draws them; `None` for a view the processor
    /// draws, composed in the image.
    scene: Option<u64>,
}

/// The output of the window that a capture reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CapturedOutput {
    pub(crate) texture: TextureId,
    /// Its size, in pixels.
    pub(crate) size: [u32; t3dd_gpu::EXTENT_AXES],
    /// The pane of the scene in it, while no other document is in front.
    pub(crate) view: Option<CaptureArea>,
}

/// A capture under way: the window composes an image of what the commands did, then a second once the
/// card ran the first. An image of the engine begun before the first one was composed may show the
/// view as it was before; none begun after it does.
#[derive(Debug)]
pub(crate) struct CaptureWait {
    /// The image asked of the window.
    asked: u64,
    /// Whether it is the second.
    second: bool,
    until: Instant,
}

impl CaptureWait {
    /// Asks the first image of the window, waited for `most` at most.
    pub(crate) fn start(most: Duration) -> Self {
        Self::of(&MAIN, Instant::now(), most)
    }

    /// What the output of the window holds once it shows what the commands did before
    /// [`Self::start`]; `None` until then.
    pub(crate) fn look(&mut self) -> Option<CapturedOutput> {
        self.look_in(&MAIN, |image| {
            let shared = MAIN.output.load();
            let shared = shared.as_ref()?;
            let (texture, _) = shared.output()?;
            (texture == image.output.texture).then(|| shared.holds_painted(texture, image.number))
        })
    }

    /// Asks both images again: the output read is gone, its window resized.
    pub(crate) fn again(&mut self) {
        self.asks_again(&MAIN);
    }

    fn asks_again(&mut self, main: &MainOutput) {
        self.asked = main.ask_capture();
        self.second = false;
    }

    /// Whether it waited as long as it may.
    pub(crate) fn is_late(&self) -> bool {
        Instant::now() >= self.until
    }

    fn of(main: &MainOutput, now: Instant, most: Duration) -> Self {
        Self {
            asked: main.ask_capture(),
            second: false,
            until: now + most,
        }
    }

    /// As [`Self::look`], in `main`, `ran` saying whether the card ran an image; `None` for one whose
    /// output was made again, or is gone: nothing shows it any more, both images are asked again.
    fn look_in(
        &mut self,
        main: &MainOutput,
        ran: impl Fn(&ComposedImage) -> Option<bool>,
    ) -> Option<CapturedOutput> {
        let given = main.capture_given.load();
        let Some(image) = given.as_ref().filter(|image| image.asked >= self.asked) else {
            // Not composed, or not taken: the window had no output of its size, one being resized.
            main.wake_for_view();
            return None;
        };
        let Some(ran) = ran(image) else {
            self.asks_again(main);
            return None;
        };
        let read = main.scene_read.load(Ordering::SeqCst);
        if image.scene.is_some_and(|scene| scene > read) || !ran {
            return None;
        }
        if self.second {
            return Some(image.output);
        }
        self.second = true;
        self.asked = main.ask_capture();
        None
    }
}

/// Says where the pane of the scene is in the main window, if it is there, and the longest side of
/// a capture: kept only when one of them changed.
pub(crate) fn say_capture(view: Option<Rect>, (side_most, wait_ms): (u32, u32)) {
    let shape = CaptureShape {
        view: view
            .map(area_of)
            .map(|area| ([area.x, area.y], [area.w, area.h])),
        side_most,
        wait_ms,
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
    /// The render draws the grid, the outline and the handles too.
    aids: AtomicBool,
    /// The view the window opened there, as a word; zero while none is.
    opened: AtomicU64,
}

impl ViewSource {
    /// Closes the view the window opened there: the module no longer gives it, and a window that
    /// composes no image (covered, put away) would leave the scene on the card.
    fn close_view(&self) {
        let opened = RawHandle::from_word(self.opened.swap(0, Ordering::SeqCst));
        if let Some(view) = opened.map(ViewOutputId::from_raw) {
            // Closed by the window meanwhile: nothing left to close.
            let _ = self.views.close_view(view);
        }
    }
}

/// What the render draws of what the window gave it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Drawn {
    /// Its entities, all on the card.
    scene: bool,
    /// The grid, the outline and the handles.
    aids: bool,
}

/// Why the render draws no view, as the log of the editor says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Undrawn {
    /// What misses, and why.
    pub(crate) why: String,
    /// What to do; empty when nothing says it.
    pub(crate) remedy: &'static str,
    /// Whether the editor asks again by itself.
    pub(crate) again: bool,
}

impl Undrawn {
    /// The engine refused, for `why`, what brings the view: it is asked again.
    pub(crate) fn refused(why: &str) -> Self {
        Self {
            why: why.to_owned(),
            remedy: "",
            again: true,
        }
    }

    /// Writes in `out` why, then what to do or what the editor does.
    pub(crate) fn say(&self, out: &mut String, language: Language) {
        out.push_str(&self.why);
        let again = self.again.then(|| Label::EngineAskedAgain.text(language));
        for sentence in [Some(self.remedy), again].into_iter().flatten() {
            if !sentence.is_empty() {
                out.push_str(if out.ends_with('.') { " " } else { ". " });
                out.push_str(sentence);
            }
        }
    }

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
        Self {
            why,
            remedy,
            again: false,
        }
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
        drawn: Drawn,
        service: &ServiceRequester,
    ) {
        let filled = drawn.scene;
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
        // What the pointer can take changed: looked at again.
        let aids = held
            .as_ref()
            .is_some_and(|held| held.aids.swap(drawn.aids, Ordering::SeqCst) != drawn.aids);
        // SeqCst, as the window's: the wait it says before it looks for an image is seen here, or
        // it sees the image this service follows. Nothing to show before the entities are there.
        let waited = held
            .as_ref()
            .filter(|_| filled)
            .is_some_and(|held| held.waits.swap(false, Ordering::SeqCst));
        if !kept {
            if let Some(held) = &held {
                held.close_view();
            }
            self.view.store(source.map(|(views, output)| {
                views.follow_images(service.clone());
                Arc::new(ViewSource {
                    views,
                    output,
                    service: service.clone(),
                    waits: AtomicBool::new(false),
                    filled: AtomicBool::new(filled),
                    aids: AtomicBool::new(drawn.aids),
                    opened: AtomicU64::new(0),
                })
            }));
        }
        if waited || left || aids || !kept {
            self.wake_for_view();
        }
    }

    /// Gives the window why its view is not drawn, for it to say; `None` once it is again.
    fn say_undrawn(&self, why: Option<Undrawn>) {
        self.undrawn.store(why.map(Arc::new));
        self.wake_for_view();
    }

    /// Asks the window an image for a capture: its number.
    fn ask_capture(&self) -> u64 {
        let asked = self.capture_asked.fetch_add(1, Ordering::SeqCst) + 1;
        self.wake_for_view();
        asked
    }

    /// The capture that waits for an image of the window which shows the entities `scene`; `None` when
    /// it has one: an image composed since would only be waited for again.
    fn capture_waits(&self, scene: Option<u64>) -> Option<u64> {
        let asked = self.capture_asked.load(Ordering::SeqCst);
        let given = self.capture_given.load();
        let has = given.as_ref().map_or(asked == 0, |image| {
            image.asked >= asked && image.scene.is_some() == scene.is_some()
        });
        (!has).then_some(asked)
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

/// Why the engine draws no view, as long as it does not.
pub(crate) fn undrawn() -> Option<Arc<Undrawn>> {
    MAIN.undrawn.load_full()
}

/// Says how long the module waits before it asks again what it was refused, and before it looks
/// again at a step under way, in milliseconds.
pub(crate) fn say_ask_again(millis: u32, step_look_ms: u32) {
    MAIN.ask_again_ms.store(millis, Ordering::Relaxed);
    MAIN.step_look_ms.store(step_look_ms, Ordering::Relaxed);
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
                asking: AskAgain::default(),
                asked_with: 0,
                read: 0,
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
    /// What refused the last step asked, or the source it is asked by: owed still, and asked again.
    asking: AskAgain,
    /// The last time the window gave its entities that the world held as the step was asked.
    asked_with: u64,
    /// The last of those times the render read.
    read: u64,
}

/// Fixed (format): the command that plays steps of a paused track, and its arguments: one step.
const STEP: (&str, &str) = ("frame.step", "{\"steps\":1}");

impl MainStep {
    /// Reads what was answered, then asks the step owed once none plays; what was refused, once
    /// `again` passed. The world holds the entities the window gave last the time `brought`.
    fn serve(&mut self, service: &ServiceRequester, again: Duration, brought: u64) {
        while let Some(answer) = self
            .source
            .as_mut()
            .and_then(|source| source.next_answer(&self.commands))
        {
            if answer.status != Status::Pending {
                self.playing = false;
                self.answered(&answer, again);
            }
        }
        if !self.owed && !self.playing {
            self.read = brought;
        }
        if !self.owed || self.playing || !self.asking.is_due(Instant::now()) {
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
                    self.refused(error.to_string(), again);
                    return;
                }
            },
        };
        self.owed = false;
        let (name, args) = STEP;
        self.asked_with = brought;
        match source.call(&self.commands, CallRequest::json(name, args)) {
            CallTicket::Ready(answer) if answer.status != Status::Pending => {
                self.answered(&answer, again);
            }
            CallTicket::Ready(_) | CallTicket::Queued(_) => self.playing = true,
        }
    }

    /// Takes the end of a step: one not played stays owed.
    fn answered(&mut self, answer: &Envelope, again: Duration) {
        let played = answer
            .result_as::<StepResult>()
            .map(|result| result.steps_played);
        let end = StepEnd::of(played, answer.error.as_ref());
        let why = answer.error.as_ref().map(ToString::to_string);
        self.ended(end, why.unwrap_or_default(), again);
    }

    /// Follows the `end` of the step asked last, refused for `why`.
    fn ended(&mut self, end: StepEnd, why: String, again: Duration) {
        match end {
            // What came since waits for the next step: a world that moves is read all the same.
            StepEnd::Read => {
                self.asking.granted();
                self.read = self.asked_with;
            }
            StepEnd::Owed => self.owed = true,
            StepEnd::Refused => {
                self.owed = true;
                self.refused(why, again);
            }
        }
    }

    /// The step owed is refused for `why`: said, and asked again after `again`.
    fn refused(&mut self, why: String, again: Duration) {
        if self.asking.refused(why, again) {
            let why = self.asking.why().unwrap_or_default();
            t3dd_base::say_error!("t3dd-editor: the view in space: {why}");
        }
    }

    /// How long until the module looks again at the step: until then, an answer sent on the thread
    /// that read the one before wakes nobody. None once the render read the world as it is.
    fn looks_again_after(&self, now: Instant, look: Duration) -> Option<Duration> {
        let refused = self.asking.at().filter(|at| !self.playing && *at > now);
        (self.playing || self.owed).then(|| refused.map_or(look, |at| at - now))
    }

    /// Owes one step to the complete publication `asked` by the render, once: its track is paused, and
    /// nothing else brings it. Zero is none.
    fn follow_publication(&mut self, asked: u64) {
        if asked != 0 && asked != self.publication {
            self.publication = asked;
            self.owed = true;
        }
    }

    /// Lets its source go.
    fn close(&mut self) {
        if let Some(source) = self.source.take() {
            // Its registry is the one it opened in: nothing is refused.
            let _ = source.close(&self.commands);
        }
    }
}

/// What became of a step asked for the render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepEnd {
    /// The render read the world, or reads it at the next step of a track that plays already.
    Read,
    /// Nothing was played, for a cause that passes: the step is owed still.
    Owed,
    /// Refused for a cause that does not pass at once.
    Refused,
}

impl StepEnd {
    /// The end that `steps_played` or `error` says: another control that held the track, a pause
    /// come before the step or during it, leave the step to play.
    fn of(steps_played: Option<u64>, error: Option<&CommandError>) -> Self {
        match error {
            None if steps_played == Some(0) => Self::Owed,
            None => Self::Read,
            Some(error) if error.code() == NOT_PAUSED => Self::Read,
            Some(error) if error.0.retryable || error.code() == CONTROL_SUPERSEDED => Self::Owed,
            Some(_) => Self::Refused,
        }
    }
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
            MAIN.give_view(None, Drawn::default(), &self.opener.service_requester());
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
        // Read first: the entities taken are those of that time, or later ones.
        let given = MAIN.scene_given.load(Ordering::SeqCst);
        if let Some(objects) = MAIN.objects.swap(None) {
            self.bring(ctx.world, &objects);
        }
        // First: the step it owes is asked at once.
        self.follow_render(ctx.world);
        let again = u64::from(MAIN.ask_again_ms.load(Ordering::Relaxed));
        self.step
            .serve(&service, Duration::from_millis(again), given);
        let output = filled.as_ref().and_then(|record| record.graph);
        self.say_undrawn(ctx.world, output);
        let render = ctx.world.resource::<RenderModule>().ok();
        let drawn = Drawn {
            // Without its steps, the render draws a world that is no longer the one shown; without
            // the shaders of the aids, a view nobody can work in. The processor draws both.
            scene: self.filled && self.undrawn.is_none(),
            aids: output
                .zip(render)
                .is_some_and(|(output, render)| render.draws_helpers(output)),
        };
        if self.holds_meshes(ctx.world) {
            MAIN.scene_read.store(self.step.read, Ordering::SeqCst);
        }
        MAIN.give_view(views, drawn, &service);
        MAIN.give(filled.map(|record| record.shared));
    }

    fn service_due(&self) -> Option<Nanos> {
        let look = Duration::from_millis(MAIN.step_look_ms.load(Ordering::Relaxed).into());
        let after = self.step.looks_again_after(Instant::now(), look)?;
        let nanos = u64::try_from(after.as_nanos()).unwrap_or(u64::MAX);
        Some(Nanos(self.clock.now().0.saturating_add(nanos)))
    }

    fn stop(mut self: Box<Self>, context: &mut StopContext<'_>) {
        MAIN.give_view(None, Drawn::default(), &self.opener.service_requester());
        MAIN.give(None);
        MAIN.objects.store(None);
        // The window is woken: the reason leaves the view with the module.
        MAIN.say_undrawn(None);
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

    /// Reads what the render of `world` holds of the entities.
    fn follow_render(&mut self, world: &World) {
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
    }

    /// Whether the images of `world` begun from now on show the entities the render read: it holds their
    /// meshes on the card.
    fn holds_meshes(&self, world: &World) -> bool {
        let render = world.resource::<RenderModule>().ok();
        let scene = self.scene.as_ref().zip(render);
        scene.is_some_and(|(scene, render)| render.holds_scene(TrackId::MAIN, scene.objects()))
    }

    /// Gives the window why the render of `world` draws no view on `output`, when it is another reason
    /// than before.
    fn say_undrawn(&mut self, world: &World, output: Option<RenderOutputId>) {
        let refused = self.step.asking.why().map(Undrawn::refused);
        let undrawn = refused.or_else(|| Undrawn::of(world, output?));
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
    given: GivenScene,
}

/// The scene the engine was given last.
#[derive(Debug, Default)]
struct GivenScene {
    /// Where it was given, the rank of its world among those made, and the edits of it then.
    last: Option<(Arc<ViewSource>, u64, u64)>,
}

impl GivenScene {
    /// Whether `source` holds what `swarm` shows: another world has its own rank, though it was
    /// edited as many times.
    fn holds(&self, source: &Arc<ViewSource>, swarm: &Swarm) -> bool {
        self.last.as_ref().is_some_and(|(held, birth, edits)| {
            Arc::ptr_eq(held, source) && (*birth, *edits) == (swarm.birth(), swarm.changes())
        })
    }

    /// `source` was given what `swarm` shows.
    fn note(&mut self, source: &Arc<ViewSource>, swarm: &Swarm) {
        self.last = Some((Arc::clone(source), swarm.birth(), swarm.changes()));
    }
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

    /// The image just handed is the one a capture waits for: `viewed`, the engine draws its view.
    fn tell_capture(&self, viewed: bool) {
        let scene = viewed.then(|| MAIN.scene_given.load(Ordering::SeqCst));
        let Some(asked) = MAIN.capture_waits(scene) else {
            return;
        };
        if let Some((number, target, texture)) = self.layer.last_handed() {
            let output = CapturedOutput {
                texture,
                size: target.extent,
                view: capture_shape().and_then(|shape| shape.view),
            };
            MAIN.capture_given.store(Some(Arc::new(ComposedImage {
                asked,
                number,
                output,
                scene,
            })));
        }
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
            given: GivenScene::default(),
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
        let opened = self.view.opened().map_or(0, |view| view.raw().to_word());
        source.opened.store(opened, Ordering::SeqCst);
        if place.is_some() {
            source.waits.store(false, Ordering::SeqCst);
        }
        place
    }

    /// Takes `editor.view.visible_capacity`, for the next [`Self::follow_view`].
    pub(crate) fn set_visible_capacity(&mut self, visible_capacity: Option<u32>) {
        self.view.set_visible_capacity(visible_capacity);
    }

    /// Lays `aids` over the view the engine draws, once [`Self::follow_view`] opened it.
    pub(crate) fn lay_aids(&mut self, aids: &[HelperBatch]) {
        if let Some(source) = MAIN.view.load().as_ref() {
            self.view.lay(&source.views, aids);
        }
    }

    /// Whether the engine draws the last aids laid: handles it does not draw are not to be taken.
    pub(crate) fn draws_aids(&self) -> bool {
        let source = MAIN.view.load();
        self.view.takes_aids()
            && source
                .as_ref()
                .is_some_and(|source| source.aids.load(Ordering::SeqCst))
    }

    /// Gives the engine the entities `swarm` shows, when they changed since the last time.
    /// Allocates nothing once warm.
    pub(crate) fn give_scene(&mut self, swarm: &mut Swarm) -> Result<(), String> {
        let source = MAIN.view.load();
        let Some(source) = source.as_ref().filter(|_| self.own.is_none()) else {
            return Ok(());
        };
        if self.given.holds(source, swarm) && !swarm.moving() {
            return Ok(());
        }
        let list = self.lists.filled(|objects| {
            swarm.visit(|entity, seen| objects.extend(ShownObject::try_from((entity, &seen))))
        })?;
        MAIN.objects.store(Some(list));
        MAIN.scene_given.fetch_add(1, Ordering::SeqCst);
        source.service.request();
        self.given.note(source, swarm);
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
        // At each turn of the loop, one that composes no image included: the view of a module that
        // left goes with it.
        let source = MAIN.view.load();
        self.view
            .keep_to(source.as_ref().map(|source| &source.views));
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
    pub(crate) fn follow_screen(&mut self, period_ms: f32, main: MainThreadMarker) {
        if let Some(own) = self.own.as_mut() {
            own.follow_screen(period_ms, main);
        }
    }

    /// Follows its window onto another screen, of period `period_ms` ([`Presenter::change_screen`]):
    /// the presentation of the engine makes its own link anew once its signal is lost.
    pub(crate) fn change_screen(&mut self, period_ms: f32, main: MainThreadMarker) {
        if let Some(own) = self.own.as_mut() {
            own.change_screen(period_ms, main);
        }
    }

    /// Its window is back in sight: its link made anew ([`Presenter::renew_link`]); the presentation of
    /// the engine asks its own by itself.
    pub(crate) fn renew_link(&self, main: MainThreadMarker) {
        if let Some(own) = &self.own {
            own.renew_link(main);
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

    /// The image just handed is the one a capture waits for: `viewed`, the engine draws its view.
    pub(crate) fn tell_capture(&self, viewed: bool) {
        if let Some(engine) = self.engine.as_ref().filter(|_| self.own.is_none()) {
            engine.tell_capture(viewed);
        }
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
        view.close();
        drop(engine);
        if let Some(own) = own {
            kept.add(own.close_keeping_times(gpu)?);
        }
        Ok(kept)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_frame::commands::control_codes::CONTROL_STALLED;
    use t3dd_module::test_support::asks_nobody;
    use t3dd_render_graph::test_support::output_id;

    use super::*;
    use crate::session::own_registry;
    use crate::view::PaneCamera;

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
            asking: AskAgain::default(),
            asked_with: 0,
            read: 0,
        };
        let owed = [0, 1, 1, 0, 4, 4].map(|asked| {
            step.follow_publication(asked);
            core::mem::take(&mut step.owed)
        });
        assert_eq!(owed, [false, true, false, false, true, false]);
    }

    /// A step finished without being played stays owed, and so does one another control kept from the
    /// track; one the track plays by itself is not. Faults to see failing: a pause of another client
    /// that leaves the object moved at its old place; a step asked for ever of a track that plays.
    #[test]
    fn a_step_not_played_stays_owed() {
        let refused = |code| {
            let error = CommandError::new(code, t3dd_base::message!("not played"));
            StepEnd::of(None, Some(&error))
        };
        let passing = CommandError::new(CONTROL_STALLED, t3dd_base::message!("not played"));
        assert_eq!(
            [
                StepEnd::of(Some(1), None),
                StepEnd::of(Some(0), None),
                refused(CONTROL_SUPERSEDED),
                StepEnd::of(None, Some(&passing.worth_retrying())),
                refused(NOT_PAUSED),
                refused(CONTROL_STALLED),
            ],
            [
                StepEnd::Read,
                StepEnd::Owed,
                StepEnd::Owed,
                StepEnd::Owed,
                StepEnd::Read,
                StepEnd::Refused,
            ]
        );
    }

    /// A step whose source is refused stays owed, asked again once its time passed, without anything
    /// else to change; and why is there to be said. Fault seen failing: the step forgotten until the
    /// next change, a still scene left empty.
    #[test]
    fn a_source_refused_is_asked_again_by_itself() -> Result<(), String> {
        let commands = own_registry(1)?;
        let service = asks_nobody();
        // Every place taken: the registry refuses the next source.
        let mut held = Vec::new();
        while let Ok(source) = commands.open_local_source(
            CallOrigin::Local,
            Grants::interface().grant_all(),
            (AuthorKind::Person, 0),
            Box::new(AnswerCame(service.clone())),
        ) {
            held.push(source);
        }
        let mut step = MainStep {
            commands: Arc::clone(&commands),
            source: None,
            playing: false,
            owed: true,
            publication: 0,
            asking: AskAgain::default(),
            asked_with: 0,
            read: 0,
        };
        let after = Duration::from_millis(20);
        step.serve(&service, after, 0);
        assert!(step.owed && step.asking.why().is_some());
        let waits = step.looks_again_after(Instant::now(), after);
        assert!(waits.is_some_and(|waits| waits <= after), "{waits:?}");
        // A step under way is looked at again as soon as the setting says, whatever was refused.
        step.playing = true;
        let look = Duration::from_millis(7);
        assert_eq!(step.looks_again_after(Instant::now(), look), Some(look));
        step.playing = false;
        for source in held {
            let _ = source.close(&commands);
        }
        let granted = t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, after, &mut || {
            step.serve(&service, after, 0);
            step.source.is_some()
        });
        assert!(granted, "asked again by itself");
        step.close();
        Ok(())
    }

    /// The entities a step was asked with are read once it played, though others came meanwhile and
    /// are owed a step. Fault seen failing: a world that moves never said read, its capture refused.
    #[test]
    fn a_world_that_moves_is_read_step_after_step() -> Result<(), String> {
        let mut step = MainStep {
            commands: own_registry(1)?,
            source: None,
            playing: true,
            owed: true,
            publication: 0,
            asking: AskAgain::default(),
            asked_with: 3,
            read: 2,
        };
        step.ended(StepEnd::Read, String::new(), Duration::ZERO);
        assert_eq!((step.read, step.owed), (3, true));
        Ok(())
    }

    /// A capture reads the second image composed after it was asked, once the card ran it, the first
    /// showing the entities given: neither the image already there, nor one of the entities as they
    /// were. Faults seen failing: the image already there read; the entities not waited for.
    #[test]
    fn a_capture_shows_what_the_commands_before_it_did() {
        let main = main_output();
        let compose = |scene, number| {
            let asked = main.capture_waits(scene)?;
            let image = ComposedImage {
                asked,
                number,
                output: CapturedOutput {
                    texture: TextureId::from_raw(RawHandle::new(1, core::num::NonZeroU32::MIN)),
                    size: [640, 480],
                    view: None,
                },
                scene,
            };
            main.capture_given.store(Some(Arc::new(image)));
            Some(image.output)
        };
        assert_eq!(compose(None, 1), None, "nobody asks");
        let mut wait = CaptureWait::of(&main, Instant::now(), Duration::ZERO);
        let mut look = |ran: u64| wait.look_in(&main, |image| Some(image.number <= ran));
        assert_eq!(look(1), None, "not composed yet");
        main.scene_given.store(3, Ordering::SeqCst);
        let composed = compose(Some(3), 2);
        assert!(composed.is_some());
        assert_eq!(
            compose(Some(3), 3),
            None,
            "one that moves is not awaited for ever"
        );
        assert_eq!(look(2), None, "the render did not read the entities");
        main.scene_read.store(3, Ordering::SeqCst);
        assert_eq!(look(1), None, "the card did not run it");
        assert_eq!(look(2), None, "the first may show the view as it was");
        assert_eq!(look(2), None, "the second is not composed");
        assert!(compose(Some(3), 4).is_some());
        assert_eq!(look(3), None);
        assert_eq!(look(4), composed);
    }

    /// An image composed for an output made again before the card ran it is not waited for: the window
    /// composes both again, for its new output. Fault seen failing: the image of the output that is gone
    /// awaited until the end of the capture, refused.
    #[test]
    fn a_capture_never_waits_for_an_output_that_is_gone() {
        let main = main_output();
        let output = |index| CapturedOutput {
            texture: TextureId::from_raw(RawHandle::new(index, core::num::NonZeroU32::MIN)),
            size: [640, 480],
            view: None,
        };
        let compose = |number, output| {
            let Some(asked) = main.capture_waits(None) else {
                return false;
            };
            main.capture_given.store(Some(Arc::new(ComposedImage {
                asked,
                number,
                output,
                scene: None,
            })));
            true
        };
        let (left, now) = (output(1), output(2));
        let mut wait = CaptureWait::of(&main, Instant::now(), Duration::ZERO);
        let mut look = || wait.look_in(&main, |image| (image.output == now).then_some(true));
        assert!(compose(1, left));
        assert!(!compose(2, now), "nobody asks: it has one");
        assert_eq!(look(), None, "its output is gone");
        assert!(compose(3, now), "asked again");
        assert_eq!(look(), None, "the first of the two");
        assert!(compose(4, now));
        assert_eq!(look(), Some(now));
    }

    /// The render that no longer draws the view leaves no capture waiting for it: the image the
    /// processor draws is taken. Fault seen failing: the capture refused at the end of its time.
    #[test]
    fn a_capture_never_waits_for_a_view_the_render_left() {
        let main = main_output();
        let _wait = CaptureWait::of(&main, Instant::now(), Duration::ZERO);
        assert_eq!(main.capture_waits(Some(1)), Some(1));
        main.capture_given.store(Some(Arc::new(ComposedImage {
            asked: 1,
            number: 1,
            output: CapturedOutput {
                texture: TextureId::from_raw(RawHandle::new(1, core::num::NonZeroU32::MIN)),
                size: [640, 480],
                view: None,
            },
            scene: Some(1),
        })));
        assert_eq!(main.capture_waits(Some(2)), None);
        assert_eq!(main.capture_waits(None), Some(1));
    }

    /// The window of the editor of a test without one: it paints the output of the engine for the
    /// captures alone.
    #[derive(Default)]
    pub(crate) struct PaintedWindow(Option<EngineScreen>);

    impl PaintedWindow {
        /// A turn of its loop: an image of the colour `ink` handed when a capture asks one.
        pub(crate) fn turn(&mut self, ink: t3dd_controls::canvas::Pixel) {
            let output = MAIN.output.load_full();
            if !same(
                self.0.as_ref().map(|screen| &screen.shared),
                output.as_ref(),
            ) {
                self.0 = None;
                self.0 = output.and_then(|shared| {
                    Some(EngineScreen {
                        layer: PaintedLayer::open(&shared, Box::new(|| {}))?,
                        shared,
                        presented_at_first: 0,
                        behind: false,
                    })
                });
            }
            let Some(screen) = &mut self.0 else {
                return;
            };
            let Some(target) = screen.layer.target() else {
                return;
            };
            let [width, height] = target.extent;
            if screen.ready(LayerExtent { width, height }) && MAIN.capture_waits(None).is_some() {
                let mut image = Canvas::default();
                image.resize_filled(width, height, ink);
                if screen.hand(&image, &Changed::whole(), None).is_some() {
                    screen.tell_capture(false);
                }
            }
        }
    }

    /// A main window shared by nobody.
    fn main_output() -> MainOutput {
        MainOutput {
            output: ArcSwapOption::empty(),
            view: ArcSwapOption::empty(),
            objects: ArcSwapOption::empty(),
            undrawn: ArcSwapOption::empty(),
            wake: ArcSwapOption::empty(),
            view_came: AtomicBool::new(false),
            capture: ArcSwapOption::empty(),
            scene_given: AtomicU64::new(0),
            scene_read: AtomicU64::new(0),
            capture_asked: AtomicU64::new(0),
            capture_given: ArcSwapOption::empty(),
            ask_again_ms: AtomicU32::new(0),
            step_look_ms: AtomicU32::new(EngineHostSettings::STEP_LOOK_MS_DEFAULT),
        }
    }

    /// The view of the window closes with the module that gave where to open it, the render still
    /// there and the window composing nothing; and by the window itself when it opened it as the
    /// module left. Fault seen failing: the view open for ever, the scene kept on the card.
    #[test]
    fn the_view_closes_with_its_module() {
        let service = asks_nobody();
        let views = RenderViews::without_a_render(service.clone());
        let main = main_output();
        let shown = Drawn {
            scene: true,
            aids: true,
        };
        let mut seen = EngineView::default();
        let camera = PaneCamera {
            eye: t3dd_math::Vec3::ZERO,
            rotation: t3dd_math::Quat::IDENTITY,
            field: 1.0,
        };
        main.give_view(Some((views.clone(), output_id(0))), shown, &service);
        let open = |seen: &mut EngineView| {
            let area = t3dd_present::Area::new(0, 0, 64, 48);
            assert!(
                seen.follow(&views, Some((output_id(0), area)), &camera)
                    .is_none()
            );
            let view = seen.opened();
            assert!(view.is_some_and(|view| views.is_open(view)));
            view.unwrap_or_else(|| panic!("the view is open"))
        };
        let first = open(&mut seen);
        if let Some(source) = main.view.load().as_ref() {
            source.opened.store(first.raw().to_word(), Ordering::SeqCst);
        }
        main.give_view(None, Drawn::default(), &service);
        assert!(!views.is_open(first), "closed by the module");
        let late = open(&mut seen);
        seen.keep_to(Some(&views));
        assert!(views.is_open(late), "kept while its render is there");
        seen.keep_to(None);
        assert!(!views.is_open(late), "closed by the window");
    }

    /// Another scene is given though it was edited as many times. Fault seen failing: the edits
    /// alone compared, the scene before shown.
    #[test]
    fn another_scene_is_never_taken_for_the_one_given() -> Result<(), String> {
        let service = asks_nobody();
        let main = main_output();
        let views = RenderViews::without_a_render(service.clone());
        main.give_view(Some((views, output_id(0))), Drawn::default(), &service);
        let source = main.view.load_full().ok_or("the source is given")?;
        let (before, after) = (Swarm::new(0, None)?, Swarm::new(0, None)?);
        assert_eq!(before.changes(), after.changes());
        let mut given = GivenScene::default();
        assert!(!given.holds(&source, &before));
        given.note(&source, &before);
        assert!(given.holds(&source, &before));
        assert!(!given.holds(&source, &after));
        Ok(())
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
