//! The board on its own (its records written and read back) and under a conductor of the
//! tests, whose cycles are led by hand at instants given: what a cycle builds and writes.

use core::convert::Infallible;
use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;
use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT};

use t3dd_base::{ModuleName, NameKey, NanoDuration, Nanos, Rate, TrackId};
use t3dd_collections::{FixedRecord, SequencedRing};
use t3dd_command::test_support::test_registry;
use t3dd_tasks::test_support::FinishingNode;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, ExclusiveTask, RunInput, Scheduler,
    SchedulerConfig, TaskContext, TaskFault,
};
use t3dd_topology::CpuTopology;

use super::{
    AWAKE_NAMES_SAID, AwakeBy, BOARD_RECORDS, ClockMode, ClockSourceKind, ConductorCycle,
    ConductorEvents, ConductorHolds, ConductorRecord, ConductorTallies, CycleCounts, CycleTally,
    CycleWords, DueWord, FrameLoad, HoldWord, MainServiceCounts, OutputImages, OutputPlace,
    OutputRecord, RoleWord, SourceStanding, SourceTally, StateWord, StatusBoard, StatusReader,
    StepMode, TrackAsked, TrackAwake, TrackCounts, TrackHold, TrackProgress, TrackRecord,
    ViewRecord, ViewRunState, ViewTable, WaitMethod,
};
use crate::clock::SimSpeed;
use crate::commands::{FRAME_SET, Words, WordsIn, WordsOut};
use crate::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, NoServices, ParkWaiter, TrackGraphs, TrackLot,
};
use crate::service::ServiceGraph;
use crate::step::tests::world;
use crate::track::{TrackRole, TrackSpec};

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
        let done = t3dd_base::saturated_u32_of(slot.end().0.saturating_sub(first));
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

/// A graph of one exclusive node `task`, compiled and bound.
fn graph_of(scheduler: &Scheduler, name: &'static str, task: Box<dyn ExclusiveTask>) -> BoundGraph {
    t3dd_tasks::test_support::one_node_graph(scheduler, name, MODULE, task)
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
        let config = SchedulerConfig::for_tests(1, 1);
        let scheduler = Scheduler::start(&config, &CpuTopology::given_one_level(2)?)?;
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
            step: graph_of(&self.scheduler, "board_test.step", Box::new(PlaySteps)),
            service: ServiceGraph {
                graph: graph_of(
                    &self.scheduler,
                    "board_test.service",
                    Box::new(FinishingNode),
                ),
                main: true,
                trim: None,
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
        let mut failed = None;
        // No pause but a yield of the thread between two looks: each look cycles once.
        let came =
            t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                if self.conductor.in_flight() == 0 {
                    return true;
                }
                failed = self.cycle(now).err();
                failed.is_some()
            });
        match failed {
            Some(error) => Err(error),
            None if came => Ok(()),
            None => Err("the lots never came back".into()),
        }
    }

    /// Plays the step due at the conductor's time and takes it back; the instant of the next.
    fn step(&mut self) -> Outcome<Nanos> {
        let now = self.conductor.time();
        self.cycle(now)?;
        self.finish(now)?;
        Ok(now.saturating_add(NanoDuration(STEP_120)))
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
        now = now.saturating_add(NanoDuration(STEP_120));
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
    assert_eq!(records.counts.steps_played, STEPS + 1);
    Ok(())
}

/// The topics of the loop, nobody reading them: the board looks once at the topic of what
/// changed, at no topic when nothing did, and writes no event.
#[test]
fn topics_cost_one_read_without_subscriber() -> Outcome {
    let mut rig = Rig::new()?;
    let registry = Arc::new(test_registry(&[&FRAME_SET], Vec::new())?);
    let (mut board, _reader) = StatusBoard::new();
    board.with_topics(Arc::clone(&registry));
    let looks = Arc::clone(&board.topics.as_ref().ok_or("the topics")?.looks);
    let looks = || looks.load(Ordering::Relaxed);
    rig.conductor.set_status_board(Some(Box::new(board)));
    let track = rig.add_track("board_test.unread", false)?;
    let mut now = rig.step()?;
    for _ in 0..20 {
        // The lot that leaves changes nothing a topic says; its step played, one topic.
        let before = looks();
        rig.cycle(now)?;
        assert_eq!(looks(), before, "nothing to say as the lot leaves");
        rig.finish(now)?;
        assert_eq!(
            looks(),
            before + 1,
            "a step played: one look, at `frame.ticked`"
        );
        now = now.saturating_add(NanoDuration(STEP_120));
    }
    let before = looks();
    let paused = rig
        .conductor
        .track_mut(track)
        .ok_or("the track")?
        .pause(now);
    for _ in 0..20 {
        rig.cycle(now)?;
        now = now.saturating_add(NanoDuration(STEP_120));
    }
    let next = rig
        .conductor
        .track_mut(track)
        .ok_or("the track")?
        .clock
        .next_tick();
    assert_eq!(next, paused, "the track stays paused");
    assert_eq!(looks(), before + 1, "a pause: one look, at `frame.paused`");
    assert!(!registry.events_pending(), "no event written");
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
        assert_eq!(
            rig.reader.cycle().conductor.in_flight,
            1,
            "the lot out is counted"
        );
        rig.finish(now)?;
        now = now.saturating_add(NanoDuration(STEP_120));
    }
    assert_eq!(
        rig.reader.shared.conductor.newest(),
        written,
        "no record of the conductor written on an ordinary cycle"
    );
    let (before, after) = (before.conductor, rig.reader.cycle().conductor);
    assert!(
        after.tally.cycles >= before.tally.cycles + 40,
        "{before:?} {after:?}"
    );
    assert!(after.now_ns > before.now_ns);
    assert_eq!(after.in_flight, 0);
    assert!(after.deadline_ns.is_some(), "its next step is a deadline");
    assert_eq!(
        after.tally.sleeps_skipped, before.tally.sleeps_skipped,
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
        // No pause but a yield of the thread between two looks.
        if !t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            rig.conductor.in_flight() <= rig.conductor.lots_back()
        }) {
            return Err("the lots never came back".into());
        }
        host_time = host_time.saturating_add(NanoDuration(STEP_120));
    }
    // A last image at the same time: the lot of the step comes home, the next step is ahead.
    let last = Nanos(host_time.0 - STEP_120);
    rig.conductor
        .run_one_image(&rig.scheduler, &mut rig.services, last, None)?;
    assert_eq!(rig.conductor.in_flight(), 0, "the track is home");
    let cycle = rig.reader.cycle().conductor;
    assert_eq!(cycle.now_ns, last.0, "the host's last image");
    assert!(cycle.deadline_ns.is_some(), "its next step is a deadline");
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
    let mut clock = FrameSettings::default().track_clock;
    clock.time_scale = SimSpeed::new(2.0).ok_or("a speed of two")?;
    clock.max_step_ticks = Some(5);
    let asked = |rig: &Rig| rig.reader.track(paused).map(|record| record.asked);
    assert_eq!(asked(&rig), Some(TrackAsked::default()), "`auto` at first");
    let lots = rig.conductor.track_lots(paused);
    assert!(rig.conductor.read_clock_again(paused, clock), "at home");
    rig.cycle(now)?;
    assert_eq!(
        rig.conductor.track_lots(paused),
        lots,
        "no lot of the track left"
    );
    assert_eq!(speed(&rig), Some(2.0), "the speed taken is said");
    // The value asked is said beside the value in effect
    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137
    // (b)).
    assert_eq!(
        asked(&rig).and_then(|asked| asked.max_step_ticks_asked),
        Some(5)
    );
    Ok(())
}

/// Each of `records` written into its words and read back as it was.
fn read_back<R: FixedRecord + PartialEq + core::fmt::Debug>(records: impl IntoIterator<Item = R>) {
    for record in records {
        assert_eq!(again(&record), record);
    }
}

/// The runs of the views have a place for every track a number gives, and keep the number of
/// their stage, however high: 4 096 tracks of 17 views, and the highest track, whose views are
/// the highest stages; each is read back, none lost, and the tables hold one reader per view,
/// never more: N tracks of E views, N × E readers.
#[test]
fn every_run_of_a_view_has_its_place() {
    let table = ViewTable::new();
    let views = 17_u16;
    let mut rings = Vec::new();
    let mut wanted = Vec::new();
    let tracks: Vec<u16> = (0..4_096_u16).chain([u16::MAX]).collect();
    for &track in &tracks {
        let mut readers = Vec::new();
        for rank in 0..views {
            let output = if track == u16::MAX {
                u16::MAX - rank
            } else {
                rank
            };
            let record = ViewRecord {
                track,
                output,
                state: ViewRunState::Open,
                completes: u64::from(track) + u64::from(output),
            };
            let mut ring = SequencedRing::new(BOARD_RECORDS);
            ring.push(record);
            readers.push(ring.reader());
            rings.push(ring);
            wanted.push(record);
        }
        table.publish(usize::from(track), readers);
    }
    let mut read = Vec::new();
    table.newest(|record| read.push(record));
    let key = |record: &ViewRecord| (record.track, record.output);
    read.sort_by_key(key);
    wanted.sort_by_key(key);
    assert_eq!(read, wanted, "every run read back");
    assert_eq!(
        table.cells(),
        tracks.len() * usize::from(views),
        "one reader per view and per track"
    );
    // A track whose views grow: its table is swapped whole, the size of its views.
    let mut ring = SequencedRing::<ViewRecord>::new(BOARD_RECORDS);
    ring.push(ViewRecord::EMPTY);
    table.publish(0, (0..=views).map(|_| ring.reader()).collect());
    assert_eq!(table.cells(), tracks.len() * usize::from(views) + 1);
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
        progress: TrackProgress {
            state_tick: Some(105),
            wakes_at: Some(106),
            next_tick: 107,
            sim_time_ns: 108,
        },
        rate: Rate::new_const(109, 110),
        step_mode: StepMode::Variable,
        clock_mode: ClockMode::External,
        speed_bits: 111,
        counts: TrackCounts {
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
            pipeline_slots_asked: 122,
            pipeline_slots: 123,
            in_flight: true,
            waits_for_output: true,
            step_lots: 124,
            service_lots: 125,
            step_lots_refused: 126,
            service_lots_refused: 127,
            dated_entries: 128,
            sheared_rows: 1_301,
        },
        due: DueWord::NextBeat,
        due_at: Some(129),
        hold: TrackHold {
            kind: HoldWord::GroupChecking,
            until: Some(130),
            since: Some(1_300),
            ended: Some(1_301),
            receipts: 131,
        },
        asked: TrackAsked {
            max_ticks_per_job_asked: Some(132),
            max_backlog_ticks_asked: Some(133),
            max_pending_ticks_asked: Some(134),
            max_step_ticks_asked: Some(135),
            lockstep_substeps_asked: Some(136),
            step_mode_asked: Some(crate::clock::StepMode::Variable),
        },
        awake: TrackAwake::of(&awake_by(17, &[137, 138, 139])),
        failed: [140, 141],
        service_failures: 142,
    };
    read_back([track]);
    read_back([TrackRecord {
        asked: TrackAsked::default(),
        awake: TrackAwake::default(),
        ..track
    }]);
    read_back(RoleWord::ALL.map(|role| TrackRecord { role, ..track }));
    read_back(StateWord::ALL.map(|state| TrackRecord { state, ..track }));
    read_back(StepMode::ALL.map(|step_mode| TrackRecord { step_mode, ..track }));
    read_back(ClockMode::ALL.map(|clock_mode| TrackRecord {
        clock_mode,
        ..track
    }));
    read_back(DueWord::ALL.map(|due| TrackRecord { due, ..track }));
    read_back(HoldWord::ALL.map(|kind| TrackRecord {
        hold: TrackHold { kind, ..track.hold },
        ..track
    }));
    read_back([false, true].map(|live| TrackRecord { live, ..track }));
    read_back([false, true].map(|in_flight| TrackRecord {
        counts: TrackCounts {
            in_flight,
            ..track.counts
        },
        ..track
    }));
    read_back([false, true].map(|waits_for_output| TrackRecord {
        counts: TrackCounts {
            waits_for_output,
            ..track.counts
        },
        ..track
    }));
    read_back([TrackRecord {
        authority: None,
        group: None,
        progress: TrackProgress {
            state_tick: None,
            wakes_at: None,
            ..track.progress
        },
        due_at: None,
        ..track
    }]);
    let output = OutputRecord {
        live: true,
        output: 101,
        name: Some(4_000_000_002),
        place: OutputPlace {
            generation: 4_000_000_000,
            leaving: true,
            group: Some(4_000_000_001),
            phase_master: true,
            graphs_replaced: 114,
            graph_waiting: true,
        },
        images: OutputImages {
            images: 102,
            images_refused: 103,
            steps_skipped: 104,
            load: FrameLoad {
                cpu_ns: 105,
                gpu_ns: Some(106),
                period_ns: 107,
            },
        },
        redraw: 1,
        reason: Some(5),
        last_image_ns: Some(108),
        rested_at_ns: Some(109),
        hidden_after_ns: Some(110),
        failed: 111,
        case_changes: 112,
        case: Some(4),
        period_ns: Some(113),
    };
    read_back([output]);
    read_back([false, true].map(|phase_master| OutputRecord {
        place: OutputPlace {
            phase_master,
            ..output.place
        },
        ..output
    }));
    read_back([false, true].map(|live| OutputRecord { live, ..output }));
    read_back([OutputRecord {
        name: None,
        ..output
    }]);
    read_back([false, true].map(|leaving| OutputRecord {
        place: OutputPlace {
            leaving,
            ..output.place
        },
        ..output
    }));
    read_back([false, true].map(|graph_waiting| OutputRecord {
        place: OutputPlace {
            graph_waiting,
            ..output.place
        },
        ..output
    }));
    read_back([OutputRecord {
        place: OutputPlace {
            group: None,
            ..output.place
        },
        images: OutputImages {
            load: FrameLoad {
                gpu_ns: None,
                ..output.images.load
            },
            ..output.images
        },
        redraw: 0,
        reason: None,
        last_image_ns: None,
        rested_at_ns: None,
        hidden_after_ns: None,
        ..output
    }]);
    let view = ViewRecord {
        track: 111,
        output: 112,
        state: ViewRunState::Owing,
        completes: 113,
    };
    read_back([view]);
    read_back(ViewRunState::ALL.map(|state| ViewRecord { state, ..view }));
    let source = SourceStanding {
        kind: ClockSourceKind::Audio,
        cadence: Rate::new_const(116, 117),
        lost: true,
    };
    let conductor = ConductorRecord {
        run_refused: [101, 102, 103],
        stage_failed: [104, 105, 106],
        holds: ConductorHolds {
            settings_held_back: 107,
            settings_only_lots: 108,
            woken_by_settings: 109,
            slot_blocked: 110,
            pending_blocked: 111,
            service_graphs_refused: 112,
            replay_waits: 199,
        },
        main_track: Some(113),
        phase_master: Some(114),
        master_fell_back: true,
        master_asked: NameKey::new("a_name_of_thirty_one_bytes_long")
            .unwrap_or(crate::conductor::MAIN_OUTPUT),
        wait_method: WaitMethod::FutexDeadline,
        frame_period_ns: Some(115),
        source: Some(source),
        source_tally: SourceTally {
            losses: 118,
            restorations: 119,
        },
        tallies: ConductorTallies {
            drains_refused: 120,
            main_service: MainServiceCounts {
                swaps: 121,
                swaps_failed: 122,
                swaps_overran: 123,
                overran: 124,
                s2_ns: 125,
                budget_reads: 126,
            },
            events: ConductorEvents {
                births: 127,
                births_refused: 128,
                step_graphs_refused: 129,
                clock_reloads: 130,
                clock_reloads_refused: 131,
                system_image_requests: 132,
                system_image_wakes: 133,
                service_lots_idle: 134,
                lend_wanted: 148,
                lend_holds: 149,
                lend_held_ns_max: 150,
                rekeys: 151,
                rekey_pause_ns_max: 152,
                stages_added: 135,
                stages_removed: 136,
                stage_names_not_kept: 137,
                graph_swaps_put_off: 143,
            },
            stage_requests_refused: 138,
            stage_requests_cancelled: 139,
            stage_requests_in_flight: 140,
            stage_requests_max: 141,
            graph_requests_refused: 144,
            graph_requests_cancelled: 145,
            graph_requests_in_flight: 146,
            graph_requests_max: 147,
            group_waits: 142,
        },
    };
    read_back([conductor]);
    read_back(WaitMethod::ALL.map(|wait_method| ConductorRecord {
        wait_method,
        ..conductor
    }));
    read_back(ClockSourceKind::ALL.map(|kind| ConductorRecord {
        source: Some(SourceStanding { kind, ..source }),
        ..conductor
    }));
    read_back([false, true].map(|master_fell_back| ConductorRecord {
        master_fell_back,
        ..conductor
    }));
    // A name of one byte and the longest, whole.
    read_back(
        ["s", "a_name_of_thirty_one_bytes_long"].map(|name| ConductorRecord {
            master_asked: NameKey::new(name).unwrap_or(crate::conductor::MAIN_OUTPUT),
            ..conductor
        }),
    );
    read_back([false, true].map(|lost| ConductorRecord {
        source: Some(SourceStanding { lost, ..source }),
        ..conductor
    }));
    read_back([ConductorRecord {
        main_track: None,
        phase_master: None,
        frame_period_ns: None,
        source: None,
        ..conductor
    }]);
    // Each record keeps as many words as when its words were written field by field; a track,
    // three more since, those of its hold, then six for the values asked of its clock, nine
    // for the systems that keep it awake, one for the step its control began at, two for
    // its lots that failed, one for the step the steps of its last control ended at, one for
    // its lots of service that failed in a row and one for its rows published sheared; a stage, one more since, its name, then one for its images that
    // failed and three for its cadence, then two for the exchanges of its graph; the conductor, four
    // for the name of the phase master asked, then one for the names of stages not kept, then one
    // for the waits of a track for the line of a replay (spec 379), then five for the graphs that
    // replace the one of a stage, then three for the tracks held to lend their worlds,
    // then two for the new keys of the types.
    assert_eq!(
        [
            TrackRecord::WORDS,
            OutputRecord::WORDS,
            ViewRecord::WORDS,
            ConductorRecord::WORDS
        ],
        [61, 24, 4, 61]
    );
}

/// A part of several words held in an `Option` reads as absent when one of its words names no
/// value, even past its first, and every one of its words is passed over all the same.
#[test]
fn a_part_that_names_no_value_reads_absent() {
    let source = SourceStanding {
        kind: ClockSourceKind::Genlock,
        cadence: Rate::new_const(116, 117),
        lost: true,
    };
    let mut words = [0_u64; <Option<SourceStanding> as Words>::LEN + 1];
    Words::put(&Some(source), &mut WordsOut::new(&mut words));
    let after = words.len() - 1;
    words[after] = 118;
    let read = |words: &[u64]| {
        let mut words = WordsIn::new(words);
        let source = <Option<SourceStanding> as Words>::take(&mut words);
        (source, <u64 as Words>::take(&mut words))
    };
    assert_eq!(read(&words), (Some(source), 118));
    // The rank past the last kind of source: no kind.
    let mut unknown = words;
    unknown[0] = u64::try_from(ClockSourceKind::ALL.len()).unwrap_or(u64::MAX);
    assert_eq!(read(&unknown), (None, 118));
    // A rate whose denominator is zero: no rate.
    let mut no_rate = words;
    no_rate[2] = 0;
    assert_eq!(read(&no_rate), (None, 118));
}

/// The counts of a cycle read back as they were stored, a word each, absent or not.
#[test]
fn cycle_counts_read_back_as_stored() {
    let words = CycleWords::default();
    let counts = CycleCounts {
        conductor: ConductorCycle {
            now_ns: 101,
            deadline_ns: Some(102),
            tally: CycleTally {
                cycles: 103,
                wakes_at_deadline: 104,
                wakes_woken: 105,
                sleeps_skipped: 106,
            },
            in_flight: 107,
            cycle_ns: Some(109),
        },
        source_beats: 108,
    };
    for counts in [
        counts,
        CycleCounts {
            conductor: ConductorCycle {
                deadline_ns: None,
                cycle_ns: None,
                ..counts.conductor
            },
            ..counts
        },
    ] {
        words.store(&counts);
        assert_eq!(words.load(), counts);
    }
}

/// What node 10 would bring of `count` systems keeping a track awake, the first named
/// `numbers`.
fn awake_by(count: u32, numbers: &[u32]) -> AwakeBy {
    let mut by = AwakeBy::default();
    by.count = count;
    for (slot, number) in by.names.iter_mut().zip(numbers) {
        *slot = Some(*number);
    }
    by
}

#[test]
fn the_names_keeping_a_track_awake_read_back_in_their_order() {
    let numbers: Vec<u32> = (0..u32::try_from(AWAKE_NAMES_SAID).unwrap_or(u32::MAX))
        .map(|at| at * 3 + 1)
        .collect();
    let full = TrackAwake::of(&awake_by(40, &numbers));
    assert_eq!(full.numbers().collect::<Vec<_>>(), numbers);
    assert_eq!(full.count, 40);
    // Holes are skipped: a name the table had no room for is counted, not named.
    let mut by = awake_by(3, &[5, 6]);
    by.names[0] = None;
    assert_eq!(TrackAwake::of(&by).numbers().collect::<Vec<_>>(), [6]);
    assert_eq!(TrackAwake::default().numbers().count(), 0);
}

/// What the board says of the conductor and of a stage, from the record written last to the
/// next: a swap past its cap, the source lost then back, the phase master fallen back, an image
/// that failed, the case of the cadences of a stage; nothing for a record that changed nothing they carry.
#[test]
fn the_board_says_what_changed_of_the_conductor_and_of_a_stage() -> Outcome {
    use crate::commands::{
        CADENCE_CHANGED, CLOCK_SOURCE_LOST, CLOCK_SOURCE_RESTORED, FRAME_SET,
        PHASE_MASTER_FALLBACK, RELOAD_OVERRAN, STAGE_FAILED,
    };
    let registry = std::sync::Arc::new(t3dd_command::test_support::test_registry(
        &[&FRAME_SET],
        Vec::new(),
    )?);
    let names = [
        RELOAD_OVERRAN.name,
        CLOCK_SOURCE_LOST.name,
        CLOCK_SOURCE_RESTORED.name,
        PHASE_MASTER_FALLBACK.name,
        STAGE_FAILED.name,
        CADENCE_CHANGED.name,
    ];
    let (topics, mut sorter) =
        t3dd_command::test_support::listen(&registry, &names, t3dd_command::SourceId::live(3))?;
    let said = super::BoardTopics::of(std::sync::Arc::clone(&registry));
    let source = SourceStanding {
        kind: ClockSourceKind::Timecode,
        cadence: Rate::whole(25),
        lost: false,
    };
    let before = ConductorRecord {
        run_refused: [0; 3],
        stage_failed: [0; 3],
        holds: ConductorHolds::default(),
        main_track: Some(0),
        phase_master: Some(2),
        master_fell_back: false,
        master_asked: crate::conductor::MAIN_OUTPUT,
        wait_method: WaitMethod::Park,
        frame_period_ns: None,
        source: Some(source),
        source_tally: SourceTally::default(),
        tallies: ConductorTallies::default(),
    };
    // Nothing changed: nothing said.
    said.say_conductor(&before, &before);
    let mut now = before;
    now.tallies.main_service.swaps_overran = 1;
    now.source_tally.losses = 1;
    now.master_fell_back = true;
    said.say_conductor(&before, &now);
    let back = ConductorRecord {
        source_tally: SourceTally {
            losses: 1,
            restorations: 1,
        },
        ..now
    };
    said.say_conductor(&now, &back);
    let output = OutputRecord {
        live: true,
        output: 2,
        name: None,
        place: OutputPlace::default(),
        images: OutputImages::default(),
        redraw: 0,
        reason: None,
        last_image_ns: None,
        rested_at_ns: None,
        hidden_after_ns: None,
        failed: 0,
        case_changes: 0,
        case: None,
        period_ns: Some(16_666_667),
    };
    said.say_output(&output, &output);
    said.say_output(
        &output,
        &OutputRecord {
            failed: 1,
            ..output
        },
    );
    let measured = OutputRecord {
        case_changes: 1,
        case: Some(3),
        ..output
    };
    said.say_output(&output, &measured);
    registry.sort_events(&mut sorter);
    let events = registry.read_events(&topics, 0, usize::MAX).events;
    let mut seen: Vec<(u16, [u64; 3])> = events
        .iter()
        .map(|event| {
            let [a, b, c, ..] = event.payload;
            (event.topic, [a, b, c])
        })
        .collect();
    seen.sort_unstable();
    let topic = |at: usize| topics.get(at).map_or(u16::MAX, |topic| topic.0);
    let timecode = ClockSourceKind::Timecode.wide_word();
    let mut expected = [
        (topic(0), [1, 0, 0]),
        (topic(1), [timecode, 0, 0]),
        (topic(3), [2, 0, 0]),
        (topic(2), [timecode, 0, 0]),
        (topic(4), [2, 2, 1]),
        (topic(5), [2, 16_666_667, 3]),
    ];
    expected.sort_unstable();
    assert_eq!(seen, expected, "each change said once: {events:?}");
    Ok(())
}
