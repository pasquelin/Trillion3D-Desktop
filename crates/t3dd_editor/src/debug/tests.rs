//! The debugging of the engine: what its lines read, what it says limits the image, its panel and
//! its pill drawn.

use std::time::{Duration, Instant};

use serde_json::json;
use t3dd_controls::canvas::{Canvas, rgb};
use t3dd_controls::widgets::{MeasureState, Rect};

use super::reader::{Ended, Pace, Reader, Said};
use super::rows::{self, ROWS, Row, Section};
use super::view::{DebugHit, Dropped, Pill, paint};
use super::{Cause, Chart, Debug, Focus, Measures, NO_VALUE, Shown};
use crate::command::{DebugState, Writ};
use crate::labels::{Label, Language};
use crate::panels::Folds;
use crate::session::{Host, Session};
use crate::ui::{Hit, Inputs, Paint, Ui};

const MILLI: u64 = 1_000_000;

/// Takes one answer as a whole reading.
fn take(debug: &mut Debug, command: &str, result: &serde_json::Value) {
    debug.take(command, result);
    debug.judge();
}

/// The answers of the engine for an image of `cpu` and `gpu` milliseconds every `period`, on a
/// screen of 60 images a second.
fn read(debug: &mut Debug, (period, cpu, gpu): (u64, u64, u64)) {
    let fps = 1000.0 / period as f64;
    take(
        debug,
        rows::MEASURES,
        &json!({"visible": true, "windows": [{"window": "1v1",
            "fps": fps, "screen_hz": 60.0, "at_screen_rate": fps >= 60.0,
            "mean_ns": period * MILLI, "worst_ns": (period + 21) * MILLI,
            "cpu_ns": (cpu + 3) * MILLI,
            "cpu_work_ns": cpu * MILLI, "cpu_wait_ns": 3 * MILLI, "gpu_ns": gpu * MILLI,
            "ram_bytes": 734_003_200_u64, "gpu_bytes": 1_503_238_553_u64,
            "width_px": 2560, "height_px": 1440,
        }]}),
    );
    let images: Vec<_> = (1..=90_u64)
        .map(|image| {
            let hitch = if image == 40 { 21 } else { image % 3 };
            json!({"number": image, "image": image, "delay_ns": 12 * MILLI,
                "period_ns": (period + hitch) * MILLI,
                "cpu_work_ns": cpu * MILLI + image * 9_000,
                "gpu_ns": gpu * MILLI + hitch * MILLI / 2})
        })
        .collect();
    take(debug, rows::HISTORY, &json!({"images": images, "last": 90}));
    let steps: Vec<_> = (30..=90_u64)
        .map(|image| {
            let shares = [
                ("render_raster_instances", 5),
                ("render_shade_plain", 3),
                ("render_cull_instances", 1),
                ("render_cull_meshlets", 1),
                ("render_helpers_draw", 1),
                ("present_final", 1),
            ];
            let mut at = 0;
            let mut ranges = vec![json!({"label": "image", "depth": 0, "begin_ns": 0,
                "end_ns": gpu * MILLI})];
            for (label, share) in shares {
                let long = gpu * MILLI * share / 12 + (image % 4) * 60_000;
                ranges.push(json!({"label": label, "depth": 1, "begin_ns": at,
                    "end_ns": at + long}));
                at += long;
            }
            json!({"image": image, "gpu_ns": gpu * MILLI, "ranges": ranges})
        })
        .collect();
    take(debug, rows::TIMING, &json!({"images": steps}));
    take(
        debug,
        rows::PRESENT,
        &json!({"outputs": [{"window": "1v1", "lost": [{"reason": "late", "count": 2}], "in_flight": 2,
            "mode": "fifo"}]}),
    );
    take(
        debug,
        rows::CARD_MEMORY,
        &json!({"budget_bytes": 11_453_246_122_u64, "used_bytes": 1_503_238_553_u64,
            "textures": 214, "buffers": 96, "pressure": "none"}),
    );
    take(
        debug,
        rows::RENDER,
        &json!({"instances": 1284, "mesh_pending": 0}),
    );
    take(
        debug,
        rows::MESHES,
        &json!({"meshes": [{"triangles": 12, "users": 1200}, {"triangles": 960, "users": 84}]}),
    );
    take(
        debug,
        rows::GRAPH,
        &json!({"outputs": [{"counts": {"last_fault_code": ""}}]}),
    );
    take(
        debug,
        rows::TASKS,
        &json!({"live_workers": 9, "frame_asleep": 4, "service_asleep": 2}),
    );
    take(
        debug,
        rows::ADAPTERS,
        &json!({"adapters": [{"name": "card", "api": "metal"}]}),
    );
}

fn debug() -> Debug {
    let mut debug = Debug::new(120, 120);
    debug.speak(Language::French);
    debug
}

/// A value never read, or absent of an answer, reads « -- » and has no number and no state; one the
/// engine does not publish stays so whatever is answered. Fault to see failing: a zero shown for
/// what was not measured.
#[test]
fn a_value_absent_is_never_a_zero() {
    let mut debug = debug();
    for spec in &ROWS {
        assert_eq!(debug.text(spec.row), NO_VALUE, "{}", spec.key);
        assert_eq!(debug.state(spec.row), None, "{}", spec.key);
    }
    for command in [
        rows::MEASURES,
        rows::RENDER,
        rows::TASKS,
        rows::ADAPTERS,
        rows::MESHES,
    ] {
        take(&mut debug, command, &json!({"windows": [{}]}));
    }
    assert!(ROWS.iter().all(|spec| !debug.known(spec.row)));
    read(&mut debug, (16, 4, 9));
    for spec in &ROWS {
        // The error, when there is none; the cost of the panel, written by its window.
        let quiet = [Row::Fault, Row::OwnCost].contains(&spec.row);
        assert_eq!(
            debug.known(spec.row),
            spec.published && !quiet,
            "{}",
            spec.key
        );
    }
    assert_eq!(debug.text(Row::Triangles), "95\u{202f}040");
    assert_eq!(debug.text(Row::Rate), "62\u{a0}FPS");
    // The view stops: its last measures stay, never turned into nothing.
    take(
        &mut debug,
        rows::MEASURES,
        &json!({"windows": [{"fps": null}]}),
    );
    assert_eq!(debug.text(Row::Rate), "62\u{a0}FPS");
    assert_eq!(debug.cause, Cause::Unknown, "nothing measured says why");
}

/// Each line is found by its rank, named once, and hangs on a section that shows it.
#[test]
fn the_table_of_the_lines_holds_together() {
    for (rank, spec) in ROWS.iter().enumerate() {
        assert_eq!(spec.row.rank(), rank, "{}", spec.key);
        assert!(!ROWS[..rank].iter().any(|other| other.key == spec.key));
    }
    for section in Section::ALL {
        assert!(ROWS.iter().any(|spec| spec.section == section));
    }
}

/// What limits the image is said for each cause, and never guessed when a measure is missing.
/// Fault to see failing: the card named while the time of the processor is unknown.
#[test]
fn what_limits_the_image_is_said_or_not_known() {
    let slow = Measures {
        moving: true,
        at_screen_rate: false,
        processor: Some(5.0),
        card: Some(22.0),
        budget: Some(16.7),
        memory_short: false,
    };
    let of = |read| Cause::of(read, 1.0);
    assert_eq!(of(slow), Cause::Card);
    let processor = Measures {
        processor: Some(30.0),
        ..slow
    };
    assert_eq!(of(processor), Cause::Both);
    let alone = Measures {
        card: Some(4.0),
        ..processor
    };
    assert_eq!(of(alone), Cause::Processor);
    let silent = Measures {
        card: None,
        ..processor
    };
    assert_eq!(of(silent), Cause::Processor, "late by its own work");
    assert_eq!(
        of(Measures {
            card: Some(9.0),
            ..slow
        }),
        Cause::Display
    );
    assert_eq!(
        of(Measures {
            at_screen_rate: true,
            ..slow
        }),
        Cause::Nothing
    );
    assert_eq!(
        of(Measures {
            memory_short: true,
            ..slow
        }),
        Cause::Memory
    );
    for card in [slow.card, None] {
        let still = Measures {
            moving: false,
            card,
            ..slow
        };
        assert_eq!(of(still), Cause::Still, "{card:?}");
    }
    for missing in [
        Measures {
            processor: None,
            ..slow
        },
        Measures { card: None, ..slow },
        Measures {
            budget: None,
            ..slow
        },
        Measures::default(),
    ] {
        assert_eq!(of(missing), Cause::Unknown);
    }
    let mut debug = debug();
    assert!(debug.sentence().starts_with("Pas encore assez de mesures"));
    read(&mut debug, (24, 5, 22));
    assert_eq!(debug.cause, Cause::Card);
    let said = debug.sentence();
    assert!(
        said.contains("22,00") && said.contains("Dessin des formes"),
        "{said}"
    );
    assert_eq!(debug.state(Row::Card), Some(MeasureState::Bad));
    assert!(debug.in_trouble(Row::Card) && !debug.in_trouble(Row::Processor));
}

/// A card that gives no time: its view at rest is said at rest, the sentence and the lines of the card
/// say that it gives none, and no movement is asked, which would bring none. Before its first image, a
/// movement is what it waits for. Fault seen failing: « move the view » said for ever over a view at
/// rest.
#[test]
fn a_card_that_gives_no_time_is_said_and_a_view_at_rest_too() {
    let silent = Label::DebugCardSilent.text(Language::French);
    let mut debug = debug();
    let timing = json!({"gives_no_time": true, "images": []});
    take(&mut debug, rows::TIMING, &timing);
    assert!(debug.sentence().ends_with("Bougez la vue."), "no image yet");
    let window = json!({"visible": true, "windows": [{
        "fps": 40, "screen_hz": 60.0, "at_screen_rate": false, "mean_ns": 24 * MILLI,
        "worst_ns": 33 * MILLI, "cpu_work_ns": 5 * MILLI, "gpu_ns": null}]});
    let image = json!({"images": [{"image": 91, "period_ns": 24 * MILLI}], "last": 91});
    debug.begin(false);
    debug.take(rows::MEASURES, &window);
    debug.take(rows::HISTORY, &image);
    debug.end();
    assert_eq!((debug.cause, debug.sentence()), (Cause::Unknown, silent));
    debug.begin(true);
    debug.take(rows::MEASURES, &window);
    debug.take(rows::TIMING, &timing);
    debug.end();
    assert_eq!(debug.cause, Cause::Still);
    let said = debug.sentence();
    assert!(
        said.starts_with("La vue est immobile") && said.ends_with(silent),
        "{said}"
    );
    assert!(!said.contains("Bougez"), "{said}");
    for row in [Row::Card, Row::SlowestStep] {
        assert_eq!(debug.text(row), NO_VALUE);
        assert_eq!(debug.why(row as u8), Some(silent));
    }
    assert!(!debug.awaits_card(), "its time never comes");
    // Its clock not read yet, or its times asked by nobody: nothing is said of the card.
    let unread = json!({"calibration_carried": false, "gives_no_time": false, "images": []});
    take(&mut debug, rows::TIMING, &unread);
    assert_eq!(debug.cause, Cause::Still);
    assert!(!debug.sentence().contains(silent));
}

/// The work of the processor and its wait are two lines, and only its work is weighed: an image worked
/// 5 ms and taken back 20 ms later accuses it of nothing. An engine that tells them not apart says
/// neither. Fault to see failing: the whole 25 ms read as the work of the processor, accused of a slow
/// image.
#[test]
fn the_wait_of_the_processor_accuses_it_of_nothing() {
    let mut debug = debug();
    let window = |apart: bool, work: u64, wait: u64| {
        let of = |time: u64| apart.then_some(time * MILLI);
        json!({"visible": true, "windows": [{
            "fps": 40, "screen_hz": 60.0, "at_screen_rate": false, "mean_ns": 25 * MILLI,
            "worst_ns": 33 * MILLI, "cpu_ns": (work + wait) * MILLI, "cpu_work_ns": of(work),
            "cpu_wait_ns": of(wait), "gpu_ns": 9 * MILLI}]})
    };
    take(&mut debug, rows::MEASURES, &window(false, 5, 20));
    for row in [Row::Processor, Row::ProcessorWait] {
        assert_eq!(debug.text(row), NO_VALUE);
    }
    assert_eq!(debug.cause, Cause::Unknown);
    take(&mut debug, rows::MEASURES, &window(true, 5, 20));
    assert_eq!(debug.text(Row::Processor), "5,00\u{a0}ms");
    assert_eq!(debug.text(Row::ProcessorWait), "20,00\u{a0}ms");
    assert_eq!(debug.cause, Cause::Display);
    assert!(!debug.in_trouble(Row::Processor) && !debug.in_trouble(Row::ProcessorWait));
    take(&mut debug, rows::MEASURES, &window(true, 25, 0));
    assert_eq!(debug.cause, Cause::Processor);
    let said = debug.sentence();
    assert!(said.contains("25,00\u{a0}ms de travail"), "{said}");
    // Only what the engine said with it: nothing waited is a zero it gave.
    assert_eq!(debug.text(Row::ProcessorWait), "0,00\u{a0}ms");
}

/// With several windows open, the panel reads that of the editor alone, whatever its place in the
/// lists, and says which: its rate, its display, its images, the steps and the time of the card, its
/// fault. A window away leaves nothing of another in its place. Fault to see failing: the first window
/// of each list read, and the times of the card of all of them in one chart.
#[test]
fn only_the_window_of_the_editor_is_read() {
    let [ours, other] =
        [1, 2].map(|at| t3dd_platform::WindowId::from_raw(t3dd_base::test_support::handle_at(at)));
    let mut bench = Bench::new();
    let debug = &mut bench.session.debug;
    let window = |id: t3dd_platform::WindowId, fps: u64| {
        json!({"window": id.to_string(), "fps": fps,
        "screen_hz": 60.0, "mean_ns": 24 * MILLI, "cpu_work_ns": MILLI, "gpu_ns": MILLI})
    };
    let both = json!({"visible": true, "windows": [window(other, 60), window(ours, 41)]});
    // Not known yet by the engine: the first, its name for a program alone.
    take(debug, rows::MEASURES, &both);
    assert_eq!(debug.number(Row::Rate), Some(60.0));
    assert_eq!(debug.text(Row::View), "Fenêtre pas encore reconnue");
    assert_eq!(debug.view_read(), other.to_string());
    let image = |output: u64, number: u64, millis: u64| {
        json!({"output": output, "generation": 1, "image": number, "gpu_ns": millis * MILLI,
            "ranges": [{"label": "render_shade_plain", "depth": 0, "begin_ns": 0,
                "end_ns": millis * MILLI}]})
    };
    // No stage known: the images of several windows are of nobody.
    let mixed = json!({"images": [image(4, 900, 30), image(3, 7, 5), image(4, 901, 31)]});
    take(debug, rows::TIMING, &mixed);
    assert_eq!(debug.chart(Chart::Steps).len(), 0);

    debug.watch(Some(ours));
    assert!(!debug.known(Row::Rate), "nothing of the other is kept");
    // Its stage not said yet: what is read may be of the other.
    let alone = json!({"images": [image(4, 902, 30)]});
    take(debug, rows::TIMING, &alone);
    let theirs =
        json!({"output": 4, "last": 902, "images": [{"image": 902, "period_ns": 16 * MILLI}]});
    take(debug, rows::HISTORY, &theirs);
    assert_eq!(debug.chart(Chart::Steps).len(), 0);
    assert_eq!(debug.chart(Chart::Images).len(), 0);
    let output = |id: t3dd_platform::WindowId, stage: u64, mode: &str| {
        json!({"window": id.to_string(), "stage": stage,
        "generation": 1, "graph_output": format!("graph {stage}"), "mode": mode, "in_flight": stage})
    };
    debug.begin(false);
    debug.take(rows::MEASURES, &both);
    let present = json!({"outputs": [output(other, 4, "mailbox"), output(ours, 3, "fifo")]});
    debug.take(rows::PRESENT, &present);
    let history = |stage: u64, number: u64| {
        json!({"output": stage, "last": number,
        "images": [{"image": number, "period_ns": 24 * MILLI}]})
    };
    debug.take(rows::HISTORY, &history(4, 901));
    assert_eq!(debug.chart(Chart::Images).len(), 0, "of the other");
    debug.take(rows::HISTORY, &history(3, 7));
    debug.take(rows::TIMING, &mixed);
    let fault = |stage: u64, code: &str| json!({"id": format!("graph {stage}"), "counts": {"last_fault_code": code}});
    let graph = json!({"outputs": [fault(4, "theirs"), fault(3, "ours")]});
    debug.take(rows::GRAPH, &graph);
    debug.end();
    assert_eq!(debug.number(Row::Rate), Some(41.0));
    assert_eq!(debug.text(Row::View), "Fenêtre de l’éditeur");
    assert_eq!(debug.text(Row::Mode), "fifo");
    assert_eq!(debug.number(Row::InFlight), Some(3.0));
    assert_eq!(debug.text(Row::Fault), "ours");
    assert_eq!(debug.chart(Chart::Images).len(), 1);
    assert_eq!(debug.step_numbers, [7]);
    assert!(debug.text(Row::SlowestStep).ends_with("5,00\u{a0}ms"));
    // What is asked next is asked of its stage.
    let args = |command| rows::args_of(command, debug.history_at(), debug.output());
    assert_eq!(
        args(rows::HISTORY),
        r#"{"kind":"image","after":6,"output":"3"}"#
    );
    assert_eq!(args(rows::TIMING), r#"{"images":1,"output":3}"#);
    // A program reads which, and the panel says it in the language of the window.
    debug.speak(Language::English);
    assert_eq!(debug.text(Row::View), "Window of the editor");
    assert_eq!(bench.state().window, ours.to_string());
    // Its window away: nothing of the other stands for it.
    let debug = &mut bench.session.debug;
    let alone = json!({"visible": true, "windows": [window(other, 60)]});
    take(debug, rows::MEASURES, &alone);
    take(
        debug,
        rows::PRESENT,
        &json!({"outputs": [output(other, 4, "mailbox")]}),
    );
    for row in [
        Row::View,
        Row::Rate,
        Row::Processor,
        Row::Mode,
        Row::InFlight,
    ] {
        assert_eq!(debug.text(row), NO_VALUE, "{row:?}");
    }
    assert_eq!(bench.state().window, "");
}

/// While the engine does not know the window of the editor, the display said is that of the window whose
/// measures are read, whatever its place among the outputs. Fault to see failing: the first of each
/// list, the rate of a window beside the display of another.
#[test]
fn the_measures_and_the_display_are_of_one_window() {
    let mut debug = debug();
    let measured = json!({"visible": true, "windows": [{"window": "2v1", "fps": 60}]});
    take(&mut debug, rows::MEASURES, &measured);
    let outputs = json!({"outputs": [{"window": "1v1", "mode": "fifo"},
        {"window": "2v1", "mode": "mailbox"}]});
    take(&mut debug, rows::PRESENT, &outputs);
    assert_eq!(debug.view_read(), "2v1");
    assert_eq!(debug.text(Row::Mode), "mailbox");
    let images = json!({"images": [{"image": 1, "period_ns": 16 * MILLI}], "last": 1});
    take(&mut debug, rows::HISTORY, &images);
    assert_eq!(debug.chart(Chart::Images).len(), 1);
    // Another listed before it: the window read stays, as long as it is there.
    let moved = json!({"visible": true, "windows": [{"window": "1v1", "fps": 30},
        {"window": "2v1", "fps": 60}]});
    debug.take_left();
    take(&mut debug, rows::MEASURES, &moved);
    assert_eq!(debug.view_read(), "2v1");
    assert_eq!(debug.chart(Chart::Images).len(), 1);
    assert!(!debug.take_left());
    // It is no more: a reading of the other is asked, its old losses are not of now, and no image of the
    // first stays or comes back by an answer asked before.
    let measured = json!({"visible": true, "windows": [{"window": "1v1", "fps": 60}]});
    take(&mut debug, rows::MEASURES, &measured);
    assert!(debug.take_left());
    let late = json!({"output": 4, "images": [{"image": 2, "period_ns": 16 * MILLI}], "last": 2});
    take(&mut debug, rows::HISTORY, &late);
    assert_eq!(debug.chart(Chart::Images).len(), 0);
    let outputs = json!({"outputs": [{"window": "1v1", "lost": [{"count": 40}]}]});
    take(&mut debug, rows::PRESENT, &outputs);
    assert_eq!(debug.view_read(), "1v1");
    assert_eq!(debug.text(Row::Lost), "40");
    assert!(!debug.in_trouble(Row::Lost));
}

/// Times of different ages accuse nobody: a card that says nothing any more, an image that follows
/// none, an engine that refuses to answer. Fault to see failing: the time of the card kept from a
/// reading before weighed against the processor of now.
#[test]
fn measures_of_different_ages_accuse_nobody() {
    let mut debug = debug();
    read(&mut debug, (24, 5, 22));
    assert_eq!(debug.cause, Cause::Card);
    let window = |gpu: Option<u64>| {
        json!({"visible": true, "windows": [{
            "fps": 40, "screen_hz": 60.0, "at_screen_rate": false, "mean_ns": 24 * MILLI,
            "worst_ns": 33 * MILLI, "cpu_work_ns": 5 * MILLI, "gpu_ns": gpu}]})
    };
    take(&mut debug, rows::MEASURES, &window(None));
    assert_eq!(debug.text(Row::Card), "22,00\u{a0}ms", "its last is kept");
    assert_eq!(debug.cause, Cause::Unknown);
    // One image after a rest, as the engine says it: the window is of the movement before.
    let image = |period: u64, after_rest: bool| {
        json!({"images": [{"image": 91, "period_ns": period * MILLI, "after_rest": after_rest}],
            "last": 91})
    };
    debug.begin(false);
    take(&mut debug, rows::MEASURES, &window(Some(22 * MILLI)));
    take(&mut debug, rows::HISTORY, &image(8, true));
    assert_eq!(debug.cause, Cause::Still);
    // As long, it follows the one before: the view moves, and it is slow.
    debug.begin(false);
    take(&mut debug, rows::HISTORY, &image(3_000, false));
    assert_ne!(debug.cause, Cause::Still);
    debug.begin(false);
    take(&mut debug, rows::MEASURES, &window(Some(22 * MILLI)));
    take(&mut debug, rows::HISTORY, &image(24, false));
    assert_eq!(debug.cause, Cause::Card);
    // The view stops: what limited it is still said, and its section still shown.
    debug.begin(true);
    take(&mut debug, rows::MEASURES, &window(Some(22 * MILLI)));
    assert_eq!(
        (debug.cause, debug.section()),
        (Cause::Still, Section::Steps)
    );
    let said = debug.sentence();
    assert!(
        said.contains("immobile") && said.contains("22,00"),
        "{said}"
    );
    debug.refused(rows::MEASURES);
    debug.judge();
    assert_eq!(debug.cause, Cause::Unknown);
    assert_eq!(debug.text(Row::Rate), NO_VALUE);
}

/// The image captured is that of the window measured, among those that showed one.
#[test]
fn the_window_measured_is_the_one_captured() {
    let mut debug = debug();
    let surface = |handle: &str, width: u32, output: &str| {
        json!({"handle": handle, "target": "window", "width": width, "height": 1440,
            "output": output})
    };
    let none = json!({"surfaces": [surface("surface:0v1", 2560, "")]});
    assert_eq!(debug.capture_args(&none), None);
    read(&mut debug, (24, 5, 22));
    let two = json!({"surfaces": [surface("surface:1v1", 300, "texture:1v1"),
        surface("surface:2v1", 2560, "texture:2v1")]});
    let args = debug.capture_args(&two).unwrap_or_default();
    assert!(
        args.contains("surface:2v1") && args.contains("project:capture-90.png"),
        "{args}"
    );
}

/// Images lost before the opening of the panel are not to watch, those lost since are; none lost at all
/// is well. Fault to see failing: « 2 » images lost beside a green check.
#[test]
fn only_images_lost_since_the_last_reading_are_to_watch() {
    let mut debug = debug();
    let lost = |count: u64| json!({"outputs": [{"lost": [{"count": count}]}]});
    take(&mut debug, rows::PRESENT, &lost(0));
    assert_eq!(debug.state(Row::Lost), Some(MeasureState::Good));
    debug.lost_before = None;
    take(&mut debug, rows::PRESENT, &lost(40));
    assert_eq!(debug.state(Row::Lost), None);
    take(&mut debug, rows::PRESENT, &lost(41));
    assert!(debug.in_trouble(Row::Lost));
    take(&mut debug, rows::PRESENT, &lost(41));
    assert_eq!(debug.state(Row::Lost), None);
}

/// The scale of each chart is said in words, in round values and in its unit, a short time with its
/// decimals. Fault to see failing: a curve read only by pointing it.
#[test]
fn the_scale_of_each_chart_is_said() {
    let mut debug = debug();
    let scale = |debug: &mut Debug, chart: Chart| {
        let spec = t3dd_controls::widgets::ChartSpec {
            lay: t3dd_controls::widgets::ChartLay::Lines,
            inks: &[],
            limit: debug.limit(chart).map(|limit| (limit, rgb(0, 0, 0))),
            least_worst: debug.is_rate(chart),
            ways: crate::test_kit::look(1.0).chart_ways,
            graduations: [None; t3dd_controls::widgets::GRADUATIONS],
            marked: None,
            ground: rgb(0, 0, 0),
        };
        debug.graduate(chart, &spec);
        let words = debug.scale().iter().filter(|words| !words.is_empty());
        words.cloned().collect::<Vec<String>>()
    };
    assert!(scale(&mut debug, Chart::Images).is_empty(), "nothing read");
    read(&mut debug, (24, 5, 22));
    assert_eq!(
        scale(&mut debug, Chart::Images),
        ["20\u{a0}FPS", "40\u{a0}FPS", "60\u{a0}FPS"]
    );
    let sizes = scale(&mut debug, Chart::Memory);
    assert!(sizes.len() >= 2 && sizes[0].ends_with('o'), "{sizes:?}");
    debug.show_images_in(super::settings::ImageUnit::Milliseconds);
    assert_eq!(
        scale(&mut debug, Chart::Images),
        ["20\u{a0}ms", "40\u{a0}ms"]
    );
    let mut short = self::debug();
    let image = json!({"images": [{"image": 1, "period_ns": MILLI}], "last": 1});
    take(&mut short, rows::HISTORY, &image);
    short.show_images_in(super::settings::ImageUnit::Milliseconds);
    assert_eq!(
        scale(&mut short, Chart::Images),
        ["0,50\u{a0}ms", "1,00\u{a0}ms"]
    );
}

/// A step keeps its ink while others come, those past the inks go together, and an image read
/// twice counts once. Fault to see failing: the inks given again by order of time.
#[test]
fn a_step_keeps_its_ink() {
    let mut debug = debug();
    let image = |number: u64, times: &[(&str, u64)]| {
        let ranges: Vec<_> = times
            .iter()
            .map(|(name, long)| json!({"label": name, "depth": 0, "begin_ns": 0, "end_ns": long * MILLI}))
            .collect();
        json!({"images": [{"image": number, "ranges": ranges}]})
    };
    take(&mut debug, rows::TIMING, &image(1, &[("a", 5), ("b", 2)]));
    take(&mut debug, rows::TIMING, &image(1, &[("a", 5), ("b", 2)]));
    assert_eq!(debug.chart(Chart::Steps).len(), 1);
    let more = [("c", 9), ("b", 3), ("d", 4), ("e", 1), ("f", 1)];
    take(&mut debug, rows::TIMING, &image(2, &more));
    let keys: Vec<&str> = debug.step_list.iter().map(|step| &*step.key).collect();
    assert_eq!(keys, ["a", "b", "c", "d", ""]);
    let others = debug.step(4).map(|step| step.passes.as_str());
    assert_eq!(others, Some("e, f"));
    assert_eq!(
        debug.step_times,
        [None, Some(3.0), Some(9.0), Some(4.0), Some(2.0)]
    );
}

/// The sample pointed says its image, its time and its steps, « -- » for what was not read of it.
#[test]
fn a_peak_pointed_says_its_image_and_its_steps() {
    let mut debug = debug();
    read(&mut debug, (24, 5, 22));
    // The image 40, a hitch, whose steps were read; the image 10, whose steps were not.
    debug.point(Some((Chart::Images, 39)));
    let [image, steps] = debug.captions(Chart::Images).clone();
    assert!(
        image.starts_with("Image 40 · 22\u{a0}FPS · 45,00\u{a0}ms"),
        "{image}"
    );
    assert!(steps.contains("Lumière et matières"), "{steps}");
    debug.point(Some((Chart::Images, 9)));
    let [_, steps] = debug.captions(Chart::Images);
    assert!(steps.ends_with(NO_VALUE), "{steps}");
}

/// The image pointed stays the one read while others come, until it leaves the chart. Fault to see
/// failing: its words gone at the next reading, or those of another image in their place.
#[test]
fn the_image_pointed_stays_while_others_come() {
    let mut debug = debug();
    read(&mut debug, (24, 5, 22));
    let more = |debug: &mut Debug, count: u64| {
        let images: Vec<_> = (0..count)
            .map(|at| json!({"image": 100 + at, "period_ns": 24 * MILLI}))
            .collect();
        take(debug, rows::HISTORY, &json!({"images": images, "last": 99}));
    };
    debug.point(Some((Chart::Images, 39)));
    more(&mut debug, 60);
    assert_eq!(
        debug.pointed,
        Some((Chart::Images, 9)),
        "30 images left the chart"
    );
    assert!(debug.captions(Chart::Images)[0].starts_with("Image 40 "));
    more(&mut debug, 10);
    assert_eq!(debug.pointed, None);
}

/// Everything the panel is painted with, at 2 pixels a point.
struct Bench {
    canvas: Canvas,
    text: t3dd_controls::text::Text,
    ui: Ui,
    inputs: Inputs,
    host: Host,
    session: Session,
}

impl Bench {
    fn new() -> Self {
        let mut inputs = Inputs::new();
        inputs.look = crate::test_kit::look(2.0);
        let (host, mut session) = crate::test_kit::opened(0);
        session.debug.speak(Language::French);
        let mut canvas = Canvas::with_capacity(0);
        canvas.resize_filled(680, 2300, rgb(0x19, 0x1a, 0x1c));
        Self {
            canvas,
            text: crate::test_kit::text(2.0),
            ui: Ui::new(),
            inputs,
            host,
            session,
        }
    }

    fn paint(&mut self, folds: &Folds) {
        self.ui.begin_under();
        let mut to = Paint {
            canvas: &mut self.canvas,
            text: &self.text,
            scale: 2.0,
            language: Language::French,
            ui: &mut self.ui,
            inputs: &mut self.inputs,
        };
        paint(
            &mut to,
            Rect::new(0, 0, 680, 2300),
            &mut self.session,
            folds,
        );
    }

    /// Plays `editor.debug.set` with `json`: its refusal, if it is refused.
    fn show(&mut self, json: &str) -> Option<String> {
        let refused = self.host.call_json("editor.debug.set", json).or_else(|| {
            self.host.boundary(&mut self.session);
            self.host.answer()
        });
        refused.and_then(|envelope| envelope.error.as_ref().map(ToString::to_string))
    }

    fn state(&mut self) -> DebugState {
        let answered = self.host.call_json("editor.debug.get", "{}").or_else(|| {
            self.host.boundary(&mut self.session);
            self.host.answer()
        });
        match answered.and_then(|envelope| envelope.result_as::<DebugState>().cloned()) {
            Some(state) => state,
            None => panic!("editor.debug.get answers its state"),
        }
    }

    fn line(&self, row: Row) -> Option<Rect> {
        let known = self.session.debug.known(row);
        let row = row as u8;
        self.ui.rect_of(Hit::Debug(DebugHit::Line { row, known }))
    }
}

/// A command opens the panel on a section or a line and the state says it; a name unknown is
/// refused and changes nothing. Fault to see failing: a line asked in a section left folded.
#[test]
fn a_command_opens_the_panel_on_a_line_and_its_state_is_read() {
    let mut bench = Bench::new();
    read(&mut bench.session.debug, (24, 5, 22));
    assert_eq!(bench.state().size, Shown::Closed.key());
    assert_eq!(bench.show(r#"{"line": "triangles"}"#), None);
    let state = bench.state();
    assert_eq!(
        (state.size.as_str(), state.line.as_str()),
        ("open", "triangles")
    );
    assert_eq!(
        (state.limited_by.as_str(), state.lines.len()),
        ("gpu", ROWS.len())
    );
    assert_eq!(state.steps[0].passes, "render_raster_instances");
    let triangles = &state.lines[Row::Triangles.rank()];
    assert_eq!(triangles.value, Some(95_040.0));
    assert_eq!(state.lines[Row::Lights.rank()].text, NO_VALUE);
    let folds = bench.session.editor.kept().folds;
    bench.paint(&folds);
    assert!(bench.line(Row::Triangles).is_some(), "its section is open");
    assert!(bench.line(Row::Rate).is_none(), "the others are folded");
    assert!(bench.show(r#"{"section": "nowhere"}"#).is_some());
    assert_eq!(
        bench.session.debug.focus,
        Some(Focus::Line(Row::Triangles as u8))
    );
    assert_eq!(bench.show(r#"{"size": "closed"}"#), None);
    assert_eq!(bench.state().size, "closed");
}

/// A search by the plain name or the technical one, and the lines to watch alone, keep the lines
/// they name, their section folded or not.
#[test]
fn the_search_and_the_lines_to_watch_keep_their_lines() {
    let mut bench = Bench::new();
    read(&mut bench.session.debug, (24, 5, 22));
    let Some(place) = crate::ui::search_of(crate::session::PanelId::Debug) else {
        panic!("the panel has a search");
    };
    let name = Label::DebugStepShapes.text(Language::French).to_lowercase();
    for words in ["raster_instances", &name] {
        let filter = &mut bench.session.editor.kept_mut(Writ::for_tests()).filters;
        words.clone_into(&mut filter[usize::from(place)]);
        bench.paint(&Folds::OPENING);
        let step = bench.ui.rect_of(Hit::Debug(DebugHit::Step(0)));
        assert!(
            step.is_some(),
            "a step by its pass or its plain name: {words}"
        );
        assert!(bench.ui.rect_of(Hit::Debug(DebugHit::Step(1))).is_none());
    }
    for words in ["triangles", "thread", "fils"] {
        let filter = &mut bench.session.editor.kept_mut(Writ::for_tests()).filters;
        words.clone_into(&mut filter[usize::from(place)]);
        bench.paint(&Folds::OPENING);
        let kept = if words == "triangles" {
            Row::Triangles
        } else {
            Row::Workers
        };
        assert!(bench.line(kept).is_some(), "{words}");
        assert!(bench.line(Row::Rate).is_none(), "{words}");
    }
    bench.session.editor.kept_mut(Writ::for_tests()).filters[usize::from(place)].clear();
    bench.session.debug.only_problems = true;
    bench.paint(&Folds::OPENING);
    assert!(bench.line(Row::Card).is_some());
    assert!(bench.line(Row::Processor).is_none());
}

/// The panel painted again allocates nothing: it is painted while it measures. Fault to see
/// failing: a line written in words of its own at each painting.
#[test]
fn the_panel_painted_again_allocates_nothing() {
    let mut bench = Bench::new();
    read(&mut bench.session.debug, (24, 5, 22));
    bench.session.debug.point(Some((Chart::Images, 39)));
    bench.paint(&Folds::OPENING);
    let counted = allocation_counter::measure(|| bench.paint(&Folds::OPENING));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

/// The panel and the pill drawn: the images a person looks at, written beside the build when
/// `T3DD_DEBUG_IMAGES` names a folder. The pill lies in the view, off a bar.
#[test]
fn the_panel_and_the_pill_are_drawn() -> Result<(), String> {
    let mut bench = Bench::new();
    let folder = std::env::var_os("T3DD_DEBUG_IMAGES").map(std::path::PathBuf::from);
    let write = |canvas: &Canvas, name: &str| match &folder {
        Some(folder) => t3dd_controls::snapshot::write(canvas, &folder.join(name)),
        None => Ok(()),
    };
    let open = {
        let mut folds = Folds::OPENING;
        for section in 0..u32::try_from(Section::ALL.len()).unwrap_or_default() {
            folds.set(crate::session::PanelId::Debug.rank(), section, true);
        }
        folds
    };
    bench.paint(&open);
    write(&bench.canvas, "panneau-sans-mesure.bmp")?;
    read(&mut bench.session.debug, (24, 5, 22));
    bench.session.debug.point(Some((Chart::Images, 39)));
    bench.paint(&open);
    write(&bench.canvas, "panneau-carte-limite.bmp")?;
    let chart = bench.ui.rect_of(Hit::Debug(DebugHit::Chart(Chart::Images)));
    assert!(chart.is_some_and(|rect| rect.w > 0));
    let view = Rect::new(0, 0, 1200, 400);
    let bar = Rect::new(700, 0, 500, 60);
    for (name, times) in [
        ("pastille-bonne.bmp", (16, 4, 9)),
        ("pastille-mauvaise.bmp", (40, 5, 38)),
    ] {
        read(&mut bench.session.debug, times);
        let settings = super::settings::DebugSettings::default();
        let mut canvas = Canvas::with_capacity(0);
        canvas.resize_filled(1200, 400, rgb(0x33, 0x36, 0x3b));
        let mut pill = Pill::default();
        let look = &bench.inputs.look;
        let setup = (&bench.text, look);
        pill.lay((&bench.session.debug, &settings), setup, (view, 16), &[bar]);
        pill.draw(&mut canvas, (&bench.session.debug, &settings), setup, None);
        let Some(parts) = pill.parts else {
            panic!("the pill is laid");
        };
        assert!(parts.card.within(&view) && !parts.card.overlaps(&bar));
        write(&canvas, name)?;
    }
    rest_of(&mut bench.session.debug);
    bench.paint(&open);
    write(&bench.canvas, "panneau-au-repos.bmp")?;
    bench.session.debug.stop();
    bench.paint(&open);
    write(&bench.canvas, "panneau-moteur-arrete.bmp")?;
    Ok(())
}

/// Nothing lost and nothing drawn read « 0 ». Fault to see failing: the sum of no number, which is
/// minus zero, written « -0 ».
#[test]
fn nothing_counted_reads_zero_without_a_sign() {
    let mut debug = debug();
    take(
        &mut debug,
        rows::PRESENT,
        &json!({"outputs": [{"lost": []}]}),
    );
    take(&mut debug, rows::MESHES, &json!({"meshes": []}));
    assert_eq!(debug.text(Row::Lost), "0");
    assert_eq!(debug.text(Row::Triangles), "0");
}

/// Beside the link of the editor, a host in its defaults gives a source to its session, to the
/// module of the window, to the view in space, to the debugging and to the reader of the schema,
/// held together. Fault to see failing: `command.local.sources_max` at 4, where the debugging took
/// the place of the view, which then showed nothing.
#[test]
fn every_reader_of_the_editor_has_its_source() {
    let mut turn = crate::test_kit::host_turn();
    // Never the host the tests share: its project gives the setting.
    let folder = turn.alone();
    let (link, _served) = match folder.start(&[]) {
        Ok(joined) => joined,
        Err(why) => panic!("the host starts: {why}"),
    };
    let held: Result<Vec<_>, String> = (0..5).map(|_| link.source_beside()).collect();
    assert_eq!(held.as_ref().map(Vec::len), Ok(5));
    drop(held);
    link.stop();
}

/// A click on a line plays its command on the engine, whose answer comes back to be written in the
/// log under the name of the command, a refusal said as one. Fault to see failing: the answer taken
/// for one of a reading and never said.
#[test]
fn a_line_clicked_gives_the_answer_of_its_command() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let mut debug = debug();
    for (command, refused) in [(rows::TASKS, false), ("editor.no_such.get", true)] {
        let mut told: Vec<Said> = reader.ask(command, "{}").into_iter().collect();
        assert!(crate::test_kit::until(|| {
            reader.answers(&mut debug, |said| told.push(said));
            !told.is_empty()
        }));
        assert_eq!((told[0].command, told[0].refused), (command, refused));
        assert!(!told[0].answer.is_empty());
    }
    assert!(
        !debug.known(Row::Workers),
        "said to the person, not read by the panel"
    );
    // Read by the panel, the same command fills its line.
    reader.read(&mut debug, Instant::now(), pace(Duration::ZERO));
    assert!(crate::test_kit::until(|| {
        reader.answers(&mut debug, |_| {});
        reader.settled()
    }));
    assert!(debug.known(Row::Workers));
}

/// The panel opened while the measures of the engine are hidden has them all the same, and hides
/// them again as it goes. Fault to see failing: a panel that reads « -- » for ever.
#[test]
fn a_panel_opened_without_the_pill_is_measured() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let mut debug = debug();
    let hidden = json!({"visible": false, "windows": []});
    take(&mut debug, rows::MEASURES, &hidden);
    assert!(debug.unmeasured);
    let now = Instant::now();
    reader.due = None;
    reader.measure(now, Duration::ZERO);
    assert_eq!(reader.due, Some(now), "read again");
    reader.due = None;
    reader.measure(now, Duration::ZERO);
    assert_eq!(reader.due, None, "asked once");
    take(
        &mut debug,
        rows::MEASURES,
        &json!({"visible": true, "windows": []}),
    );
    assert!(!debug.unmeasured);
    reader.measured();
    reader.measure(now, Duration::ZERO);
    assert_eq!(
        reader.due,
        Some(now),
        "hidden again while it is open: asked again"
    );
    reader.rest();
}

/// How a test reads the engine, `period` apart.
fn pace(period: Duration) -> Pace {
    Pace {
        period,
        figures: Duration::ZERO,
        steps: 8,
        card: 8,
        waits: false,
    }
}

/// A reader asleep over a view at rest reads again as the window it follows changes, and that alone. Fault
/// to see failing: the panel emptied for the new window, « move the view » said until something moves.
#[test]
fn another_window_is_read_over_a_view_at_rest() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let mut debug = debug();
    let at = (Instant::now(), Duration::from_millis(50));
    let window = t3dd_platform::WindowId::from_raw(t3dd_base::test_support::handle_at(1));
    for followed in [Some(window), None] {
        reader.due = None;
        reader.follow(&mut debug, followed, at);
        assert_eq!(reader.due, Some(at.0 + at.1), "{followed:?}");
        reader.due = None;
        reader.follow(&mut debug, followed, at);
        assert_eq!(reader.due, None, "the same: nothing to read");
    }
}

/// The last reading waits for the figures of the engine. Fault to see failing: the end of a movement
/// never read.
#[test]
fn the_last_reading_waits_for_the_figures() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let (now, period) = (Instant::now(), Duration::from_millis(50));
    let figures = period * 10;
    let paced = Pace {
        figures,
        ..pace(period)
    };
    reader.read(&mut debug(), now, paced);
    assert_eq!(reader.due, Some(now + figures));
    reader.image(now, period);
    assert_eq!(reader.due, Some(now + period), "an image is read as soon");
}

/// The history cut at a page is read on, its pages weighed together (one that follows no other after
/// one that does is of the movement), and an image the timing cut is
/// left out. Fault to see failing: a chart that stays on images seconds old, a step missing drawn as
/// a step that took no time.
#[test]
fn a_page_cut_is_read_on_and_an_image_cut_is_left_out() {
    let mut debug = debug();
    debug.page = Some(2);
    let page = |from: u64, count: u64, after_rest: bool| {
        let images: Vec<_> = (from..from + count)
            .map(|at| json!({"image": at, "period_ns": 10 * MILLI, "after_rest": after_rest}))
            .collect();
        json!({"images": images, "last": from + count})
    };
    debug.begin(false);
    take(&mut debug, rows::HISTORY, &page(1, 2, false));
    assert!(debug.behind, "a whole page: more may wait");
    take(&mut debug, rows::HISTORY, &page(3, 1, true));
    assert!(!debug.behind);
    assert_eq!(debug.followed, Some(true), "both pages weighed");
    let image = |number: u64, complete: bool| {
        json!({"image": number, "complete": complete, "ranges": [
            {"label": "render_shade_plain", "depth": 0, "begin_ns": 0, "end_ns": MILLI}]})
    };
    take(
        &mut debug,
        rows::TIMING,
        &json!({"images": [image(1, false), image(2, true)]}),
    );
    assert_eq!(debug.chart(Chart::Steps).len(), 1);
}

/// The pill asked is measured whatever hid the measures, until two readings find them shown; past
/// them, a command that hides them is let be. Fault to see failing: a pill asked that never shows.
#[test]
fn a_pill_asked_is_measured_and_a_command_hides_it_after() {
    let mut debug = debug();
    let shown = |debug: &mut Debug, visible: bool| {
        debug.take(rows::MEASURES, &json!({"visible": visible, "windows": []}));
        debug.end();
    };
    debug.want();
    shown(&mut debug, true);
    shown(&mut debug, false);
    assert!(debug.to_measure(false), "hidden by the close of the panel");
    shown(&mut debug, true);
    shown(&mut debug, false);
    assert!(!debug.to_measure(false), "hidden by a command");
    assert!(debug.to_measure(true), "the panel open");
}

/// The pill dropped stays there until its settings hold the place, or another is written. Fault to
/// see failing: a pill that jumps back to where it was taken.
#[test]
fn a_pill_dropped_waits_for_its_settings() {
    let dropped = Dropped {
        from: (1.0, 0.0),
        to: (0.0, 0.5),
    };
    assert!(dropped.awaits((1.0, 0.0)));
    assert!(dropped.awaits((0.0, 0.0)), "one share came");
    assert!(!dropped.awaits((0.0, 0.5)), "held");
    assert!(!dropped.awaits((0.3, 0.0)), "written elsewhere");
}

/// A view at rest is read once more, then never, whatever woke the window for itself: the calls of a
/// reading played, its figures shown, the readout of the header, an image refused and composed again.
/// One of the view asks a reading. Fault to see failing: the panel that keeps its own images going,
/// eight a second for ever.
#[test]
fn a_still_view_is_read_no_more() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let mut debug = debug();
    let period = Duration::from_millis(1);
    let mut now = Instant::now();
    let mut reads = 0;
    let mut movement = crate::movement::Movement::default();
    while reader.due.is_some() {
        now += period * 2;
        reader.read(&mut debug, now, pace(period));
        assert!(crate::test_kit::until(|| {
            reader.answers(&mut debug, |_| {});
            reader.settled()
        }));
        assert!(reader.ended().is_some(), "its cost, once");
        assert!(reader.ended().is_none(), "never again");
        // The images of a window at rest, as the window asks a reading for them.
        for _ in 0..4 {
            movement.want(true, now);
            if movement.compose(false) {
                reader.image(now, period);
            }
            movement.hand(now);
        }
        reads += 1;
        assert!(reads <= 2, "it reads on by itself");
    }
    if movement.compose(true) {
        reader.image(now, period);
    }
    assert!(reader.due.is_some(), "the view moved");
}

/// The time of a last image timed late by the card, in the answer of `gpu.timing.get`: the image
/// `number`, drawn in `gpu` milliseconds, its one step half of it.
fn timed(number: u64, gpu: u64) -> serde_json::Value {
    json!({"image": number, "gpu_ns": gpu * MILLI, "ranges": [
        {"label": "render_shade_plain", "depth": 0, "begin_ns": 0, "end_ns": gpu * MILLI / 2}]})
}

/// A view stops at the image 92, the times of the card read up to the image 90.
fn stopped_at_92(debug: &mut Debug, (period, cpu, gpu): (u64, u64, u64)) {
    read(debug, (period, cpu, gpu));
    debug.begin(true);
    let last = [91, 92].map(|image| json!({"image": image, "period_ns": period * MILLI}));
    debug.take(rows::HISTORY, &json!({"images": last, "last": 92}));
    debug.end();
}

/// At rest, the line of the card and that of the slowest step are of the last image, never of the images
/// the editor draws to show them. Fault to see failing: both left on the image 90, the last the card had
/// timed when the view stopped.
#[test]
fn the_card_is_read_until_the_last_image() {
    let mut debug = debug();
    stopped_at_92(&mut debug, (24, 5, 22));
    assert!(debug.awaits_card());
    let late = json!({"images": [timed(91, 18), timed(92, 20), timed(93, 60)]});
    debug.begin(true);
    debug.take(rows::TIMING, &late);
    debug.end();
    assert_eq!(debug.text(Row::Card), "20,00\u{a0}ms");
    assert!(debug.text(Row::SlowestStep).ends_with("10,00\u{a0}ms"));
    assert!(!debug.awaits_card(), "read");
    // An image the editor drew for itself, told by the history: of the interface, never of the view.
    let own = json!({"images": [{"image": 93, "period_ns": 24 * MILLI, "after_rest": true, "aside": true}],
            "last": 93});
    for still in [false, true] {
        debug.begin(still);
        debug.take(rows::HISTORY, &own);
        debug.take(
            rows::TIMING,
            &json!({"images": [timed(92, 20), timed(93, 1)]}),
        );
        debug.end();
        assert_eq!(debug.text(Row::Card), "20,00\u{a0}ms", "still: {still}");
        assert!(!debug.awaits_card());
    }
    // The view drawn once after a rest, by a command: the card is that of its image.
    debug.begin(true);
    let once = json!({"images": [{"image": 94, "period_ns": 900 * MILLI, "after_rest": true}],
        "last": 94});
    debug.take(rows::HISTORY, &once);
    debug.end();
    assert!(debug.awaits_card(), "a view drawn again");
    debug.begin(true);
    debug.take(rows::TIMING, &json!({"images": [timed(94, 30)]}));
    debug.end();
    assert_eq!(debug.text(Row::Card), "30,00\u{a0}ms");
    // In a movement, the card is the mean of its images.
    debug.begin(false);
    read(&mut debug, (24, 5, 22));
    assert_eq!(debug.text(Row::Card), "22,00\u{a0}ms");
    // A card that gives no time is waited for no more.
    debug = self::debug();
    stopped_at_92(&mut debug, (24, 5, 22));
    assert!(debug.awaits_card());
    debug.refused(rows::TIMING);
    assert!(!debug.awaits_card());
}

/// The times of a last image that never come are asked a bounded number of times, alone, then never;
/// they end as soon as they come, and an image of the view starts it all again. Fault to see failing: a
/// view at rest that wakes for ever.
#[test]
fn a_card_that_says_nothing_leaves_the_view_at_rest() {
    let (_turn, _host, _session, link) = crate::test_kit::opened_on_host(0);
    let Ok(source) = link.source_beside() else {
        panic!("the host gives a source");
    };
    let mut reader = Reader::new(source);
    let mut debug = debug();
    let period = Duration::from_millis(1);
    let mut now = Instant::now();
    let mut settle = |reader: &mut Reader, debug: &mut Debug, comes: Option<usize>| {
        let mut alone = 0;
        while reader.due.is_some() {
            now += period * 2;
            reader.read(debug, now, pace(period));
            assert!(crate::test_kit::until(|| {
                reader.answers(debug, |_| {});
                reader.settled()
            }));
            alone += usize::from(reader.ended() == Some(Ended::Card));
            // This host draws nothing and refuses its history at each whole reading: its images and
            // what its card says are given here.
            if debug.last_moved.is_none() {
                debug.take(
                    rows::HISTORY,
                    &json!({"images": [{"image": 92, "period_ns": 24 * MILLI}], "last": 92}),
                );
            }
            let came = comes.is_some_and(|comes| alone >= comes);
            let images = if came {
                vec![timed(92, 20)]
            } else {
                Vec::new()
            };
            debug.take(rows::TIMING, &json!({"images": images}));
            debug.end();
            reader.follow_card(debug, now, period);
            assert!(alone <= 8, "it reads on by itself");
        }
        alone
    };
    assert_eq!(settle(&mut reader, &mut debug, None), 8);
    reader.image(Instant::now(), period);
    assert_eq!(settle(&mut reader, &mut debug, Some(2)), 2);
    assert_eq!(debug.text(Row::Card), "20,00\u{a0}ms");
}

/// At rest, the sentence says what the lines say, numbers and cause. Fault to see failing: the sentence
/// of the movement kept, « 22,00 ms » above a line that reads « 9,00 ms ».
#[test]
fn the_sentence_of_a_view_at_rest_is_that_of_its_lines() {
    let late = |debug: &mut Debug, gpu: u64| {
        debug.begin(true);
        debug.take(rows::TIMING, &json!({"images": [timed(92, gpu)]}));
        debug.end();
    };
    let mut debug = debug();
    stopped_at_92(&mut debug, (24, 5, 22));
    late(&mut debug, 20);
    let step = debug.text(Row::SlowestStep).to_owned();
    let said = debug.sentence();
    assert!(
        said.contains("20,00\u{a0}ms") && said.contains(&step),
        "{said}"
    );
    assert_eq!(debug.section(), Section::Steps);
    // The last image ended in time: the card is accused no more, the time of an image stands for the rate.
    debug = self::debug();
    stopped_at_92(&mut debug, (24, 5, 22));
    late(&mut debug, 9);
    let said = debug.sentence();
    assert!(
        said.contains("24,00\u{a0}ms") && !said.contains("22,00"),
        "{said}"
    );
    assert_eq!(debug.section(), Section::Image);
    // At the rate of the screen, that rate is said, never « at rest »; a last image late is said.
    debug = self::debug();
    stopped_at_92(&mut debug, (16, 5, 9));
    let said = debug.sentence();
    assert!(
        said.contains("elle suit le rythme de l’écran, 60\u{a0}Hz"),
        "{said}"
    );
    // The panel closed, then opened again: the engine measures nothing yet, the cause stays.
    debug.begin(true);
    debug.take(rows::MEASURES, &json!({"visible": false, "windows": []}));
    debug.end();
    assert_eq!(debug.last_cause(), Some(Cause::Nothing));
    late(&mut debug, 30);
    let said = debug.sentence();
    assert!(
        said.contains("30,00\u{a0}ms") && !said.contains("elle suit le rythme"),
        "{said}"
    );
    // Another language: the same cause.
    debug.speak(Language::English);
    let said = debug.sentence();
    assert!(
        said.contains("The graphics card") && said.contains("30,00\u{a0}ms"),
        "{said}"
    );
}

/// A window hidden is said paused, by its line, its sentence and a command, whatever the last images
/// were; seen again, it is at rest. Fault to see failing: « 42 FPS », and nothing that limits the image,
/// before a window that draws nothing.
#[test]
fn a_window_hidden_is_said_paused() {
    let mut bench = Bench::new();
    let debug = &mut bench.session.debug;
    read(debug, (24, 5, 22));
    debug.hide(true);
    let version = debug.version;
    debug.hide(true);
    assert_eq!(debug.version, version, "said once");
    // An answer still on its way changes nothing of it.
    debug.end();
    assert_eq!(debug.text(Row::Rate), "en pause, fenêtre cachée");
    for row in super::TIMES {
        assert_eq!(debug.state(row), None, "{row:?}");
        assert!(
            debug
                .why(row as u8)
                .is_some_and(|why| why.contains("cachée"))
        );
    }
    let state = bench.state();
    assert_eq!(state.limited_by, "hidden");
    assert_eq!(state.last_limited_by, "gpu");
    assert!(state.sentence.starts_with("En pause, fenêtre cachée"));
    assert_eq!(state.lines[Row::Rate.rank()].value, None);
    let debug = &mut bench.session.debug;
    debug.hide(false);
    assert_eq!(
        (debug.cause, debug.text(Row::Rate)),
        (Cause::Still, "au repos")
    );
    // An engine stopped stays said so.
    debug.stop();
    debug.hide(true);
    assert_eq!(debug.cause, Cause::Stopped);
}

/// The images of a window at rest, each after a rest, as the engine says it.
fn rest_of(debug: &mut Debug) {
    let images: Vec<_> = [8_u64, 208, 8, 276]
        .iter()
        .zip(91..)
        .map(|(period, image)| json!({"image": image, "period_ns": period * MILLI, "after_rest": true, "aside": true}))
        .collect();
    debug.begin(false);
    take(debug, rows::HISTORY, &json!({"images": images, "last": 94}));
}

/// A view at rest says so and nothing of it is red, though its last movement was slow; its images make
/// no point of the chart. Moving again, slow, it is red again. Fault to see failing: « 5 FPS » in red
/// on a view nobody moves.
#[test]
fn a_view_at_rest_says_so_and_a_slow_movement_stays_bad() {
    let mut debug = debug();
    read(&mut debug, (40, 5, 38));
    assert_eq!(debug.state(Row::Rate), Some(MeasureState::Bad));
    rest_of(&mut debug);
    assert_eq!(debug.text(Row::Rate), "au repos");
    assert_eq!(debug.number(Row::Rate), None);
    for row in super::TIMES {
        assert_eq!(debug.state(row), None, "{row:?}");
        let why = debug.why(row as u8).unwrap_or_default();
        assert!(why.contains("immobile"), "{row:?}: {why}");
    }
    assert_eq!(debug.cause, Cause::Still);
    // Its bubble still says what the line is, by its name.
    let Some((name, explains)) = debug.explained(Row::WorstTime as u8) else {
        panic!("a view at rest says why");
    };
    assert_eq!(name, Label::DebugWorstTime.text(Language::French));
    assert!(explains.ends_with(Label::DebugWorstTimeHelp.text(Language::French)));
    // A reading asked by a command brings no image: at rest all the same.
    debug.begin(false);
    take(
        &mut debug,
        rows::HISTORY,
        &json!({"images": [], "last": 94}),
    );
    assert_eq!(
        (debug.text(Row::Rate), debug.cause),
        ("au repos", Cause::Still)
    );
    let chart = debug.chart(Chart::Images);
    assert_eq!(chart.value(chart.len() - 1, 0), None, "a gap, no point");
    read(&mut debug, (40, 5, 38));
    assert_eq!(debug.state(Row::Rate), Some(MeasureState::Bad));
    assert_eq!(debug.text(Row::Rate), "25\u{a0}FPS");
    assert_eq!(
        debug.why(Row::ImageTime as u8),
        Some("Trop lent : 40,00\u{a0}ms, l’écran en donne 16,67\u{a0}ms.")
    );
}

/// The reading that ends a movement brings its last images: the view is at rest all the same, as no
/// reading comes after it. Fault to see failing: « waits for the screen, 7 FPS » in red for ever over a
/// still view.
#[test]
fn the_last_reading_of_a_movement_says_the_rest() {
    let mut debug = debug();
    read(&mut debug, (40, 5, 38));
    debug.begin(true);
    let last = json!({"images": [{"image": "92", "period_ns": 40 * MILLI, "after_rest": false}],
        "last": "92"});
    debug.take(rows::HISTORY, &last);
    debug.end();
    assert_eq!(debug.text(Row::Rate), "au repos");
    assert_eq!(debug.state(Row::Rate), None);
}

/// The chart shows the images a second and the rate of the screen, or the time of each on the setting;
/// pointed, an image says both, and a program reads both. Fault to see failing: a chart in
/// milliseconds under the title « images a second ».
#[test]
fn the_chart_of_the_images_reads_in_images_a_second() {
    let mut bench = Bench::new();
    let debug = &mut bench.session.debug;
    read(debug, (24, 5, 22));
    // The image 40, a hitch of 45 ms.
    assert!(debug.is_rate(Chart::Images));
    let value = |debug: &Debug| debug.chart(Chart::Images).value(39, 0).unwrap_or(0.0);
    assert!((value(debug) - 1000.0 / 45.0).abs() < 1e-3);
    assert_eq!(debug.limit(Chart::Images), Some(60.0));
    let said = debug.captions(Chart::Images)[0].clone();
    assert_eq!(said, "Ligne : rythme de l’écran 60\u{a0}Hz");
    debug.show_images_in(super::settings::ImageUnit::Milliseconds);
    assert!((value(debug) - 45.0).abs() < 1e-3);
    assert!(
        debug
            .limit(Chart::Images)
            .is_some_and(|ms| (ms - 16.67).abs() < 0.01)
    );
    let state = bench.state();
    assert_eq!(state.images.len(), 8, "`editor.debug.step_images`");
    let last = &state.images[7];
    assert_eq!(last.image, 90);
    assert_eq!(last.milliseconds, Some(24.0));
    assert!(
        last.images_per_second
            .is_some_and(|rate| (rate - 1000.0 / 24.0).abs() < 1e-3)
    );
}

/// The engine stopped under the editor: nothing it said holds any more, the panel and each line say
/// why; it answers again, the panel reads it from the start. Fault to see failing: « not enough
/// measures, move the view » before an engine that is gone.
#[test]
fn an_engine_stopped_is_said_and_read_again_when_it_answers() {
    let mut debug = debug();
    read(&mut debug, (24, 5, 22));
    let version = debug.version;
    debug.stop();
    let said = Label::EngineStopped.text(Language::French);
    assert_eq!((debug.sentence(), debug.cause.key()), (said, "stopped"));
    assert!(debug.version > version);
    for spec in &ROWS {
        assert_eq!(debug.text(spec.row), NO_VALUE, "{}", spec.key);
        assert_eq!(debug.why(spec.row as u8), Some(said), "{}", spec.key);
    }
    let version = debug.version;
    debug.stop();
    assert_eq!(debug.version, version, "said once");
    // An engine served again refused its source, then stopped too: no word of the refusal stays.
    let why = t3dd_command::codes::LIMIT_EXCEEDED.as_str();
    debug.refuse(Some(why));
    assert!(debug.sentence().ends_with(why));
    debug.stop();
    assert_eq!(debug.sentence(), said);
    // Asked again, it refuses every call: still stopped.
    for (command, _) in ASKED {
        debug.refused(command);
    }
    debug.end();
    assert_eq!((debug.sentence(), debug.cause), (said, Cause::Stopped));
    // Its images and its records are numbered from the start.
    assert_eq!(debug.history_at(), None);
    read(&mut debug, (24, 5, 22));
    assert_eq!(
        (debug.cause, debug.text(Row::Rate)),
        (Cause::Card, "42\u{a0}FPS")
    );
    assert!(debug.known(Row::SlowestStep));
}

/// An output made again numbers its images from one: their steps are read all the same. Fault to see
/// failing: no step any more until its images pass the number of the last one read before.
#[test]
fn the_steps_of_an_output_made_again_are_read() {
    let mut debug = debug();
    let image = |generation: u64, number: u64, millis: u64| {
        json!({"images": [{"generation": generation, "image": number, "ranges": [
            {"label": "render_shade_plain", "depth": 0, "begin_ns": 0, "end_ns": millis * MILLI}]}]})
    };
    take(&mut debug, rows::TIMING, &image(1, 4_000, 3));
    take(&mut debug, rows::TIMING, &image(2, 1, 7));
    assert!(debug.text(Row::SlowestStep).contains("7,00"));
}

/// A pass the card did not time is no step: its length of zero is not a time. Fault to see failing: the
/// pass listed among the steps, drawn at zero.
#[test]
fn a_pass_the_card_did_not_time_is_no_step() {
    let range = |label: &str, end: u64, timed: bool| {
        json!({"label": label, "depth": 0, "begin_ns": 0, "end_ns": end,
            "gpu_ns": timed.then_some(end), "timed": timed})
    };
    let mut debug = debug();
    let untimed = range("present_final", 0, false);
    let image = |number: u64, ranges: &[&serde_json::Value]| json!({"images": [{"generation": 1, "image": number, "ranges": ranges}]});
    take(&mut debug, rows::TIMING, &image(1, &[&untimed]));
    assert!(!debug.known(Row::SlowestStep));
    let shaded = range("render_shade_plain", 3 * MILLI, true);
    take(&mut debug, rows::TIMING, &image(2, &[&shaded, &untimed]));
    assert!(debug.text(Row::SlowestStep).contains("3,00"));
    let passes: Vec<_> = debug.step_list.iter().map(|step| &step.passes).collect();
    assert!(
        passes
            .iter()
            .all(|passes| !passes.contains("present_final")),
        "{passes:?}"
    );
}

/// A step the card did not time says so and why, by the line of the steps: which one, and the setting that
/// parts them; on a card that times whole submissions alone, that. An image where every step has its time
/// says nothing more, and a step shown with a time is never said without. Faults seen failing: the step
/// left out without a word; the step with a time named too.
#[test]
fn a_step_the_card_did_not_time_says_why() {
    let mut debug = debug();
    let mut why = |number: u64, untimed: Option<&str>| {
        // The first step has a time by its first range, whatever its second says.
        let range = |label: &str, untimed: Option<&str>| {
            json!({"label": label, "depth": 0, "begin_ns": 0, "end_ns": MILLI,
                "gpu_ns": untimed.is_none().then_some(MILLI), "timed": untimed.is_none(),
                "untimed": untimed})
        };
        let ranges = [
            range("render_shade_plain", None),
            range("render_shade_plain", untimed),
            range("present_final", untimed),
            range("present_final", untimed),
        ];
        take(
            &mut debug,
            rows::TIMING,
            &json!({"images": [{"generation": 1, "image": number, "ranges": ranges}]}),
        );
        assert_eq!(debug.untimed(), debug.why(Row::SlowestStep as u8));
        debug.untimed().map(str::to_owned)
    };
    assert_eq!(why(1, None), None);
    let mut name = String::new();
    super::steps::write_name(&mut name, "present_final", Language::French);
    let said = why(2, Some("inside_render_pass")).unwrap_or_default();
    assert!(
        said.starts_with(&format!("{name} : pas de temps propre"))
            && said.contains("gpu.timing.split_passes"),
        "{said}"
    );
    assert_eq!(
        why(3, Some("whole_submission")).as_deref(),
        Some(Label::DebugStepsWholeSubmission.text(Language::French))
    );
    assert_eq!(why(4, None), None);
}

/// The engine writes a whole number of 64 bits in words: the steps, the numbers of the images and the
/// place in the history are read all the same. Fault to see failing: such a number taken for none: no
/// step at all, and the whole history read again each time.
#[test]
fn the_numbers_the_engine_writes_in_words_are_read() {
    let mut debug = debug();
    let steps = [
        ("render_scene_upload", 11_000),
        ("render_view_setup", 58_584),
        ("render_raster_instances", 420_000),
        ("render_shade_plain", 910_000),
        ("render_helpers_draw", 73_000),
        ("present_final", 44_000),
        ("present_view", 39_000),
        ("present_painted", 25_000),
    ];
    let mut at = 1_000_000_000_u64;
    let ranges: Vec<_> = steps
        .iter()
        .enumerate()
        .map(|(rank, (label, nanos))| {
            let begin = at;
            at += nanos;
            json!({"sequence": rank.to_string(), "label": label, "queue": 0, "value": "9000",
                "depth": 0, "begin_ns": begin.to_string(), "end_ns": at.to_string(),
                "gpu_ns": nanos.to_string()})
        })
        .collect();
    let timing = json!({"images": [{"output": 0, "generation": 1, "image": "4073",
        "gpu_ns": (at - 1_000_000_000).to_string(), "ranges": ranges, "complete": true}]});
    take(&mut debug, rows::TIMING, &timing);
    assert!(debug.text(Row::SlowestStep).contains("0,91"));
    assert!(!debug.step_list.is_empty());
    let history = json!({"images": [{"image": "4073", "period_ns": "8333000",
        "delay_ns": "18570000", "after_rest": false}], "last": "977"});
    take(&mut debug, rows::HISTORY, &history);
    assert_eq!(debug.history_at(), Some(977));
    assert_eq!(debug.image_numbers.back(), Some(&4_073));
    assert!(debug.text(Row::Delay).contains("18,57"));
}

/// The commands a reading plays, in its order, with the arguments it gives them.
const ASKED: [(&str, &str); 10] = [
    (rows::MEASURES, "{}"),
    (rows::PRESENT, "{}"),
    (rows::HISTORY, r#"{"kind":"image","after":0}"#),
    (rows::TIMING, r#"{"images":8,"limit":4294967295}"#),
    (rows::CARD_MEMORY, "{}"),
    (rows::RENDER, "{}"),
    (rows::MESHES, "{}"),
    (rows::GRAPH, "{}"),
    (rows::TASKS, "{}"),
    (rows::ADAPTERS, "{}"),
];

/// What a window that draws a scene answers to each command of [`ASKED`], the fields the lines read:
/// their names are held to those the engine declares.
fn window_answers() -> [serde_json::Value; 10] {
    let image = |number: u64, period: u64, after_rest: bool| {
        json!({"image": number, "period_ns": period, "delay_ns": null, "starved": true,
            "cpu_work_ns": 2_100_000, "cpu_wait_ns": 4_300_000, "gpu_ns": 1_300_000, "after_rest": after_rest, "aside": false})
    };
    let range = |label: &str, begin: u64, end: u64| json!({"label": label, "depth": 1, "begin_ns": begin, "end_ns": end, "gpu_ns": end - begin});
    [
        json!({"visible": true, "windows": [{"window": "1v1", "fps": 119.8, "screen_hz": 120.0,
            "at_screen_rate": true, "mean_ns": 8_347_000, "worst_ns": 24_410_000,
            "cpu_work_ns": 2_100_000, "cpu_wait_ns": 4_300_000, "gpu_ns": 1_300_000, "ram_bytes": 412_090_368_u64,
            "gpu_bytes": 731_906_048_u64, "width_px": 4112, "height_px": 2580}]}),
        json!({"outputs": [{"window": "1v1", "stage": 3, "generation": 1, "graph_output": "2v1",
            "in_flight": 2, "mode": "fifo",
            "lost": [{"reason": "skipped", "count": 0}, {"reason": "refused", "count": 0}]}]}),
        json!({"images": [image(7, 90_000_000, true), image(8, 8_333_000, false)], "last": 41,
            "output": 3}),
        json!({"images": [{"output": 3, "image": 8, "generation": 1, "complete": true, "ranges": [
            {"label": "image", "depth": 0, "begin_ns": 0, "end_ns": 900_000, "gpu_ns": 900_000},
            range("render_view_setup", 0, 58_584), range("render_cull_instances", 60_000, 400_000)]}]}),
        json!({"budget_bytes": 28_991_029_248_u64, "used_bytes": 731_906_048_u64, "textures": 214, "buffers": 387,
            "pressure": "none"}),
        json!({"instances": 12, "mesh_pending": 0, "meshes_building": 0}),
        json!({"meshes": []}),
        json!({"outputs": [{"id": "2v1", "counts": {"last_fault_code": ""}}]}),
        json!({"live_workers": 9, "frame_asleep": 5, "service_asleep": 2}),
        json!({"adapters": [{"name": "card", "api": "metal", "opened": true}]}),
    ]
}

/// The number `value` says, or its digits in words, as the engine writes one of 64 bits.
fn told(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|words| words.parse().ok()))
}

/// `value`, each whole number written in words, as the engine writes those of 64 bits.
fn in_words(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Number(number) if number.is_u64() => json!(number.to_string()),
        serde_json::Value::Array(all) => all.iter().map(in_words).collect(),
        serde_json::Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.clone(), in_words(value)))
            .collect(),
        _ => value.clone(),
    }
}

/// What the line `row` is to read of `answers`, in the order of [`ASKED`], computed apart from the
/// panel: its number, or none when the engine gives none.
fn expected(row: Row, answers: &[serde_json::Value; 10]) -> Option<f64> {
    let [
        measures,
        present,
        history,
        _,
        memory,
        render,
        meshes,
        _,
        tasks,
        _,
    ] = answers;
    let window = &measures["windows"][0];
    let millis = |value: &serde_json::Value| told(value).map(|nanos| nanos / 1e6);
    let sum = |list: &serde_json::Value, of: fn(&serde_json::Value) -> Option<f64>| {
        list.as_array()
            .map(|all| all.iter().filter_map(of).fold(0.0, |sum, one| sum + one))
    };
    match row {
        Row::Rate => told(&window["fps"]),
        Row::ScreenRate => told(&window["screen_hz"]),
        Row::ImageTime => millis(&window["mean_ns"]),
        Row::WorstTime => millis(&window["worst_ns"]),
        Row::Delay => millis(&history["images"].as_array()?.last()?["delay_ns"]),
        Row::Lost => sum(&present["outputs"][0]["lost"], |one| told(&one["count"]))
            .or_else(|| present["outputs"].get(0).map(|_| 0.0)),
        Row::InFlight => told(&present["outputs"][0]["in_flight"]),
        Row::Processor => millis(&window["cpu_work_ns"]),
        Row::ProcessorWait => millis(&window["cpu_wait_ns"]),
        Row::Card => millis(&window["gpu_ns"]),
        Row::ProcessMemory => told(&window["ram_bytes"]),
        Row::CardMemory => told(&memory["used_bytes"]).or_else(|| told(&memory["taken_bytes"])),
        Row::CardBudget => told(&memory["budget_bytes"]).filter(|bytes| *bytes > 0.0),
        Row::Textures => told(&memory["textures"]),
        Row::Buffers => told(&memory["buffers"]),
        Row::Objects => told(&render["instances"]),
        Row::Building => told(&render["mesh_pending"]),
        Row::Triangles => sum(&meshes["meshes"], |mesh| {
            Some(told(&mesh["triangles"])? * told(&mesh["users"])?)
        }),
        Row::Workers => told(&tasks["live_workers"]),
        Row::Asleep => Some(told(&tasks["frame_asleep"])? + told(&tasks["service_asleep"])?),
        _ => None,
    }
}

/// Holds each line of `debug` to `answers`, its value, its unit and its sign, and says it when the test
/// shows what it writes.
fn hold_lines(debug: &Debug, answers: &[serde_json::Value; 10]) {
    for spec in &ROWS {
        let (key, text, number) = (spec.key, debug.text(spec.row), debug.number(spec.row));
        eprintln!(
            "{key} | {} | {text} | {number:?} | {:?}",
            spec.command,
            debug.state(spec.row)
        );
        assert!(!text.starts_with('-') || text == NO_VALUE, "{key}: {text}");
        assert!(
            !text.contains("NaN") && !text.contains("inf"),
            "{key}: {text}"
        );
        // The cost of the panel is its own measure, written by its window.
        if spec.row == Row::OwnCost {
            continue;
        }
        let wanted = expected(spec.row, answers);
        if spec.unit != rows::Unit::Words {
            assert_eq!(number, wanted, "{key}");
            assert!(
                number.is_none_or(|number| !number.is_sign_negative()),
                "{key}"
            );
            assert_eq!(text == NO_VALUE, wanted.is_none(), "{key}: {text}");
        }
        let unit = match spec.unit {
            _ if text == NO_VALUE => "",
            rows::Unit::ImagesPerSecond => "FPS",
            rows::Unit::Hertz => "Hz",
            rows::Unit::Millis => "ms",
            rows::Unit::Bytes => "o",
            rows::Unit::Count | rows::Unit::Words => "",
        };
        assert!(text.ends_with(unit), "{key}: {text}");
    }
}

/// What an engine that runs beside the editor, as a person starts it, answers to each command of
/// [`ASKED`], nothing for one refused; and what it declares of each, nothing for one it has not.
fn asked_of_an_engine() -> ([serde_json::Value; 10], [Option<String>; 10]) {
    crate::app::hosted::tests::beside_the_conductor(&[], |link, _window| {
        let Ok((commands, source)) = link.source_beside() else {
            panic!("the host gives a source");
        };
        let mut reader = Reader::new((std::sync::Arc::clone(&commands), source));
        let mut debug = debug();
        let mut ask = |command: &'static str, args: &str| {
            let mut told: Vec<Said> = reader.ask(command, args).into_iter().collect();
            assert!(crate::test_kit::until(|| {
                reader.answers(&mut debug, |said| told.push(said));
                !told.is_empty()
            }));
            told.remove(0)
        };
        let starting = |said: &Said| said.refused && said.answer.starts_with("module.starting");
        // The card first: without one, the modules that draw never start.
        let mut card = ask(rows::CARD_MEMORY, "{}");
        assert!(crate::test_kit::until(|| {
            if starting(&card) {
                card = ask(rows::CARD_MEMORY, "{}");
            }
            !starting(&card)
        }));
        let answers = ASKED.map(|(command, args)| {
            let mut said = ask(command, args);
            assert!(crate::test_kit::until(|| {
                if starting(&said) && !card.refused {
                    said = ask(command, args);
                }
                card.refused || !starting(&said)
            }));
            eprintln!("{command}: {}", said.answer);
            if said.refused {
                // A module that does not run, an output not there yet: never what the panel gives.
                assert!(
                    !said.answer.starts_with("command.invalid_arguments"),
                    "{command} {args}: {}",
                    said.answer
                );
                return serde_json::Value::Null;
            }
            match serde_json::from_str(&said.answer) {
                Ok(answer) => answer,
                Err(why) => panic!("{command}: {why}"),
            }
        });
        let declared = ASKED.map(|(command, _)| {
            let described = commands.describe(command).ok()?;
            Some(String::from_utf8_lossy(&described).into_owned())
        });
        (answers, declared)
    })
}

/// Each line says what its command answers, on an engine started as a person starts it, then for a window
/// that draws, whose fields are those the engine declares: the value, the unit, the sign, the state,
/// and nothing where the engine says nothing. Fault to see failing: « -0 », a zero for an absent
/// measure, or « -- » under a value the engine gives, its field read by another name.
#[test]
fn every_line_says_what_its_source_answers() {
    let (answers, declared) = asked_of_an_engine();
    let mut debug = debug();
    for ((command, _), answer) in ASKED.iter().zip(&answers) {
        if answer.is_null() {
            debug.refused(command);
        } else {
            debug.take(command, answer);
        }
    }
    debug.end();
    hold_lines(&debug, &answers);

    let window = window_answers();
    for (((command, _), answer), declared) in ASKED.iter().zip(&window).zip(&declared) {
        // A machine without a card: its host has none of the commands that draw.
        let Some(declared) = declared else {
            continue;
        };
        let mut names = Vec::new();
        names_in(answer, &mut names);
        for name in names {
            assert!(
                declared.contains(&format!("\"{name}\"")),
                "{command}: {name}"
            );
        }
    }
    // The same answers, their whole numbers as numbers, then in words.
    for window in [window.clone(), window.each_ref().map(in_words)] {
        debug = self::debug();
        debug.begin(false);
        for ((command, _), answer) in ASKED.iter().zip(&window) {
            debug.take(command, answer);
        }
        debug.end();
        hold_lines(&debug, &window);
    }
    let words = [
        // The two passes of one step together.
        (Row::SlowestStep, "0,40\u{a0}ms"),
        (Row::CardName, "card"),
        (Row::Api, "metal"),
        (Row::Mode, "fifo"),
        (Row::Size, "4112 × 2580"),
        (Row::View, Label::DebugWindowUnknown.text(Language::French)),
        (Row::Fault, NO_VALUE),
    ];
    for (row, said) in words {
        assert!(debug.text(row).ends_with(said), "{}", debug.text(row));
    }
    for (row, state) in [
        (Row::Rate, Some(MeasureState::Good)),
        (Row::ImageTime, Some(MeasureState::Good)),
        (Row::WorstTime, Some(MeasureState::Bad)),
        (Row::Processor, Some(MeasureState::Good)),
        (Row::Lost, Some(MeasureState::Good)),
        (Row::ScreenRate, None),
    ] {
        assert_eq!(debug.state(row), state, "{row:?}");
    }
    assert_eq!(debug.text(Row::Lost), "0");
    assert_eq!(debug.text(Row::Triangles), "0");
    let why = debug.why(Row::Delay as u8);
    assert_eq!(why, Some(Label::DebugNoDelay.text(Language::French)));
}

/// The names of the fields of `answer`, its lists and its objects within.
fn names_in<'a>(answer: &'a serde_json::Value, names: &mut Vec<&'a str>) {
    match answer {
        serde_json::Value::Object(fields) => {
            for (name, value) in fields {
                names.push(name);
                names_in(value, names);
            }
        }
        serde_json::Value::Array(all) => all.iter().for_each(|one| names_in(one, names)),
        _ => {}
    }
}
