//! The output of the example without a window: an output of the graph of rendering that no surface
//! shows, with a stage of its own. The scene is drawn in it as in that of a window; the capture
//! reads the texture of its view.
//!
//! Its follow-up runs at the point of service of the module, off the image. The first graph goes
//! with the stage, each one after it replaces the one in place between two images. A form that
//! loses its images gives way to the last one that drew; without one the output fails, and is not
//! opened again. An output whose device ends is opened again on the next one.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_base::{ErrorCode, HasErrorCode, NameKey, NanoDuration, Nanos, Rate};
use t3dd_ecs::World;
use t3dd_frame::conductor::{
    GraphState, ImageGroup, ImageInput, ImageReport, ImageRequest, OutputBoard, OutputStage,
    StageLease, StageRequest, StageState,
};
use t3dd_gpu::{EXTENT_AXES, GpuDevice, ImageAccess, QueueRole};
use t3dd_module::{ServiceContext, ServiceRequester};
use t3dd_render_graph::{
    GraphBefore, ImageEnd, ImageLoss, OutputDesc, OutputHooks, OutputImage, OutputOutcome,
    RenderGraphState, RenderGraphs, RenderOutputId,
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

/// Who is told of each image of the output that came back.
pub trait ImageWatch: core::fmt::Debug + Send + Sync {
    /// An image came back; whether it `drew`: one lost comes back at once, without a fault. On the
    /// thread of the conductor, between two images: no wait.
    fn image_done(&self, report: &ImageReport, drew: bool);
}

/// What an offscreen output is opened with.
#[derive(Clone, Debug)]
pub struct OffscreenRules {
    /// The size of its images, width then height, in pixels.
    pub extent: [u32; EXTENT_AXES],
    /// The least time between the starts of two of its images.
    pub period: NanoDuration,
    /// With one, an image leaves at each period, news or not: a measure.
    pub watch: Option<Arc<dyn ImageWatch>>,
}

/// What the stage says to the point of service.
#[derive(Debug, Default)]
struct Shared {
    /// The last form that drew an image that left, until it is read.
    proved: AtomicU64,
    /// The form given up, until it is read.
    given_up: AtomicU64,
    /// Whether the output is to open again, whatever its forms.
    lost: AtomicBool,
}

impl Shared {
    /// An image of the form `form` left: the word of those it lost before, not read yet, falls. Read
    /// first: no write at each image.
    fn note_drawn(&self, form: u64) {
        if self.given_up.load(Ordering::Acquire) == form {
            self.given_up.store(NO_FORM, Ordering::Release);
        }
    }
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

    /// The image due at `now`; `held`, asked when one is, says that it waits for another period.
    fn image_due(&mut self, now: Nanos, held: impl FnOnce() -> bool) -> Option<ImageRequest> {
        if now < self.next {
            return None;
        }
        self.next = now.saturating_add(self.period);
        if held() {
            return None;
        }
        Some(ImageRequest {
            redraw: core::mem::take(&mut self.asked),
            ..ImageRequest::at(now)
        })
    }
}

/// The images the card may not have ended yet. One more than the device has rings for is lost at its
/// plan, at once: without this bound, a card slower than the processor would lose most of them.
#[derive(Debug)]
struct InFlight {
    /// The values of the main queue the last images end at, by turns: as many as may be in flight.
    ends: Box<[u64]>,
    next: usize,
}

impl InFlight {
    /// On a device whose rings hold `capacity` images, the one being recorded among them.
    fn new(capacity: u32) -> Self {
        let most = usize::try_from(capacity.saturating_sub(1))
            .unwrap_or(1)
            .max(1);
        Self {
            ends: vec![0; most].into(),
            next: 0,
        }
    }

    /// An image left, which the card ends at `value`.
    fn note(&mut self, value: u64) {
        self.ends[self.next] = value;
        self.next = (self.next + 1) % self.ends.len();
    }

    /// Whether as many as may be are in flight, the card having reached `completed`: the
    /// values only grow, the next one written over is the oldest.
    fn is_full(&self, completed: u64) -> bool {
        self.ends[self.next] > completed
    }
}

/// What follows an image that came back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// It drew: its form is proved.
    Proved,
    /// It was lost: another one is asked.
    Again,
    /// Its form lost as many images as it may.
    GiveUp,
    /// The device ends, or its tapes are lost: the output opens again, no form is at fault.
    Reopen,
}

impl Next {
    /// After an image that ended as `lost` says, whose run `failed` or not; `gives_up`: whether its
    /// form lost as many as it may.
    fn after(lost: Option<ImageLoss>, failed: bool, gives_up: bool) -> Self {
        match lost {
            Some(ImageLoss::DeviceEnded | ImageLoss::TapesLost) => Self::Reopen,
            None if !failed => Self::Proved,
            _ if gives_up => Self::GiveUp,
            _ => Self::Again,
        }
    }
}

/// The stage of the output.
struct OffscreenStage {
    shared: Arc<Shared>,
    outcome: OutputOutcome,
    service: ServiceRequester,
    clock: ImageClock,
    /// The images begun when the last one was judged.
    begun: u64,
    /// The form of the last image, and its images in a row whose run failed.
    form: u64,
    failed_runs: u32,
    proved: u64,
    access: ImageAccess,
    in_flight: InFlight,
    watch: Option<Arc<dyn ImageWatch>>,
}

impl OutputStage for OffscreenStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        // Looked at again a period later: the images in flight keep the card busy meanwhile.
        self.clock.image_due(now, || {
            self.access
                .enter()
                .is_some_and(|device| self.in_flight.is_full(device.completed(QueueRole::Main)))
        })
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
        let unplanned = end.begun == self.begun;
        let failed = unplanned || report.failed;
        self.begun = end.begun;
        if self.form != end.form {
            self.form = end.form;
            self.failed_runs = 0;
        }
        self.failed_runs = if failed {
            self.failed_runs.saturating_add(1)
        } else {
            0
        };
        if end.lost.is_none_or(ImageLoss::went_to_its_end)
            && let Some(device) = self.access.enter()
        {
            self.in_flight
                .note(device.last_point(QueueRole::Main).value);
        }
        let gives_up = self.outcome.gives_up_after(end.form, self.failed_runs)
            || (self.proved != end.form && self.outcome.names_gone_objects());
        match Next::after(end.lost, failed, gives_up) {
            Next::Proved => {
                self.shared.note_drawn(end.form);
                self.outcome.drew();
                if self.proved != end.form {
                    self.proved = end.form;
                    self.shared.proved.store(end.form, Ordering::Release);
                    self.service.request();
                }
            }
            Next::Again => self.clock.asked = true,
            Next::GiveUp => {
                // Before its plan: the outcome says the image before it.
                self.outcome.give_up(if unplanned {
                    ImageEnd {
                        lost: Some(ImageLoss::Interrupted),
                        ..end
                    }
                } else {
                    end
                });
                self.shared.given_up.store(end.form, Ordering::Release);
                self.service.request();
            }
            Next::Reopen => {
                // Asked at each image lost so: the next device is not there at once.
                self.clock.asked = true;
                self.shared.lost.store(true, Ordering::Release);
                self.service.request();
            }
        }
        if let Some(watch) = &self.watch {
            watch.image_done(report, end.lost.is_none() && !failed);
            self.clock.asked = true;
        }
    }

    fn system_image_requested(&mut self) {
        self.clock.asked = true;
    }

    fn image_group(&self) -> Option<ImageGroup> {
        Some(ImageGroup(self.access.group()))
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
    in_flight_capacity: u32,
    period: NanoDuration,
    watch: Option<Arc<dyn ImageWatch>>,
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
            in_flight_capacity: device.images_in_flight_capacity(),
            period: rules.period,
            watch: rules.watch.clone(),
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

    /// Whether it serves on `device`: not on another one, nor once lost while the device goes on.
    /// Lost with its device, it waits for the next one.
    fn serves_on(&self, device: &Arc<GpuDevice>) -> bool {
        self.access.same_device(&Arc::downgrade(device))
            && !(self.shared.lost.load(Ordering::Acquire) && self.access.enter().is_some())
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
                        begun: 0,
                        form: NO_FORM,
                        failed_runs: 0,
                        proved: NO_FORM,
                        access: self.access.clone(),
                        in_flight: InFlight::new(self.in_flight_capacity),
                        watch: self.watch.clone(),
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
pub struct Offscreen {
    rules: OffscreenRules,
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
    /// An output not open yet, opened with `rules`.
    pub fn new(rules: OffscreenRules) -> Self {
        Self {
            rules,
            opened: None,
            failed: false,
        }
    }

    /// Opens the output once the device is there, opens it again on another device or once lost, and
    /// follows its graphs.
    pub fn serve(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        service: &ServiceRequester,
    ) -> OffscreenServed {
        let device = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade());
        let serves = |opened: &Opened| device.as_ref().is_some_and(|held| opened.serves_on(held));
        if let Some(opened) = self.opened.take_if(|opened| !serves(opened)) {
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
        match self.follow(ctx, device, service) {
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
            none => none.insert(Opened::open(
                &mut state.graphs,
                device,
                &self.rules,
                service,
            )?),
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
    /// request kept after the image it asked; that of an image held dropped with it.
    #[test]
    fn an_image_is_due_each_period() {
        let mut clock = ImageClock::new(NanoDuration(10));
        let due = |clock: &mut ImageClock, now| {
            let due = clock.image_due(Nanos(now), || false);
            due.map(|due| due.redraw)
        };
        assert_eq!(due(&mut clock, 5), Some(true));
        assert_eq!(due(&mut clock, 14), None);
        assert_eq!(due(&mut clock, 15), Some(false));
        clock.asked = true;
        assert_eq!(due(&mut clock, 20), None);
        assert_eq!(due(&mut clock, 25), Some(true));
        assert_eq!(due(&mut clock, 35), Some(false));
        clock.asked = true;
        assert!(clock.image_due(Nanos(45), || true).is_none());
        assert_eq!(due(&mut clock, 54), None);
        assert_eq!(due(&mut clock, 55), Some(true));
    }

    /// No image starts while the card has all those its rings hold but one to end. Faults to see
    /// failing: the bound of the rings itself, which loses an image at each turn; the end of an image
    /// written over that of the last one.
    #[test]
    fn an_image_waits_for_the_end_of_one_in_flight() {
        let mut in_flight = InFlight::new(3);
        assert!(!in_flight.is_full(0));
        in_flight.note(4);
        assert!(!in_flight.is_full(0));
        in_flight.note(6);
        assert!(in_flight.is_full(3));
        assert!(!in_flight.is_full(4), "the first one ended");
        in_flight.note(9);
        assert!(in_flight.is_full(5));
        assert!(!in_flight.is_full(6));
    }

    /// A form that draws again is not given up for the images it lost before. Fault to see failing: the
    /// word kept, which ends for ever an output that draws.
    #[test]
    fn a_form_that_draws_again_is_not_given_up() {
        let shared = Shared::default();
        shared.given_up.store(3, Ordering::Release);
        shared.note_drawn(2);
        assert_eq!(shared.given_up.load(Ordering::Acquire), 3, "another form");
        shared.note_drawn(3);
        assert_eq!(shared.given_up.load(Ordering::Acquire), NO_FORM);
    }

    /// The end of the device accuses no form, however many images it loses: the output opens again.
    /// A form is given up for what counts against it alone. Fault to see failing: every loss judged
    /// by the count of its form, which ends the output for ever with the device.
    #[test]
    fn the_end_of_the_device_gives_no_form_up() {
        for lost in [ImageLoss::DeviceEnded, ImageLoss::TapesLost] {
            assert_eq!(Next::after(Some(lost), true, true), Next::Reopen);
        }
        let fault = Some(ImageLoss::PassFault);
        assert_eq!(Next::after(fault, false, false), Next::Again);
        assert_eq!(Next::after(fault, false, true), Next::GiveUp);
        assert_eq!(Next::after(None, false, false), Next::Proved);
        assert_eq!(Next::after(None, true, false), Next::Again);
    }
}
