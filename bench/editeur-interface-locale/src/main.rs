//! The bench `editeur-interface-locale`: what a change of the interface alone costs the editor in
//! the full screen of the system, and the cadence of its images (`docs/design/editeur.md` §12:
//! the cost of a local change, C-6, T-LAT-2). README.md of the bench.
//!
//! Four launches of the editor, each for the same time: `--sweep hover` (the pointer from a row of
//! the tree of the scene to the next at every image) and `--sweep type` (a letter typed in its
//! search and taken away), which say the work of an image of the interface alone and the bytes it
//! sends to the GPU; then `--spin` (the camera turned at every image) with four images in flight,
//! then two, which say the cadence of the images the screen shows (C-6) and whether two images in
//! flight skip more images than four (T-LAT-2).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale -- [--trial] [--output <file>]
//! ```

#[path = "../../editeur-au-repos/src/editor_run.rs"]
mod editor_run;
mod journal;

use bench_runner::{Bench, Context, Gap, Stop, bounded_whole_setting, whole_setting};
use editor_run::{BuiltEditor, EDITOR, MILLI, build_editor, launch, losses};
use journal::{
    Image, MEDIAN, cadence, images, presented_and_replaced, screen_period_ms, shown_ms,
    skipped_share, summary,
};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;

/// The folder the editor is built into, relative to the root.
const BUILD_FOLDER: &str = "target/bench/editeur-interface-locale-editor";

/// The result of a measure.
const OUTPUT: &str = "bench/resultats/P3b/editeur-interface-locale.json";

/// Setting default (bench.editeur_interface_locale.seconds): 10 s a launch, the time of C-6. Read
/// from `T3DD_EDITEUR_INTERFACE_LOCALE_SECONDS`.
pub const SECONDS_DEFAULT: u64 = 10;

/// Setting default (bench.editeur_interface_locale.settle_ms): the first 2 000 ms of a launch left
/// out of its figures: the opening, its first image sent whole, the first image of each panel.
/// Less than the launch. Read from `T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS`.
pub const SETTLE_MS_DEFAULT: u64 = 2_000;

/// Setting default (bench.editeur_interface_locale.work_most_us): 2 000 µs, the work of an image
/// of the interface alone on the main thread, the threshold the design proposes (§12, « image
/// d'interface seule sous 2 ms ici (proposé, à confirmer par la mesure) »). Read from
/// `T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US`.
pub const WORK_MOST_US_DEFAULT: u64 = 2_000;

/// Setting default (bench.editeur_interface_locale.spin_milliradians): the turn of the camera at
/// every image of `--spin`, 10 milliradians, the one the measures of the editor take. Read from
/// `T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_MILLIRADIANS`.
pub const SPIN_MILLIRADIANS_DEFAULT: u64 = 10;

/// Setting default (bench.editeur_interface_locale.in_flight_many): the images in flight of the
/// first launch of T-LAT-2, 4, the default of the editor. Read from
/// `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_MANY`.
pub const IN_FLIGHT_MANY_DEFAULT: u64 = 4;

/// Setting default (bench.editeur_interface_locale.in_flight_few): the images in flight of the
/// second launch of T-LAT-2, 2, the rule « at most two images in flight ». Read from
/// `T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_FEW`.
pub const IN_FLIGHT_FEW_DEFAULT: u64 = 2;

/// Setting default (bench.editeur_interface_locale.spin_runs): the launches of each count of
/// images in flight, 5, in turn: a median and its interquartile range, which the noise rule of
/// DEC-103 reads. Read from `T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_RUNS`.
pub const SPIN_RUNS_DEFAULT: u64 = 5;

/// Setting bound (bench.editeur_interface_locale.spin_runs): two launches at least, a range.
pub const SPIN_RUNS_LEAST: u64 = 2;

/// Fixed (structure): the launches of a pair of counts of images in flight, the order turned
/// round every other pair.
const PAIR_TURN: u64 = 2;

/// Setting bound (bench.editeur_interface_locale.in_flight_many): the fewest images in flight,
/// one, as `editor.present.images_in_flight` takes them.
pub const IN_FLIGHT_LEAST: u64 = 1;

/// Setting bound (bench.editeur_interface_locale.in_flight_many): the most images in flight, 4,
/// as `editor.present.images_in_flight` takes them.
pub const IN_FLIGHT_MOST: u64 = 4;

/// Fixed (format): the milliradians of a radian, as `--spin` takes its turn.
const MILLIRADIANS: f64 = 1000.0;

/// Fixed (structure): the fewest times shown a cadence is read from: two make one gap.
const LEAST_SHOWN: usize = 2;

/// What a launch measures: a change of the interface alone, or the camera turned with some images
/// in flight (C-6, T-LAT-2).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Sweep(&'static str),
    Spin(u64),
}

impl Part {
    /// Its name in the result.
    fn name(self) -> String {
        match self {
            Self::Sweep(what) => what.to_owned(),
            Self::Spin(images) => format!("spin-{images}-in-flight"),
        }
    }

    /// What it asks of the editor besides its time.
    fn args(self, settings: &Settings) -> Vec<String> {
        match self {
            Self::Sweep(what) => vec!["--sweep".to_owned(), what.to_owned()],
            Self::Spin(images) => vec![
                "--spin".to_owned(),
                (settings.spin_milliradians as f64 / MILLIRADIANS).to_string(),
                "--images-in-flight".to_owned(),
                images.to_string(),
            ],
        }
    }
}

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
struct Settings {
    seconds: u64,
    settle_ms: u64,
    work_most_us: u64,
    spin_milliradians: u64,
    in_flight: (u64, u64),
    spin_runs: u64,
}

#[derive(Default)]
struct LocalChange {
    settings: Option<Settings>,
    editor: Option<BuiltEditor>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut LocalChange::default())
}

/// What the images of a launch of the interface alone say against the cost of a local change:
/// their work, their bytes, the images sent whole (none, past the opening).
fn local_figures(read: &[Image], work_most_us: u64) -> Value {
    let work: Vec<f64> = read.iter().map(|image| image.work_ms).collect();
    let bytes: Vec<f64> = read.iter().map(|image| image.bytes as f64).collect();
    let whole = read.iter().filter(|image| image.whole).count();
    let mut sorted = work.clone();
    sorted.sort_by(f64::total_cmp);
    let median = bench_runner::quantile(&sorted, MEDIAN);
    json!({
        "work_ms": summary(&work),
        "bytes_sent": summary(&bytes),
        "images_sent_whole": whole,
        "local_change": {
            "never_the_whole_image": whole == 0,
            "work_of_an_image_under_the_threshold": median * MILLI <= work_most_us as f64,
        },
    })
}

/// The times the screen showed from the first image handed over after the opening on: a time
/// shown before it is an image of the opening, out of the figures. An error when the launch left
/// no image or fewer than two times to read: no figure is read from nothing.
fn settled(
    read: &[Image],
    shown: &[f64],
    settle_ms: u64,
) -> Result<(Vec<Image>, Vec<f64>), String> {
    let images: Vec<Image> = read
        .iter()
        .copied()
        .filter(|image| image.at_ms >= settle_ms as f64)
        .collect();
    let first = images
        .first()
        .ok_or_else(|| format!("no image handed over after the first {settle_ms} ms"))?;
    let times: Vec<f64> = shown
        .iter()
        .copied()
        .filter(|time| *time >= first.handed_ms)
        .collect();
    if times.len() < LEAST_SHOWN {
        return Err(format!(
            "{} times shown after the first {settle_ms} ms: a cadence needs two at least",
            times.len()
        ));
    }
    Ok((images, times))
}

impl Bench for LocalChange {
    fn name(&self) -> &'static str {
        "editeur-interface-locale"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT
    }

    fn launch(&self) -> &'static str {
        "cargo run --locked --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[EDITOR]
    }

    fn settings(&mut self, _root: &Path, _trial: bool) -> Result<Value, Stop> {
        let seconds = whole_setting("T3DD_EDITEUR_INTERFACE_LOCALE_SECONDS", SECONDS_DEFAULT, 1)?;
        let settle_ms = whole_setting(
            "T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS",
            SETTLE_MS_DEFAULT,
            0,
        )?;
        if settle_ms as f64 >= seconds as f64 * MILLI {
            return Err(Stop::Usage(format!(
                "T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS {settle_ms} leaves nothing of a launch of \
                 {seconds} s"
            )));
        }
        let in_flight = |name: &str, default: u64| {
            bounded_whole_setting(name, default, IN_FLIGHT_LEAST, IN_FLIGHT_MOST)
        };
        let settings = Settings {
            seconds,
            settle_ms,
            work_most_us: whole_setting(
                "T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US",
                WORK_MOST_US_DEFAULT,
                1,
            )?,
            spin_milliradians: whole_setting(
                "T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_MILLIRADIANS",
                SPIN_MILLIRADIANS_DEFAULT,
                1,
            )?,
            spin_runs: whole_setting(
                "T3DD_EDITEUR_INTERFACE_LOCALE_SPIN_RUNS",
                SPIN_RUNS_DEFAULT,
                SPIN_RUNS_LEAST,
            )?,
            in_flight: (
                in_flight(
                    "T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_MANY",
                    IN_FLIGHT_MANY_DEFAULT,
                )?,
                in_flight(
                    "T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_FEW",
                    IN_FLIGHT_FEW_DEFAULT,
                )?,
            ),
        };
        // T-LAT-2 compares fewer images in flight with more: the same, or more, compares nothing.
        let (many, few) = settings.in_flight;
        if few >= many {
            return Err(Stop::Usage(format!(
                "T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_FEW {few} is not fewer than \
                 T3DD_EDITEUR_INTERFACE_LOCALE_IN_FLIGHT_MANY {many}"
            )));
        }
        self.settings = Some(settings);
        Ok(json!({
            "seconds": settings.seconds,
            "settle_ms": settings.settle_ms,
            "work_most_us": settings.work_most_us,
            "spin_milliradians": settings.spin_milliradians,
            "in_flight_many": settings.in_flight.0,
            "in_flight_few": settings.in_flight.1,
            "spin_runs": settings.spin_runs,
        }))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.editor = Some(build_editor(context, BUILD_FOLDER)?);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = *bench_runner::read_before(&self.settings)?;
        let editor = self
            .editor
            .as_ref()
            .ok_or_else(|| bench_runner::not_read_before("the build of the editor"))?;
        let (many, few) = settings.in_flight;
        // The sweeps once each; the turns of the camera, each count of images in flight
        // `spin_runs` times, in turn, the order of each pair turned round.
        let mut parts = vec![Part::Sweep("hover"), Part::Sweep("type")];
        for run in 0..settings.spin_runs {
            let pair = if run.is_multiple_of(PAIR_TURN) {
                [many, few]
            } else {
                [few, many]
            };
            parts.extend(pair.map(Part::Spin));
        }
        let mut launches = Vec::with_capacity(parts.len());
        // What each count of images in flight gave, launch by launch: the share of the images
        // skipped, the standard deviation of the gaps shown.
        let mut spun: (Spun, Spun) = Default::default();
        for (rank, part) in parts.into_iter().enumerate() {
            let name = format!("{}-{rank}", part.name());
            let mut args = vec!["--seconds".to_owned(), settings.seconds.to_string()];
            args.extend(part.args(&settings));
            let journal = context.raw.join(format!("{name}.txt"));
            let before = context.machine.conditions();
            let run = launch(editor, &args, &journal, &mut |_| Ok(()))?;
            let after = context.machine.conditions();
            if let Some(lost) = losses(&run.journal) {
                return Err(Stop::Failed(format!(
                    "{name}: the journal lost what the figures are read from: {lost}"
                )));
            }
            let (images_read, shown) = settled(
                &images(&run.journal),
                &shown_ms(&run.journal),
                settings.settle_ms,
            )
            .map_err(|why| Stop::Failed(format!("{name}: {why}")))?;
            let period = screen_period_ms(&run.stdout).ok_or_else(|| {
                Stop::Failed(format!(
                    "{EDITOR} said no period of its screen: {}",
                    run.stdout
                ))
            })?;
            let figures = match part {
                Part::Sweep(_) => local_figures(&images_read, settings.work_most_us),
                Part::Spin(_) => {
                    let work: Vec<f64> = images_read.iter().map(|image| image.work_ms).collect();
                    json!({ "work_ms": summary(&work) })
                }
            };
            let counts = presented_and_replaced(&run.stdout);
            let share = counts.and_then(skipped_share);
            let cadence = cadence(&shown, period);
            if let Part::Spin(images) = part {
                let side = if images == few {
                    &mut spun.1
                } else {
                    &mut spun.0
                };
                // A launch that says neither its images skipped nor its cadence measured nothing:
                // it fails, as one with no image does; no figure is written as not a number.
                let share = share.ok_or_else(|| {
                    Stop::Failed(format!(
                        "{name}: the editor said no images presented and replaced: {}",
                        run.stdout
                    ))
                })?;
                let deviation = cadence["standard_deviation_ms"]
                    .as_f64()
                    .filter(|deviation| deviation.is_finite())
                    .ok_or_else(|| Stop::Failed(format!("{name}: no cadence read")))?;
                side.0.push(share);
                side.1.push(deviation);
            }
            launches.push(json!({
                "launch": name,
                "command": format!("{} --full-screen {} --events-log <raw>/{name}.txt", editor.program.display(), args.join(" ")),
                "screen_period_ms": period,
                "images": figures,
                "cadence": cadence,
                "presented_and_replaced": counts,
                "share_skipped": share,
                "end_lines": run.stdout,
                "machine_not_at_rest": context.not_at_rest_around("the launch", &before, &after),
            }));
        }
        let ((many_skipped, many_deviation), (few_skipped, few_deviation)) = &spun;
        let (many_share, few_share) = (spread(many_skipped)?, spread(few_skipped)?);
        let (take_the_few, verdict) = t_lat_2(many_share.0, few_share.0);
        Ok(json!({
            "build": { "replay": editor.replay, "cpu_level": editor.cpu.level },
            "launches": launches,
            "t_lat_2": {
                "in_flight": { "many": many, "few": few },
                "share_skipped": { "many": many_share.1, "few": few_share.1 },
                "standard_deviation_ms": {
                    "many": spread(many_deviation)?.1,
                    "few": spread(few_deviation)?.1,
                },
                "noise_rule": bench_runner::noise_rule_text(),
                "take_the_few": take_the_few,
                "verdict": verdict,
            },
        }))
    }
}

/// The median and the interquartile range of `values`, and what a result writes of them: their
/// spread ([`bench_runner::spread`]) and the values in their order.
fn spread(values: &[f64]) -> Result<((f64, f64), Value), Stop> {
    let mut written = bench_runner::spread(values);
    let figure = |name: &str| {
        written[name]
            .as_f64()
            .ok_or_else(|| Stop::Failed(format!("no {name} of {values:?}")))
    };
    let pair = (figure("median")?, figure("iqr")?);
    written["values"] = json!(values);
    Ok((pair, written))
}

/// What the launches of one count of images in flight gave: the share of the images skipped, and
/// the standard deviation of the gaps shown, launch by launch.
type Spun = (Vec<f64>, Vec<f64>);

/// The verdict of T-LAT-2 between the share of the images skipped with many images in flight and
/// with few, each its median and its interquartile range, by the noise rule of DEC-103, as the
/// design says it (§8, amendment 11 point 8): the few are taken when they skip **no more** than
/// the many, in the noise or fewer; only a gap beyond the noise in favour of the many keeps them.
/// Whether the few are taken, none when the gap is not measured, and its words.
fn t_lat_2(many: (f64, f64), few: (f64, f64)) -> (Option<bool>, &'static str) {
    match bench_runner::noise_gap(many, few, None) {
        Gap::FirstLower => (
            Some(false),
            "the many skip fewer, beyond the noise: the many stay",
        ),
        Gap::SecondLower => (Some(true), "the few skip fewer: take the few"),
        Gap::InTheNoise | Gap::BelowTheClock => (
            Some(true),
            "the few skip no more than the many: take the few",
        ),
        Gap::NotMeasured => (None, bench_runner::GAP_NOT_MEASURED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(at_ms: f64, handed_ms: f64, bytes: u64, whole: bool) -> Image {
        Image {
            at_ms,
            handed_ms,
            work_ms: 1.0,
            bytes,
            whole,
        }
    }

    /// T-LAT-2 is read by the noise rule: a gap inside the noise keeps the count in place; the
    /// few are taken only when they skip a smaller share beyond it.
    #[test]
    fn the_few_in_flight_are_taken_unless_the_many_skip_fewer_beyond_the_noise() {
        assert_eq!(
            t_lat_2((0.02, 0.01), (0.019, 0.01)).0,
            Some(true),
            "in the noise"
        );
        assert_eq!(
            t_lat_2((0.10, 0.001), (0.01, 0.001)).0,
            Some(true),
            "the few fewer"
        );
        assert_eq!(
            t_lat_2((0.01, 0.001), (0.10, 0.001)).0,
            Some(false),
            "the many fewer, beyond the noise"
        );
        assert_eq!(t_lat_2((f64::NAN, 0.0), (0.1, 0.0)).0, None, "not measured");
        let Ok(((median, range), _)) = spread(&[1.0, 2.0, 3.0, 4.0, 5.0]) else {
            panic!("a spread of five values");
        };
        assert_eq!((median, range), (3.0, 2.0));
    }

    #[test]
    fn an_image_sent_whole_breaks_the_rule_of_a_local_change() {
        let held = local_figures(
            &[
                image(3000.0, 0.0, 400, false),
                image(3010.0, 0.0, 800, false),
            ],
            2_000,
        );
        assert_eq!(held["local_change"]["never_the_whole_image"], true);
        assert_eq!(
            held["local_change"]["work_of_an_image_under_the_threshold"],
            true
        );
        let broken = local_figures(
            &[
                image(3000.0, 0.0, 400, false),
                image(3010.0, 0.0, 43_000_000, true),
            ],
            500,
        );
        assert_eq!(broken["local_change"]["never_the_whole_image"], false);
        assert_eq!(
            broken["local_change"]["work_of_an_image_under_the_threshold"],
            false
        );
    }

    /// The fault: the times shown during the opening counted in the cadence, and a launch with no
    /// image or one time read nothing yet passed. The times before the first image handed over
    /// after the opening are left out; too few, the launch fails.
    #[test]
    fn the_cadence_is_read_after_the_opening_and_not_from_too_little() {
        let read = [
            image(500.0, 10_500.0, 1, true),
            image(2_100.0, 12_100.0, 1, false),
            image(2_110.0, 12_110.0, 1, false),
        ];
        let shown = [10_508.0, 12_000.0, 12_108.0, 12_116.0];
        let Ok((kept, times)) = settled(&read, &shown, 2_000) else {
            panic!("two images and two times after the opening");
        };
        assert_eq!(kept.len(), 2);
        assert_eq!(times, [12_108.0, 12_116.0]);
        assert!(settled(&read, &shown[..3], 2_000).is_err(), "one time only");
        assert!(
            settled(&read[..1], &shown, 2_000).is_err(),
            "no image after"
        );
    }
}
