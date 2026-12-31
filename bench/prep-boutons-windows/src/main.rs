//! The command of the preparatory bench `prep-boutons-windows` (README.md): what the caption
//! buttons of Windows, drawn by Windows in our header, cost in delay before the screen.
//!
//! From the root of the repository, on Windows:
//!
//! ```text
//! cargo run --release --locked --manifest-path bench/prep-boutons-windows/Cargo.toml --target-dir target/bench/prep-boutons-windows -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command reads its settings (`settings.rs`, the table in README.md); then, round after
//! round, it opens the window of every case once (`cases.rs`), each round starting one case
//! further; it keeps what the system said of each image and compares the forms (`report.rs`). The
//! calls of Windows are those of the boundary crate `t3dd_window_frame_probe`. The first round
//! also reads the pixels of the screen, which prove who drew the buttons.

mod cases;
mod report;
mod settings;

use bench_runner::{Bench, Context, Stop};
use cases::{Case, REFERENCE, SYSTEM_BUTTONS};
use report::Record;
use serde_json::{Value, json};
use settings::Settings;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use t3dd_window_frame_probe::{Area, Facts, Picture};

/// The result of a measure.
const OUTPUT: &str = "bench/resultats/P2/prep-boutons-windows.json";

/// The bench, its settings once read.
#[derive(Default)]
struct PrepBoutonsWindows {
    settings: Option<Settings>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepBoutonsWindows::default())
}

impl PrepBoutonsWindows {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)
    }
}

impl Bench for PrepBoutonsWindows {
    bench_runner::bench_identity! {
        default_output: OUTPUT,
        programs: &[],
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        let written = s.written();
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, _context: &Context) -> Result<(), Stop> {
        if cfg!(windows) {
            Ok(())
        } else {
            Err(Stop::Refused("this bench runs on Windows alone".to_owned()))
        }
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let cases = cases::cases(s);
        let mut records: Vec<Record> = cases.iter().map(|_| Record::default()).collect();
        let mut machine: Option<Facts> = None;
        let mut pictures = Vec::new();
        for round in 0..s.rounds {
            let first = usize::try_from(round).unwrap_or_default();
            for turn in 0..cases.len() {
                let place = (first + turn) % cases.len();
                let (case, record) = (&cases[place], &mut records[place]);
                match t3dd_window_frame_probe::run(&case.request(s, round == 0)) {
                    Ok(run) => {
                        record.add(&run);
                        if let Some(picture) = &run.picture {
                            pictures.push(shown(
                                context,
                                case,
                                picture,
                                run.facts.caption_buttons,
                            )?);
                        }
                        machine.get_or_insert(run.facts);
                    }
                    Err(error) => record.refusals.push(error.to_string()),
                }
            }
        }
        let machine = machine.ok_or_else(|| {
            let said = records.iter().flat_map(|record| record.refusals.first());
            Stop::Failed(said.cloned().collect::<Vec<_>>().join("; "))
        })?;
        let written: Vec<Value> = cases
            .iter()
            .zip(&records)
            .map(|(case, record)| record.written(case))
            .collect();
        Ok(json!({
            "machine": facts(&machine),
            "pictures": pictures,
            "noise_rule": bench_runner::noise_rule_text(),
            "compared": "for each case, the median and the interquartile range of the means of its rounds",
            "against_frameless": against_reference(&cases, &records, s.least_rounds),
            "cases": written,
        }))
    }
}

/// Each case against the reference form of the same size and pace.
fn against_reference(cases: &[Case], records: &[Record], least_rounds: usize) -> Vec<Value> {
    let pairs = || cases.iter().zip(records);
    pairs()
        .filter(|(case, _)| case.form.name != REFERENCE)
        .filter_map(|(case, record)| {
            let (_, reference) = pairs().find(|(other, _)| {
                other.form.name == REFERENCE && other.pace == case.pace && other.size == case.size
            })?;
            Some(record.against(case, reference, least_rounds))
        })
        .collect()
}

/// What the machine is and offers, as the result writes it.
fn facts(facts: &Facts) -> Value {
    json!({
        "adapter": facts.adapter,
        "adapter_is_software": facts.adapter_is_software,
        "has_output": facts.has_output,
        "hardware_composition_flags": facts.hardware_composition,
        "overlay_flags": facts.overlay,
        "tearing_offered": facts.tearing_offered,
    })
}

/// Writes the pixels of the screen of `case` in the raw folder of the run, and says what they
/// show where the system says its caption buttons are.
fn shown(
    context: &Context,
    case: &Case,
    picture: &Picture,
    buttons: Option<Area>,
) -> Result<Value, Stop> {
    let name = format!("{}-{}-{}.ppm", case.form.name, case.size, case.pace);
    let file = context.raw.join(&name);
    let mut bytes = format!("P6 {} {} 255\n", picture.width, picture.height).into_bytes();
    bytes.extend(&picture.rgb);
    fs::create_dir_all(&context.raw)
        .and_then(|()| fs::write(&file, bytes))
        .map_err(|error| Stop::Failed(format!("{}: {error}", file.display())))?;
    let area = buttons.map(|area| [area.left, area.top, area.right, area.bottom]);
    let colors = buttons.map(|area| report::colors_in(picture, report::middle_rows(area)));
    Ok(json!({
        "file": name,
        "window": [picture.width, picture.height],
        "caption_buttons": area,
        "colors_in_caption_buttons": colors,
        "drawn_by_windows": (case.form.name == SYSTEM_BUTTONS).then(|| colors > Some(1)),
    }))
}
