//! The rings of the history reserved anew at their reload (`docs/design/frame.md` amendment 67
//! point 8): a new `frame.history.span_ms` or `frame.history.image_rate_ceiling_hz` waits for
//! the reload `frame_history`; node S2 of the main track tells the conductor the values that
//! wait, node S6 of each lot of service reserves the rings of its track anew, and that of the
//! main track the rings of the images of the stages; once every ring is of the new reserve, the
//! conductor says the rings reloaded and the values run. The numbers of the history go on from
//! one ring to the next. No ring is reserved nor given back on the thread of the conductor: a
//! reload in a steady state allocates nothing there.

use std::sync::Arc;

use t3dd_base::test_support::{allocations_of, name_key};
use t3dd_command::Registry;
use t3dd_frame::commands::{FRAME_SET, FrameHistoryReadCommand, HistoryPage, StatusBoard};
use t3dd_frame::settings::FrameHistorySettings;
use t3dd_frame::step::StepSystem;
use t3dd_settings::{Address, SettingValue};

use super::commands::project_write;
use super::service::{served, two_tracks_with};
use super::trial::{SECOND, service_graph};
use crate::l2_common::{ImageProbe, Rig, TestStage, image_graph, within};
use t3dd_frame::service::ServiceTemplate;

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
    let service = rig
        .conductor
        .main_service_load()
        .and_then(|load| load.settings.as_deref())?;
    let registry = service.registry();
    let key = match registry.decl_index().lookup(name) {
        t3dd_settings::Lookup::Found { key, .. } => key,
        _ => return None,
    };
    registry.running(key, Address::Common).cloned()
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
