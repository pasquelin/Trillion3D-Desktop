//! The output of the example without a window: an output of the graph of rendering that no surface
//! shows, with a stage of its own. The scene is drawn in it as in that of a window; the capture
//! reads the texture of its view.
//!
//! Its follow-up runs at the point of service of the module, off the image. The first graph goes
//! with the stage, each one after it replaces the one in place between two images. A form that
//! loses its images gives way to the last one that drew; without one the output fails, and is not
//! opened again.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{ErrorCode, HasErrorCode, NameKey, NanoDuration, Nanos, Rate};
use t3dd_ecs::World;
use t3dd_frame::conductor::{
    GraphState, ImageGroup, ImageInput, ImageReport, ImageRequest, OutputBoard, OutputStage,
    StageLease, StageRequest, StageState,
};
use t3dd_gpu::{EXTENT_AXES, GpuDevice, ImageAccess};
use t3dd_module::{ServiceContext, ServiceRequester};
use t3dd_render_graph::{
    GraphBefore, ImageLoss, OutputDesc, OutputHooks, OutputImage, OutputOutcome, RenderGraphState,
    RenderGraphs, RenderOutputId,
};
use t3dd_renderer::OffscreenOutput;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{
    BoundGraph, ExclusiveOutcome, ExclusiveTask, GraphCompiler, NodeKind, NodeSpec, RunInput,
    TaskContext, TaskFault,
};

/// Fixed (format): the name of the output, that of its stage too.
const OUTPUT_NAME: &str = "first_scene_offscreen";
/// Fixed (format): the name of the head of the graph of its images.
const HEAD_NODE: &str = "first_scene.head";
/// Fixed (structure): the number of no form: the graph numbers them from one.
const NO_FORM: u64 = 0;

/// What an offscreen output is opened with.
#[derive(Clone, Copy, Debug)]
pub struct OffscreenRules {
    /// The size of its images, width then height, in pixels.
    pub extent: [u32; EXTENT_AXES],
    /// The least time between the starts of two of its images.
    pub period: NanoDuration,
}

/// What the stage says to the point of service.
#[derive(Debug, Default)]
struct Shared {
    /// The last form that drew an image that left, until it is read.
    proved: AtomicU64,
    /// The form given up, until it is read.
    given_up: AtomicU64,
}

/// The head of the graph of an image: its settings applied, its instant placed, its consumers fed.
struct Head;

impl ExclusiveTask for Head {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if let Some(input) = input.as_any_mut().downcast_mut::<ImageInput>() {
            input.apply_settings();
            let instant = input.place_image();
            input.feed_consumers(instant);
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The nodes of the example around the passes of its image: the head alone.
struct Hooks;

impl OutputHooks for Hooks {
    fn head(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        vec![NodeSpec::new(
            HEAD_NODE,
            crate::MODULE_NAME,
            NodeKind::Exclusive(Box::new(Head)),
        )]
    }

    fn before_submit(&self, _image: &Arc<OutputImage>) -> Option<NodeSpec> {
        None
    }

    fn after_submit(&self, _image: &Arc<OutputImage>) -> Vec<NodeSpec> {
        Vec::new()
    }
}

/// When the images are due: one a period, drawn without news when one was asked.
#[derive(Debug)]
struct ImageClock {
    period: NanoDuration,
    next: Nanos,
    asked: bool,
}

impl ImageClock {
    fn new(period: NanoDuration) -> Self {
        Self {
            period,
            next: Nanos(0),
            // The first image, whatever happened before.
            asked: true,
        }
    }

    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if now < self.next {
            return None;
        }
        self.next = now.saturating_add(self.period);
        Some(ImageRequest {
            redraw: core::mem::take(&mut self.asked),
            ..ImageRequest::at(now)
        })
    }
}

/// What follows an image that came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// It drew: its form is proved.
    Proved,
    /// It was lost: another one is asked.
    Again,
    /// Its form lost as many images in a row as it may.
    GiveUp,
}

/// The images a form lost in a row.
#[derive(Debug, Default)]
struct LostRow {
    form: u64,
    lost: u32,
}

impl LostRow {
    /// Judges an image of the form `form` that ended as `lost` says, a form losing at most `most`
    /// in a row. What the card had no room for at that instant blames no form.
    fn judge(&mut self, form: u64, lost: Option<ImageLoss>, most: u32) -> Next {
        if self.form != form {
            *self = Self { form, lost: 0 };
        }
        match lost {
            None => {
                self.lost = 0;
                Next::Proved
            }
            Some(ImageLoss::NoReserve | ImageLoss::LendRefused | ImageLoss::Retaken) => Next::Again,
            Some(_) => {
                self.lost = self.lost.saturating_add(1);
                if self.lost >= most {
                    Next::GiveUp
                } else {
                    Next::Again
                }
            }
        }
    }
}

/// The stage of the output.
struct OffscreenStage {
    shared: Arc<Shared>,
    outcome: OutputOutcome,
    service: ServiceRequester,
    clock: ImageClock,
    row: LostRow,
    /// The images begun when the last one was judged.
    begun: u64,
    proved: u64,
    group: ImageGroup,
}

impl OutputStage for OffscreenStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        self.clock.image_due(now)
    }

    fn next_due(&self) -> Option<Nanos> {
        Some(self.clock.next)
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, report: &ImageReport, _copies: &PublishedCopies) {
        let end = self.outcome.last();
        // An image that ended before its plan, or whose run failed, left no word of its loss.
        let failed = end.begun == self.begun || report.failed;
        self.begun = end.begun;
        let lost = end.lost.or(failed.then_some(ImageLoss::Interrupted));
        match self.row.judge(end.form, lost, self.outcome.bound()) {
            Next::Proved => {
                if self.proved != end.form {
                    self.proved = end.form;
                    self.shared.proved.store(end.form, Ordering::Release);
                    self.service.request();
                }
            }
            Next::Again => self.clock.asked = true,
            Next::GiveUp => {
                self.shared.given_up.store(end.form, Ordering::Release);
                self.service.request();
            }
        }
    }

    fn system_image_requested(&mut self) {
        self.clock.asked = true;
    }

    fn image_group(&self) -> Option<ImageGroup> {
        Some(self.group)
    }
}

/// What a graph is given to the conductor through.
struct Desk<'d> {
    board: &'d OutputBoard,
    compiler: GraphCompiler,
    service: &'d ServiceRequester,
}

/// The output open.
struct Opened {
    id: RenderOutputId,
    access: ImageAccess,
    period: NanoDuration,
    shared: Arc<Shared>,
    lease: Option<StageLease>,
    /// The stage the full board gave back, asked again.
    unadded: Option<StageRequest>,
    /// The graph the full board gave back, given again.
    ungiven: Option<BoundGraph>,
    /// Whether the graph of the lease waits for its answer.
    deposited: bool,
    /// The output as the render knows it.
    said: OffscreenOutput,
}

impl Opened {
    /// Opens the output on `device`.
    ///
    /// # Errors
    ///
    /// The code of what the card or the graph refused.
    fn open(
        graphs: &mut RenderGraphs,
        device: &Arc<GpuDevice>,
        rules: &OffscreenRules,
        service: &ServiceRequester,
    ) -> Result<Self, ErrorCode> {
        let access = device.image_access().map_err(|error| error.code())?;
        let id = graphs
            .open_output(
                OutputDesc {
                    name: NameKey::new(OUTPUT_NAME).map_err(|error| error.code())?,
                    access: access.clone(),
                    images_in_flight: device.images_in_flight_capacity(),
                    extent: rules.extent,
                    guard_band_permille: 0,
                    views: 1,
                    owner: service.clone(),
                },
                Box::new(Hooks),
            )
            .map_err(|error| error.code())?;
        Ok(Self {
            id,
            access,
            period: rules.period,
            shared: Arc::default(),
            lease: None,
            unadded: None,
            ungiven: None,
            deposited: false,
            said: OffscreenOutput {
                graph: id,
                stage: None,
            },
        })
    }

    /// Brings its graphs forward. Whether an answer of the conductor is awaited.
    ///
    /// # Errors
    ///
    /// The code by which nothing is left to draw.
    fn follow(&mut self, graphs: &mut RenderGraphs, desk: &Desk<'_>) -> Result<bool, ErrorCode> {
        let Some(lease) = &mut self.lease else {
            return self.add_stage(graphs, desk);
        };
        if self.said.stage.is_none() {
            match lease.state() {
                StageState::Waiting => return Ok(true),
                StageState::Refused(code) => return Err(code),
                StageState::Added { output, generation } => {
                    self.said.stage = Some((output, generation));
                    let _ = graphs.graph_in_force(self.id);
                }
            }
        }
        // Read before the answer: a form that drew is exchanged already.
        let proved = self.shared.proved.swap(NO_FORM, Ordering::AcqRel);
        match lease.graph_state() {
            GraphState::Idle | GraphState::Waiting => {}
            GraphState::InForce => {
                self.deposited = false;
                let _ = graphs.graph_in_force(self.id);
            }
            GraphState::Refused(code) => {
                // The one before draws.
                self.deposited = false;
                let _ = graphs.graph_refused(self.id, code);
            }
        }
        if proved != NO_FORM {
            let _ = graphs.form_proved(self.id, proved);
        }
        if !self.deposited {
            let lost = self.shared.given_up.swap(NO_FORM, Ordering::AcqRel);
            let before = if lost != NO_FORM && graphs.form_in_force(self.id) == Some(lost) {
                self.form_before(graphs, lost, &desk.compiler)?
            } else {
                None
            };
            let next = self.ungiven.take().or(before);
            if let Some(graph) = next.or_else(|| graphs.take_ready_graph(self.id))
                && let Some(lease) = &self.lease
            {
                self.ungiven = desk.board.replace_graph(lease, graph).err();
                self.deposited = self.ungiven.is_none();
            }
        }
        Ok(self.deposited || self.ungiven.is_some())
    }

    /// The graph of the last form that drew, in place of the form `lost`.
    fn form_before(
        &self,
        graphs: &mut RenderGraphs,
        lost: u64,
        compiler: &GraphCompiler,
    ) -> Result<Option<BoundGraph>, ErrorCode> {
        let cause = graphs
            .loss_code(self.id, lost)
            .unwrap_or(t3dd_render_graph::codes::FORM_REJECTED);
        match graphs.graph_before(self.id, lost, compiler) {
            Ok(GraphBefore::Graph(graph)) => Ok(Some(graph)),
            Ok(GraphBefore::AlreadyRejected) => Ok(None),
            Ok(GraphBefore::NoFormBefore | GraphBefore::NotOnTrial) => Err(cause),
            Err(error) => Err(error.code()),
        }
    }

    /// Asks its stage with its first graph, once the passes of its view are compiled.
    fn add_stage(&mut self, graphs: &mut RenderGraphs, desk: &Desk<'_>) -> Result<bool, ErrorCode> {
        let request = match self.unadded.take() {
            Some(request) => request,
            None => {
                let Some(graph) = graphs.take_ready_graph(self.id) else {
                    return match graphs.failure(self.id) {
                        Some(error) if !graphs.compiles(self.id) => Err(error.code()),
                        // The graph asks the service of its owner once one is ready.
                        _ => Ok(false),
                    };
                };
                let outcome = graphs
                    .outcome_handle(self.id)
                    .map_err(|error| error.code())?;
                StageRequest {
                    name: NameKey::new(OUTPUT_NAME).map_err(|error| error.code())?,
                    stage: Box::new(OffscreenStage {
                        shared: Arc::clone(&self.shared),
                        outcome,
                        service: desk.service.clone(),
                        clock: ImageClock::new(self.period),
                        row: LostRow::default(),
                        begun: 0,
                        proved: NO_FORM,
                        group: ImageGroup(self.access.group()),
                    }),
                    graph,
                }
            }
        };
        match desk.board.add_stage(request) {
            Ok(lease) => self.lease = Some(lease),
            Err(request) => self.unadded = Some(request),
        }
        Ok(true)
    }

    /// Closes it: its stage first, so that no image starts on it any more.
    fn close(self, world: &mut World) {
        let id = self.id;
        drop(self);
        if let Some(views) = t3dd_renderer::render_views(world) {
            views.remove_offscreen(id);
        }
        if let Ok(mut state) = world.resource_mut::<RenderGraphState>() {
            // Gone with its device already: nothing is left to close.
            let _ = state.graphs.close_output(id);
        }
    }
}

/// The output of the example without a window, followed from a point of service to the next.
#[derive(Default)]
pub struct Offscreen {
    opened: Option<Opened>,
    failed: bool,
}

/// What a point of service found of the output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffscreenServed {
    /// The output, once open.
    pub output: Option<RenderOutputId>,
    /// Whether to come back: the device, or an answer of the conductor, is awaited.
    pub awaits: bool,
    /// The code by which it failed, said once.
    pub failure: Option<ErrorCode>,
}

impl Offscreen {
    /// Opens the output once the device is there, opens it again on another device, and follows its
    /// graphs.
    pub fn serve(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        rules: &OffscreenRules,
        service: &ServiceRequester,
    ) -> OffscreenServed {
        let device = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade());
        let same = |opened: &Opened| {
            device
                .as_ref()
                .is_some_and(|device| opened.access.same_device(&Arc::downgrade(device)))
        };
        if let Some(opened) = self.opened.take_if(|opened| !same(opened)) {
            opened.close(ctx.world);
        }
        let mut served = OffscreenServed {
            output: None,
            awaits: !self.failed,
            failure: None,
        };
        let (Some(device), false) = (&device, self.failed) else {
            return served;
        };
        match self.follow(ctx, device, rules, service) {
            Ok(awaits) => served.awaits = awaits,
            Err(code) => {
                self.failed = true;
                served.awaits = false;
                served.failure = Some(code);
                self.close(ctx.world);
            }
        }
        served.output = self.opened.as_ref().map(|opened| opened.id);
        served
    }

    fn follow(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        device: &Arc<GpuDevice>,
        rules: &OffscreenRules,
        service: &ServiceRequester,
    ) -> Result<bool, ErrorCode> {
        let Some((board, compiler)) = ctx
            .output
            .and_then(|board| Some((board, board.graph_compiler()?)))
        else {
            return Ok(true);
        };
        let desk = Desk {
            board,
            compiler,
            service,
        };
        let Ok(mut state) = ctx.world.resource_mut::<RenderGraphState>() else {
            return Ok(true);
        };
        let opening = self.opened.is_none();
        let opened = match &mut self.opened {
            Some(opened) => opened,
            none => none.insert(Opened::open(&mut state.graphs, device, rules, service)?),
        };
        let before = opened.said;
        let followed = opened.follow(&mut state.graphs, &desk);
        drop(state);
        if (opening || opened.said != before)
            && let Some(views) = t3dd_renderer::render_views(ctx.world)
        {
            views.set_offscreen(opened.said);
        }
        followed
    }

    /// Closes the output: the module stops, or it failed.
    pub fn close(&mut self, world: &mut World) {
        if let Some(opened) = self.opened.take() {
            opened.close(world);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One image a period; an image asked is drawn without news, once. Fault to see failing: the
    /// request kept after the image it asked.
    #[test]
    fn an_image_is_due_each_period() {
        let mut clock = ImageClock::new(NanoDuration(10));
        let due = |clock: &mut ImageClock, now| clock.image_due(Nanos(now)).map(|due| due.redraw);
        assert_eq!(due(&mut clock, 5), Some(true));
        assert_eq!(due(&mut clock, 14), None);
        assert_eq!(due(&mut clock, 15), Some(false));
        clock.asked = true;
        assert_eq!(due(&mut clock, 20), None);
        assert_eq!(due(&mut clock, 25), Some(true));
        assert_eq!(due(&mut clock, 35), Some(false));
    }

    /// A form is given up after the images it lost in a row, never for a card without room, and an
    /// image that left ends the row. Fault to see failing: every loss counted.
    #[test]
    fn a_form_that_loses_its_images_is_given_up() {
        let mut row = LostRow::default();
        let fault = Some(ImageLoss::PassFault);
        assert_eq!(row.judge(1, fault, 2), Next::Again);
        for _ in 0..4 {
            assert_eq!(row.judge(1, Some(ImageLoss::NoReserve), 2), Next::Again);
        }
        assert_eq!(row.judge(1, None, 2), Next::Proved);
        assert_eq!(row.judge(1, fault, 2), Next::Again);
        assert_eq!(row.judge(2, fault, 2), Next::Again, "another form");
        assert_eq!(row.judge(2, fault, 2), Next::GiveUp);
    }
}
