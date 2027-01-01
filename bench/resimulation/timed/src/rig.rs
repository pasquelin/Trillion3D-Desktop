//! The track the part measures: a scheduler, the calling thread attached as its conductor, and one
//! paused track led by its commands, as a tool leads it. The cycles are led by hand, at the instant of
//! the clock.

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, NanoDuration, Rate, SessionSeed,
    ShippedOutput, TrackId, intern,
};
use t3dd_command::{
    BoundaryBudget, CallRequest, CallSource, CallTicket, Capabilities, CommandSettingsValues,
    Envelope, HostFacts, PlayLimits, PlayValues, Registry, RegistryBuilder, Status,
};
use t3dd_ecs::World;
use t3dd_frame::clock::StepMode;
use t3dd_frame::commands::{FRAME_SET, FrameStepCommand};
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, ParkWaiter, TrackGraphs,
};
use t3dd_frame::resim::commands::{
    FrameResimEnableCommand, FrameResimRunCommand, ResimRunResult, SET,
};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::settings::FrameResimSettings;
use t3dd_frame::step::{BoundarySettingsReader, StepTarget, StepTemplate};
use t3dd_frame::track::{TrackRole, TrackSpec};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Count, Scheduler, SchedulerConfig};

use crate::load;

/// Fixed (structure): one worker of service: a track has lots of service.
const SERVICE_WORKERS: u32 = 1;

/// Fixed (structure): the busy threads beside the workers of frame: the conductor, which looks for
/// its lots without sleeping, and the worker of service.
const OTHER_THREADS: u32 = 1 + SERVICE_WORKERS;

/// Fixed (format): the number of the source of the calls, the only one of the program.
const SOURCE: u32 = 1;

/// Fixed (unit): the milliseconds of a second.
const MS_PER_SECOND: u64 = 1000;

/// The modules the registry knows.
static DIRECTORY: [KnownModule; 1] = [KnownModule {
    name: ModuleName("frame"),
    extra_domains: &[],
    hosts: HostSet::ALL,
}];

/// What node 1 reads: the declared defaults, the budget of a boundary without a limit (0): a call is
/// played at the boundary it waits for. The world has no copy of a setting, so the sets named are
/// never read.
const READER: BoundarySettingsReader = BoundarySettingsReader {
    budget_set: FrameResimSettings::DECL,
    limits_set: FrameResimSettings::DECL,
    read: read_boundary,
};

fn read_boundary(_: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let budget = BoundaryBudget {
        budget_permille: 0,
        ..BoundaryBudget::with_defaults(step_ns(rate))
    };
    (budget, PlayLimits::from_values(PlayValues::default(), rate))
}

/// What a step of `rate` lasts, in nanoseconds.
fn step_ns(rate: Rate) -> u64 {
    u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX)
}

/// The track and what it needs to be led.
pub struct Rig {
    scheduler: Scheduler,
    conductor: FrameConductor,
    registry: Arc<Registry>,
    source: CallSource,
    track: TrackId,
    workers: u32,
}

/// The registry of the commands of the track.
fn registry(rate: Rate) -> Result<Registry, String> {
    // Fixed (structure): a game in development, no right asked and no folder of data. The bound of a
    // history nobody writes is one byte.
    let settings = CommandSettingsValues::with_rules(None, 1);
    let host = HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0),
        steps_per_second: rate,
        project_fingerprint: 0,
    };
    let mut builder = RegistryBuilder::new(&DIRECTORY, &settings, host);
    for set in [&FRAME_SET, &SET] {
        builder
            .add_set(set)
            .map_err(|e| format!("the commands of the frame loop: {e}"))?;
    }
    builder.freeze().map_err(|e| format!("the registry: {e}"))
}

impl Rig {
    /// Starts the scheduler, the conductor and the track, paused, at `rate_hz` steps a second, in a
    /// world of `entities` bodies, `predicted` of them marked. `workers` of frame, or as many as the
    /// machine has units left when 0.
    pub fn start(
        workers: u32,
        rate_hz: u32,
        entities: u32,
        predicted: u32,
    ) -> Result<Self, String> {
        let topology = timed_tasks::machine()?;
        let workers = match workers {
            0 => u32::try_from(topology.permitted_units().len())
                .unwrap_or(u32::MAX)
                .saturating_sub(OTHER_THREADS)
                .max(1),
            workers => workers,
        };
        timed_tasks::fits(
            u64::from(workers) + u64::from(OTHER_THREADS),
            &topology,
            "the frame loop",
            "the workers",
        )?;
        let config = SchedulerConfig {
            service_workers: Count::Set(SERVICE_WORKERS),
            ..timed_tasks::config(workers)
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
        let mut conductor = FrameConductor::new(
            &settings,
            Box::new(waiter),
            attached,
            &scheduler,
            ConductorDrive::Owned,
        )
        .map_err(|e| format!("the conductor: {e}"))?;
        let rate = Rate::whole(rate_hz);
        let registry = Arc::new(registry(rate)?);
        let mut world = load::world(entities, predicted, step_ns(rate))?;
        let step = StepTemplate::ordinary()
            .with_commands(Arc::clone(&registry), READER)
            .assemble(&StepTarget::of(&world), &load::SYSTEMS)
            .map_err(|e| format!("the step assembled: {e}"))?
            .compile(&scheduler, None)
            .map_err(|e| format!("the step compiled: {e}"))?
            .bind(&mut world)
            .map_err(|refused| format!("the step bound: {}", refused.error))?;
        let service = ServiceTemplate::track()
            .bound(&scheduler, &mut world)
            .map_err(|e| format!("the graph of service: {e}"))?;
        let spec = TrackSpec {
            name: intern("bench").map_err(|e| format!("the name of the track: {e}"))?,
            rate,
            step_mode: StepMode::Fixed,
            paused: true,
            role: TrackRole::Authority,
        };
        let graphs = TrackGraphs {
            step,
            service,
            more: Vec::new(),
        };
        let track = conductor
            .add_track(&scheduler, spec, world, graphs)
            .map_err(|e| format!("the track: {e}"))?;
        conductor
            .open_boundary(track)
            .map_err(|e| format!("the boundary of the track: {e}"))?;
        Ok(Self {
            scheduler,
            conductor,
            registry,
            source: CallSource::interface(SOURCE),
            track,
            workers,
        })
    }

    /// The workers of frame.
    pub const fn workers(&self) -> u32 {
        self.workers
    }

    /// Keeps the last steps of the track, `steps` at least, those of the marked entities alone.
    pub fn keep(&mut self, steps: u64, rate_hz: u32) -> Result<(), String> {
        // One step more: a track goes back to the end of the step before the burst.
        let window_ms = ((steps + 1) * MS_PER_SECOND).div_ceil(u64::from(rate_hz));
        let args = format!("{{\"scope\":\"marked\",\"window_ms\":{window_ms}}}");
        self.done(FrameResimEnableCommand::NAME, &args).map(|_| ())
    }

    /// Plays `steps` steps.
    pub fn play(&mut self, steps: u64) -> Result<(), String> {
        let args = format!("{{\"steps\":{steps}}}");
        self.done(FrameStepCommand::NAME, &args).map(|_| ())
    }

    /// Plays again the steps after `from`.
    pub fn again(&mut self, from: u64) -> Result<ResimRunResult, String> {
        let args = format!("{{\"from_tick\":\"{from}\"}}");
        self.done(FrameResimRunCommand::NAME, &args)?
            .result_as::<ResimRunResult>()
            .copied()
            .ok_or_else(|| "the burst answered another result".into())
    }

    /// Calls `name` with `args` on the track, and leads the cycles until its answer.
    fn done(&mut self, name: &'static str, args: &str) -> Result<Box<Envelope>, String> {
        let request = CallRequest {
            track: Some(self.track),
            ..CallRequest::json(name, args)
        };
        let mut answer = match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(answer) => Some(answer),
            CallTicket::Queued(_) => None,
        };
        loop {
            // One call at a time: the answer taken is its own, `pending` first for a long one.
            match answer {
                Some(answer) if answer.status == Status::Done => return Ok(answer),
                Some(answer) if answer.status != Status::Pending => {
                    return Err(format!("{name}: {answer:?}"));
                }
                _ => {}
            }
            let now = self.scheduler.clock().now();
            self.conductor
                .cycle(&self.scheduler, &mut NoServices, now)
                .map_err(|e| format!("a cycle: {e}"))?;
            answer = self.registry.take_outbound();
            std::hint::spin_loop();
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
