//! The history of the steps of a track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` and
//! `010-reglages.md` `002-architecture-conducteur-et-lots.md` A14.128, A17.157): one record per step played,
//! read through `frame.history.read` after a number, the numbers going on from one read to the
//! next, a pause cutting a step said so.

use core::num::NonZeroU32;

use t3dd_base::test_support::name_key;
use t3dd_frame::cadence::CadenceCase;
use t3dd_frame::commands::{FramePauseCommand, HistoryPage};
use t3dd_frame::conductor::ImageShown;
use t3dd_tasks::ExclusiveOutcome;

use super::bench::Bench;
use crate::l2_common::{TestStage, WORK_SHARE, graph_of, image, within};

/// Fixed (test): the steps of time played before the history is read.
const STEPS: u32 = 12;

/// The page `args` reads, or the test fails.
fn page(bench: &Bench, args: &str) -> HistoryPage {
    bench
        .history(args)
        .unwrap_or_else(|said| panic!("frame.history.read {args}: {said}"))
}

#[test]
fn each_step_played_is_read_once_in_order() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.history.steps", false);
        bench.steps_of_time(STEPS);
        let args = format!(r#"{{"track":"{}"}}"#, track.to_raw());
        let first = page(&bench, &args);
        assert_eq!(first.track, Some(u32::from(track.to_raw())));
        assert_eq!(first.lost, 0, "nothing lost: {first:?}");
        let steps: Vec<_> = first
            .records
            .iter()
            .filter(|record| !record.service)
            .collect();
        assert_eq!(
            u64::try_from(steps.len()).unwrap_or(u64::MAX),
            bench.steps(track),
            "one record per step played"
        );
        for pair in steps.windows(2) {
            let [before, after] = pair else { continue };
            assert_eq!(after.tick, before.tick + 1, "the steps follow each other");
            assert!(after.number > before.number, "numbers go up");
            if after.lot == before.lot {
                assert_eq!(after.rank, before.rank + 1, "ranks follow in a lot");
            } else {
                assert_eq!(after.rank, 0, "a lot starts at rank zero");
            }
        }
        for record in &steps {
            assert!(record.lot >= 1, "lots count from one");
            assert!(record.duration_ns > 0, "a step lasts");
            // Under the clock of the bench, in real time: each step is due at an instant.
            assert!(record.due_ns.is_some(), "a step is due: {record:?}");
            if let (Some(start), Some(end)) = (record.start_ns, record.end_ns) {
                assert!(end >= start, "a step ends after it begins");
            }
        }
        assert_eq!(
            first.last,
            first.records.last().map_or(0, |record| record.number),
            "the last number read is said"
        );
        // Read again from there: only what came after.
        bench.steps_of_time(2);
        let next = page(
            &bench,
            &format!(r#"{{"track":"{}","after":{}}}"#, track.to_raw(), first.last),
        );
        assert!(!next.records.is_empty(), "the steps played since are read");
        assert!(next.records.iter().all(|record| record.number > first.last));
        // A limit stops the read.
        let one = page(
            &bench,
            &format!(r#"{{"track":"{}","limit":1}}"#, track.to_raw()),
        );
        assert_eq!(one.records.len(), 1);
        assert_eq!(
            one.records.first().map(|record| record.number),
            Some(one.last)
        );
    });
}

#[test]
fn a_read_beyond_its_limit_or_of_another_kind_is_refused() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.history.refused", false);
        bench.steps_of_time(2);
        let raw = track.to_raw();
        for (args, code) in [
            (
                format!(r#"{{"track":"{raw}","limit":16001}}"#),
                "invalid_arguments",
            ),
            (
                format!(r#"{{"track":"{raw}","limit":0}}"#),
                "invalid_arguments",
            ),
            (
                format!(r#"{{"track":"{raw}","kind":"frames"}}"#),
                "invalid_arguments",
            ),
            (r#"{"output":"main"}"#.to_owned(), "invalid_arguments"),
            (
                format!(r#"{{"track":"{raw}","kind":"image"}}"#),
                "invalid_arguments",
            ),
            (
                r#"{"kind":"image","output":"l6b_no_stage"}"#.to_owned(),
                "unknown_output",
            ),
        ] {
            let said = bench
                .history(&args)
                .err()
                .unwrap_or_else(|| panic!("{args} is refused"));
            assert!(said.contains(code), "{args}: {said}");
        }
    });
}

#[test]
fn a_step_a_pause_cuts_is_said_cut() {
    within(|| {
        let mut bench = Bench::new();
        let track = bench.track("l6b.history.cut", false);
        bench.steps_of_time(3);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let _ = bench.final_answer(pause);
        let read = page(
            &bench,
            &format!(r#"{{"track":"{}","limit":16000}}"#, track.to_raw()),
        );
        let cut: Vec<_> = read.records.iter().filter(|record| record.cut).collect();
        assert_eq!(
            cut.len(),
            1,
            "the step the pause cut is said once: {read:?}"
        );
        let played = read
            .records
            .iter()
            .filter(|record| !record.cut && !record.service);
        assert!(
            played.clone().all(|record| record.tick < cut[0].tick),
            "the step cut is never played"
        );
        assert!(
            cut[0].commands >= 1,
            "the pause was applied at its boundary"
        );
    });
}

/// Each image of a stage that came back is read once, in order, with the steps it took and
/// what its head node said of its instant; a stage is named by its name or its number, the one
/// that sets the phase by default.
#[test]
fn each_image_is_read_once_with_what_its_node_said() {
    within(|| {
        let mut bench = Bench::new();
        bench.track("l6b.history.shown", false);
        let shown = ImageShown {
            delay_ns: 4_000_000,
            fraction: 0.5,
            case: CadenceCase::StepsPerImage(NonZeroU32::MIN.saturating_add(1)),
            case_changes: 1,
        };
        let graph = graph_of(
            &bench.rig.scheduler,
            "l6b.history.image",
            move |_, input| {
                let image = image(input);
                let _ = image.apply_settings();
                image.note_shown(shown);
                Ok(ExclusiveOutcome::Finish)
            },
        );
        let start = bench.rig.conductor.time();
        let output = bench.rig.add_stage(
            name_key("l6b_history_stage"),
            TestStage::new(graph, 60, start),
        );
        bench.steps_of_time(STEPS);
        let by_default = page(&bench, r#"{"kind":"image"}"#);
        assert_eq!(by_default.output, Some(u32::from(output.to_raw())));
        assert!(by_default.records.is_empty() && by_default.track.is_none());
        assert!(!by_default.images.is_empty(), "{by_default:?}");
        assert_eq!(by_default.lost, 0);
        for pair in by_default.images.windows(2) {
            let [before, after] = pair else { continue };
            assert_eq!(after.number, before.number + 1, "{by_default:?}");
            assert_eq!(after.image, before.image + 1, "{by_default:?}");
            assert!(after.at_ns > before.at_ns, "{by_default:?}");
        }
        // The work of the processor on each image, as its stage says it once told of that image, and
        // the rest of its time, which it waited. Fault to see failing: the work of the image before.
        for image in &by_default.images {
            let work = image.cpu_ns / WORK_SHARE;
            assert_eq!(image.cpu_work_ns, Some(work), "{image:?}");
            assert_eq!(image.cpu_wait_ns, Some(image.cpu_ns - work), "{image:?}");
        }
        let took = by_default
            .images
            .iter()
            .find(|entry| !entry.starved)
            .unwrap_or_else(|| panic!("an image took steps: {by_default:?}"));
        assert!(took.slots > 0 && took.first_tick.is_some() && took.last_tick >= took.first_tick);
        assert_eq!(took.delay_ns, Some(4_000_000));
        assert_eq!(took.fraction, Some(0.5));
        assert_eq!(took.case, "steps_per_image");
        // By its name, then by its number, read on after the last read: nothing again.
        let by_name = page(
            &bench,
            &format!(
                r#"{{"kind":"image","output":"l6b_history_stage","after":{}}}"#,
                by_default.last
            ),
        );
        assert!(by_name.images.is_empty() && by_name.last == by_default.last);
        let by_number = page(
            &bench,
            &format!(
                r#"{{"kind":"image","output":"{}","limit":1}}"#,
                output.to_raw()
            ),
        );
        assert_eq!(by_number.images.len(), 1);
    });
}
