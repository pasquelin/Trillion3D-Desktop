//! The graph of the image of an output, made by the graph of rendering
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! P1): the nodes `present` places around it, the pass it deposits, and the follow-up of the
//! graphs it gives to the conductor.
//!
//! **The pass** `present_copy` copies the image shown into the output of the window, both read
//! once per image from their cells: a texture changed compiles nothing. Another module adds its
//! own passes to the window by a contribution of its own (`OutputRecord::graph`).
//!
//! **One writer per image.** A form that carries the import `DRAWN_OUTPUT` is filled by the pass
//! of another module: the head of each image says so, the copy is then not due, and the notice
//! reads the content of that import. A form without it copies again, nothing asked.
//!
//! **The follow-up**, at the point of service of the module, off the image: the first graph goes
//! with the stage; each one after it replaces the one in place between two images, one at a time,
//! the newest form waiting in the graph of rendering. A form whose images are lost gives way to
//! the last one that drew.

use core::sync::atomic::{AtomicBool, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use t3dd_base::{ErrorCode, FrameIndex, HasErrorCode, NameKey};
use t3dd_frame::conductor::{GraphState, ImageInput, OutputBoard, StageLease, StageRequest};
use t3dd_frame::interp::DisplayInstant;
use t3dd_gpu::{EXTENT_AXES, ImageAccess, TextureCopy, TextureRegion};
use t3dd_module::ServiceRequester;
use t3dd_platform::WindowId;
use t3dd_render_graph::graphs::TrialState;
use t3dd_render_graph::{
    ContentSlot, ContributionId, CurrentTextures, DeclaredResource, DeclaredTexture, GraphBefore,
    ImageFacts, ImportedTexture, OutputDesc, OutputHooks, OutputImage, PassContext, PassRecord,
    PassSet, PassSetBuilder, RecordFault, RenderGraphError, RenderGraphs, RenderOutputId, Stamp,
    TextureCell, Use, UseToken,
};
use t3dd_tasks::{
    BoundGraph, ExclusiveOutcome, ExclusiveTask, GraphCompiler, NodeKind, NodeOrigin, NodeSpec,
    RunInput, TaskContext, TaskFault,
};

use crate::counters::{LostReason, OutputCounters};
use crate::final_pass::DRAWN_OUTPUT;
use crate::module::PRESENT_CHANNEL;
use crate::stage::{ImageSubmitted, OutputShared};

/// Fixed (format): the name of the head of the graph of an image.
const ROOT_NODE: &str = "present.root";
/// Fixed (format): the name of the node of the notice « image submitted ».
const NOTICE_NODE: &str = "present.notice";

/// Fixed (format): the start of the name of the output of a window, its slot after it: the name of
/// its stage, the scope of the settings of that stage, and of its output of the graph.
const OUTPUT_PREFIX: &str = "present_window_";

/// Fixed (format): the contribution of `present` to the output it opens, the first of it: the
/// contributions of the other modules take other numbers.
const OUTPUT_CONTRIBUTION: ContributionId = ContributionId(0);
/// Fixed (format): the rank of that contribution, before every other: the image shown is copied
/// first; a module that draws the output itself takes the place of that copy.
const OUTPUT_RANK: u16 = 0;

/// Fixed (format): the name of the pass that copies the image shown into the output, as
/// `render_graph.pass.list` says it.
pub(crate) const COPY_PASS: NameKey = match NameKey::new("present_copy") {
    Ok(key) => key,
    Err(_) => panic!("`present_copy` is a name key"),
};
/// Fixed (format): the name of the import of the image shown.
const SHOWN_IMPORT: NameKey = match NameKey::new("present_shown") {
    Ok(key) => key,
    Err(_) => panic!("`present_shown` is a name key"),
};
/// Fixed (format): the name of the import of the output of the window.
const OUTPUT_IMPORT: NameKey = match NameKey::new("present_output") {
    Ok(key) => key,
    Err(_) => panic!("`present_output` is a name key"),
};

/// Fixed (format): the stamp of the copy: it depends on its two textures alone, whose
/// publications the graph follows.
const COPY_STAMP: Stamp = Stamp(0);

/// Fixed (structure): the views of a window: one.
const WINDOW_VIEWS: u32 = 1;
/// Fixed (structure): the guard band of a window, none before the reprojection reads its own
/// setting (`presentation-L4`).
const NO_GUARD_BAND: u32 = 0;

/// The nodes of `present` around the graph of the image of an output, made again at each form.
pub(crate) struct PresentHooks {
    shared: Arc<OutputShared>,
}

impl PresentHooks {
    /// The nodes of the output `shared`.
    pub(crate) fn new(shared: &Arc<OutputShared>) -> Self {
        Self {
            shared: Arc::clone(shared),
        }
    }
}

impl OutputHooks for PresentHooks {
    fn head(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        let mut root = exclusive(
            ROOT_NODE,
            Box::new(RootTask {
                shared: Arc::clone(&self.shared),
                form: image.number(),
                drawn: image.content_slot(DRAWN_OUTPUT).is_some(),
                consumer_said: AtomicBool::new(false),
                panic_said: AtomicBool::new(false),
            }),
        );
        // A node of the frame of the image, never a system a fault suspends: suspended, the head
        // would leave the settings and the consumers of every image after it aside.
        root.origin = NodeOrigin::Template;
        vec![root]
    }

    fn before_submit(&self, _image: &Arc<OutputImage>) -> Option<NodeSpec> {
        // The lock of the camera comes with `presentation-L4`.
        None
    }

    fn after_submit(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        #[cfg(test)]
        self.shared.keep_image_for_tests(image);
        vec![exclusive(
            NOTICE_NODE,
            Box::new(NoticeTask {
                shared: Arc::clone(&self.shared),
                slot: image
                    .content_slot(DRAWN_OUTPUT)
                    .or_else(|| image.content_slot(OUTPUT_IMPORT)),
                image: Arc::clone(image),
                panic_said: AtomicBool::new(false),
            }),
        )]
    }
}

/// An exclusive node of the module, `name`.
fn exclusive(name: &'static str, task: Box<dyn ExclusiveTask>) -> NodeSpec {
    NodeSpec::new(name, crate::MODULE_NAME, NodeKind::Exclusive(task))
}

/// Runs `body`, what a node of the graph of a window does, and turns its panic into the fault
/// `code`: let out of the node, it would suspend it for good, and the window would show nothing
/// more without a word, or stop the host; it costs its image alone. `what` names who panicked in
/// the journal, said once a series, `said` holding whether it was since the last image without one.
///
/// # Errors
///
/// `code`, when `body` panicked.
fn caught(
    shared: &OutputShared,
    said: &AtomicBool,
    (what, code): (&str, ErrorCode),
    body: impl FnOnce(),
) -> Result<(), TaskFault> {
    // Unwind safe: the image is lost, and nothing `body` wrote of it is read after.
    let Err(panic) = catch_unwind(AssertUnwindSafe(body)) else {
        // Read first: no write of the word at each image.
        if said.load(Ordering::Relaxed) {
            said.store(false, Ordering::Relaxed);
        }
        return Ok(());
    };
    if !said.swap(true, Ordering::Relaxed) {
        t3dd_journal::journal!(
            error,
            PRESENT_CHANNEL,
            "{} of the window {} panicked, the image {} is lost: {}",
            what,
            shared.window().raw(),
            shared.image.load(Ordering::Relaxed),
            t3dd_base::panic_text(panic.as_ref())
        );
    }
    Err(TaskFault { code })
}

/// `caught` for the node `what` of the module, whose panic counts against the form `form` its graph
/// draws.
///
/// # Errors
///
/// `present.node_panicked`, when `body` panicked.
fn node_caught(
    shared: &OutputShared,
    said: &AtomicBool,
    form: u64,
    what: &str,
    body: impl FnOnce(),
) -> Result<(), TaskFault> {
    let ended = caught(shared, said, (what, crate::codes::NODE_PANICKED), body);
    if ended.is_err() {
        shared.panicked.store(form, Ordering::Relaxed);
    }
    ended
}

/// The head of the graph, the one node that places the image and feeds its consumers, in this
/// order: its form said, the settings of the stage applied, the image noted, the instant it shows
/// placed under those settings, then each consumer fed once, a new step or not. The records
/// presented late (`ImageInput::late_mut`) are written between the note and the place.
struct RootTask {
    shared: Arc<OutputShared>,
    /// The number of its form.
    form: u64,
    /// Whether a pass of another module fills the output in this form.
    drawn: bool,
    /// Whether the panic of a consumer was said (`caught`).
    consumer_said: AtomicBool,
    /// Whether its own panic was said (`node_caught`).
    panic_said: AtomicBool,
}

impl RootTask {
    /// What the head does for the image of `input`, `None` outside an image of the conductor.
    ///
    /// # Errors
    ///
    /// `present.consumer_panicked`: nothing after the head runs, the image is lost.
    fn root(&self, input: Option<&mut ImageInput>) -> Result<(), TaskFault> {
        if let Some(input) = input {
            #[cfg(test)]
            self.shared.measuring(|| self.place_and_feed(input))?;
            #[cfg(not(test))]
            self.place_and_feed(input)?;
        }
        self.shared.note_drawn(self.drawn);
        #[cfg(test)]
        self.shared.note_node_thread();
        #[cfg(test)]
        if let Some(watch) = self.shared.watch.get() {
            let out = watch.out.fetch_add(1, Ordering::AcqRel) + 1;
            watch.most.fetch_max(out, Ordering::AcqRel);
        }
        Ok(())
    }

    /// The settings of the stage applied, the image noted, its instant placed, its consumers fed.
    ///
    /// # Errors
    ///
    /// As `root`.
    fn place_and_feed(&self, input: &mut ImageInput) -> Result<(), TaskFault> {
        input.apply_settings();
        self.shared.image.store(input.image.0, Ordering::Relaxed);
        let instant = input.place_image();
        self.feed(input, instant)
    }

    /// Feeds the consumers of the image of `input` at `instant`. The panic of one ends here: let
    /// out of the node, it would stop the host as a fault of the engine, when it costs its image
    /// alone; the conductor reads which consumer it was as the image returns
    /// (`ImageReport::consumer_fault`).
    fn feed(&self, input: &mut ImageInput, instant: DisplayInstant) -> Result<(), TaskFault> {
        // The packages handed to the consumer at fault are thrown by the conductor.
        caught(
            &self.shared,
            &self.consumer_said,
            ("a consumer", crate::codes::CONSUMER_PANICKED),
            || {
                let _ = input.feed_consumers(instant);
            },
        )
    }
}

impl ExclusiveTask for RootTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        // First: an image that ends before its plan is judged by it.
        self.shared.drawing.store(self.form, Ordering::Release);
        #[cfg(test)]
        self.shared.head_fault_for_tests(self.form)?;
        // The panic of a consumer is caught inside, under its own code: it never counts against the
        // form.
        let mut fed = Ok(());
        node_caught(&self.shared, &self.panic_said, self.form, ROOT_NODE, || {
            fed = self.root(input.as_any_mut().downcast_mut::<ImageInput>());
        })?;
        fed?;
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The notice « image submitted », pushed to the thread of presentation, which it wakes.
struct NoticeTask {
    shared: Arc<OutputShared>,
    /// The image of the form, which says whether the output of the window holds its content.
    image: Arc<OutputImage>,
    /// The output of the window in that form; `None` when no pass of it names the output.
    slot: Option<ContentSlot>,
    /// Whether its panic was said (`node_caught`).
    panic_said: AtomicBool,
}

impl NoticeTask {
    /// What the notice does: « image submitted » pushed to the thread of presentation, woken.
    fn notice(&self) {
        let shared = &self.shared;
        #[cfg(test)]
        shared.note_node_thread();
        #[cfg(test)]
        if let Some(watch) = shared.watch.get() {
            // Saturating: a watch posed while an image was out sees its end without its start.
            let _ = watch
                .out
                .try_update(Ordering::AcqRel, Ordering::Acquire, |out| {
                    out.checked_sub(1)
                });
        }
        #[cfg(test)]
        shared.notice_panic_for_tests();
        let shown = self
            .slot
            .filter(|slot| self.image.holds_content(*slot))
            .and_then(|slot| self.image.texture_read(slot));
        shared.note_content(shown.is_some());
        let notice = ImageSubmitted {
            image: FrameIndex(shared.image.load(Ordering::Relaxed)),
            shown,
        };
        if shared.push_notice(notice) {
            shared.wake();
        } else {
            shared.counters.lose(LostReason::NoticeRingFull);
        }
    }
}

impl ExclusiveTask for NoticeTask {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        node_caught(
            &self.shared,
            &self.panic_said,
            self.image.number(),
            NOTICE_NODE,
            || self.notice(),
        )?;
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The code of the pass `present_copy`: the image shown copied into the output, over the corner
/// their two sizes share.
struct ShownCopy {
    shared: Arc<OutputShared>,
    /// The image shown.
    shown: CopySide,
    /// The output of the window.
    output: CopySide,
}

/// One of the two textures of the copy.
struct CopySide {
    /// The texture, as the contribution declares it.
    import: DeclaredTexture,
    /// Its use by the pass.
    token: UseToken,
}

impl PassRecord for ShownCopy {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        COPY_STAMP
    }

    /// Due when both textures are there, of one format: the rule of a copy. An image shown of
    /// another format is counted, and nothing is presented for it. Never due in a form another
    /// module fills: one writer per image.
    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        if self.shared.drawn_by_a_pass() {
            return false;
        }
        let (Some(shown), Some(output)) = (
            current.get(self.shown.import),
            current.get(self.output.import),
        ) else {
            return false;
        };
        let same = shown.format == output.format;
        if !same {
            OutputCounters::count(&self.shared.counters.format_mismatch);
        }
        same
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let (Some(shown), Some(output)) = (
            ctx.current(self.shown.token),
            ctx.current(self.output.token),
        ) else {
            // Never recorded without its two textures: not due then.
            return Err(RecordFault {
                code: t3dd_render_graph::codes::UNKNOWN_RESOURCE,
            });
        };
        #[cfg(test)]
        let _ = self.shared.first_region.set(ctx.facts().region());
        ctx.recorder().copy_texture(&TextureCopy::TextureToTexture {
            from: TextureRegion::corner(shown.texture),
            to: TextureRegion::corner(output.texture),
            extent: [
                shown.extent[0].min(output.extent[0]),
                shown.extent[1].min(output.extent[1]),
            ],
        });
        Ok(())
    }
}

/// The contribution of `present` to the output of a window: the copy of the image shown into its
/// output. Both textures are read from their cells at each image; the output leaves the graph
/// ready to be copied into the image of the surface.
///
/// # Errors
///
/// What the graph of rendering refuses of a declaration.
pub(crate) fn output_contribution(shared: &Arc<OutputShared>) -> Result<PassSet, RenderGraphError> {
    let mut builder = PassSetBuilder::new(OUTPUT_CONTRIBUTION, OUTPUT_RANK);
    let mut import = |name, cell: &TextureCell| {
        builder.import_texture(
            name,
            ImportedTexture::Current(cell.clone()),
            Use::CopySource,
            Use::CopySource,
        )
    };
    let shown = import(SHOWN_IMPORT, shared.shown_cell());
    let output = import(OUTPUT_IMPORT, shared.output_cell());
    let mut pass = builder.pass(COPY_PASS);
    let shown = CopySide {
        import: shown,
        token: pass.copy_from(DeclaredResource::Texture(shown)).token(),
    };
    let output = CopySide {
        import: output,
        token: pass.copy_to(DeclaredResource::Texture(output)).token(),
    };
    // Nothing new, nothing copied: the output keeps its image, presented again when asked.
    pass.optional().keeps_output();
    pass.record(Box::new(ShownCopy {
        shared: Arc::clone(shared),
        shown,
        output,
    }));
    builder.finish()
}

/// The name of the output of `window`: of its stage and of its output of the graph.
///
/// # Errors
///
/// `base.name_key_invalid`, for a slot whose digits pass the longest key.
pub(crate) fn output_name(window: WindowId) -> Result<NameKey, ErrorCode> {
    NameKey::new(&format!("{OUTPUT_PREFIX}{}", window.raw().index())).map_err(|error| error.code())
}

/// Where the last graph of an output stands, on the side of `present`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GraphStep {
    /// No graph given to the conductor yet: the first form compiles.
    Compiling,
    /// A graph given to the conductor, its answer awaited, or held to be given again.
    Deposited,
    /// The last graph given is in force.
    InForce,
    /// The last graph given was refused for good: the one before draws.
    Refused(ErrorCode),
}

/// What the commands say of the graph of an output, as the last point of service left it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GraphFacts {
    /// Where its graph stands (`present.output.list`).
    pub(crate) state: GraphStanding,
    /// The code of the last refusal, while it stands.
    pub(crate) failure: Option<ErrorCode>,
}

/// Where the graph of an output stands, as `present.output.list` says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum GraphStanding {
    /// Its first form compiles.
    Compiling,
    /// A graph waits for its exchange between two images.
    Waiting,
    /// The form in force has not drawn an image that left yet.
    OnTrial,
    /// The form in force drew.
    InForce,
    /// The last compilation without a form in place, or the last graph given, was refused.
    Refused,
}

impl GraphStanding {
    /// Its name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Compiling => "compiling",
            Self::Waiting => "waiting",
            Self::OnTrial => "on_trial",
            Self::InForce => "in_force",
            Self::Refused => "refused",
        }
    }
}

/// What a window gives as its output of the graph is opened.
pub(crate) struct Opening<'a> {
    /// Its shared state.
    pub(crate) shared: &'a Arc<OutputShared>,
    /// The gate of the image of its device.
    pub(crate) access: &'a ImageAccess,
    /// `gpu.images_in_flight_capacity` of that device: `present.images_in_flight` changes under it
    /// without a graph made again.
    pub(crate) images_in_flight: u32,
    /// Its extent.
    pub(crate) extent: [u32; EXTENT_AXES],
    /// The service of the module.
    pub(crate) owner: ServiceRequester,
}

/// What a graph is given to the conductor through.
pub(crate) struct GraphDesk<'a> {
    pub(crate) board: &'a OutputBoard,
    /// The compiler of the graphs of the scheduler, for the form before made again.
    pub(crate) compiler: &'a GraphCompiler,
}

/// The output of the graph of one window, and its graphs given to the conductor.
pub(crate) struct OutputGraph {
    id: RenderOutputId,
    step: GraphStep,
    /// The contribution the full queue gave back, deposited again at the next point of service.
    undeposited: Option<PassSet>,
    /// The stage the full board gave back with its first graph, asked again then.
    pub(crate) first: Option<StageRequest>,
    /// The graph the board gave back, given again then.
    held: Option<BoundGraph>,
    /// Whether the graph given is that of the form before, drawn again after a rejection: refused,
    /// no form is left to draw.
    restores: bool,
}

impl OutputGraph {
    /// Opens the output of the window of `opening` in `graphs`, and deposits its contribution.
    ///
    /// # Errors
    ///
    /// The code of what the graph of rendering refused; nothing stays open.
    pub(crate) fn open(
        graphs: &mut RenderGraphs,
        opening: &Opening<'_>,
    ) -> Result<Self, ErrorCode> {
        let refused = |error: RenderGraphError| error.code();
        let shared = opening.shared;
        let contribution = output_contribution(shared).map_err(refused)?;
        let id = graphs
            .open_output(
                OutputDesc {
                    name: output_name(shared.window())?,
                    access: opening.access.clone(),
                    images_in_flight: opening.images_in_flight,
                    extent: opening.extent,
                    guard_band_permille: NO_GUARD_BAND,
                    views: WINDOW_VIEWS,
                    owner: opening.owner.clone(),
                },
                Box::new(PresentHooks::new(shared)),
            )
            .map_err(refused)?;
        // The thread of presentation writes the extent from now on, as it makes its output.
        shared.follow_extent(graphs.extent_handle(id).map_err(refused)?);
        let mut graph = Self {
            id,
            step: GraphStep::Compiling,
            undeposited: Some(contribution),
            first: None,
            held: None,
            restores: false,
        };
        graph.deposit_contribution(graphs);
        Ok(graph)
    }

    /// Its identifier, for the modules that deposit their passes and for the commands.
    pub(crate) fn id(&self) -> RenderOutputId {
        self.id
    }

    /// Closes it: every form it holds is given back. Its lease is let go before: no image starts
    /// on it any more.
    pub(crate) fn close(self, graphs: &mut RenderGraphs) {
        // Refused, it is closed already.
        let _ = graphs.close_output(self.id);
    }

    /// Whether it waits for a cause that passes, for which the module is served at the next lot:
    /// the answer of the conductor, a place in a queue.
    pub(crate) fn awaits(&self) -> bool {
        self.step == GraphStep::Deposited || self.undeposited.is_some()
    }

    /// Deposits its contribution, when it is not deposited yet; kept when the queue is full.
    fn deposit_contribution(&mut self, graphs: &RenderGraphs) {
        if let Some(set) = self.undeposited.take() {
            self.undeposited = graphs.sink().deposit(self.id, set).err();
        }
    }

    /// Its first graph, for the stage to be added with it; `None` while it compiles.
    ///
    /// # Errors
    ///
    /// The code its compilation was refused by: no form is in place, nothing draws.
    pub(crate) fn first_graph(
        &mut self,
        graphs: &mut RenderGraphs,
    ) -> Result<Option<BoundGraph>, ErrorCode> {
        self.deposit_contribution(graphs);
        if let Some(graph) = graphs.take_ready_graph(self.id) {
            self.step = GraphStep::Deposited;
            return Ok(Some(graph));
        }
        // A newer form compiles or waits to (another module deposited its passes meanwhile): the
        // refusal is that of a form nobody asks for any more.
        match graphs.failure(self.id) {
            Some(error) if !graphs.compiles(self.id) => Err(error.code()),
            _ => Ok(None),
        }
    }

    /// Follows its graphs once its stage is added, held by `lease`: the answer to the last one
    /// given, the forms its images proved or gave up, the newest form given in its turn.
    ///
    /// # Errors
    ///
    /// The code its images failed by, no form being left to draw: the output fails.
    pub(crate) fn follow(
        &mut self,
        graphs: &mut RenderGraphs,
        desk: &GraphDesk<'_>,
        lease: &mut StageLease,
        shared: &OutputShared,
    ) -> Result<(), ErrorCode> {
        self.deposit_contribution(graphs);
        // Taken before the answer is read: a form proved is exchanged already, so the answer read
        // after says it in force. Taken after, it could be that of a graph read as waiting, lost.
        let proved = shared.take_proved_form();
        self.read_answer(graphs, lease, shared)?;
        if let Some(form) = proved {
            let _ = graphs.form_proved(self.id, form);
        }
        if let Some(graph) = self.held.take() {
            self.give(graph, desk, lease);
        }
        if self.step == GraphStep::Deposited {
            // One graph at a time: the newest form waits, and a form given up keeps its word until
            // the answer says whether it is still in force.
            return Ok(());
        }
        if let Some(form) = shared.take_given_up_form() {
            self.give_way(graphs, desk, lease, shared, form)?;
        }
        if self.step != GraphStep::Deposited
            && let Some(graph) = graphs.take_ready_graph(self.id)
        {
            self.give(graph, desk, lease);
        }
        Ok(())
    }

    /// Reads the answer of the conductor to the last graph given; the first one is answered by the
    /// stage itself, added with it.
    fn read_answer(
        &mut self,
        graphs: &mut RenderGraphs,
        lease: &mut StageLease,
        shared: &OutputShared,
    ) -> Result<(), ErrorCode> {
        // The first graph, its stage added; one the board gave back has no answer to read.
        let answer = match lease.graph_state() {
            GraphState::Idle if self.step == GraphStep::Deposited && self.held.is_none() => {
                GraphState::InForce
            }
            answer => answer,
        };
        match answer {
            GraphState::Idle | GraphState::Waiting => Ok(()),
            GraphState::InForce => {
                let _ = graphs.graph_in_force(self.id);
                self.step = GraphStep::InForce;
                self.restores = false;
                Ok(())
            }
            GraphState::Refused(code) => {
                let _ = graphs.graph_refused(self.id, code);
                self.step = GraphStep::Refused(code);
                t3dd_journal::journal!(
                    warn,
                    PRESENT_CHANNEL,
                    "the new graph of the window {} was refused ({}): the one before draws",
                    shared.window().raw(),
                    code.as_str()
                );
                if core::mem::take(&mut self.restores) {
                    // The form in place is the one rejected.
                    return Err(code);
                }
                Ok(())
            }
        }
    }

    /// Gives `graph` to the conductor in place of the one in force; kept when the board gives it
    /// back.
    fn give(&mut self, graph: BoundGraph, desk: &GraphDesk<'_>, lease: &StageLease) {
        self.held = desk.board.replace_graph(lease, graph).err();
        self.step = GraphStep::Deposited;
    }

    /// The form `form`, whose images are lost, gives way to the last one that drew.
    fn give_way(
        &mut self,
        graphs: &mut RenderGraphs,
        desk: &GraphDesk<'_>,
        lease: &StageLease,
        shared: &OutputShared,
        form: u64,
    ) -> Result<(), ErrorCode> {
        if graphs.form_in_force(self.id) != Some(form) {
            // Replaced meanwhile: another draws.
            return Ok(());
        }
        let window = shared.window();
        // Read before the form is rejected: what the output fails by when none is left to draw.
        let cause = graphs
            .loss_code(self.id, form)
            .or_else(|| {
                (shared.panicked.load(Ordering::Relaxed) == form)
                    .then_some(crate::codes::NODE_PANICKED)
            })
            .unwrap_or(t3dd_render_graph::codes::FORM_REJECTED);
        match graphs
            .graph_before(self.id, form, desk.compiler)
            .map_err(|error| error.code())?
        {
            GraphBefore::Graph(graph) => {
                t3dd_journal::journal!(
                    warn,
                    PRESENT_CHANNEL,
                    "the new graph of the window {} lost its images ({}): the one before draws again",
                    window.raw(),
                    cause.as_str()
                );
                self.restores = true;
                // Before the exchange: its images may return before the answer is read.
                if let Some(form) = graphs.form_deposited(self.id) {
                    shared.say_restored(form);
                }
                self.give(graph, desk, lease);
                Ok(())
            }
            // Answered already: the graph before is given.
            GraphBefore::AlreadyRejected => Ok(()),
            GraphBefore::NoFormBefore => {
                t3dd_journal::journal!(
                    warn,
                    PRESENT_CHANNEL,
                    "the graph of the window {} lost its images ({}), and none drew before it",
                    window.raw(),
                    cause.as_str()
                );
                Err(cause)
            }
            // A form that drew, at fault since.
            GraphBefore::NotOnTrial => Err(cause),
        }
    }

    /// What the commands say of it.
    pub(crate) fn facts(&self, graphs: &RenderGraphs) -> GraphFacts {
        let failure = graphs.failure(self.id).map(|error| error.code());
        let on_trial = || {
            graphs
                .output_facts(self.id)
                .is_some_and(|facts| facts.trial == TrialState::OnTrial)
        };
        let (state, refused) = match self.step {
            GraphStep::Compiling if failure.is_some() && !graphs.compiles(self.id) => {
                (GraphStanding::Refused, None)
            }
            GraphStep::Compiling => (GraphStanding::Compiling, None),
            GraphStep::Deposited => (GraphStanding::Waiting, None),
            GraphStep::InForce if on_trial() => (GraphStanding::OnTrial, None),
            GraphStep::InForce => (GraphStanding::InForce, None),
            GraphStep::Refused(code) => (GraphStanding::Refused, Some(code)),
        };
        GraphFacts {
            state,
            failure: failure.or(refused),
        }
    }
}
