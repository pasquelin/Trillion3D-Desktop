//! The answers of `frame.status` that flatten parts of the records of the board
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A53)
//! keep the form they had when they wrote every field themselves: the conductor, a track and an
//! output stage, the same schema, documentation included, the same fingerprint, the same JSON for
//! the same values. Each form is kept in `forms/`: the form of the structures as `develop` held
//! them at `c1b2614e5`, before the parts, passed through the `form_of` of this branch, for the
//! values below and the default value. The form of a track gained since the four fields of its
//! control (`hold`, `hold_until`, `held_answers`, `aligned`,
//! `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A14.137 (e),
//! `006-multijoueur-par-defaut.md` A19.177), written once more, then the values asked of its clock
//! and the systems that keep it awake (spec 343), written once more, then the step mode asked (spec
//! 343, precision 21), written once more, then the rows it published sheared
//! (`004-point-de-service-et-publication.md`, A21.17), written once more; the form of the conductor
//! gained the time of its last cycle (`cycle_ns`, A14.137 (d)), written once more, then the name of
//! the phase master asked (`002-architecture-conducteur-et-lots.md` A14.135,
//! `011-plan-de-tests-et-mesures.md` A69.11), written once more; then the names of stages not kept,
//! written once more; then the waits of a track for the line of a replay (`replay_waits`, spec
//! 379), written once more; then the requests that replace the graph of a stage and the exchanges
//! put off (`008-api-publique.md` F1.12), written once more; the form of a stage gained its name
//! (`010-reglages.md` A14.137 (c)), written once more, and says since why it may be empty, then the
//! exchanges of its graph (F1.12), written once more.

use t3dd_command::test_support::written_as_kept;

use super::{
    ActivityHolderEntry, ConductorCycle, ConductorEntry, ConductorEvents, ConductorHolds,
    ConductorTallies, CycleTally, MainServiceCounts, OutputEntry, OutputImages, OutputPlace,
    RequestImageResult, SourceEntry, SourceTally, TrackAsked, TrackCounts, TrackEntry,
    TrackProgress, ViewRunEntry,
};
use crate::conductor::FrameLoad;

/// The external source of the values compared.
fn source() -> SourceEntry {
    SourceEntry {
        kind: "genlock".to_owned(),
        rate: "60000/1001".to_owned(),
        lost: true,
        beats: 70,
        tally: SourceTally {
            losses: 71,
            restorations: 72,
        },
    }
}

#[test]
fn the_conductor_is_answered_as_before() -> Result<(), String> {
    let now = ConductorEntry {
        cycle: ConductorCycle {
            now_ns: 1,
            deadline_ns: Some(2),
            tally: CycleTally {
                cycles: 3,
                wakes_at_deadline: 4,
                wakes_woken: 5,
                sleeps_skipped: 6,
            },
            in_flight: 7,
            cycle_ns: None,
        },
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
            replay_waits: 48,
        },
        main_track: Some(20),
        phase_master: Some(21),
        phase_master_fallback: true,
        phase_master_asked: "side".to_owned(),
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
            events: ConductorEvents {
                births: 33,
                births_refused: 34,
                step_graphs_refused: 35,
                clock_reloads: 36,
                clock_reloads_refused: 37,
                system_image_requests: 38,
                system_image_wakes: 39,
                service_lots_idle: 40,
                lend_wanted: 54,
                lend_holds: 55,
                lend_held_ns_max: 56,
                rekeys: 57,
                rekey_pause_ns_max: 58,
                stages_added: 41,
                stages_removed: 42,
                stage_names_not_kept: 48,
                graph_swaps_put_off: 49,
            },
            stage_requests_refused: 43,
            stage_requests_cancelled: 44,
            stage_requests_in_flight: 45,
            stage_requests_max: 46,
            graph_requests_refused: 50,
            graph_requests_cancelled: 51,
            graph_requests_in_flight: 52,
            graph_requests_max: 53,
            group_waits: 47,
        },
    };
    written_as_kept(
        &[&now, &ConductorEntry::default()],
        include_str!("forms/frame.conductor_entry.json"),
        &[],
    )
}

#[test]
fn a_track_is_answered_as_before() -> Result<(), String> {
    let now = TrackEntry {
        track: 1,
        name: "main".to_owned(),
        main: true,
        role: "mirror".to_owned(),
        authority: Some(2),
        group: Some(3),
        state: "asleep".to_owned(),
        progress: TrackProgress {
            state_tick: Some(4),
            wakes_at: Some(5),
            next_tick: 6,
            sim_time_ns: 7,
        },
        rate: "60000/1001".to_owned(),
        step_mode: "variable".to_owned(),
        clock_mode: "lockstep".to_owned(),
        time_scale: 0.5,
        counts: TrackCounts {
            max_ticks_per_job: 8,
            max_backlog_ticks: 9,
            max_pending_ticks: 10,
            lockstep_substeps: 11,
            drops: 12,
            dropped_ticks: 13,
            dropped_ns: 14,
            steps_played: 15,
            steps_slept: 16,
            sleeps_held: 17,
            pipeline_slots_asked: 18,
            pipeline_slots: 19,
            in_flight: true,
            waits_for_output: true,
            step_lots: 20,
            service_lots: 21,
            step_lots_refused: 22,
            service_lots_refused: 23,
            dated_entries: 24,
            sheared_rows: 33,
        },
        due: "at".to_owned(),
        due_at_ns: Some(25),
        hold: "group_stepping".to_owned(),
        hold_until: Some(26),
        held_answers: 27,
        aligned: Some(true),
        asked: TrackAsked {
            max_ticks_per_job_asked: Some(28),
            max_backlog_ticks_asked: None,
            max_pending_ticks_asked: Some(29),
            max_step_ticks_asked: None,
            lockstep_substeps_asked: Some(30),
            step_mode_asked: Some(crate::clock::StepMode::Variable),
        },
        awake_systems: vec!["spin".to_owned()],
        awake_system_count: 31,
        service_failures: 32,
    };
    written_as_kept(
        &[&now, &TrackEntry::default()],
        include_str!("forms/frame.track_entry.json"),
        &[],
    )
}

#[test]
fn an_output_stage_is_answered_as_before() -> Result<(), String> {
    let now = OutputEntry {
        output: 1,
        name: "main".to_owned(),
        place: OutputPlace {
            generation: 2,
            leaving: true,
            group: Some(3),
            phase_master: true,
            graphs_replaced: 14,
            graph_waiting: true,
        },
        images: OutputImages {
            images: 4,
            images_refused: 5,
            steps_skipped: 6,
            load: FrameLoad {
                cpu_ns: 7,
                gpu_ns: Some(8),
                period_ns: 9,
            },
        },
        redraw: "while_awake".to_owned(),
        last_image_reason: Some("input".to_owned()),
        last_image_ns: Some(10),
        resting_since_ns: Some(11),
        activity_holders: vec![ActivityHolderEntry {
            module: "editor".to_owned(),
            holder: "drag".to_owned(),
        }],
        hidden: true,
        runs: vec![ViewRunEntry {
            track: 12,
            run: "owing".to_owned(),
            complete_publications: 13,
        }],
    };
    written_as_kept(
        &[&now, &OutputEntry::default()],
        include_str!("forms/frame.output_entry.json"),
        &[],
    )
}

/// What `frame.output.request_image` answers, kept as it was first written.
#[test]
fn a_request_of_an_image_is_answered_as_before() -> Result<(), String> {
    let now = RequestImageResult {
        outputs: vec![1, 2],
    };
    written_as_kept(
        &[&now, &RequestImageResult::default()],
        include_str!("forms/frame.output_request_image_result.json"),
        &[],
    )
}
