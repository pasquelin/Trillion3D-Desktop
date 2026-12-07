//! The board on its own (its records written and read back) and under a conductor of the
//! tests, whose cycles are led by hand at instants given: what a cycle builds and writes.

use core::convert::Infallible;
use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use core::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use t3dd_base::{ModuleName, NanoDuration, Nanos, Rate, TrackId};
use t3dd_collections::FixedRecord;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, Count, ExclusiveOutcome, ExclusiveTask, GraphSpec,
    NodeKind, NodeSpec, RunInput, Scheduler, SchedulerConfig, TaskContext, TaskFault,
};
use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

use super::{
    CLOCK_MODES, ClockMode, ClockSourceKind, ConductorRecord, DueWord, OutputRecord, RoleWord,
    SOURCE_KINDS, STEP_MODES, StateWord, StatusBoard, StatusReader, StepMode, TrackRecord,
    WAIT_METHODS, WaitMethod,
};
use crate::clock::SimSpeed;
use crate::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, ParkWaiter, TrackGraphs, TrackLot,
};
use crate::service::ServiceGraph;
use crate::step::tests::{Outcome, world};
use crate::track::{TrackRole, TrackSpec};

/// The bound of a test: a lot that never comes back fails it, never a success.
const LIMIT: Duration = Duration::from_secs(60);

/// The period of a step at 120 per second, what the cycles are led by.
const STEP_120: u64 = 8_333_334;

/// The module of the nodes of the tests.
const MODULE: ModuleName = ModuleName("board_test");

/// `record` written into its words and read back.
fn again<R: FixedRecord>(record: &R) -> R {
    let mut words = R::EMPTY_WORDS;
    record.to_words(words.as_mut());
    R::from_words(words.as_mut())
}

/// The node of the graph of steps of a test track: it closes each step of its lot in its slot.
struct PlaySteps;

impl ExclusiveTask for PlaySteps {
    fn run(
        &self,
        _: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let Some(lot) = input.as_any_mut().downcast_mut::<TrackLot>() else {
            return Ok(ExclusiveOutcome::EndRun);
        };
        let ticks = lot.plan.ticks;
        let first = lot.plan.first.0;
        let Some(slot) = lot.slot.as_mut() else {
            return Ok(ExclusiveOutcome::EndRun);
        };
        let done = t3dd_base::noise::saturated_u32_of(slot.end().0.saturating_sub(first));
        if slot.close_tick(crate::clock::SimClock::default()).is_err() {
            return Ok(ExclusiveOutcome::EndRun);
        }
        if done + 1 < ticks {
            Ok(ExclusiveOutcome::RepeatStep)
        } else {
            Ok(ExclusiveOutcome::Finish)
        }
    }
}

/// The node of a graph of service that does nothing.
struct Idle;

impl ExclusiveTask for Idle {
    fn run(
        &self,
        _: &TaskContext<'_>,
        _: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        Ok(ExclusiveOutcome::Finish)
    }
}

/// A graph of one exclusive node `task`, compiled and bound.
fn graph_of(
    scheduler: &Scheduler,
    name: &'static str,
    task: Box<dyn ExclusiveTask>,
) -> Outcome<BoundGraph> {
    let spec = GraphSpec::new(
        name,
        vec![NodeSpec::new(name, MODULE, NodeKind::Exclusive(task))],
    );
    let compiled = scheduler.compile_graph(spec)?;
    compiled
        .bind(&mut ())
        .map_err(|refused| format!("not bound: {}", refused.node).into())
}

/// A scheduler of one worker of frame, a conductor on the test's thread with a board, and the
/// reading end of the board.
struct Rig {
    scheduler: Scheduler,
    conductor: FrameConductor,
    reader: StatusReader,
    services: NoServices,
}

impl Rig {
    fn new() -> Outcome<Self> {
        Self::driven(ConductorDrive::Owned)
    }

    /// The rig of `new`, its conductor driven as `drive`.
    fn driven(drive: ConductorDrive) -> Outcome<Self> {
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        config.max_participants = Count::Set(3);
        config.stack_bytes_frame = 256 << 10;
        config.stack_bytes_service = 256 << 10;
        config.arena_initial_bytes = Some(64 << 10);
        let description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 2)],
            128,
            16_384,
        );
        let scheduler = Scheduler::start(&config, &CpuTopology::from_description(&description)?)?;
        let attached =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        let settings = FrameSettings::default();
        let window =
            NonZeroUsize::new(settings.wait_precision_window).ok_or("a window of no wake")?;
        let waiter = Box::new(ParkWaiter::new(scheduler.clock(), NanoDuration(0), window));
        let mut conductor = FrameConductor::new(&settings, waiter, attached, &scheduler, drive)?;
        let (board, reader) = StatusBoard::new();
        conductor.set_status_board(Some(Box::new(board)));
        Ok(Self {
            scheduler,
            conductor,
            reader,
            services: NoServices,
        })
    }

    /// Adds a track `name` at 120 steps a second, paused or not.
    fn add_track(&mut self, name: &str, paused: bool) -> Outcome<TrackId> {
        let graphs = TrackGraphs {
            step: graph_of(&self.scheduler, "board_test.step", Box::new(PlaySteps))?,
            service: ServiceGraph {
                graph: graph_of(&self.scheduler, "board_test.service", Box::new(Idle))?,
                main: true,
            },
            more: Vec::new(),
        };
        let spec = TrackSpec {
            name: t3dd_collections::intern(name)?,
            rate: Rate::whole(120),
            step_mode: StepMode::Fixed,
            paused,
            role: TrackRole::Authority,
        };
        Ok(self
            .conductor
            .add_track(&self.scheduler, spec, world(0)?, graphs)?)
    }

    /// One cycle at `now`.
    fn cycle(&mut self, now: Nanos) -> Outcome {
        self.conductor
            .cycle(&self.scheduler, &mut self.services, now)?;
        Ok(())
    }

    /// Cycles at `now` until no lot is in flight: the lots out are taken back.
    fn finish(&mut self, now: Nanos) -> Outcome {
        let started = Instant::now();
        while self.conductor.in_flight() > 0 {
            std::thread::yield_now();
            self.cycle(now)?;
            if started.elapsed() > LIMIT {
                return Err("the lots never came back".into());
            }
        }
        Ok(())
    }

    /// Plays the step due at the conductor's time and takes it back; the instant of the next.
    fn step(&mut self) -> Outcome<Nanos> {
        let now = self.conductor.time();
        self.cycle(now)?;
        self.finish(now)?;
        Ok(Nanos(now.0 + STEP_120))
    }

    /// The records of tracks the board built.
    fn built(&self) -> u64 {
        self.reader.shared.built.load(Ordering::Relaxed)
    }
}

/// Eight tracks, one that plays: each cycle builds the record of that one at most; the seven
/// paused, which no cycle touches, are neither built nor compared.
#[test]
fn status_board_reads_only_touched_tracks() -> Outcome {
    let mut rig = Rig::new()?;
    let playing = rig.add_track("board_test.playing", false)?;
    for rank in 0..7 {
        rig.add_track(&format!("board_test.paused_{rank}"), true)?;
    }
    // The first cycle writes every track, the board being new.
    let mut now = rig.step()?;
    let warm = rig.built();
    assert!(warm >= 8, "every track written once: {warm}");
    const STEPS: u64 = 20;
    for _ in 0..STEPS {
        let before = rig.built();
        rig.cycle(now)?;
        // The cycle that launched the lot of the track built its record alone.
        assert_eq!(rig.built(), before + 1, "the lot launched");
        let launched = rig.built();
        rig.finish(now)?;
        // The cycle that took it back built it again; the cycles between, nothing.
        assert_eq!(rig.built(), launched + 1, "the lot taken back");
        now = Nanos(now.0 + STEP_120);
    }
    assert_eq!(
        rig.conductor.track_steps(playing),
        Some(STEPS + 1),
        "the track played each step"
    );
    let records = rig
        .reader
        .track(playing)
        .ok_or("the playing track is written")?;
    assert_eq!(records.steps_played, STEPS + 1);
    Ok(())
}

/// Eight tracks: a walk that breaks at the second reads two records, not eight, and gives
/// the one it broke at; a walk that never breaks reads them all.
#[test]
fn track_walk_stops_where_it_breaks() -> Outcome {
    let mut rig = Rig::new()?;
    let mut ids = Vec::with_capacity(8);
    for rank in 0..8 {
        ids.push(rig.add_track(&format!("board_test.walk_{rank}"), true)?);
    }
    rig.step()?;
    let wanted = *ids.get(1).ok_or("a second track")?;
    let mut read = 0_usize;
    let found = rig
        .reader
        .tracks(|record| {
            read += 1;
            if record.track == wanted.to_raw() {
                ControlFlow::Break(record.track)
            } else {
                ControlFlow::Continue(())
            }
        })
        .break_value();
    assert_eq!(found, Some(wanted.to_raw()));
    assert_eq!(read, 2, "the tracks after the one found are not read");
    let mut every = 0_usize;
    let ControlFlow::<Infallible>::Continue(()) = rig.reader.tracks(|_| {
        every += 1;
        ControlFlow::Continue(())
    });
    assert_eq!(every, ids.len());
    Ok(())
}

/// A track taken back, then launched again, cycle after cycle: the record of the conductor is
/// not written again, while four counts of the cycle move on: its instant, its cycles, the lots
/// out, its deadline; the sleeps skipped stay as they were, no sleep being skipped. The wakes,
/// the beats and the sleeps skipped move only in the conductor's own loop
/// (`tests/l6_status.rs`).
#[test]
fn conductor_record_not_written_on_an_ordinary_cycle() -> Outcome {
    let mut rig = Rig::new()?;
    rig.add_track("board_test.ordinary", false)?;
    let mut now = rig.step()?;
    let written = rig.reader.shared.conductor.newest();
    assert!(written > 0, "the record of the conductor is written once");
    let before = rig.reader.cycle();
    for _ in 0..20 {
        rig.cycle(now)?;
        assert_eq!(rig.reader.cycle().in_flight, 1, "the lot out is counted");
        rig.finish(now)?;
        now = Nanos(now.0 + STEP_120);
    }
    assert_eq!(
        rig.reader.shared.conductor.newest(),
        written,
        "no record of the conductor written on an ordinary cycle"
    );
    let after = rig.reader.cycle();
    assert!(after.cycles >= before.cycles + 40, "{before:?} {after:?}");
    assert!(after.now > before.now);
    assert_eq!(after.in_flight, 0);
    assert!(after.deadline.is_some(), "its next step is a deadline");
    assert_eq!(
        after.sleeps_skipped, before.sleeps_skipped,
        "no sleep skipped on an ordinary cycle"
    );
    Ok(())
}

/// A conductor a host drives says its deadline on the board, as the owner's loop does: the
/// image a host asks for computes it only for the board, which reads it.
#[test]
fn a_host_driven_cycle_writes_its_deadline_on_the_board() -> Outcome {
    let mut rig = Rig::driven(ConductorDrive::Host)?;
    rig.add_track("board_test.host", false)?;
    let mut host_time = Nanos(1_000_000_000);
    for _ in 0..4 {
        rig.conductor
            .run_one_image(&rig.scheduler, &mut rig.services, host_time, None)?;
        let started = Instant::now();
        while rig.conductor.in_flight() > rig.conductor.lots_back() {
            std::thread::yield_now();
            if started.elapsed() > LIMIT {
                return Err("the lots never came back".into());
            }
        }
        host_time = Nanos(host_time.0 + STEP_120);
    }
    // A last image at the same time: the lot of the step comes home, the next step is ahead.
    let last = Nanos(host_time.0 - STEP_120);
    rig.conductor
        .run_one_image(&rig.scheduler, &mut rig.services, last, None)?;
    assert_eq!(rig.conductor.in_flight(), 0, "the track is home");
    let cycle = rig.reader.cycle();
    assert_eq!(cycle.now, last.0, "the host's last image");
    assert!(cycle.deadline.is_some(), "its next step is a deadline");
    Ok(())
}

/// The clock of a paused track read again with another speed, as a lot of service of the main
/// track asks: no lot of the track leaves, and the cycle that takes the speed marks the track;
/// the board says it, the guard of debugging checking every track not marked.
#[test]
fn status_board_sees_a_clock_read_again() -> Outcome {
    let mut rig = Rig::new()?;
    let paused = rig.add_track("board_test.read_again", true)?;
    let now = rig.step()?;
    let speed = |rig: &Rig| {
        rig.reader
            .track(paused)
            .map(|record| f64::from_bits(record.speed_bits))
    };
    assert_eq!(speed(&rig), Some(1.0));
    let mut clock = FrameSettings::default().track_clock();
    clock.time_scale = SimSpeed::new(2.0).ok_or("a speed of two")?;
    let lots = rig.conductor.track_lots(paused);
    assert!(rig.conductor.read_clock_again(paused, clock), "at home");
    rig.cycle(now)?;
    assert_eq!(
        rig.conductor.track_lots(paused),
        lots,
        "no lot of the track left"
    );
    assert_eq!(speed(&rig), Some(2.0), "the speed taken is said");
    Ok(())
}

/// Each of `records` written into its words and read back as it was.
fn read_back<R: FixedRecord + PartialEq + core::fmt::Debug>(records: impl IntoIterator<Item = R>) {
    for record in records {
        assert_eq!(again(&record), record);
    }
}

/// Every number of a record a value of its own, above every rank of a variant and every flag;
/// two neighbouring words never alike; then each variant and each flag taken in turn, the rest
/// kept, so that a word that takes the place of another, neighbour or not, reads back wrong.
/// Absent values read back absent.
#[test]
fn records_read_back_as_written() {
    let track = TrackRecord {
        live: true,
        track: 101,
        name: 102,
        role: RoleWord::Predicting,
        authority: Some(103),
        group: Some(104),
        state: StateWord::Asleep,
        state_tick: Some(105),
        wakes_at: Some(106),
        next_tick: 107,
        sim_ns: 108,
        rate_num: 109,
        rate_den: 110,
        step_mode: StepMode::Variable,
        clock_mode: ClockMode::External,
        speed_bits: 111,
        max_ticks_per_job: 112,
        max_backlog_ticks: 113,
        max_pending_ticks: 114,
        lockstep_substeps: 115,
        drops: 116,
        dropped_ticks: 117,
        dropped_ns: 118,
        steps_played: 119,
        steps_slept: 120,
        sleeps_held: 121,
        slots_asked: 122,
        slots: 123,
        in_flight: true,
        step_lots: 124,
        service_lots: 125,
        step_lots_refused: 126,
        service_lots_refused: 127,
        dated: 128,
        due: DueWord::NextBeat,
        due_at: Some(129),
    };
    read_back([track]);
    read_back(RoleWord::ALL.map(|role| TrackRecord { role, ..track }));
    read_back(StateWord::ALL.map(|state| TrackRecord { state, ..track }));
    read_back(STEP_MODES.map(|step_mode| TrackRecord { step_mode, ..track }));
    read_back(CLOCK_MODES.map(|clock_mode| TrackRecord {
        clock_mode,
        ..track
    }));
    read_back(DueWord::ALL.map(|due| TrackRecord { due, ..track }));
    read_back([false, true].map(|live| TrackRecord { live, ..track }));
    read_back([false, true].map(|in_flight| TrackRecord { in_flight, ..track }));
    read_back([TrackRecord {
        authority: None,
        group: None,
        state_tick: None,
        wakes_at: None,
        due_at: None,
        ..track
    }]);
    let output = OutputRecord {
        output: 101,
        master: true,
        images: 102,
        images_refused: 103,
        steps_skipped: 104,
        cpu_ns: 105,
        gpu_ns: Some(106),
        period_ns: 107,
    };
    read_back([output]);
    read_back([false, true].map(|master| OutputRecord { master, ..output }));
    read_back([OutputRecord {
        gpu_ns: None,
        ..output
    }]);
    let conductor = ConductorRecord {
        run_refused: [101, 102, 103],
        stage_failed: [104, 105, 106],
        settings_held_back: 107,
        settings_only_lots: 108,
        woken_by_settings: 109,
        slot_blocked: 110,
        pending_blocked: 111,
        service_graphs_refused: 112,
        main_track: Some(113),
        phase_master: Some(114),
        master_fell_back: true,
        wait_method: WaitMethod::FutexDeadline,
        frame_period_ns: Some(115),
        source: Some(ClockSourceKind::Audio),
        source_num: 116,
        source_den: 117,
        source_lost: true,
        source_losses: 118,
        source_restorations: 119,
        drains_refused: 120,
        swaps: 121,
        swaps_failed: 122,
        swaps_overran: 123,
        overran: 124,
        s2_ns: 125,
        budget_reads: 126,
        births: 127,
        births_refused: 128,
        step_graphs_refused: 129,
        clock_reloads: 130,
        clock_reloads_refused: 131,
        system_image_requests: 132,
        system_image_wakes: 133,
        service_lots_idle: 134,
    };
    read_back([conductor]);
    read_back(WAIT_METHODS.map(|wait_method| ConductorRecord {
        wait_method,
        ..conductor
    }));
    read_back(SOURCE_KINDS.map(|kind| ConductorRecord {
        source: Some(kind),
        ..conductor
    }));
    read_back([false, true].map(|master_fell_back| ConductorRecord {
        master_fell_back,
        ..conductor
    }));
    read_back([false, true].map(|source_lost| ConductorRecord {
        source_lost,
        ..conductor
    }));
    read_back([ConductorRecord {
        main_track: None,
        phase_master: None,
        frame_period_ns: None,
        source: None,
        ..conductor
    }]);
}
