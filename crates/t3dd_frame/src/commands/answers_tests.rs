//! The conductor of `frame.status`, which flattens the parts of the record of the conductor
//! (`frame.md` amendment 53), keeps the form it had when it wrote every field itself: the same
//! schema, documentation included, the same fingerprint, the same JSON for the same value. The
//! form written before is kept here as it was, its stable name and its texts included.

use t3dd_command::test_support::written_as_before;

use super::{ConductorEntry, ConductorHolds, ConductorTallies, MainServiceCounts, SourceEntry};

/// The conductor, as `frame.status` gave it before.
#[t3dd_command::command_result]
#[reflect(name = "frame.conductor_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
struct ConductorEntryBefore {
    /// The instant of its last cycle, in nanoseconds.
    now_ns: u64,
    /// The instant it sleeps until, in nanoseconds; none: until something wakes it.
    deadline_ns: Option<u64>,
    /// Its cycles.
    cycles: u64,
    /// Its wakes at a deadline.
    wakes_at_deadline: u64,
    /// Its wakes before a deadline, by a lot that came back or a command.
    wakes_woken: u64,
    /// The sleeps it skipped because a lot was already back, or, at rest, because the
    /// system had asked for an image already: a cycle followed at once.
    sleeps_skipped: u64,
    /// The lots in flight.
    in_flight: u64,
    /// The lots of steps the scheduler refused, tried again (`frame.run_refused`).
    step_lots_refused: u64,
    /// The lots of service the scheduler refused, tried again.
    service_lots_refused: u64,
    /// The images the scheduler refused, tried again.
    image_lots_refused: u64,
    /// The lots of steps that failed (`frame.stage_failed`): their track paused.
    step_lots_failed: u64,
    /// The lots of service that failed: their track paused.
    service_lots_failed: u64,
    /// The images that failed.
    image_lots_failed: u64,
    /// The cycles the main track's lot of service was held back by a mailbox
    /// (`frame.settings.held_back`).
    settings_held_back: u64,
    /// The lots of no step launched for a paused track with settings to apply.
    settings_only_lots: u64,
    /// The sleeping tracks woken by settings.
    woken_by_settings: u64,
    /// The lots that found no slot of their track to write in.
    slot_blocked: u64,
    /// The lots held back by `frame.pipeline.max_pending_ticks`.
    pending_blocked: u64,
    /// The graphs of service the scheduler refused to install.
    service_graphs_refused: u64,
    /// The main track, if any.
    main_track: Option<u32>,
    /// The output stage that sets the phase of the simulation, if any.
    phase_master: Option<u32>,
    /// Whether `frame.output.phase_master` named no stage and the loop took `main`, or
    /// the first stage (`frame.phase_master_fallback`).
    phase_master_fallback: bool,
    /// The lateness of its wakes at the 99th centile, in nanoseconds, computed when read.
    wait_p99_ns: u64,
    /// The lateness of its wakes at the 99.9th centile, in nanoseconds.
    wait_p999_ns: u64,
    /// How it waits: `park`, `park_then_spin`, `helper_sleep` or `futex_deadline`.
    #[reflect(trusted)]
    wait_method: String,
    /// The wakes at a deadline its precision is measured on.
    wait_samples: u32,
    /// The period of an image it aims at, in nanoseconds, if any.
    frame_period_ns: Option<u64>,
    /// The external source that drives the loop, if one does.
    clock_source: Option<SourceEntry>,
    /// The drains of the journal refused at rest, in the process: each woke the loop.
    drains_refused: u64,
    /// The swaps of the game code done.
    swaps: u64,
    /// The swaps of the game code that failed.
    swaps_failed: u64,
    /// The swaps whose pause or photo passed its cap (`frame.reload_overran`).
    swaps_overran: u64,
    /// The lots of service of the main track whose node S2 ended past the budget of the
    /// lot.
    overran: u64,
    /// What the last lot of service of the main track took up to the end of node S2, in
    /// nanoseconds.
    s2_ns: u64,
    /// The times node S1 read the budget of the lot again in the copies of the main track:
    /// at its first lot, then only after a version was applied to them.
    budget_reads: u64,
    /// The tracks born at node S2 and added.
    births: u64,
    /// The births refused: by the table, by node S2, or when added.
    births_refused: u64,
    /// The graphs of steps a lot of service bound that the scheduler refused to install:
    /// the graph before stays.
    step_graphs_refused: u64,
    /// The reloads of the clock of a track put in place: its bounds, its steps per image
    /// and the ring they ask, back with its lot of service.
    clock_reloads: u64,
    /// The reloads of the clock of a track its world refused, waiting for its next lot of
    /// service.
    clock_reloads_refused: u64,
    /// The cycles that found an image asked by the system: a request, an image asked again
    /// after the scheduler refused it, or an empty pass. Never a cycle without a request.
    system_image_requests: u64,
    /// The requests of an image by the system that woke it at rest; in play, a request
    /// wakes nothing.
    system_image_wakes: u64,
    /// The lots of service of the main track that came back having done nothing: a source
    /// of lots for nothing, the first of each series said in the journal.
    service_lots_idle: u64,
    /// The output stages added: before the loop, or at the request of a module through the
    /// board of the outputs.
    stages_added: u64,
    /// The output stages removed: the lease of their module dropped, or the conductor
    /// closed.
    stages_removed: u64,
    /// The requests of stages given back to their module: every case of answer or place of
    /// the queue taken, or the conductor closed. The module asks again.
    stage_requests_refused: u64,
    /// The requests of stages whose lease dropped before the conductor applied them.
    stage_requests_cancelled: u64,
    /// The requests of stages in flight: deposited, and whose answer their module has not
    /// read yet.
    stage_requests_in_flight: u32,
    /// The bound of the requests in flight (`frame.output.stage_requests_max`).
    stage_requests_max: u32,
    /// The cycles at which a stage due waited for the image of its group out: two outputs of
    /// one graphics card, whose images leave in turn.
    group_waits: u64,
}

/// The external source of the values compared.
fn source() -> SourceEntry {
    SourceEntry {
        kind: "genlock".to_owned(),
        rate: "60000/1001".to_owned(),
        lost: true,
        beats: 70,
        losses: 71,
        restorations: 72,
    }
}

#[test]
fn the_conductor_is_answered_as_before() -> Result<(), String> {
    let now = ConductorEntry {
        now_ns: 1,
        deadline_ns: Some(2),
        cycles: 3,
        wakes_at_deadline: 4,
        wakes_woken: 5,
        sleeps_skipped: 6,
        in_flight: 7,
        step_lots_refused: 8,
        service_lots_refused: 9,
        image_lots_refused: 10,
        step_lots_failed: 11,
        service_lots_failed: 12,
        image_lots_failed: 13,
        holds: ConductorHolds {
            settings_held_back: 14,
            settings_only_lots: 15,
            woken_by_settings: 16,
            slot_blocked: 17,
            pending_blocked: 18,
            service_graphs_refused: 19,
        },
        main_track: Some(20),
        phase_master: Some(21),
        phase_master_fallback: true,
        wait_p99_ns: 22,
        wait_p999_ns: 23,
        wait_method: "futex_deadline".to_owned(),
        wait_samples: 24,
        frame_period_ns: Some(25),
        clock_source: Some(source()),
        tallies: ConductorTallies {
            drains_refused: 26,
            main_service: MainServiceCounts {
                swaps: 27,
                swaps_failed: 28,
                swaps_overran: 29,
                overran: 30,
                s2_ns: 31,
                budget_reads: 32,
            },
            births: 33,
            births_refused: 34,
            step_graphs_refused: 35,
            clock_reloads: 36,
            clock_reloads_refused: 37,
            system_image_requests: 38,
            system_image_wakes: 39,
            service_lots_idle: 40,
            stages_added: 41,
            stages_removed: 42,
            stage_requests_refused: 43,
            stage_requests_cancelled: 44,
            stage_requests_in_flight: 45,
            stage_requests_max: 46,
            group_waits: 47,
        },
    };
    let before = ConductorEntryBefore {
        now_ns: 1,
        deadline_ns: Some(2),
        cycles: 3,
        wakes_at_deadline: 4,
        wakes_woken: 5,
        sleeps_skipped: 6,
        in_flight: 7,
        step_lots_refused: 8,
        service_lots_refused: 9,
        image_lots_refused: 10,
        step_lots_failed: 11,
        service_lots_failed: 12,
        image_lots_failed: 13,
        settings_held_back: 14,
        settings_only_lots: 15,
        woken_by_settings: 16,
        slot_blocked: 17,
        pending_blocked: 18,
        service_graphs_refused: 19,
        main_track: Some(20),
        phase_master: Some(21),
        phase_master_fallback: true,
        wait_p99_ns: 22,
        wait_p999_ns: 23,
        wait_method: "futex_deadline".to_owned(),
        wait_samples: 24,
        frame_period_ns: Some(25),
        clock_source: Some(source()),
        drains_refused: 26,
        swaps: 27,
        swaps_failed: 28,
        swaps_overran: 29,
        overran: 30,
        s2_ns: 31,
        budget_reads: 32,
        births: 33,
        births_refused: 34,
        step_graphs_refused: 35,
        clock_reloads: 36,
        clock_reloads_refused: 37,
        system_image_requests: 38,
        system_image_wakes: 39,
        service_lots_idle: 40,
        stages_added: 41,
        stages_removed: 42,
        stage_requests_refused: 43,
        stage_requests_cancelled: 44,
        stage_requests_in_flight: 45,
        stage_requests_max: 46,
        group_waits: 47,
    };
    written_as_before(&now, &before, true)?;
    written_as_before(
        &ConductorEntry::default(),
        &ConductorEntryBefore::default(),
        true,
    )
}
