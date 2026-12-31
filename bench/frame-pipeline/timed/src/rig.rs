//! The conductor the parts measure: a scheduler of one worker of frame and one of service, the
//! calling thread attached as its conductor, and stages that draw when asked. The cycles are led by
//! hand, at the instant of the clock.

use core::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{
    HostKind, HostProfile, ModuleName, NameKey, NanoDuration, Nanos, Rate, SessionSeed,
    ShippedOutput,
};
use t3dd_command::{Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder};
use t3dd_frame::commands::FRAME_SET;
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, GraphState, ImageReport, ImageRequest,
    NoServices, OutputBoard, OutputId, OutputStage, ParkWaiter, StageLease, StageRequest,
    StageState,
};
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, Count, ExclusiveOutcome, ExclusiveTask, GraphSpec,
    NodeKind, NodeSpec, RunInput, Scheduler, SchedulerConfig, TaskContext, TaskFault,
};

/// Fixed (structure): one worker of frame plays the images, and one of service frees the graphs
/// replaced: the least that keeps both off the thread timed.
const WORKERS: u32 = 1;

/// Fixed (structure): the busy threads of the program: the conductor, which looks for its lots
/// without sleeping, and the two workers.
const BUSY_THREADS: u64 = 3;

/// Fixed (format): the module that owns the graphs of this program.
const MODULE: ModuleName = ModuleName("bench");

/// A node of a graph of an image that draws nothing: what a graph does is not measured.
struct Nothing;

impl ExclusiveTask for Nothing {
    fn run(
        &self,
        _: &TaskContext<'_>,
        _: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Finish)
    }
}

/// A stage that draws once per request, as an editor at rest.
#[derive(Default)]
struct OnDemand {
    asked: bool,
}

impl OutputStage for OnDemand {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        core::mem::take(&mut self.asked).then(|| ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        self.asked.then_some(Nanos(0))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn system_image_requested(&mut self) {
        self.asked = true;
    }
}

/// A stage of the bench, added.
pub struct Stage {
    lease: StageLease,
    output: OutputId,
}

/// The conductor and what it needs to be led.
pub struct Rig {
    scheduler: Scheduler,
    conductor: FrameConductor,
    board: OutputBoard,
    /// The nodes of a graph.
    nodes: u32,
}

/// The registry that receives the events of the board, as in a game: an exchange sends one.
fn registry() -> Result<Registry, String> {
    // Fixed (structure): a game in development, no right asked and no folder of data: nothing here
    // calls a command. The bound of a history nobody writes is one byte.
    let settings = CommandSettingsValues::with_rules(None, 1);
    let host = HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0),
        steps_per_second: Rate::WHOLE_MAX,
        project_fingerprint: 0,
    };
    let mut builder = RegistryBuilder::new(&[], &settings, host);
    builder
        .add_set(&FRAME_SET)
        .map_err(|e| format!("the commands of the frame loop: {e}"))?;
    builder.freeze().map_err(|e| format!("the registry: {e}"))
}

impl Rig {
    /// Starts the scheduler and the conductor; each graph has `nodes` nodes.
    pub fn start(nodes: u32) -> Result<Self, String> {
        let topology = timed_tasks::machine()?;
        timed_tasks::fits(
            BUSY_THREADS,
            &topology,
            "the frame loop",
            "nothing: a larger machine",
        )?;
        let config = SchedulerConfig {
            service_workers: Count::Set(WORKERS),
            ..timed_tasks::config(WORKERS)
        };
        let scheduler =
            Scheduler::start(&config, &topology).map_err(|e| format!("the scheduler: {e}"))?;
        let attached = scheduler
            .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
            .map_err(|e| format!("the conductor not attached: {e}"))?;
        let settings = FrameSettings::default();
        let window = NonZeroUsize::new(settings.wait_precision_window)
            .ok_or("a window of the precision of the waits without a wake")?;
        let waiter = ParkWaiter::new(scheduler.clock(), NanoDuration(0), window);
        let conductor = FrameConductor::new(
            &settings,
            Box::new(waiter),
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )
        .map_err(|e| format!("the conductor: {e}"))?;
        let board = conductor.output_board();
        if !board.send_events_to(Arc::new(registry()?)) {
            return Err("the board sends its events elsewhere already".into());
        }
        Ok(Self {
            scheduler,
            conductor,
            board,
            nodes,
        })
    }

    /// A graph of an image, compiled and bound, ready to be given.
    pub fn graph(&self) -> Result<BoundGraph, String> {
        // One name for all: no constraint of order names a node here.
        let nodes = (0..self.nodes)
            .map(|_| NodeSpec::new("bench.node", MODULE, NodeKind::Exclusive(Box::new(Nothing))))
            .collect();
        self.scheduler
            .compile_graph(GraphSpec::new("bench.image", nodes))
            .map_err(|e| format!("the graph of an image: {e}"))?
            .bind(&mut ())
            .map_err(|refused| format!("the graph of an image: {}", refused.error.code))
    }

    /// Adds the stage `name`, its first image drawn.
    pub fn stage(&mut self, name: &str) -> Result<Stage, String> {
        let request = StageRequest {
            name: NameKey::new(name).map_err(|e| format!("{name}: {e}"))?,
            stage: Box::new(OnDemand::default()),
            graph: self.graph()?,
        };
        let mut lease = self
            .board
            .add_stage(request)
            .map_err(|_| format!("the stage {name} came back"))?;
        self.settle()?;
        match lease.state() {
            StageState::Added { output, .. } => Ok(Stage { lease, output }),
            state => Err(format!("the stage {name} was not added: {state:?}")),
        }
    }

    /// Deposits `graph` for `stage`, off any cycle.
    pub fn replace(&self, stage: &Stage, graph: BoundGraph) -> Result<(), String> {
        self.board
            .replace_graph(&stage.lease, graph)
            .map_err(|_| "a graph came back at its deposit".into())
    }

    /// Asks an image of `stage`, and times the one cycle that launches it, in nanoseconds; then
    /// takes the image back, off the time.
    pub fn time_image(&mut self, stage: &Stage) -> Result<f64, String> {
        let before = self.images(stage)?;
        self.conductor.image_requests().request(stage.output);
        let now = self.scheduler.clock().now();
        let start = Instant::now();
        let done = self.conductor.cycle(&self.scheduler, &mut NoServices, now);
        let took = start.elapsed();
        done.map_err(|e| format!("a cycle: {e}"))?;
        if self.images(stage)? != before + 1 {
            return Err("the cycle timed launched no image".into());
        }
        self.settle()?;
        // Under 2⁵³ ns, a hundred days: exact.
        Ok(bench_runner::whole_nanos(took) as f64)
    }

    /// Whether the last graph deposited for `stage` is in force; a second reading says no.
    pub fn exchanged(&self, stage: &mut Stage) -> bool {
        stage.lease.graph_state() == GraphState::InForce
    }

    /// The images of `stage` launched so far.
    fn images(&self, stage: &Stage) -> Result<u64, String> {
        self.conductor
            .output_images(stage.output)
            .map(|(launched, _)| launched)
            .ok_or_else(|| "the stage left".into())
    }

    /// Cycles until every lot is back.
    fn settle(&mut self) -> Result<(), String> {
        loop {
            let now = self.scheduler.clock().now();
            self.conductor
                .cycle(&self.scheduler, &mut NoServices, now)
                .map_err(|e| format!("a cycle: {e}"))?;
            if self.conductor.in_flight() == 0 {
                return Ok(());
            }
            std::thread::yield_now();
        }
    }

    /// Closes the conductor, then stops the scheduler.
    pub fn stop(self) -> Result<(), String> {
        self.conductor
            .close(&self.scheduler, &mut NoServices)
            .map_err(|e| format!("the conductor closed: {e}"))?;
        self.scheduler.stop();
        Ok(())
    }
}
