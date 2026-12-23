//! The debugging of the engine: what its lines read, what it says limits the image, its panel and
//! its pill drawn.

use std::time::{Duration, Instant};

use serde_json::json;
use t3dd_controls::canvas::{Canvas, rgb};
use t3dd_controls::widgets::{MeasureState, Rect};

use super::reader::{Pace, Reader, Said};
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
    let fps = 1000 / period;
    take(
        debug,
        rows::MEASURES,
        &json!({"visible": true, "windows": [{
            "fps": fps, "screen_hz": 60.0, "at_screen_rate": fps >= 60,
            "mean_ns": period * MILLI, "worst_ns": (period + 9) * MILLI,
            "cpu_ns": cpu * MILLI, "gpu_ns": gpu * MILLI,
            "ram_bytes": 734_003_200_u64, "gpu_bytes": 1_503_238_553_u64,
            "width_px": 2560, "height_px": 1440,
        }]}),
    );
    let images: Vec<_> = (1..=90_u64)
        .map(|image| {
            let hitch = if image == 40 { 21 } else { image % 3 };
            json!({"number": image, "image": image, "delay_ns": 12 * MILLI,
                "period_ns": (period + hitch) * MILLI,
                "cpu_ns": cpu * MILLI + image * 9_000,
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
        &json!({"outputs": [{"lost": [{"reason": "late", "count": 2}], "in_flight": 2,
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
    assert_eq!(of(processor), Cause::Both, "either may wait for the other");
    let alone = Measures {
        card: Some(4.0),
        ..processor
    };
    assert_eq!(of(alone), Cause::Processor);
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
    assert_eq!(
        of(Measures {
            moving: false,
            ..slow
        }),
        Cause::Still
    );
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

/// Times of different ages accuse nobody: a card that says nothing any more, a first image after a
/// rest, an engine that refuses to answer. Fault to see failing: the time of the card kept from a
/// reading before weighed against the processor of now.
#[test]
fn measures_of_different_ages_accuse_nobody() {
    let mut debug = debug();
    read(&mut debug, (24, 5, 22));
    assert_eq!(debug.cause, Cause::Card);
    let window = |gpu: Option<u64>| {
        json!({"visible": true, "windows": [{
            "fps": 40, "screen_hz": 60.0, "at_screen_rate": false, "mean_ns": 24 * MILLI,
            "worst_ns": 33 * MILLI, "cpu_ns": 5 * MILLI, "gpu_ns": gpu}]})
    };
    take(&mut debug, rows::MEASURES, &window(None));
    assert_eq!(debug.text(Row::Card), "22,00\u{a0}ms", "its last is kept");
    assert_eq!(debug.cause, Cause::Unknown);
    // One image, three seconds after the last: the window is of the movement before.
    let image =
        |period: u64| json!({"images": [{"image": 91, "period_ns": period * MILLI}], "last": 91});
    debug.begin(false);
    take(&mut debug, rows::MEASURES, &window(Some(22 * MILLI)));
    take(&mut debug, rows::HISTORY, &image(3_000));
    assert_eq!(debug.cause, Cause::Still);
    debug.begin(false);
    take(&mut debug, rows::MEASURES, &window(Some(22 * MILLI)));
    take(&mut debug, rows::HISTORY, &image(24));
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

/// Images lost before the opening of the panel are not to watch, those lost since are.
#[test]
fn only_images_lost_since_the_last_reading_are_to_watch() {
    let mut debug = debug();
    let lost = |count: u64| json!({"outputs": [{"lost": [{"count": count}]}]});
    take(&mut debug, rows::PRESENT, &lost(40));
    assert!(!debug.in_trouble(Row::Lost));
    take(&mut debug, rows::PRESENT, &lost(41));
    assert!(debug.in_trouble(Row::Lost));
    take(&mut debug, rows::PRESENT, &lost(41));
    assert!(!debug.in_trouble(Row::Lost));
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
    assert!(image.starts_with("Image 40 · 45,00"), "{image}");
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
    }
}

/// The last reading waits for the figures of the engine, and an image of the readout of the header
/// alone wakes none. Fault to see failing: the end of a movement never read, or the readout and the
/// debugging that wake each other without end.
#[test]
fn the_last_reading_waits_for_the_figures_and_the_readout_wakes_none() {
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
    reader.image(now, period, true);
    assert_eq!(reader.due, Some(now + period), "an image is read as soon");
    reader.due = None;
    reader.image(now, period, false);
    assert_eq!(reader.due, None, "the readout alone");
}

/// The history cut at a page is read on, its pages weighed together, and an image the timing cut is
/// left out. Fault to see failing: a chart that stays on images seconds old, a step missing drawn as
/// a step that took no time.
#[test]
fn a_page_cut_is_read_on_and_an_image_cut_is_left_out() {
    let mut debug = debug();
    debug.page = Some(2);
    let page = |from: u64, count: u64, period: u64| {
        let images: Vec<_> = (from..from + count)
            .map(|at| json!({"image": at, "period_ns": period * MILLI}))
            .collect();
        json!({"images": images, "last": from + count})
    };
    debug.begin(false);
    take(&mut debug, rows::HISTORY, &page(1, 2, 10));
    assert!(debug.behind, "a whole page: more may wait");
    take(&mut debug, rows::HISTORY, &page(3, 1, 30));
    assert!(!debug.behind);
    assert_eq!(debug.fresh, Some(10.0), "both pages weighed");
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

/// A view at rest is read once more, then never: the image that shows what was read wakes no
/// reading, one of the view does. Fault to see failing: the panel that keeps its own images going.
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
    while reader.due.is_some() {
        now += period * 2;
        reader.read(&mut debug, now, pace(period));
        assert!(crate::test_kit::until(|| {
            reader.answers(&mut debug, |_| {});
            reader.settled()
        }));
        assert!(reader.ended().is_some(), "its cost, once");
        assert!(reader.ended().is_none(), "never again");
        reader.asks_image();
        reader.image(now, period, true);
        reads += 1;
        assert!(reads <= 2, "it reads on by itself");
    }
    reader.image(now, period, true);
    assert!(reader.due.is_some(), "the view moved");
}
