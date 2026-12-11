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
//! cargo run --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale -- [--trial] [--output <file>]
//! ```

#[path = "../../editeur-au-repos/src/editor_run.rs"]
mod editor_run;
mod journal;

use bench_runner::{Bench, Context, Stop, whole_setting};
use editor_run::{BuiltEditor, EDITOR, MILLI, build_editor, launch};
use journal::{Image, MEDIAN, cadence, images, screen_period_ms, shown_ms, summary};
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
/// Read from `T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS`.
pub const SETTLE_MS_DEFAULT: u64 = 2_000;

/// Setting default (bench.editeur_interface_locale.work_most_us): 2 000 µs, the work of an image
/// of the interface alone on the main thread, the threshold the design proposes (§12, « image
/// d'interface seule sous 2 ms ici (proposé, à confirmer par la mesure) »). Read from
/// `T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US`.
pub const WORK_MOST_US_DEFAULT: u64 = 2_000;

/// Fixed (format): the turn of the camera at every image of `--spin`, in radians: the one the
/// self-test and the measures of the editor take.
const SPIN_RADIANS: &str = "0.01";

/// A launch: its name in the result, and what it asks of the editor besides its time.
struct Part {
    name: &'static str,
    args: &'static [&'static str],
    /// Whether it changes the interface alone (its images are held to the cost of a local
    /// change), or turns the camera (held to C-6).
    local: bool,
    /// The images in flight it compares, when it turns the camera (T-LAT-2).
    in_flight: Option<InFlight>,
}

/// The two counts of images in flight compared (T-LAT-2): four, the default, and two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InFlight {
    Four,
    Two,
}

/// The launches, in their order.
const PARTS: &[Part] = &[
    Part {
        name: "hover",
        args: &["--sweep", "hover"],
        local: true,
        in_flight: None,
    },
    Part {
        name: "type",
        args: &["--sweep", "type"],
        local: true,
        in_flight: None,
    },
    Part {
        name: "spin-4-in-flight",
        args: &["--spin", SPIN_RADIANS, "--images-in-flight", "4"],
        local: false,
        in_flight: Some(InFlight::Four),
    },
    Part {
        name: "spin-2-in-flight",
        args: &["--spin", SPIN_RADIANS, "--images-in-flight", "2"],
        local: false,
        in_flight: Some(InFlight::Two),
    },
];

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
struct Settings {
    seconds: u64,
    settle_ms: u64,
    work_most_us: u64,
}

#[derive(Default)]
struct LocalChange {
    settings: Option<Settings>,
    editor: Option<BuiltEditor>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut LocalChange::default())
}

/// The images replaced by a newer one before the screen showed them, from the end lines of the
/// editor (« …: 1180 presented, 3 replaced by a newer one, … »).
fn replaced(stdout: &str) -> Option<u64> {
    let before = stdout.split(" replaced by a newer one").next()?;
    before.rsplit(", ").next()?.trim().parse().ok()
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

impl Bench for LocalChange {
    fn name(&self) -> &'static str {
        "editeur-interface-locale"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/editeur-interface-locale/Cargo.toml --target-dir target/bench/editeur-interface-locale --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[EDITOR]
    }

    fn settings(&mut self, _root: &Path, _trial: bool) -> Result<Value, Stop> {
        let settings = Settings {
            seconds: whole_setting("T3DD_EDITEUR_INTERFACE_LOCALE_SECONDS", SECONDS_DEFAULT, 1)?,
            settle_ms: whole_setting(
                "T3DD_EDITEUR_INTERFACE_LOCALE_SETTLE_MS",
                SETTLE_MS_DEFAULT,
                0,
            )?,
            work_most_us: whole_setting(
                "T3DD_EDITEUR_INTERFACE_LOCALE_WORK_MOST_US",
                WORK_MOST_US_DEFAULT,
                1,
            )?,
        };
        self.settings = Some(settings);
        Ok(json!({
            "seconds": settings.seconds,
            "settle_ms": settings.settle_ms,
            "work_most_us": settings.work_most_us,
        }))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.editor = Some(build_editor(context, BUILD_FOLDER)?);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = *bench_runner::read_before(&self.settings)?;
        let editor = bench_runner::read_before(&self.editor)?;
        let mut launches = Vec::with_capacity(PARTS.len());
        let (mut four, mut two) = (None, None);
        for part in PARTS {
            let mut args = vec!["--seconds".to_owned(), settings.seconds.to_string()];
            args.extend(part.args.iter().map(|arg| (*arg).to_owned()));
            let journal = context.raw.join(format!("{}.txt", part.name));
            let before = context.machine.conditions();
            let run = launch(editor, &args, &journal, &mut |_| Ok(()))?;
            let after = context.machine.conditions();
            let settled: Vec<Image> = images(&run.journal)
                .into_iter()
                .filter(|image| image.at_ms >= settings.settle_ms as f64)
                .collect();
            let period = screen_period_ms(&run.stdout).ok_or_else(|| {
                Stop::Failed(format!(
                    "{EDITOR} said no period of its screen: {}",
                    run.stdout
                ))
            })?;
            let figures = if part.local {
                local_figures(&settled, settings.work_most_us)
            } else {
                let work: Vec<f64> = settled.iter().map(|image| image.work_ms).collect();
                json!({ "work_ms": summary(&work) })
            };
            let replaced_images = replaced(&run.stdout);
            match part.in_flight {
                Some(InFlight::Four) => four = replaced_images,
                Some(InFlight::Two) => two = replaced_images,
                None => {}
            }
            launches.push(json!({
                "launch": part.name,
                "command": format!("{} --full-screen {} --events-log <raw>/{}.txt", editor.program.display(), args.join(" "), part.name),
                "screen_period_ms": period,
                "images": figures,
                "cadence": cadence(&shown_ms(&run.journal), period),
                "replaced_by_a_newer_one": replaced_images,
                "end_lines": run.stdout,
                "machine_not_at_rest": context.not_at_rest_around("the launch", &before, &after),
            }));
        }
        // Two images in flight are taken when they skip no more images than four (T-LAT-2).
        Ok(json!({
            "build": { "replay": editor.replay, "cpu_level": editor.cpu.level },
            "launches": launches,
            "two_in_flight_skip_no_more_than_four": four.zip(two).map(|(four, two)| two <= four),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_images_replaced_are_read_from_the_end_lines() {
        let line = "t3dd-editor: the thread of presentation of the main window: 1180 presented, 3 \
                    replaced by a newer one, 0 of a size passed";
        assert_eq!(replaced(line), Some(3));
        assert_eq!(replaced("nothing"), None);
    }

    #[test]
    fn an_image_sent_whole_breaks_the_rule_of_a_local_change() {
        let image = |bytes, whole| Image {
            at_ms: 3000.0,
            work_ms: 1.0,
            bytes,
            whole,
        };
        let held = local_figures(&[image(400, false), image(800, false)], 2_000);
        assert_eq!(held["local_change"]["never_the_whole_image"], true);
        assert_eq!(
            held["local_change"]["work_of_an_image_under_the_threshold"],
            true
        );
        let broken = local_figures(&[image(400, false), image(43_000_000, true)], 500);
        assert_eq!(broken["local_change"]["never_the_whole_image"], false);
        assert_eq!(
            broken["local_change"]["work_of_an_image_under_the_threshold"],
            false
        );
    }
}
