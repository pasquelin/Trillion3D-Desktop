//! The measured program of the preparatory bench `prep-reglages-formats` (README.md of the
//! bench). The bench's command builds it and runs it; launched alone:
//!
//! ```text
//! prep-reglages-formats-work --describe
//! prep-reglages-formats-work --part loads --params <settings> --folder <folder> --output <output>
//! prep-reglages-formats-work --part measure --params <settings> --output <output>
//! prep-reglages-formats-work --part faults --output <output>
//! ```
//!
//! The command line of every measured program (`bench_runner::TimedLaunch`): a word given twice
//! or unknown is refused.
//!
//! - `--describe` prints what the build was compiled for (the `span` option of kdl, the `simd`
//!   option of the parser of TOML, debug assertions, the extensions of the processor);
//! - `loads` writes the user file (C3) in each format into `<folder>`, for the minimal programs
//!   of F5 and F6, and what it wrote as the result;
//! - `measure` times F1 to F4, with the checks of F3 and F4;
//! - `faults` writes the record of F7 as JSON, with what the build was compiled for.
//!
//! `loads` and `measure` write the result of every measured program
//! (`bench_runner::TimedLaunch::answer`: `compiled`, `params`, `result`) into `<output>` (`-`: the
//! standard output). `<settings>` is a JSON object: `seed`, `order_seed`, `samples`,
//! `warmup_samples`, `sample_ms`, `flat_sizes` (a list), `profiles`, `profile_keys`,
//! `user_keys`, `edit_keys`.

mod data;
mod edit;
mod faults;
mod fields;
mod read;
mod tally;
mod timing;
mod verdicts;
mod write;

use bench_runner::{OUTPUT_OPTION, PARAMS, PART_OPTION, ParamsReader, TimedLaunch};
use data::{Format, Load, Written, edit_file, flat, profiles, user, write as write_text};
use serde_json::{Value, json};
use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use tally::{Sink, Tally};
use timing::{Case, Protocol};

/// The settings given by the bench's command.
struct Settings {
    seed: u64,
    protocol: Protocol,
    flat_sizes: Vec<usize>,
    profiles: usize,
    profile_keys: usize,
    user_keys: usize,
    edit_keys: usize,
}

/// The word of the launch that names the folder of the loads (the part, its settings and the
/// output: `bench_runner`).
const FOLDER: &str = "--folder";

fn read_settings(s: &ParamsReader) -> Result<Settings, String> {
    Ok(Settings {
        seed: s.whole(fields::SEED)?,
        protocol: Protocol {
            samples: s.count(fields::SAMPLES)?,
            warmup_samples: s.count(fields::WARMUP_SAMPLES)?,
            sample: s.millis(fields::SAMPLE_MS)?,
            order_seed: s.whole(fields::ORDER_SEED)?,
        },
        flat_sizes: s.counts(fields::FLAT_SIZES)?,
        profiles: s.count(fields::PROFILES)?,
        profile_keys: s.count(fields::PROFILE_KEYS)?,
        user_keys: s.count(fields::USER_KEYS)?,
        edit_keys: s.count(fields::EDIT_KEYS)?,
    })
}

fn describe() -> Value {
    let mut described = bench_runner::build_description();
    described[fields::KDL_SPAN] = json!(cfg!(feature = "kdl-span"));
    described[fields::TOML_PARSER_SIMD] = json!(cfg!(feature = "simd"));
    described
}

/// The first lines of a text, to show its layout in the result.
fn head(text: &str) -> Vec<&str> {
    text.lines().take(HEAD_LINES).collect()
}
/// How many lines of a written file the result shows.
const HEAD_LINES: usize = 8;

/// One reading of F1 or F2 as a timed case.
fn reading<'a>(
    part: &str,
    load: &Load,
    written: &'a Written,
    candidate: (&'static str, read::Reader, bool),
) -> Case<'a> {
    let (name, reader, positions) = candidate;
    let expected = if positions {
        written.tally
    } else {
        written.tally.without_positions()
    };
    let text = written.text.as_str();
    Case::new(
        format!("{part}/{}/{name}", load.name),
        json!({
            fields::PART: part,
            fields::LOAD: load.name,
            fields::VALUES: expected.values,
            fields::BYTES: text.len(),
            fields::CANDIDATE: name,
            "positions": positions,
        }),
        move || {
            let mut tally = Tally::default();
            reader(black_box(text), black_box(&mut tally as &mut dyn Sink))?;
            if black_box(tally) != expected {
                return Err(format!("{name}: read {tally:?}, expected {expected:?}"));
            }
            Ok(())
        },
    )
}

/// The texts of a load in each format.
fn texts(load: &Load) -> Vec<(Format, Written)> {
    Format::ALL
        .iter()
        .map(|&f| (f, write_text(load, f)))
        .collect()
}

fn text_of(texts: &[(Format, Written)], format: Format) -> Result<&Written, String> {
    texts
        .iter()
        .find(|(f, _)| *f == format)
        .map(|(_, w)| w)
        .ok_or_else(|| format!("no text in {}", format.name()))
}

/// A load in the result: its name, its count of values and its bytes in each format.
fn load_sizes(load: &Load, texts: &[(Format, Written)]) -> Value {
    let bytes: serde_json::Map<String, Value> = texts
        .iter()
        .map(|(f, w)| (f.name().to_owned(), json!(w.text.len())))
        .collect();
    json!({ fields::NAME: load.name, fields::VALUES: load.values(), fields::BYTES: bytes })
}

fn measure(s: &Settings) -> Result<Value, String> {
    let flats: Vec<Load> = s
        .flat_sizes
        .iter()
        .map(|&n| flat(s.seed, n, &format!("flat-{n}")))
        .collect();
    let profile_load = profiles(s.seed, s.profiles, s.profile_keys);
    let user_load = user(s.seed, s.user_keys);
    // C4: the values of a C1 file, with comments at the end of some lines.
    let edit_load = edit_file(s.seed, s.edit_keys, "edit");

    let flat_texts: Vec<Vec<(Format, Written)>> = flats.iter().map(texts).collect();
    let profile_texts = texts(&profile_load);
    let edit_texts = texts(&edit_load);
    let edit_toml = text_of(&edit_texts, Format::Toml)?.text.as_str();
    let edit_kdl = text_of(&edit_texts, Format::Kdl)?.text.as_str();
    // F4: an integer changed back and forth, so that every pass writes a known length.
    let (edit_key, old) = edit::first_of_kind(&edit_load, tally::Scalar::Int(0).kind())
        .ok_or("no integer to edit")?;
    let new = old.changed();
    let edit_values = [old, new];
    let mut sizes: Vec<Value> = flats
        .iter()
        .zip(&flat_texts)
        .map(|(load, its_texts)| load_sizes(load, its_texts))
        .collect();
    sizes.push(load_sizes(&profile_load, &profile_texts));
    sizes.push(load_sizes(&user_load, &texts(&user_load)));
    sizes.push(load_sizes(&edit_load, &edit_texts));

    let mut cases: Vec<Case> = Vec::new();
    let readers = read::candidates();
    for (load, its_texts) in flats.iter().zip(&flat_texts) {
        for &(name, reader, positions, format) in &readers {
            let written = text_of(its_texts, format)?;
            cases.push(reading("F1", load, written, (name, reader, positions)));
        }
    }
    for &(name, reader, positions, format) in &readers {
        let written = text_of(&profile_texts, format)?;
        cases.push(reading(
            "F2",
            &profile_load,
            written,
            (name, reader, positions),
        ));
    }

    // F3: each writer, its text checked once by the reader of the same candidate.
    let mut writers_seen = Vec::new();
    for (name, writer) in write::candidates() {
        let text = writer(&user_load)?;
        let reader = readers
            .iter()
            .find(|r| r.0 == name)
            .map(|r| r.1)
            .ok_or_else(|| format!("{name}: no reader"))?;
        let mut tally = Tally::default();
        reader(&text, &mut tally)
            .map_err(|e| format!("{name}: the text written does not read: {e}"))?;
        if tally.without_positions() != user_load.tally() {
            return Err(format!("{name}: the text written does not hold the table"));
        }
        let expected_len = text.len();
        writers_seen.push(json!({
            fields::CANDIDATE: name,
            fields::BYTES: expected_len,
            "lines": text.lines().count(),
            "head": head(&text),
        }));
        let load = &user_load;
        cases.push(Case::new(
            format!("F3/{}/{name}", load.name),
            json!({
                fields::PART: "F3",
                fields::LOAD: load.name,
                fields::VALUES: load.values(),
                fields::BYTES: expected_len,
                fields::CANDIDATE: name,
            }),
            move || {
                let text = writer(black_box(load))?;
                if black_box(text.len()) != expected_len {
                    return Err(format!(
                        "{name}: wrote {} bytes, not {expected_len}",
                        text.len()
                    ));
                }
                Ok(())
            },
        ));
    }

    // F4: the checks of every kind, then the timed edits.
    let edit_checks = edit::checks(&edit_load, edit_toml, edit_kdl)?;
    cases.extend(edits(
        &edit_load,
        edit_toml,
        edit_kdl,
        &edit_key,
        &edit_values,
    )?);

    let samples = timing::measure(cases, s.protocol)?;
    Ok(json!({
        fields::BUILD: describe(),
        fields::LOADS: sizes,
        "written": writers_seen,
        fields::EDIT_CHECKS: edit_checks,
        fields::CASES: samples,
    }))
}

/// The timed cases of F4: for `toml_edit` and `kdl`, from the text (parse, change, write) and
/// on a document kept between passes (change, write). The value goes from one of `values` to
/// the other at each pass.
fn edits<'a>(
    load: &'a Load,
    toml: &'a str,
    kdl_text: &'a str,
    key: &'a str,
    values: &'a [data::Val; 2],
) -> Result<Vec<Case<'a>>, String> {
    let lengths_toml = [
        edit::toml_edit_from_text(toml, key, &values[0])?.len(),
        edit::toml_edit_from_text(toml, key, &values[1])?.len(),
    ];
    let lengths_kdl = [
        edit::kdl_from_text(kdl_text, key, &values[0])?.len(),
        edit::kdl_from_text(kdl_text, key, &values[1])?.len(),
    ];
    let mut kept_toml = edit::toml_edit_parse(toml)?;
    let mut kept_kdl = edit::kdl_parse(kdl_text)?;
    Ok(vec![
        edit_case(
            load,
            (fields::TOML_EDIT, "parse-change-write", toml.len()),
            lengths_toml,
            move |side| Ok(edit::toml_edit_from_text(black_box(toml), key, &values[side])?.len()),
        ),
        edit_case(
            load,
            (fields::TOML_EDIT, "change-write", toml.len()),
            lengths_toml,
            move |side| {
                edit::toml_edit_set(black_box(&mut kept_toml), key, &values[side])?;
                Ok(kept_toml.to_string().len())
            },
        ),
        edit_case(
            load,
            (read::KDL, "parse-change-write", kdl_text.len()),
            lengths_kdl,
            move |side| Ok(edit::kdl_from_text(black_box(kdl_text), key, &values[side])?.len()),
        ),
        edit_case(
            load,
            (read::KDL, "change-write", kdl_text.len()),
            lengths_kdl,
            move |side| {
                edit::kdl_set(black_box(&mut kept_kdl), key, &values[side])?;
                Ok(kept_kdl.to_string().len())
            },
        ),
    ])
}

/// One timed case of F4: `candidate` in `form` on a file of `bytes`; `write` writes the value
/// of one side (0 or 1, in turn from one pass to the next) and gives the length of the text,
/// checked against `lengths`.
fn edit_case<'a>(
    load: &Load,
    (candidate, form, bytes): (&'static str, &str, usize),
    lengths: [usize; 2],
    mut write: impl FnMut(usize) -> Result<usize, String> + 'a,
) -> Case<'a> {
    let mut side = 0usize;
    Case::new(
        format!("F4/{}/{candidate}/{form}", load.name),
        json!({
            fields::PART: "F4",
            fields::LOAD: load.name,
            fields::VALUES: load.values(),
            fields::BYTES: bytes,
            fields::CANDIDATE: candidate,
            fields::FORM: form,
        }),
        move || {
            side ^= 1;
            let len = black_box(write(side)?);
            if len == lengths[side] {
                Ok(())
            } else {
                Err(format!(
                    "{candidate}: wrote {len} bytes, not {}",
                    lengths[side]
                ))
            }
        },
    )
}

/// The user file in each format, into `folder`.
fn loads(s: &Settings, folder: &Path) -> Result<Value, String> {
    let load = user(s.seed, s.user_keys);
    let mut files = serde_json::Map::new();
    for format in Format::ALL {
        let path = folder.join(format!("{}.{}", load.name, format.name()));
        let text = write_text(&load, format).text;
        std::fs::write(&path, &text).map_err(bench_runner::io_failed_on(&path))?;
        files.insert(format.name().to_owned(), json!(text.len()));
    }
    Ok(json!({ fields::LOAD: load.name, fields::VALUES: load.values(), fields::BYTES: files }))
}

fn run() -> Result<(), String> {
    let launch = TimedLaunch::read(&[PART_OPTION, PARAMS, FOLDER, OUTPUT_OPTION])?;
    let part = if launch.describes() {
        ""
    } else {
        launch.text(PART_OPTION)?
    };
    if part == fields::FAULTS {
        return launch.write(
            OUTPUT_OPTION,
            &json!({ fields::BUILD: describe(), fields::FAULTS: faults::record() }),
        );
    }
    launch.answer(&describe, Some(OUTPUT_OPTION), &|reader| {
        let settings = read_settings(reader)?;
        match part {
            fields::LOADS => loads(&settings, Path::new(launch.text(FOLDER)?)),
            fields::MEASURE => measure(&settings),
            other => Err(format!(
                "{PART_OPTION}: {}",
                bench_runner::unknown_among(
                    fields::PART,
                    other,
                    &[fields::LOADS, fields::MEASURE, fields::FAULTS].join(", ")
                )
            )),
        }
    })
}

fn main() -> ExitCode {
    bench_runner::program_exit(env!("CARGO_PKG_NAME"), run())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn settings() -> Settings {
        Settings {
            seed: 3,
            protocol: Protocol {
                samples: 2,
                warmup_samples: 1,
                sample: Duration::from_micros(200),
                order_seed: 4,
            },
            flat_sizes: vec![20, 40],
            profiles: 6,
            profile_keys: 10,
            user_keys: 30,
            edit_keys: 40,
        }
    }

    #[test]
    fn a_short_measure_runs_every_case() {
        let out = measure(&settings());
        assert!(out.is_ok(), "{out:?}");
        let out = out.unwrap_or_default();
        let readers = read::candidates().len();
        let cases = out["cases"].as_array().map_or(0, Vec::len);
        assert_eq!(cases, 2 * readers + readers + readers + 4);
    }

    #[test]
    fn settings_are_read_or_refused() {
        let text = r#"{"seed":1,"order_seed":2,"samples":3,"warmup_samples":0,"sample_ms":1,
            "flat_sizes":[10,20],"profiles":2,"profile_keys":3,"user_keys":4,"edit_keys":5}"#;
        let read = |text: &str| {
            let params: Value = serde_json::from_str(text).unwrap_or_default();
            read_settings(&ParamsReader::new(&params)).is_ok()
        };
        assert!(read(text));
        assert!(!read(&text.replace("[10,20]", "[10,-2]")));
        assert!(!read(&text.replace("\"samples\":3,", "")));
    }
}
