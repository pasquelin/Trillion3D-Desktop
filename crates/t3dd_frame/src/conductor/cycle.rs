//! The conductor and its cycle (`docs/design/frame.md` §3.5): read the clock once, take back
//! the lots that came back, launch the lots due, sleep until the next deadline.

use core::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::{
    FrameIndex, MonotonicClock, NameKey, NanoDuration, Nanos, Rate, TickIndex, TrackId,
};
use t3dd_ecs::World;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{PublishTarget, PublishedCopies};
use t3dd_tasks::{
    AttachedThread, Band, BoundGraph, GraphSlot, PortId, RunInput, RunOutcome, RunReport,
    Scheduler, VersionBase,
};

use super::config::{ConductorDrive, FrameSettings};
use super::errors;
use super::hook::{LotChoice, TrackHook};
use super::lot::{ImageInput, MainServiceLoad, SleepRequest, TrackLot};
use super::mail::{RouteEntry, SettingsReturns};
use super::output::{FrameLoad, FrameLoadCell, ImageReport, ImageRequest, OutputId, OutputStage};
use super::port::{FrameCompletionPort, LotKind, Returned, RunEndHook};
use super::service::{ServiceDemand, ServiceSource};
use super::waiter::{ConductorWaiter, WaitPrecision, WakeCause, WakeHandle};
use crate::clock::{ClockMode, Due, LotPlan, StepMode};
use crate::clock_source::{ClockSourceState, ExternalClockFeed, ExternalClockSource, SourceChange};
use crate::pacing::{PacingMarker, PacingMarkers, PresentationClock};
use crate::ring::FrameRing;
use crate::track::{FrameError, SimTrack, TrackSpec, TrackState, TrackTable};

/// The graphs a track is born with, compiled off the frame and bound: its steps, its service,
/// and any other (the graph of resimulation of a predicting track): the conductor installs
/// them all before the track's first lot. A track never exists without its graphs.
pub struct TrackGraphs {
    /// The graph of its steps.
    pub step: BoundGraph,
    /// The graph of its service lot.
    pub service: BoundGraph,
    /// Its other graphs, which its hook may name.
    pub more: Vec<BoundGraph>,
}

/// The slots of the graphs of a track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackSlots {
    /// The graph of its steps.
    pub step: GraphSlot,
    /// The graph of its service lot.
    pub service: GraphSlot,
    /// Its other graphs, in the order they were given.
    pub more: Vec<GraphSlot>,
}

/// A lot in flight.
#[derive(Clone, Copy, Debug)]
struct Flight {
    kind: LotKind,
    plan: LotPlan,
}

/// Why a track's steps wait for an image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Blocked {
    /// Its steps may leave.
    No,
    /// Its published steps fill `max_pending_ticks`: it plans again at the instant its lag
    /// would pass `max_backlog_ticks`, to drop it, or when an image comes back.
    Room,
    /// Every slot of its ring is in a lot: it waits for an image to give one back.
    Slot,
}

/// What the conductor keeps of a track beside its `SimTrack`.
struct TrackEntry {
    carrier: Option<Box<dyn RunInput>>,
    slots: TrackSlots,
    ring: FrameRing,
    version_base: VersionBase,
    flight: Option<Flight>,
    hook: Option<Box<dyn TrackHook>>,
    waits_on: Option<TrackId>,
    fell_back: bool,
    lockstep_done: bool,
    variable_image: u64,
    blocked: Blocked,
    left_over_half: bool,
    lots: [u64; 2],
    refused: [u64; 2],
    steps: u64,
    failed: u64,
}

/// What the conductor keeps of an output stage.
struct StageEntry {
    name: NameKey,
    stage: Box<dyn OutputStage>,
    graph: GraphSlot,
    carrier: Option<Box<dyn RunInput>>,
    launched: Option<Nanos>,
    next_image: u64,
    last_start: Option<Nanos>,
    load: Arc<FrameLoadCell>,
    images: u64,
    refused: u64,
    failed: u64,
    left_over_half: bool,
}

/// Where the lockstep cycle is (§3.16 point 2): the steps of an image, then the image, then
/// the steps of the next.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LockstepPhase {
    /// The tracks in lockstep play their steps of the next image.
    Steps,
    /// The phase master shows them: no step leaves until it is back.
    Image,
}

/// What one cycle did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct CycleReport {
    /// The lots taken back.
    pub returned: u32,
    /// The lots launched.
    pub launched: u32,
    /// The images launched.
    pub images: u32,
    /// The steps the lots launched will play.
    pub steps: u32,
    /// The instant to sleep until; `None`: until woken.
    pub deadline: Option<Nanos>,
}

/// What `run_one_image` did: the image launched, if any, and the steps launched before it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ImageOutcome {
    /// The image launched by the phase master; `None` when its last one was still in flight.
    pub image: Option<FrameIndex>,
    /// The steps the lots launched by this call will play.
    pub steps: u32,
    /// The lots taken back.
    pub returned: u32,
}

/// The counts the conductor keeps, read by `frame.status` (frame-L6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ConductorStatus {
    /// Its cycles.
    pub cycles: u64,
    /// Its wakes at a deadline.
    pub wakes_at_deadline: u64,
    /// Its wakes before a deadline.
    pub wakes_woken: u64,
    /// Its lots refused by the scheduler, by kind of lot (`frame.run_refused`).
    pub run_refused: [u64; 3],
    /// The cycles the main track's service lot was held back (`frame.settings.held_back`).
    pub settings_held_back: u64,
    /// The lots that failed, by kind (`frame.stage_failed`).
    pub stage_failed: [u64; 3],
    /// The lots of steps of no step launched for a paused track with settings to apply.
    pub settings_only_lots: u64,
    /// The sleeping tracks woken by settings.
    pub woken_by_settings: u64,
    /// The service lots launched for the deadline of the settings service.
    pub service_due_lots: u64,
    /// The questions to track hooks.
    pub hook_calls: u64,
    /// The pacing markers set.
    pub markers: u64,
    /// The waits of the conductor's own loop.
    pub waits: u64,
    /// The lots that found every slot of their track in a lot.
    pub slot_blocked: u64,
    /// The graphs of service a lot bound that the scheduler refused to install.
    pub service_graphs_refused: u64,
}

/// The request to stop a conductor's loop, from any thread.
#[derive(Clone, Debug)]
pub struct ConductorStop {
    flag: Arc<AtomicBool>,
    wake: WakeHandle,
}

impl ConductorStop {
    /// Asks the loop to stop: it takes back every lot in flight, then returns.
    pub fn request(&self) {
        self.flag.store(true, Ordering::Release);
        self.wake.wake();
    }
}

/// The conductor of the frame loop (§3.5): on the thread that calls `run`, attached to the
/// scheduler as its conductor, presently asleep.
pub struct FrameConductor {
    settings: FrameSettings,
    drive: ConductorDrive,
    waiter: Box<dyn ConductorWaiter>,
    attached: AttachedThread,
    clock: MonotonicClock,
    port: Arc<FrameCompletionPort>,
    port_id: PortId,
    tracks: TrackTable,
    entries: Vec<Option<TrackEntry>>,
    main_track: Option<TrackId>,
    main_load: Option<Box<MainServiceLoad>>,
    service_due: Option<Nanos>,
    stages: Vec<StageEntry>,
    spare_returns: Vec<SettingsReturns>,
    in_flight: usize,
    source: Option<ExternalClockFeed>,
    markers: Option<Box<dyn PacingMarkers>>,
    presentation: Option<Box<dyn PresentationClock>>,
    target_period: Option<NanoDuration>,
    lockstep: LockstepPhase,
    host_anchored: bool,
    last_now: Nanos,
    stop: Arc<AtomicBool>,
    status: ConductorStatus,
}

/// The input of a track's lots, from its carrier.
#[inline]
fn track_lot(carrier: &mut Option<Box<dyn RunInput>>) -> Option<&mut TrackLot> {
    carrier.as_mut()?.as_any_mut().downcast_mut::<TrackLot>()
}

/// The input of a stage's images, from its carrier.
#[inline]
fn image_input(carrier: &mut Option<Box<dyn RunInput>>) -> Option<&mut ImageInput> {
    carrier.as_mut()?.as_any_mut().downcast_mut::<ImageInput>()
}

/// The steps a run played, from how it ended.
#[inline]
fn steps_played(plan: &LotPlan, report: &RunReport, outcome: RunOutcome) -> u32 {
    let played = match outcome {
        RunOutcome::Done if plan.ticks > 0 => report.steps.saturating_add(1),
        RunOutcome::Done => 0,
        RunOutcome::Ended {
            steps_completed, ..
        } => steps_completed,
        RunOutcome::Failed { .. } => report.steps,
    };
    played.min(plan.ticks)
}

/// The earlier of two deadlines.
#[inline]
fn earlier(deadline: Option<Nanos>, other: Nanos) -> Option<Nanos> {
    Some(deadline.map_or(other, |deadline| deadline.min(other)))
}

/// The period of `rate`, in nanoseconds.
#[inline]
fn period_of(rate: Rate) -> NanoDuration {
    NanoDuration(u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX).max(1))
}

impl FrameConductor {
    /// A conductor on `attached`, the thread attached to `scheduler` as its conductor, that
    /// sleeps by `waiter`: its port of end is registered now, for `frame.tracks.limit` + 1
    /// lots in flight; the table of tracks has room for `frame.tracks.initial`.
    ///
    /// # Errors
    ///
    /// The table of ports is full (`task.port_table_full`).
    pub fn new(
        settings: &FrameSettings,
        waiter: Box<dyn ConductorWaiter>,
        attached: AttachedThread,
        scheduler: &Scheduler,
        drive: ConductorDrive,
    ) -> Result<Self, FrameError> {
        let wake = waiter.wake_handle();
        let capacity =
            NonZeroUsize::new(settings.tracks_limit.saturating_add(1)).unwrap_or(NonZeroUsize::MIN);
        let port = Arc::new(FrameCompletionPort::new(capacity, wake.clone()));
        let port_id = scheduler
            .register_port(Arc::clone(&port) as Arc<dyn t3dd_tasks::CompletionPort>)
            .map_err(|error| errors::graph(&error))?;
        let clock = scheduler.clock();
        let owners = settings.tracks_initial.saturating_add(1);
        Ok(Self {
            settings: *settings,
            drive,
            waiter,
            attached,
            clock,
            port,
            port_id,
            tracks: TrackTable::new(settings.tracks_initial, settings.tracks_limit),
            entries: Vec::with_capacity(settings.tracks_initial),
            main_track: None,
            main_load: Some(Box::new(MainServiceLoad::new(owners))),
            service_due: None,
            stages: Vec::new(),
            spare_returns: Vec::with_capacity(owners),
            in_flight: 0,
            source: None,
            markers: None,
            presentation: None,
            target_period: None,
            lockstep: LockstepPhase::Steps,
            host_anchored: false,
            last_now: clock.now(),
            stop: Arc::new(AtomicBool::new(false)),
            status: ConductorStatus::default(),
        })
    }

    /// The time of the last cycle, or of the start: what a track added now is anchored at.
    pub fn time(&self) -> Nanos {
        self.last_now
    }

    /// The handle that wakes the conductor: for the commands, the journal, the sources.
    pub fn wake_handle(&self) -> WakeHandle {
        self.waiter.wake_handle()
    }

    /// The request that stops `run`.
    pub fn stop_handle(&self) -> ConductorStop {
        ConductorStop {
            flag: Arc::clone(&self.stop),
            wake: self.waiter.wake_handle(),
        }
    }

    /// Places the hook of end of the runs of `kind` (frame-L3 places the lots of steps'):
    /// once only, `false` when one is already placed.
    pub fn set_run_end_hook(&mut self, kind: LotKind, hook: RunEndHook) -> bool {
        self.port.set_hook(kind, hook)
    }

    /// The pacing markers; none by default.
    pub fn set_pacing_markers(&mut self, markers: Option<Box<dyn PacingMarkers>>) {
        self.markers = markers;
    }

    /// The presentation clock P2 fills, or the simulated one of the test stage; none by
    /// default.
    pub fn set_presentation_clock(&mut self, clock: Option<Box<dyn PresentationClock>>) {
        self.presentation = clock;
    }

    /// The presentation clock, if one was given.
    pub fn presentation_clock(&self) -> Option<&dyn PresentationClock> {
        self.presentation.as_deref()
    }

    /// The hook of `track`; none removes it.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`.
    pub fn set_track_hook(
        &mut self,
        track: TrackId,
        hook: Option<Box<dyn TrackHook>>,
    ) -> Result<(), FrameError> {
        self.tracks.find(track)?;
        if let Some(entry) = self.entry_mut(track) {
            entry.hook = hook;
            entry.waits_on = None;
        }
        Ok(())
    }

    /// The main track: the first added unless set. Its service lot carries the settings
    /// service.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track`.
    pub fn set_main_track(&mut self, track: TrackId) -> Result<(), FrameError> {
        self.tracks.find(track)?;
        self.main_track = Some(track);
        Ok(())
    }

    /// The main track.
    pub fn main_track(&self) -> Option<TrackId> {
        self.main_track
    }

    /// The state of the main track's settings service, at home between two of its lots:
    /// what frame-L3 fills before `run` (the service, the global ring of the record).
    pub fn main_service_load(&mut self) -> Option<&mut MainServiceLoad> {
        self.main_load.as_deref_mut()
    }

    /// The table of tracks.
    pub fn tracks(&self) -> &TrackTable {
        &self.tracks
    }

    /// The table of tracks, to change: pause, resume, groups.
    pub fn tracks_mut(&mut self) -> &mut TrackTable {
        &mut self.tracks
    }

    /// The slots of the graphs of `track`.
    pub fn track_slots(&self, track: TrackId) -> Option<&TrackSlots> {
        Some(&self.entry(track)?.slots)
    }

    /// The ring of `track`.
    pub fn ring(&self, track: TrackId) -> Option<&FrameRing> {
        Some(&self.entry(track)?.ring)
    }

    /// The input of `track`'s lots, when it is home.
    pub fn track_lot(&mut self, track: TrackId) -> Option<&mut TrackLot> {
        track_lot(&mut self.entry_mut(track)?.carrier)
    }

    /// The input of `output`'s images, when it is home.
    pub fn image_input(&mut self, output: OutputId) -> Option<&mut ImageInput> {
        image_input(&mut self.stages.get_mut(usize::from(output.0))?.carrier)
    }

    /// The lots of steps and of service launched for `track`, and those refused.
    pub fn track_lots(&self, track: TrackId) -> Option<([u64; 2], [u64; 2])> {
        let entry = self.entry(track)?;
        Some((entry.lots, entry.refused))
    }

    /// The steps `track` played.
    pub fn track_steps(&self, track: TrackId) -> Option<u64> {
        Some(self.entry(track)?.steps)
    }

    /// Whether `track` has a lot in flight.
    pub fn in_flight_of(&self, track: TrackId) -> bool {
        self.entry(track)
            .is_some_and(|entry| entry.flight.is_some())
    }

    /// The lots in flight.
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// The lots back in the port and not yet taken: a host that drives the conductor reads
    /// it to know its lots ended, without waiting.
    pub fn lots_back(&self) -> usize {
        self.port.waiting()
    }

    /// The counts of the conductor.
    pub fn status(&self) -> ConductorStatus {
        self.status
    }

    /// The precision of its waits.
    pub fn wait_precision(&self) -> WaitPrecision {
        self.waiter.precision()
    }

    /// The period of an image given to the scheduler: the shortest of the stages, or the
    /// nominal step of the main track without a stage.
    pub fn target_frame_period(&self) -> Option<NanoDuration> {
        self.target_period
    }

    /// The images of `output` launched, and refused by the scheduler.
    pub fn output_images(&self, output: OutputId) -> Option<(u64, u64)> {
        let stage = self.stages.get(usize::from(output.0))?;
        Some((stage.images, stage.refused))
    }

    /// The load of `output` at its last image, read without a lock.
    pub fn frame_load(&self, output: OutputId) -> Option<FrameLoad> {
        Some(self.stages.get(usize::from(output.0))?.load.read())
    }

    /// The stage that sets the phase of the simulation: the one `frame.output.phase_master`
    /// names, `main` when it names none, the first stage when no stage is called `main`;
    /// whether the name fell back (`frame.phase_master_fallback`).
    pub fn phase_master(&self) -> Option<(OutputId, bool)> {
        let find = |name: NameKey| self.stages.iter().position(|stage| stage.name == name);
        let (rank, fell_back) = match find(self.settings.phase_master) {
            Some(rank) => (rank, false),
            None => (find(super::config::MAIN_OUTPUT).unwrap_or(0), true),
        };
        let raw = u16::try_from(rank).ok()?;
        (rank < self.stages.len()).then_some((OutputId(raw), fell_back))
    }

    /// Where the lockstep cycle is.
    pub fn lockstep_phase(&self) -> LockstepPhase {
        self.lockstep
    }

    /// The state of the external source, if one drives the loop.
    pub fn clock_source(&self) -> Option<ClockSourceState> {
        self.source.as_ref().map(ExternalClockFeed::state)
    }

    /// The lots that found the port full: zero, by construction.
    pub fn port_lost(&self) -> u64 {
        self.port.lost()
    }

    fn entry(&self, track: TrackId) -> Option<&TrackEntry> {
        self.entries.get(usize::from(track.to_raw()))?.as_ref()
    }

    fn entry_mut(&mut self, track: TrackId) -> Option<&mut TrackEntry> {
        self.entries.get_mut(usize::from(track.to_raw()))?.as_mut()
    }

    /// The rate of the phase master, if it has one.
    fn master_rate(&self) -> Option<Rate> {
        let (master, _) = self.phase_master()?;
        self.stages.get(usize::from(master.0))?.stage.rate()
    }

    /// Adds a track with its `world` and its `graphs`, anchored at the time of the last
    /// cycle: the table grows when it must, the graphs are installed in slots reserved now,
    /// and its ring, its mailbox and its list of returns are reserved. Off the steady state:
    /// a command adds a track, never a step.
    ///
    /// # Errors
    ///
    /// `frame.track_limit`; the scheduler refused a slot or an installation.
    pub fn add_track(
        &mut self,
        scheduler: &Scheduler,
        spec: TrackSpec,
        world: World,
        graphs: TrackGraphs,
    ) -> Result<TrackId, FrameError> {
        let master = self.master_rate();
        let settings = self.settings.clock_settings(spec.rate, master);
        if let Some((asked, raised)) = self.settings.lockstep_raise(spec.rate, master) {
            // Off the frame: a track is added by a command, never in a step.
            t3dd_journal::journal!(
                info,
                "frame",
                "lockstep: frame.pipeline.max_pending_ticks raised from {} to {}, the steps of one image",
                asked,
                raised
            );
        }
        let mut sim = SimTrack::new(spec, settings, self.last_now);
        if let Some(source) = &self.source {
            sim.clock.set_external_source(source.state().cadence);
        }
        let anchor = sim.clock.anchor();
        let step = sim.clock.step();
        let pending = usize::try_from(settings.limits.max_pending_ticks).unwrap_or(usize::MAX);
        let id = self.tracks.add(sim)?;
        let installed = Self::install_all(scheduler, graphs);
        let slots = match installed {
            Ok(slots) => slots,
            Err(error) => {
                let _ = self.tracks.remove(id);
                return Err(error);
            }
        };
        let mailbox_slots = self.settings.settings_mailbox_slots;
        let carrier: Box<dyn RunInput> =
            Box::new(TrackLot::new(id, world, anchor, step, mailbox_slots));
        let entry = TrackEntry {
            carrier: Some(carrier),
            slots,
            ring: FrameRing::new(id, self.settings.pipeline_slots, pending),
            version_base: VersionBase::default(),
            flight: None,
            hook: None,
            waits_on: None,
            fell_back: false,
            lockstep_done: false,
            variable_image: 0,
            blocked: Blocked::No,
            left_over_half: false,
            lots: [0; 2],
            refused: [0; 2],
            steps: 0,
            failed: 0,
        };
        let place = usize::from(id.to_raw());
        while self.entries.len() <= place {
            self.entries.push(None);
        }
        if let Some(slot) = self.entries.get_mut(place) {
            *slot = Some(entry);
        }
        self.spare_returns
            .push(SettingsReturns::new(mailbox_slots.saturating_mul(2)));
        self.reserve_owners();
        if self.main_track.is_none() {
            self.main_track = Some(id);
        }
        self.retarget(scheduler);
        Ok(id)
    }

    /// Reserves slots for `graphs` and installs them.
    fn install_all(scheduler: &Scheduler, graphs: TrackGraphs) -> Result<TrackSlots, FrameError> {
        let install = |graph: BoundGraph| -> Result<GraphSlot, FrameError> {
            let slot = scheduler
                .reserve_graph_slot()
                .map_err(|error| errors::graph(&error))?;
            scheduler
                .install_graph(slot, graph)
                .map_err(|refused| errors::graph(&refused.error))?;
            Ok(slot)
        };
        let step = install(graphs.step)?;
        let service = install(graphs.service)?;
        let mut more = Vec::with_capacity(graphs.more.len());
        for graph in graphs.more {
            more.push(install(graph)?);
        }
        Ok(TrackSlots {
            step,
            service,
            more,
        })
    }

    /// Room for every track and stage in what the main service lot and the images carry:
    /// when a track or a stage is added, off the steady state.
    fn reserve_owners(&mut self) {
        let owners = self.tracks.capacity().saturating_add(self.stages.len());
        if let Some(load) = self.main_load.as_deref_mut() {
            load.reserve_for(owners);
        }
        let slots = self
            .tracks
            .capacity()
            .saturating_mul(self.settings.pipeline_slots.max(2));
        for stage in &mut self.stages {
            if let Some(input) = image_input(&mut stage.carrier) {
                let more = slots.saturating_sub(input.taken.capacity());
                input.taken.reserve_exact(more + input.taken.len());
            }
        }
    }

    /// Adds an output stage named `name`: the copies of the settings of its scope are made
    /// now (`output_born`) by the settings service the conductor holds, if any; its mailbox
    /// and list of returns are reserved. Off the steady state.
    ///
    /// # Errors
    ///
    /// None in this lot; the signature keeps room for the refusals of P2.
    pub fn add_output_stage(
        &mut self,
        scheduler: &Scheduler,
        name: NameKey,
        stage: Box<dyn OutputStage>,
    ) -> Result<OutputId, FrameError> {
        let raw = u16::try_from(self.stages.len()).map_err(|_| errors::unknown_output(u16::MAX))?;
        let output = OutputId(raw);
        let copies = self
            .main_load
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
            .map_or_else(PublishedCopies::default, |service: &mut SettingsService| {
                service.registry_mut().output_born(name)
            });
        let slots = self
            .tracks
            .capacity()
            .saturating_mul(self.settings.pipeline_slots.max(2));
        let input = ImageInput::new(output, copies, self.settings.settings_mailbox_slots, slots);
        self.stages.push(StageEntry {
            name,
            graph: stage.graph(),
            stage,
            carrier: Some(Box::new(input)),
            launched: None,
            next_image: 0,
            last_start: None,
            load: Arc::new(FrameLoadCell::default()),
            images: 0,
            refused: 0,
            failed: 0,
            left_over_half: false,
        });
        self.spare_returns.push(SettingsReturns::new(
            self.settings.settings_mailbox_slots.saturating_mul(2),
        ));
        self.reserve_owners();
        self.retarget(scheduler);
        Ok(output)
    }

    /// Drives the tracks in the external mode by `source`, started now on a peripheral
    /// thread; replaces the source in place.
    ///
    /// # Errors
    ///
    /// The scheduler refused the thread.
    pub fn set_clock_source(
        &mut self,
        scheduler: &Scheduler,
        source: Box<dyn ExternalClockSource>,
    ) -> Result<(), FrameError> {
        let feed = ExternalClockFeed::start(
            scheduler,
            source,
            self.waiter.wake_handle(),
            self.settings.external_timeout_periods,
            self.last_now,
        )?;
        let cadence = feed.state().cadence;
        self.source = Some(feed);
        for (_, track) in self.tracks.iter_mut() {
            track.clock.set_external_source(cadence);
        }
        Ok(())
    }

    /// Recomputes the period of an image given to the scheduler, and gives it when it
    /// changed: the shortest period of the stages, or the nominal step of the main track.
    fn retarget(&mut self, scheduler: &Scheduler) {
        let shortest = self
            .stages
            .iter()
            .filter_map(|stage| stage.stage.rate())
            .map(period_of)
            .min();
        let period = shortest.or_else(|| {
            let main = self.tracks.get(self.main_track?)?;
            Some(NanoDuration(main.clock.step().duration_ns.max(1)))
        });
        if period != self.target_period {
            self.target_period = period;
            if let Some(period) = period {
                scheduler.set_target_frame_period(period);
            }
        }
    }

    /// The loop of a conductor that owns it: cycles and sleeps until `stop_handle` asks it to
    /// stop, then takes back every lot in flight and returns.
    ///
    /// # Errors
    ///
    /// `frame.wrong_drive` for a conductor a host drives; `frame.lockstep_needs_output`.
    pub fn run(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<ConductorStatus, FrameError> {
        if self.drive != ConductorDrive::Owned {
            return Err(errors::wrong_drive());
        }
        while !self.stop.load(Ordering::Acquire) {
            let now = self.clock.now();
            let report = self.cycle(scheduler, services, now)?;
            self.sleep(report.deadline);
        }
        self.drain(scheduler, services);
        Ok(self.status)
    }

    /// Takes back every lot in flight, sleeping until each comes back: what the end of the
    /// loop and `close` do, off the frame.
    fn drain(&mut self, scheduler: &Scheduler, services: &mut dyn ServiceSource) {
        self.stop.store(true, Ordering::Release);
        while self.in_flight > 0 {
            let now = self.clock.now();
            self.take_back(scheduler, services, now);
            if self.in_flight > 0 {
                self.sleep(None);
            }
        }
    }

    /// The port of end the conductor registered at its start.
    pub fn port_id(&self) -> PortId {
        self.port_id
    }

    /// Closes the conductor (§3.5, amendment 8 point 3): every lot in flight is taken back
    /// (waiting for it, off the frame), then its port of end is unregistered and the slots of
    /// the graphs of its tracks are given back to the scheduler. The worlds go with the
    /// conductor. Gives its last counts.
    ///
    /// # Errors
    ///
    /// The scheduler refused to unregister the port or to give back a slot (a run of it
    /// still in flight, which the drain rules out).
    pub fn close(
        mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
    ) -> Result<ConductorStatus, FrameError> {
        self.drain(scheduler, services);
        scheduler
            .unregister_port(self.port_id)
            .map_err(|error| errors::graph(&error))?;
        for entry in self.entries.iter().flatten() {
            let slots = &entry.slots;
            for slot in [slots.step, slots.service].iter().chain(&slots.more) {
                scheduler
                    .release_graph_slot(*slot)
                    .map_err(|error| errors::graph(&error))?;
            }
        }
        Ok(self.status)
    }

    /// Sleeps until `deadline`: before, it asks every lot that comes back to wake it if one
    /// in flight would change what it does before then, and looks at the port once more, so
    /// that a lot that came back meanwhile is never missed.
    fn sleep(&mut self, deadline: Option<Nanos>) {
        let wanted = self.any_awaited(deadline);
        self.port.set_wake_on_return(wanted);
        if self.port.has_returned() {
            return;
        }
        self.status.waits += 1;
        match self.waiter.wait_until(deadline) {
            WakeCause::Deadline => self.status.wakes_at_deadline += 1,
            WakeCause::Woken => self.status.wakes_woken += 1,
        }
    }

    /// Whether a lot in flight would change what the conductor does before `deadline`: a
    /// lot of service, a lot of steps whose next step is due by then or that another track
    /// waits on, an image in lockstep or that a blocked track waits on.
    fn any_awaited(&self, deadline: Option<Nanos>) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return true;
        }
        for (id, track) in self.tracks.iter() {
            let Some(entry) = self.entry(id) else {
                continue;
            };
            let Some(flight) = entry.flight else { continue };
            if flight.kind == LotKind::Service || track.clock.mode() != ClockMode::Realtime {
                return true;
            }
            let next = track.clock.due_at(flight.plan.end());
            if deadline.is_none_or(|deadline| next <= deadline) {
                return true;
            }
        }
        let blocked = self
            .entries
            .iter()
            .flatten()
            .any(|entry| entry.blocked != Blocked::No);
        blocked && self.stages.iter().any(|stage| stage.launched.is_some())
    }

    /// One image, at the time `host_time` the host gives (§3.17 point 9): the lots that came
    /// back are taken, the steps due by then leave, the phase master's image leaves, and the
    /// call returns. It never waits.
    ///
    /// # Errors
    ///
    /// `frame.wrong_drive` for a conductor that owns its loop; `frame.lockstep_needs_output`.
    pub fn run_one_image(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        host_time: Nanos,
        display_at: Option<Nanos>,
    ) -> Result<ImageOutcome, FrameError> {
        if self.drive != ConductorDrive::Host {
            return Err(errors::wrong_drive());
        }
        if !self.host_anchored {
            // The host's time has its own origin: the tracks start from its first call.
            for (_, track) in self.tracks.iter_mut() {
                track.clock.re_anchor(host_time);
            }
            self.host_anchored = true;
        }
        let image = self
            .phase_master()
            .and_then(|(master, _)| self.stages.get(usize::from(master.0)))
            .map(|stage| stage.next_image);
        let request = ImageRequest {
            at: host_time,
            display_at,
            redraw: true,
        };
        let report = self.cycle_with(scheduler, services, host_time, Some(request))?;
        let launched = report.images > 0;
        Ok(ImageOutcome {
            image: launched.then_some(FrameIndex(image.unwrap_or(0))),
            steps: report.steps,
            returned: report.returned,
        })
    }

    /// One cycle at `now` (§3.5): what `run` does at each wake, without the sleep. A host or
    /// a test may call it with its own time.
    ///
    /// # Errors
    ///
    /// `frame.lockstep_needs_output`.
    pub fn cycle(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
    ) -> Result<CycleReport, FrameError> {
        self.cycle_with(scheduler, services, now, None)
    }

    fn cycle_with(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
        forced: Option<ImageRequest>,
    ) -> Result<CycleReport, FrameError> {
        let _zone = t3dd_profiling::cpu_zone!("frame conductor cycle");
        self.status.cycles += 1;
        self.last_now = now;
        let lockstep = self
            .tracks
            .iter()
            .any(|(_, track)| track.clock.mode() == ClockMode::Lockstep);
        if lockstep && self.stages.is_empty() {
            return Err(errors::lockstep_needs_output());
        }
        let mut report = CycleReport {
            returned: self.take_back(scheduler, services, now),
            ..CycleReport::default()
        };
        if report.returned > 0 && !self.stages.is_empty() {
            // A stage may have taken another cadence from its settings.
            self.retarget(scheduler);
        }
        self.follow_source(now);
        self.deliver_route(now);
        self.launch_tracks(services, now, &mut report);
        self.launch_images(now, forced, &mut report);
        report.deadline = self.deadline(now);
        Ok(report)
    }

    /// Takes back every lot that came back.
    fn take_back(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        now: Nanos,
    ) -> u32 {
        let mut returned = 0;
        while let Some(back) = self.port.take() {
            returned += 1;
            self.in_flight = self.in_flight.saturating_sub(1);
            self.returned(scheduler, services, back, now);
        }
        returned
    }

    /// A lot came back: its input goes home, its results are applied.
    fn returned(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        mut back: Returned,
        now: Nanos,
    ) {
        let any = back.input.as_any_mut();
        if let Some(lot) = any.downcast_mut::<TrackLot>() {
            let track = lot.track();
            match lot.kind() {
                LotKind::Step => self.step_back(track, back),
                LotKind::Service | LotKind::Image => {
                    self.service_back(scheduler, services, track, back)
                }
            }
        } else if let Some(image) = any.downcast_mut::<ImageInput>() {
            let output = image.output();
            self.image_back(output, back, now);
        }
    }

    /// A lot of steps came back: its clock moves on, its slot is published, its queue goes
    /// home, its sleep is applied.
    fn step_back(&mut self, track: TrackId, mut back: Returned) {
        let stages = self.stages.len();
        let failed = matches!(back.outcome, RunOutcome::Failed { .. });
        let markers = self.settings.pacing_markers;
        let is_main = self.main_track == Some(track);
        let Some(lot) = back.input.as_any_mut().downcast_mut::<TrackLot>() else {
            return;
        };
        let (Some(sim), Some(entry)) = (
            self.tracks.get_mut(track),
            self.entries
                .get_mut(usize::from(track.to_raw()))
                .and_then(Option::as_mut),
        ) else {
            return;
        };
        let Some(flight) = entry.flight.take() else {
            return;
        };
        let played = steps_played(&flight.plan, &back.report, back.outcome);
        sim.clock.complete_lot(&flight.plan, played);
        core::mem::swap(&mut sim.queue, &mut lot.queue);
        if let Some(slot) = lot.slot.take() {
            entry.ring.publish(slot, stages);
        }
        entry.version_base = back.report.version_base_end;
        entry.steps = entry.steps.saturating_add(u64::from(played));
        if sim.clock.mode() == ClockMode::Lockstep {
            entry.lockstep_done = true;
        }
        let sleep = core::mem::take(&mut lot.sleep);
        // A track paused meanwhile stays paused: only an awake track falls asleep.
        match if sim.state == TrackState::Awake {
            sleep
        } else {
            SleepRequest::Awake
        } {
            SleepRequest::Awake => {}
            SleepRequest::Indefinitely => {
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: None,
                };
            }
            SleepRequest::Until(until) => {
                sim.state = TrackState::Asleep {
                    since: sim.clock.next_tick(),
                    until: Some(until),
                };
            }
        }
        if failed {
            entry.failed += 1;
            self.status.stage_failed[LotKind::Step.rank()] += 1;
            sim.pause();
        }
        entry.carrier = Some(back.input);
        // Every track that waited on this one is asked again.
        for other in self.entries.iter_mut().flatten() {
            if other.waits_on == Some(track) {
                other.waits_on = None;
            }
        }
        if is_main {
            if markers {
                self.mark(PacingMarker::SimEnd);
            }
            if stages == 0 {
                // Without a stage, the profiler's frame is a step of the main track (§3.13).
                t3dd_profiling::mark_frame();
            }
        }
    }

    /// A lot of service came back: its graph of service is installed, what the facade lent
    /// goes back, and the main track's state comes home with its route and its deadline.
    fn service_back(
        &mut self,
        scheduler: &Scheduler,
        services: &mut dyn ServiceSource,
        track: TrackId,
        mut back: Returned,
    ) {
        let failed = matches!(back.outcome, RunOutcome::Failed { .. });
        let Some(lot) = back.input.as_any_mut().downcast_mut::<TrackLot>() else {
            return;
        };
        let bundle = lot.service.bundle.take();
        let graph = lot.service.next_service_graph.take();
        let main = lot.service.main.take();
        let Some(entry) = self
            .entries
            .get_mut(usize::from(track.to_raw()))
            .and_then(Option::as_mut)
        else {
            return;
        };
        entry.flight = None;
        if let Some(graph) = graph
            && scheduler.install_graph(entry.slots.service, graph).is_err()
        {
            // Between two lots of the track no run of its graph of service is in flight; a
            // refusal (a thread's inbox too small) keeps the graph before, and is counted.
            self.status.service_graphs_refused += 1;
        }
        entry.carrier = Some(back.input);
        if failed {
            self.status.stage_failed[LotKind::Service.rank()] += 1;
            if let Some(sim) = self.tracks.get_mut(track) {
                sim.pause();
            }
        }
        if let Some(bundle) = bundle {
            services.give_back(bundle);
        }
        if let Some(mut load) = main {
            self.service_due = load.due.0;
            // The lists S1 emptied are spare again; one it left full waits for the next lot.
            let mut kept = 0;
            while kept < load.returned.len() {
                if load
                    .returned
                    .get(kept)
                    .is_some_and(SettingsReturns::is_empty)
                {
                    let spare = load.returned.swap_remove(kept);
                    self.spare_returns.push(spare);
                } else {
                    kept += 1;
                }
            }
            self.main_load = Some(load);
        }
    }

    /// An image came back: its slots go on, its load is published, its stage is told.
    fn image_back(&mut self, output: OutputId, mut back: Returned, now: Nanos) {
        let stages = self.stages.len();
        let rank = output.0;
        let failed = matches!(back.outcome, RunOutcome::Failed { .. });
        let Some(stage) = self.stages.get_mut(usize::from(rank)) else {
            return;
        };
        let Some(input) = back.input.as_any_mut().downcast_mut::<ImageInput>() else {
            return;
        };
        for slot in input.taken.drain(..) {
            if let Some(entry) = self
                .entries
                .get_mut(usize::from(slot.track().to_raw()))
                .and_then(Option::as_mut)
            {
                entry.ring.read_by(slot, rank, stages);
            }
        }
        let launched = stage.launched.take().unwrap_or(now);
        let load = FrameLoad {
            cpu_ns: now.saturating_since(launched).0,
            gpu_ns: input.gpu_ns,
            period_ns: stage
                .last_start
                .map_or(0, |last| input.request.at.saturating_since(last).0),
        };
        stage.last_start = Some(input.request.at);
        stage.load.publish(load);
        let report = ImageReport {
            image: input.image.0,
            launched,
            returned: now,
            gpu_ns: input.gpu_ns,
            settings_applied: input.applied(),
            failed,
        };
        stage.stage.image_done(&report, &input.copies);
        if failed {
            stage.failed += 1;
            self.status.stage_failed[LotKind::Image.rank()] += 1;
        }
        stage.carrier = Some(back.input);
        let master = self.phase_master().map(|(master, _)| master);
        if master == Some(output) {
            // The profiler's frame is an image of the phase master (§3.13).
            t3dd_profiling::mark_frame();
            if self.lockstep == LockstepPhase::Image {
                self.lockstep = LockstepPhase::Steps;
                for entry in self.entries.iter_mut().flatten() {
                    entry.lockstep_done = false;
                }
            }
            if self.settings.pacing_markers {
                self.mark(PacingMarker::RenderPrepEnd);
            }
        }
        for entry in self.entries.iter_mut().flatten() {
            entry.blocked = Blocked::No;
        }
    }

    /// Sets a pacing marker for the image the phase master is about to show.
    fn mark(&mut self, marker: PacingMarker) {
        let Some(markers) = self.markers.as_deref() else {
            return;
        };
        let image = self
            .phase_master()
            .and_then(|(master, _)| self.stages.get(usize::from(master.0)))
            .map_or(0, |stage| stage.next_image);
        markers.mark(marker, FrameIndex(image));
        self.status.markers += 1;
    }

    /// Reads the beats of the external source and gives them to the tracks it drives; a
    /// lost source sends them back to real time, visibly, and its return takes them again.
    fn follow_source(&mut self, now: Nanos) {
        let Some(feed) = self.source.as_mut() else {
            return;
        };
        while let Some((tick, change)) = feed.next_beat() {
            if change == SourceChange::Restored {
                for (id, track) in self.tracks.iter_mut() {
                    let Some(entry) = self
                        .entries
                        .get_mut(usize::from(id.to_raw()))
                        .and_then(Option::as_mut)
                    else {
                        continue;
                    };
                    if core::mem::take(&mut entry.fell_back) {
                        track.clock.set_mode(ClockMode::External, now);
                    }
                }
            }
            for (_, track) in self.tracks.iter_mut() {
                if track.clock.mode() == ClockMode::External {
                    track.clock.external_beat(tick.image);
                }
            }
        }
        if feed.check_loss(now) == SourceChange::Lost {
            for (id, track) in self.tracks.iter_mut() {
                if track.clock.mode() != ClockMode::External {
                    continue;
                }
                track.clock.set_mode(ClockMode::Realtime, now);
                if let Some(entry) = self
                    .entries
                    .get_mut(usize::from(id.to_raw()))
                    .and_then(Option::as_mut)
                {
                    entry.fell_back = true;
                }
            }
        }
    }

    /// Moves the buffers of the route into the mailboxes of their targets at home; a target in
    /// flight takes its buffer when it comes back. A sleeping track that receives one wakes.
    fn deliver_route(&mut self, now: Nanos) {
        let Some(load) = self.main_load.as_deref_mut() else {
            return;
        };
        if load.route.is_empty() {
            return;
        }
        let tracks = &mut self.tracks;
        let entries = &mut self.entries;
        let stages = &mut self.stages;
        let status = &mut self.status;
        load.route.deliver(|entry: RouteEntry| match entry.target {
            PublishTarget::Track(track) => {
                let Some(lot) = entries
                    .get_mut(usize::from(track.to_raw()))
                    .and_then(Option::as_mut)
                    .and_then(|entry| track_lot(&mut entry.carrier))
                else {
                    return Some(entry);
                };
                match lot.mailbox.push(entry.delta, entry.at) {
                    Ok(()) => {
                        if let Some(sim) = tracks.get_mut(track)
                            && matches!(sim.state, TrackState::Asleep { .. })
                        {
                            // A value changed may change what its systems do: it wakes, its
                            // next step due now.
                            sim.resume(now);
                            status.woken_by_settings += 1;
                        }
                        None
                    }
                    Err((delta, at)) => Some(RouteEntry {
                        target: entry.target,
                        delta,
                        at,
                    }),
                }
            }
            PublishTarget::Output(name) => {
                let Some(input) = stages
                    .iter_mut()
                    .find(|stage| stage.name == name)
                    .and_then(|stage| image_input(&mut stage.carrier))
                else {
                    return Some(entry);
                };
                match input.mailbox.push(entry.delta, entry.at) {
                    Ok(()) => None,
                    Err((delta, at)) => Some(RouteEntry {
                        target: entry.target,
                        delta,
                        at,
                    }),
                }
            }
            PublishTarget::User(_) => Some(entry),
        });
    }

    /// Whether a buffer of the route waits for a target that lives: the back-pressure of the
    /// main service lot. A buffer for a profile, or for a target gone, goes back to the
    /// service with the next lot and holds nothing back.
    fn route_waits(&self) -> bool {
        let Some(load) = self.main_load.as_deref() else {
            return false;
        };
        load.route.targets().any(|target| match target {
            PublishTarget::Track(track) => self.tracks.get(track).is_some(),
            PublishTarget::Output(name) => self.stages.iter().any(|stage| stage.name == name),
            PublishTarget::User(_) => false,
        })
    }

    /// For each track at home, its lot of service if one waits, or its lot of steps if steps
    /// are due.
    fn launch_tracks(
        &mut self,
        services: &mut dyn ServiceSource,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        let held_back = self.main_service_held_back();
        let mut place = 0;
        while place < self.entries.len() {
            let Ok(raw) = u16::try_from(place) else {
                break;
            };
            place += 1;
            let track = TrackId::from_raw(raw);
            let home = self
                .entry(track)
                .is_some_and(|entry| entry.flight.is_none() && entry.carrier.is_some());
            if !home || self.in_flight >= self.port.capacity() {
                continue;
            }
            let demand = services.pending(track);
            let is_main = self.main_track == Some(track);
            let wants = self.track_lot(track).is_some_and(|lot| lot.wants_service);
            let wanted = if is_main {
                let due = self.service_due.is_some_and(|due| due <= now);
                let asked = !demand.is_empty() || wants || due || self.returns_over_half_at_home();
                if asked && held_back {
                    self.status.settings_held_back += 1;
                }
                if asked && !held_back && due {
                    self.status.service_due_lots += 1;
                }
                asked && !held_back
            } else {
                !demand.is_empty() || wants
            };
            if wanted {
                self.launch_service(services, track, demand, report);
            } else {
                self.launch_steps(track, now, report);
            }
        }
    }

    /// Whether the main service lot is held back (amendment 7, point 3): a buffer of the
    /// route waits for a place, or a track or stage in flight left with its list of returns
    /// over half full.
    fn main_service_held_back(&self) -> bool {
        if self.route_waits() {
            return true;
        }
        let tracks = self
            .entries
            .iter()
            .flatten()
            .any(|entry| entry.flight.is_some() && entry.left_over_half);
        tracks
            || self
                .stages
                .iter()
                .any(|stage| stage.launched.is_some() && stage.left_over_half)
    }

    /// Whether a track or stage at home has its list of returns over half full.
    fn returns_over_half_at_home(&mut self) -> bool {
        let tracks =
            self.entries.iter_mut().flatten().any(|entry| {
                track_lot(&mut entry.carrier).is_some_and(|lot| lot.returns.over_half())
            });
        tracks
            || self.stages.iter_mut().any(|stage| {
                image_input(&mut stage.carrier).is_some_and(|input| input.returns.over_half())
            })
    }

    /// Launches the service lot of `track`.
    fn launch_service(
        &mut self,
        services: &mut dyn ServiceSource,
        track: TrackId,
        demand: ServiceDemand,
        report: &mut CycleReport,
    ) {
        let is_main = self.main_track == Some(track);
        let home = self
            .entry(track)
            .is_some_and(|entry| entry.flight.is_none() && entry.carrier.is_some());
        if !home {
            return;
        }
        let bundle = services.take(track, demand);
        let main = if is_main {
            self.prepare_main_load(track)
        } else {
            None
        };
        let Some(entry) = self
            .entries
            .get_mut(usize::from(track.to_raw()))
            .and_then(Option::as_mut)
        else {
            return;
        };
        let slot = entry.slots.service;
        let Some(mut carrier) = entry.carrier.take() else {
            return;
        };
        let mut plan = None;
        if let Some(lot) = carrier.as_any_mut().downcast_mut::<TrackLot>() {
            lot.prepare(LotKind::Service, true);
            lot.wants_service = false;
            lot.service.bundle = Some(bundle);
            lot.service.main = main;
            if let Some(sim) = self.tracks.get(track) {
                lot.plan =
                    LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step());
            }
            plan = Some(lot.plan);
        }
        let Some(plan) = plan else {
            entry.carrier = Some(carrier);
            return;
        };
        match self.attached.run_graph_owned(
            slot,
            Band::Frame,
            entry.version_base,
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                entry.flight = Some(Flight {
                    kind: LotKind::Service,
                    plan,
                });
                entry.left_over_half = false;
                entry.lots[1] += 1;
                self.in_flight += 1;
                report.launched += 1;
            }
            Err(refused) => {
                entry.refused[1] += 1;
                self.status.run_refused[LotKind::Service.rank()] += 1;
                let mut input = refused.input;
                if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() {
                    // Retried at the next cycle: the lot still waits.
                    lot.wants_service = true;
                    if let Some(bundle) = lot.service.bundle.take() {
                        services.give_back(bundle);
                    }
                    if let Some(load) = lot.service.main.take() {
                        self.main_load = Some(load);
                    }
                }
                entry.carrier = Some(input);
            }
        }
    }

    /// The main service state, ready for a lot: the lists of returns of the tracks and stages
    /// at home exchanged for spare ones, the first step not planned of each track.
    fn prepare_main_load(&mut self, main: TrackId) -> Option<Box<MainServiceLoad>> {
        let mut load = self.main_load.take()?;
        load.first_unplanned.clear();
        for (id, sim) in self.tracks.iter() {
            let Some(entry) = self
                .entries
                .get_mut(usize::from(id.to_raw()))
                .and_then(Option::as_mut)
            else {
                continue;
            };
            let first = match entry.flight {
                Some(flight) if flight.kind == LotKind::Step => flight.plan.end(),
                _ => sim.clock.next_tick(),
            };
            if load.first_unplanned.len() < load.first_unplanned.capacity() {
                load.first_unplanned.push((id, first));
            }
            if id == main {
                // The main track's own list travels in its own lot: S1 reads it there.
                continue;
            }
            if let Some(lot) = track_lot(&mut entry.carrier)
                && !lot.returns.is_empty()
                && let Some(mut spare) = self.spare_returns.pop()
            {
                core::mem::swap(&mut lot.returns, &mut spare);
                load.returned.push(spare);
            }
        }
        for stage in &mut self.stages {
            if let Some(input) = image_input(&mut stage.carrier)
                && !input.returns.is_empty()
                && let Some(mut spare) = self.spare_returns.pop()
            {
                core::mem::swap(&mut input.returns, &mut spare);
                load.returned.push(spare);
            }
        }
        Some(load)
    }

    /// Launches the lot of steps of `track`, if steps are due and it may.
    fn launch_steps(&mut self, track: TrackId, now: Nanos, report: &mut CycleReport) {
        let lockstep_phase = self.lockstep;
        let stages = self.stages.len();
        let master_image = self
            .phase_master()
            .and_then(|(master, _)| self.stages.get(usize::from(master.0)))
            .map(|stage| stage.next_image);
        let markers = self.settings.pacing_markers;
        let is_main = self.main_track == Some(track);
        let Some(sim) = self.tracks.get_mut(track) else {
            return;
        };
        let Some(entry) = self
            .entries
            .get_mut(usize::from(track.to_raw()))
            .and_then(Option::as_mut)
        else {
            return;
        };
        if entry.waits_on.is_some() {
            return;
        }
        let mailbox = track_lot(&mut entry.carrier).is_some_and(|lot| !lot.mailbox.is_empty());
        // What the track would play: steps due, or a lot of no step to apply its settings.
        let due = match sim.state {
            TrackState::Paused { .. } => {
                if !mailbox {
                    return;
                }
                false
            }
            TrackState::Asleep { until, .. } => {
                let reached = until.is_some_and(|until| sim.clock.due_at(until) <= now);
                if !reached {
                    return;
                }
                // Out of its sleep: its next step is due now, without a burst (frame-L5 owns
                // the jump over the steps proven empty).
                sim.resume(now);
                true
            }
            TrackState::Awake => match sim.clock.next_due() {
                Due::At(at) => at <= now,
                Due::Now => true,
                Due::NextBeat => false,
                Due::NextImage => match sim.clock.mode() {
                    ClockMode::Lockstep => {
                        lockstep_phase == LockstepPhase::Steps && !entry.lockstep_done
                    }
                    // A variable step: one step per image of the phase master, once its image
                    // left; without a stage, one per cycle.
                    _ => master_image.is_none_or(|image| image > entry.variable_image),
                },
            },
        };
        if !due && !(mailbox && matches!(sim.state, TrackState::Paused { .. })) {
            return;
        }
        let mut graph = entry.slots.step;
        let mut cap = u32::MAX;
        if due && let Some(hook) = entry.hook.as_deref_mut() {
            self.status.hook_calls += 1;
            match hook.next_lot(track) {
                LotChoice::Run {
                    graph: chosen,
                    max_ticks,
                } => {
                    graph = chosen;
                    cap = max_ticks.max(1);
                }
                LotChoice::NotYet { wake_on } => {
                    entry.waits_on = Some(wake_on);
                    return;
                }
            }
        }
        if entry.blocked == Blocked::Slot {
            return;
        }
        // The slot first: without one, nothing is planned, and the clock keeps its step.
        let Some(slot) = entry.ring.take_for_steps(sim.clock.next_tick()) else {
            entry.blocked = Blocked::Slot;
            self.status.slot_blocked += 1;
            return;
        };
        // A slot continued keeps its steps: they still count as pending, so that it never
        // holds more than its segment index.
        let pending = entry.ring.pending_ticks().saturating_add(slot.ticks());
        let mut plan = if due {
            sim.plan_lot(now, pending)
        } else {
            LotPlan::none(sim.clock.next_tick(), sim.clock.anchor(), sim.clock.step())
        };
        plan.ticks = plan.ticks.min(cap);
        if plan.ticks == 0 {
            if due && pending >= sim.clock.limits().max_pending_ticks {
                entry.blocked = Blocked::Room;
            }
            if !mailbox {
                entry.ring.publish(slot, stages);
                return;
            }
        }
        let slot = if plan.ticks > 0 {
            Some(slot)
        } else {
            entry.ring.publish(slot, stages);
            None
        };
        let notify = sim.clock.mode() != ClockMode::Realtime
            || sim.clock.step_mode() == StepMode::Variable
            || sim.clock.due_at(plan.end()) <= now;
        let Some(mut carrier) = entry.carrier.take() else {
            return;
        };
        let mut over_half = false;
        if let Some(lot) = carrier.as_any_mut().downcast_mut::<TrackLot>() {
            lot.prepare(LotKind::Step, notify);
            lot.plan = plan;
            lot.slot = slot;
            core::mem::swap(&mut lot.queue, &mut sim.queue);
            over_half = lot.returns.over_half();
        }
        let band = Band::Frame;
        match self
            .attached
            .run_graph_owned(graph, band, entry.version_base, carrier, self.port_id)
        {
            Ok(_) => {
                entry.flight = Some(Flight {
                    kind: LotKind::Step,
                    plan,
                });
                entry.left_over_half = over_half;
                if sim.clock.step_mode() == StepMode::Variable {
                    entry.variable_image = master_image.unwrap_or(0);
                }
                entry.lots[0] += 1;
                self.in_flight += 1;
                report.launched += 1;
                report.steps = report.steps.saturating_add(plan.ticks);
                if plan.ticks == 0 {
                    self.status.settings_only_lots += 1;
                }
                if markers && is_main {
                    self.mark(PacingMarker::SimStart);
                }
            }
            Err(refused) => {
                // The input comes back: the lot is late, retried at the next cycle, counted.
                entry.refused[0] += 1;
                self.status.run_refused[LotKind::Step.rank()] += 1;
                let mut input = refused.input;
                if let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() {
                    core::mem::swap(&mut lot.queue, &mut sim.queue);
                    if let Some(slot) = lot.slot.take() {
                        entry.ring.publish(slot, stages);
                    }
                }
                entry.carrier = Some(input);
            }
        }
    }

    /// For each stage at home, its image if one is due with something new to show; in
    /// lockstep, the phase master's image once the steps of the image are all back.
    fn launch_images(
        &mut self,
        now: Nanos,
        forced: Option<ImageRequest>,
        report: &mut CycleReport,
    ) {
        let master = self.phase_master().map(|(master, _)| master);
        let lockstep_tracks = self
            .tracks
            .iter()
            .filter(|(_, track)| track.clock.mode() == ClockMode::Lockstep)
            .count();
        if lockstep_tracks > 0 && self.lockstep == LockstepPhase::Steps {
            // A track that does not play (paused, asleep) holds no image back.
            let all_done = self.tracks.iter().all(|(id, track)| {
                track.clock.mode() != ClockMode::Lockstep
                    || track.state != TrackState::Awake
                    || self
                        .entry(id)
                        .is_some_and(|entry| entry.lockstep_done && entry.flight.is_none())
            });
            if all_done {
                self.lockstep = LockstepPhase::Image;
            }
        }
        let awake = self
            .tracks
            .iter()
            .any(|(_, track)| track.state == TrackState::Awake);
        let stages = self.stages.len();
        for rank in 0..stages {
            let Ok(raw) = u16::try_from(rank) else {
                break;
            };
            let output = OutputId(raw);
            let is_master = master == Some(output);
            if self.in_flight >= self.port.capacity() {
                return;
            }
            let Some(stage) = self.stages.get_mut(rank) else {
                continue;
            };
            if stage.launched.is_some() || stage.carrier.is_none() {
                continue;
            }
            let request = if lockstep_tracks > 0 && is_master {
                if self.lockstep != LockstepPhase::Image {
                    continue;
                }
                Some(forced.unwrap_or(ImageRequest {
                    at: now,
                    display_at: None,
                    redraw: true,
                }))
            } else if is_master && forced.is_some() {
                forced
            } else {
                stage.stage.image_due(now)
            };
            let Some(request) = request else {
                continue;
            };
            let news = request.redraw
                || awake
                || image_input(&mut stage.carrier).is_some_and(|input| !input.mailbox.is_empty())
                || self
                    .entries
                    .iter()
                    .flatten()
                    .any(|entry| entry.ring.has_for(raw));
            if !news {
                continue;
            }
            self.launch_image(output, request, now, report);
        }
    }

    /// Launches an image of `output`: it takes every slot published for it.
    fn launch_image(
        &mut self,
        output: OutputId,
        request: ImageRequest,
        now: Nanos,
        report: &mut CycleReport,
    ) {
        let stages = self.stages.len();
        let lockstep = self.lockstep == LockstepPhase::Image;
        let blocked = self
            .entries
            .iter()
            .flatten()
            .any(|entry| entry.blocked != Blocked::No);
        let Some(stage) = self.stages.get_mut(usize::from(output.0)) else {
            return;
        };
        let Some(mut carrier) = stage.carrier.take() else {
            return;
        };
        let mut over_half = false;
        if let Some(input) = carrier.as_any_mut().downcast_mut::<ImageInput>() {
            input.prepare(lockstep || blocked);
            over_half = input.returns.over_half();
            input.image = FrameIndex(stage.next_image);
            input.request = request;
            for entry in self.entries.iter_mut().flatten() {
                entry.ring.take_for_image(output.0, stages, |slot| {
                    if input.taken.len() < input.taken.capacity() {
                        input.taken.push(slot);
                        Ok(())
                    } else {
                        Err(slot)
                    }
                });
            }
        }
        match self.attached.run_graph_owned(
            stage.graph,
            Band::Urgent,
            VersionBase::default(),
            carrier,
            self.port_id,
        ) {
            Ok(_) => {
                stage.launched = Some(now);
                stage.left_over_half = over_half;
                stage.next_image += 1;
                stage.images += 1;
                self.in_flight += 1;
                report.launched += 1;
                report.images += 1;
                let master = self.phase_master().map(|(master, _)| master);
                if self.settings.pacing_markers && master == Some(output) {
                    self.mark(PacingMarker::RenderPrepStart);
                }
            }
            Err(refused) => {
                stage.refused += 1;
                self.status.run_refused[LotKind::Image.rank()] += 1;
                let mut input = refused.input;
                if let Some(image) = input.as_any_mut().downcast_mut::<ImageInput>() {
                    // The slots wait again for this stage, in their tracks' rings.
                    for slot in image.taken.drain(..) {
                        if let Some(entry) = self
                            .entries
                            .get_mut(usize::from(slot.track().to_raw()))
                            .and_then(Option::as_mut)
                        {
                            entry.ring.give_back_unread(slot, output.0, stages);
                        }
                    }
                }
                stage.carrier = Some(input);
            }
        }
    }

    /// The next deadline: the earliest step due of a track at home that may play, image of a
    /// stage at home, deadline of the settings service, loss of the external source; now when
    /// something is due at once.
    fn deadline(&self, now: Nanos) -> Option<Nanos> {
        let mut deadline = None;
        for (id, track) in self.tracks.iter() {
            let Some(entry) = self.entry(id) else {
                continue;
            };
            if entry.flight.is_some() || entry.waits_on.is_some() || entry.blocked == Blocked::Slot
            {
                continue;
            }
            if entry.blocked == Blocked::Room {
                // It plans again when its lag would pass `max_backlog_ticks`, to drop it.
                let limit = u64::from(track.clock.limits().max_backlog_ticks);
                let drop_at = TickIndex(track.clock.next_tick().0.saturating_add(limit));
                deadline = earlier(deadline, track.clock.due_at(drop_at).max(now));
                continue;
            }
            match track.state {
                TrackState::Awake => match track.clock.next_due() {
                    Due::At(at) => deadline = earlier(deadline, at.max(now)),
                    Due::Now => deadline = earlier(deadline, now),
                    Due::NextImage | Due::NextBeat => {}
                },
                TrackState::Asleep {
                    until: Some(until), ..
                } => {
                    deadline = earlier(deadline, track.clock.due_at(until).max(now));
                }
                TrackState::Asleep { until: None, .. } | TrackState::Paused { .. } => {}
            }
        }
        // In lockstep, the phase master's images follow the steps, not its schedule.
        let lockstep = self
            .tracks
            .iter()
            .any(|(_, track)| track.clock.mode() == ClockMode::Lockstep);
        let master = self.phase_master().map(|(master, _)| usize::from(master.0));
        for (rank, stage) in self.stages.iter().enumerate() {
            if lockstep && master == Some(rank) {
                continue;
            }
            if stage.launched.is_none()
                && let Some(next) = stage.stage.next_due()
            {
                deadline = earlier(deadline, next.max(now));
            }
        }
        if let Some(due) = self.service_due
            && self.main_track.is_some_and(|main| !self.in_flight_of(main))
        {
            deadline = earlier(deadline, due.max(now));
        }
        if let Some(loss) = self
            .source
            .as_ref()
            .and_then(ExternalClockFeed::loss_deadline)
        {
            deadline = earlier(deadline, loss.max(now));
        }
        deadline
    }
}
