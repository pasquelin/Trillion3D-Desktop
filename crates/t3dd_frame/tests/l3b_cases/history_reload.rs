//! The rings of the history reserved anew at their reload (`docs/design/frame.md` amendment 67
//! point 8): a new `frame.history.span_ms` or `frame.history.image_rate_ceiling_hz` waits for
//! the reload `frame_history`; node S2 of the main track tells the conductor the values that
//! wait, node S6 of each lot of service reserves the rings of its track anew, and that of the
//! main track the rings of the images of the stages; once every ring is of the new reserve, the
//! conductor says the rings reloaded and the values run. The numbers of the history go on from
//! one ring to the next. No ring is reserved nor given back on the thread of the conductor: a
//! reload in a steady state allocates nothing there.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::NanoDuration;
use t3dd_base::test_support::{
    TEST_MODULE, TEST_WAIT_LIMIT, allocations_of, name_key, until_within,
};
use t3dd_command::Registry;
use t3dd_frame::commands::{FRAME_SET, FrameHistoryReadCommand, HistoryPage, StatusBoard};
use t3dd_frame::service::{ServiceGraph, ServicePlace, ServiceTemplate};
use t3dd_frame::settings::{FrameHistorySettings, FrameServiceSettings};
use t3dd_frame::step::StepSystem;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, SettingValue};
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::clock::running_at;
use super::commands::project_write;
use super::service::{served, two_tracks_served, two_tracks_with};
use super::trial::{SECOND, service_graph};
use crate::l2_common::journal::journal_lines_after;
use crate::l2_common::{ImageProbe, Rig, STEP_120, TestStage, image_graph, within};

/// Fixed (test): the span written, the shortest the setting takes: 120 steps at 120 Hz.
const SPAN_MS: u64 = 1_000;
/// Fixed (test): the ceiling written, the lowest the setting takes: 30 images over the span.
const CEILING_HZ: u64 = 30;
/// Fixed (test): the steps played after the writes, past what either new ring holds.
const STEPS: u64 = 300;
/// Fixed (test): the steps played before the writes, for the conductor to reach its steady
/// state.
const WARM: u64 = 300;

/// The writes of the span and of the ceiling of the tests, pushed to `service`.
fn write_spans(service: &mut t3dd_settings::commands::SettingsService) {
    for (at, (name, value)) in [
        (FrameHistorySettings::SPAN_MS_NAME, SPAN_MS),
        (FrameHistorySettings::IMAGE_RATE_CEILING_HZ_NAME, CEILING_HZ),
    ]
    .into_iter()
    .enumerate()
    {
        let entry = project_write(
            service.registry().decl_index(),
            name,
            SettingValue::Unsigned(value),
            u64::try_from(at).unwrap_or(u64::MAX) + 1,
        );
        assert!(service.push(entry).is_ok());
    }
}

/// The running value of the common setting `name`, as the settings service of the main track
/// says.
fn running(rig: &mut Rig, name: &str) -> Option<SettingValue> {
    running_at(rig, Address::Common, name)
}

/// What `frame.history.read` answers to `args` from the start.
fn read(status: &Registry, args: &str) -> HistoryPage {
    t3dd_command::test_support::result_now(status, FrameHistoryReadCommand::NAME, args)
        .unwrap_or_else(|said: String| panic!("frame.history.read {args}: {said}"))
}

#[test]
fn rings_are_reserved_anew_when_their_span_changes() {
    within(|| {
        let (mut rig, main, _) = two_tracks_with(
            &[("frame", FrameHistorySettings::DECL)],
            write_spans,
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let (board, reader) = StatusBoard::new();
        let status =
            t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
                .unwrap_or_else(|said| panic!("{said}"));
        rig.conductor.set_status_board(Some(Box::new(board)));
        let images = Arc::new(ImageProbe::default());
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(name_key("history_stage"), TestStage::new(graph, 60, start));
        // The values wait for the reload until every ring is of the new reserve.
        assert_eq!(
            running(&mut rig, FrameHistorySettings::SPAN_MS_NAME),
            Some(SettingValue::Unsigned(16_000))
        );
        served(&mut rig, &[main], start, 0..STEPS);
        for (name, value) in [
            (FrameHistorySettings::SPAN_MS_NAME, SPAN_MS),
            (FrameHistorySettings::IMAGE_RATE_CEILING_HZ_NAME, CEILING_HZ),
        ] {
            assert_eq!(
                running(&mut rig, name),
                Some(SettingValue::Unsigned(value)),
                "{name} runs once the rings are reloaded"
            );
        }
        // The ring of the steps of the main track holds 120 steps now: of the 300 played, read
        // from the start, the history says those it lost, never a silence.
        let steps = read(
            &status,
            &format!(r#"{{"track":"{}","after":0}}"#, main.to_raw()),
        );
        assert!(
            steps.lost > 0,
            "a ring of 120 steps lost some of 300: {steps:?}"
        );
        for pair in steps.records.windows(2) {
            let [before, after] = pair else { continue };
            assert!(
                after.number > before.number,
                "the numbers go on from one ring to the next"
            );
        }
        // The ring of the images of the stage holds 30 images.
        let shown = read(
            &status,
            r#"{"kind":"image","output":"history_stage","after":0}"#,
        );
        assert!(
            shown.images.len() <= 30 + 30,
            "the old ring and a ring of 30 at most: {}",
            shown.images.len()
        );
        assert!(shown.lost > 0, "a ring of 30 images lost some: {shown:?}");
    });
}

#[test]
fn a_reload_of_the_rings_allocates_nothing_on_the_conductor_thread() {
    within(|| {
        let (mut rig, main, _) = two_tracks_with(
            &[("frame", FrameHistorySettings::DECL)],
            |_| {},
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let images = Arc::new(ImageProbe::default());
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(name_key("history_stage"), TestStage::new(graph, 60, start));
        served(&mut rig, &[main], start, 0..WARM);
        write_spans(super::home_settings::home_settings(&mut rig));
        let counted = allocations_of!(|| served(&mut rig, &[main], start, WARM..WARM + STEPS));
        // The reload happened in the counted window.
        for (name, value) in [
            (FrameHistorySettings::SPAN_MS_NAME, SPAN_MS),
            (FrameHistorySettings::IMAGE_RATE_CEILING_HZ_NAME, CEILING_HZ),
        ] {
            assert_eq!(
                running(&mut rig, name),
                Some(SettingValue::Unsigned(value)),
                "{name} runs once the rings are reloaded"
            );
        }
        assert_eq!(
            counted, 0,
            "a reload of the rings allocates nothing on the thread of the conductor"
        );
    });
}

/// A node that fails while its flag is raised.
struct FailWhile(Arc<AtomicBool>);

impl ExclusiveTask for FailWhile {
    fn run(
        &self,
        _ctx: &TaskContext<'_>,
        _input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        if self.0.load(Ordering::Acquire) {
            return Err(TaskFault {
                code: t3dd_frame::track::codes::UNKNOWN_TRACK,
            });
        }
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The main graph of service of `template`, with a node after the trim, just before node S6,
/// that fails while `fail` is raised: a lot of service of the main track that never reaches
/// node S6.
fn main_service_failing(
    rig: &Rig,
    template: ServiceTemplate,
    fail: &Arc<AtomicBool>,
) -> ServiceGraph {
    let template = template.with_node(
        ServicePlace::AfterTrim,
        "test.failing",
        TEST_MODULE,
        Box::new(FailWhile(Arc::clone(fail))),
    );
    service_graph(rig, template)
}

/// The lots of service of the main track fail before node S6 while the rings are reloaded: the
/// stages keep the rings of images they have, counted done, as the main track does, never
/// asked again for them (`docs/design/frame.md` amendment 69 point 17).
#[test]
fn rings_of_images_a_failed_lot_did_not_reserve_end_the_reload() {
    within(|| {
        let fail = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_served(
            &[("frame", FrameHistorySettings::DECL)],
            (|_: &mut SettingsService| {}, None),
            &[StepSystem::core(&SECOND)],
            |rig, template| main_service_failing(rig, template, &fail),
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let images = Arc::new(ImageProbe::default());
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(name_key("history_stage"), TestStage::new(graph, 60, start));
        served(&mut rig, &[main, other], start, 0..WARM);
        write_spans(super::home_settings::home_settings(&mut rig));
        let reserves = rig.conductor.history_reserves();
        fail.store(true, Ordering::Release);
        // The lots of service of the main track fail again and again: each cycle looked at a
        // bounded number of times, until a reserve opened and the tracks and the stage owe
        // nothing.
        let mut at = start.saturating_add(NanoDuration(WARM * STEP_120));
        let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            rig.ask_service(main);
            rig.ask_service(other);
            at = at.saturating_add(NanoDuration(STEP_120));
            let _ = rig.cycle(at);
            rig.conductor.history_reserves() > reserves && rig.conductor.history_owed() == (0, 0)
        });
        assert!(
            settled,
            "the stages kept their rings, counted done: {:?}",
            rig.conductor.history_owed()
        );
        assert!(
            rig.conductor.status().stage_failed[1] > 0,
            "the lots of service of the main track failed"
        );
    });
}

/// Fixed (test): the cycles the main track's failing service is looked at over, a step of time
/// apart: two seconds of play, past the longest wait by default.
const FAILING_CYCLES: u64 = 240;
/// Fixed (test): the lots of service that may fail over `FAILING_CYCLES` under the waits by
/// default: one per doubling from a step to a second, then one a second, with room.
const FAILURES_MOST: u64 = 16;

/// Fixed (format): the words of the journal that say the wait after a lot of service failed.
const FAIL_WAIT_SAID: &str = "its next lot of service waits";

/// A lot of service that fails every time is tried again after a wait that doubles, never at
/// each cycle and never given up; served again, the count starts over (`docs/design/frame.md`
/// amendment 69 point 18).
#[test]
fn a_lot_of_service_that_fails_waits_longer_each_time() {
    within(|| {
        let fail = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_served(
            &[("frame", FrameHistorySettings::DECL)],
            (|_: &mut SettingsService| {}, None),
            &[StepSystem::core(&SECOND)],
            |rig, template| main_service_failing(rig, template, &fail),
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let (board, reader) = StatusBoard::new();
        let status =
            t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
                .unwrap_or_else(|said| panic!("{said}"));
        rig.conductor.set_status_board(Some(Box::new(board)));
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..WARM);
        let failures = |rig: &Rig| rig.conductor.status().stage_failed[1];
        let before = failures(&rig);
        fail.store(true, Ordering::Release);
        let describe = |status: &Registry| -> t3dd_frame::commands::TrackEntry {
            t3dd_command::test_support::result_at_once(
                status,
                t3dd_frame::commands::FrameTrackDescribeCommand::NAME,
                &format!(r#"{{"track":"{}"}}"#, main.to_raw()),
            )
        };
        let mut at = WARM;
        let said = || journal_lines_after(0, t3dd_frame::CHANNEL, FAIL_WAIT_SAID);
        let said_before = said();
        // The failures, their waits and the lines of the journal that say them: nothing
        // allocated on the conductor's thread.
        let counted = allocations_of!(|| {
            for _ in 0..FAILING_CYCLES {
                rig.ask_service(main);
                rig.settle(start.saturating_add(NanoDuration(at * STEP_120)));
                at += 1;
            }
        });
        assert_eq!(counted, 0, "the conductor allocated for the failures");
        assert!(said() > said_before, "the waits are said in the journal");
        let failed = failures(&rig) - before;
        assert!(
            (2..=FAILURES_MOST).contains(&failed),
            "tried again, never at each cycle: {failed} failures over {FAILING_CYCLES} cycles"
        );
        assert_eq!(u64::from(describe(&status).service_failures), failed);
        // The fault gone: served again at its next try, the count started over.
        fail.store(false, Ordering::Release);
        for _ in 0..FAILING_CYCLES {
            rig.ask_service(main);
            rig.settle(start.saturating_add(NanoDuration(at * STEP_120)));
            at += 1;
        }
        assert_eq!(failures(&rig) - before, failed, "no failure more");
        assert_eq!(
            describe(&status).service_failures,
            0,
            "the count started over"
        );
    });
}

/// Fixed (test): the first wait and the longest after a lot of service that failed the tests
/// write, in milliseconds, both the same: a wait that never grows, far from either default.
const FAIL_WAIT_MS: u64 = 100;

/// `frame.service.fail_retry_ms` and `frame.service.fail_retry_max_ms`, written for the tracks in
/// the file of the project, are taken from the copies of the world of the main track: both at
/// `FAIL_WAIT_MS`, its lot of service that fails every time is tried again every
/// `FAIL_WAIT_MS`, never sooner (the first not taken: the step of the track, doubling) nor later
/// (the longest not taken: a second, the waits doubling up to it).
#[test]
fn the_wait_after_a_failed_lot_follows_its_settings() {
    within(|| {
        let fail = Arc::new(AtomicBool::new(false));
        let (mut rig, main, other) = two_tracks_served(
            &[
                ("frame", FrameHistorySettings::DECL),
                ("frame", FrameServiceSettings::DECL),
            ],
            (
                |service: &mut SettingsService| {
                    let value = SettingValue::Unsigned(FAIL_WAIT_MS);
                    let entry = t3dd_settings::test_support::project_swap(
                        service.registry().decl_index(),
                        &[
                            (FrameServiceSettings::FAIL_RETRY_MS_NAME, value.clone()),
                            (FrameServiceSettings::FAIL_RETRY_MAX_MS_NAME, value),
                        ],
                        1,
                    );
                    assert!(service.push(entry).is_ok());
                },
                None,
            ),
            &[StepSystem::core(&SECOND)],
            |rig, template| main_service_failing(rig, template, &fail),
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..WARM);
        let failures = |rig: &Rig| rig.conductor.status().stage_failed[1];
        let before = failures(&rig);
        fail.store(true, Ordering::Release);
        for at in WARM..WARM + FAILING_CYCLES {
            rig.ask_service(main);
            rig.settle(start.saturating_add(NanoDuration(at * STEP_120)));
        }
        // A failure, then one at the first cycle past each wait: every `apart` cycles.
        let apart = (FAIL_WAIT_MS * t3dd_base::NS_PER_MS).div_ceil(STEP_120);
        assert_eq!(
            failures(&rig) - before,
            FAILING_CYCLES.div_ceil(apart),
            "one failure every {apart} cycles"
        );
    });
}

/// Fixed (test): the most a read takes, written in play, below the default of a read.
const READ_MOST: u64 = 100;

/// A main track that plays no step still says the limits of the reads: a version its copies
/// take in a lot without a step is read for them (`docs/design/frame.md` amendment 69 point 19).
#[test]
fn the_limits_of_a_read_follow_a_main_track_that_plays_no_step() {
    within(|| {
        let (mut rig, main, other) = two_tracks_with(
            &[("frame", FrameHistorySettings::DECL)],
            |_| {},
            None,
            &[StepSystem::core(&SECOND)],
            |rig| service_graph(rig, ServiceTemplate::track()),
        );
        let (board, reader) = StatusBoard::new();
        let status =
            t3dd_command::test_support::test_registry(&[&FRAME_SET], vec![Box::new(reader)])
                .unwrap_or_else(|said| panic!("{said}"));
        rig.conductor.set_status_board(Some(Box::new(board)));
        let start = rig.conductor.time();
        served(&mut rig, &[main, other], start, 0..WARM);
        super::service::pause(&mut rig, main);
        let service = super::home_settings::home_settings(&mut rig);
        for (at, name) in [
            FrameHistorySettings::READ_LIMIT_NAME,
            FrameHistorySettings::READ_LIMIT_MAX_NAME,
        ]
        .into_iter()
        .enumerate()
        {
            let entry = project_write(
                service.registry().decl_index(),
                name,
                SettingValue::Unsigned(READ_MOST),
                u64::try_from(at).unwrap_or(u64::MAX) + 1,
            );
            assert!(service.push(entry).is_ok());
        }
        served(&mut rig, &[main, other], start, WARM..WARM + STEPS);
        let refused = t3dd_command::test_support::result_now::<HistoryPage>(
            &status,
            FrameHistoryReadCommand::NAME,
            &format!(r#"{{"limit":{}}}"#, READ_MOST + 1),
        );
        assert!(
            refused
                .as_ref()
                .is_err_and(|said| said.contains("limit must be from 1")),
            "the most a read takes followed the copies of the paused main track: {refused:?}"
        );
    });
}
