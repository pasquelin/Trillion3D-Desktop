//! The measured program of the preparatory bench `prep-reglages-formats` (README.md of the
//! bench). The bench's command builds it and runs it; launched alone:
//!
//! ```text
//! prep-reglages-formats-work describe
//! prep-reglages-formats-work loads <settings> <folder>
//! prep-reglages-formats-work measure <settings> <output>
//! prep-reglages-formats-work faults <output>
//! ```
//!
//! - `describe` prints what the build was compiled for (the `span` option of kdl, debug
//!   assertions, the extensions of the processor);
//! - `loads` writes the user file (C3) in each format into `<folder>`, for the minimal programs
//!   of F5 and F6;
//! - `measure` times F1 to F4, with the checks of F3 and F4, and writes them as JSON;
//! - `faults` writes the record of F7 as JSON.
//!
//! `<settings>` is a JSON object: `seed`, `order_seed`, `samples`, `warmup_samples`,
//! `sample_ms`, `flat_sizes` (a list), `profiles`, `profile_keys`, `user_keys`, `edit_keys`.

mod data;
mod edit;
mod faults;
mod read;
mod tally;
mod timing;
mod write;

use data::{Format, Load, Written, flat, profiles, user, write as write_text};
use serde_json::{Value, json};
use std::hint::black_box;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;
use tally::{Sink, Tally};
use timing::{Protocol, Timed};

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

fn whole(settings: &Value, key: &str) -> Result<u64, String> {
    settings[key]
        .as_u64()
        .ok_or_else(|| format!("settings: {key} is not a whole number"))
}

fn count(settings: &Value, key: &str) -> Result<usize, String> {
    usize::try_from(whole(settings, key)?).map_err(|e| format!("settings: {key}: {e}"))
}

fn read_settings(text: &str) -> Result<Settings, String> {
    let s: Value = serde_json::from_str(text).map_err(|e| format!("settings: {e}"))?;
    let flat_sizes = s["flat_sizes"]
        .as_array()
        .ok_or("settings: flat_sizes is not a list")?
        .iter()
        .map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()))
        .collect::<Option<Vec<usize>>>()
        .ok_or("settings: flat_sizes holds something else than whole numbers")?;
    Ok(Settings {
        seed: whole(&s, "seed")?,
        protocol: Protocol {
            samples: count(&s, "samples")?,
            warmup_samples: count(&s, "warmup_samples")?,
            sample: Duration::from_millis(whole(&s, "sample_ms")?),
            order_seed: whole(&s, "order_seed")?,
        },
        flat_sizes,
        profiles: count(&s, "profiles")?,
        profile_keys: count(&s, "profile_keys")?,
        user_keys: count(&s, "user_keys")?,
        edit_keys: count(&s, "edit_keys")?,
    })
}

fn describe() -> Value {
    json!({
        "kdl_span": cfg!(feature = "kdl-span"),
        "debug_assertions": cfg!(debug_assertions),
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
        },
    })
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
) -> Timed<'a> {
    let (name, reader, positions) = candidate;
    let expected = if positions {
        written.tally
    } else {
        written.tally.without_positions()
    };
    let text = written.text.as_str();
    Timed {
        id: format!("{part}/{}/{name}", load.name),
        about: json!({
            "part": part,
            "load": load.name,
            "values": expected.values,
            "bytes": text.len(),
            "candidate": name,
            "positions": positions,
        }),
        pass: Box::new(move || {
            let mut tally = Tally::default();
            reader(black_box(text), black_box(&mut tally as &mut dyn Sink))?;
            if black_box(tally) != expected {
                return Err(format!("{name}: read {tally:?}, expected {expected:?}"));
            }
            Ok(())
        }),
    }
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
    json!({ "name": load.name, "values": load.values(), "bytes": bytes })
}

fn measure(s: &Settings) -> Result<Value, String> {
    let flats: Vec<Load> = s
        .flat_sizes
        .iter()
        .map(|&n| flat(s.seed, n, &format!("flat-{n}")))
        .collect();
    let profile_load = profiles(s.seed, s.profiles, s.profile_keys);
    let user_load = user(s.seed, s.user_keys);
    let edit_load = flat(s.seed, s.edit_keys, "edit");

    let flat_texts: Vec<Vec<(Format, Written)>> = flats.iter().map(texts).collect();
    let profile_texts = texts(&profile_load);
    let edit_texts = texts(&edit_load);
    let edit_toml = text_of(&edit_texts, Format::Toml)?.text.as_str();
    let edit_kdl = text_of(&edit_texts, Format::Kdl)?.text.as_str();
    let mut sizes: Vec<Value> = flats
        .iter()
        .zip(&flat_texts)
        .map(|(load, its_texts)| load_sizes(load, its_texts))
        .collect();
    sizes.push(load_sizes(&profile_load, &profile_texts));
    sizes.push(load_sizes(&user_load, &texts(&user_load)));
    sizes.push(load_sizes(&edit_load, &edit_texts));

    let mut cases: Vec<Timed> = Vec::new();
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
            "candidate": name,
            "bytes": expected_len,
            "lines": text.lines().count(),
            "head": head(&text),
        }));
        let load = &user_load;
        cases.push(Timed {
            id: format!("F3/{}/{name}", load.name),
            about: json!({
                "part": "F3",
                "load": load.name,
                "values": load.values(),
                "bytes": expected_len,
                "candidate": name,
            }),
            pass: Box::new(move || {
                let text = writer(black_box(load))?;
                if black_box(text.len()) != expected_len {
                    return Err(format!(
                        "{name}: wrote {} bytes, not {expected_len}",
                        text.len()
                    ));
                }
                Ok(())
            }),
        });
    }

    // F4: an integer changed back and forth, so that every pass writes a known length.
    let edit_checks = edit::checks(&edit_load)?;
    let (key, old) =
        edit::first_of_kind(&edit_load, edit::KINDS[0].1).ok_or("no integer to edit")?;
    let new = old.changed();
    cases.extend(edits(&edit_load, edit_toml, edit_kdl, &key, [old, new])?);

    let samples = timing::measure(&mut cases, s.protocol)?;
    drop(cases);
    Ok(json!({
        "build": describe(),
        "loads": sizes,
        "written": writers_seen,
        "edit_checks": edit_checks,
        "cases": samples,
    }))
}

/// The timed cases of F4: for `toml_edit` and `kdl`, from the text (parse, change, write) and
/// on a document kept between passes (change, write). The value goes from one of `values` to
/// the other at each pass.
fn edits<'a>(
    load: &'a Load,
    toml: &'a str,
    kdl_text: &'a str,
    key: &str,
    values: [data::Val; 2],
) -> Result<Vec<Timed<'a>>, String> {
    let lengths_toml = [
        edit::toml_edit_from_text(toml, key, &values[0])?.len(),
        edit::toml_edit_from_text(toml, key, &values[1])?.len(),
    ];
    let lengths_kdl = [
        edit::kdl_from_text(kdl_text, key, &values[0])?.len(),
        edit::kdl_from_text(kdl_text, key, &values[1])?.len(),
    ];
    let (k1, k2, k3, k4) = (
        key.to_owned(),
        key.to_owned(),
        key.to_owned(),
        key.to_owned(),
    );
    let about = |candidate: &str, form: &str, bytes: usize| {
        json!({
            "part": "F4",
            "load": load.name,
            "values": load.values(),
            "bytes": bytes,
            "candidate": candidate,
            "form": form,
        })
    };
    let check = |name: &str, len: usize, expected: usize| {
        if len == expected {
            Ok(())
        } else {
            Err(format!("{name}: wrote {len} bytes, not {expected}"))
        }
    };
    let mut kept_toml = edit::toml_edit_parse(toml)?;
    let mut kept_kdl = edit::kdl_parse(kdl_text)?;
    let (v1, v2, v3, v4) = (values.clone(), values.clone(), values.clone(), values);
    let (mut s1, mut s2, mut s3, mut s4) = (0usize, 0usize, 0usize, 0usize);
    Ok(vec![
        Timed {
            id: format!("F4/{}/toml_edit/parse-change-write", load.name),
            about: about("toml_edit", "parse-change-write", toml.len()),
            pass: Box::new(move || {
                s1 ^= 1;
                let out = edit::toml_edit_from_text(black_box(toml), &k1, &v1[s1])?;
                check("toml_edit", black_box(out.len()), lengths_toml[s1])
            }),
        },
        Timed {
            id: format!("F4/{}/toml_edit/change-write", load.name),
            about: about("toml_edit", "change-write", toml.len()),
            pass: Box::new(move || {
                s2 ^= 1;
                edit::toml_edit_set(black_box(&mut kept_toml), &k2, &v2[s2])?;
                check(
                    "toml_edit",
                    black_box(kept_toml.to_string().len()),
                    lengths_toml[s2],
                )
            }),
        },
        Timed {
            id: format!("F4/{}/{}/parse-change-write", load.name, read::KDL),
            about: about(read::KDL, "parse-change-write", kdl_text.len()),
            pass: Box::new(move || {
                s3 ^= 1;
                let out = edit::kdl_from_text(black_box(kdl_text), &k3, &v3[s3])?;
                check(read::KDL, black_box(out.len()), lengths_kdl[s3])
            }),
        },
        Timed {
            id: format!("F4/{}/{}/change-write", load.name, read::KDL),
            about: about(read::KDL, "change-write", kdl_text.len()),
            pass: Box::new(move || {
                s4 ^= 1;
                edit::kdl_set(black_box(&mut kept_kdl), &k4, &v4[s4])?;
                check(
                    read::KDL,
                    black_box(kept_kdl.to_string().len()),
                    lengths_kdl[s4],
                )
            }),
        },
    ])
}

/// The user file in each format, into `folder`.
fn loads(s: &Settings, folder: &Path) -> Result<Value, String> {
    let load = user(s.seed, s.user_keys);
    let mut files = serde_json::Map::new();
    for format in Format::ALL {
        let path = folder.join(format!("{}.{}", load.name, format.name()));
        let text = write_text(&load, format).text;
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        files.insert(format.name().to_owned(), json!(text.len()));
    }
    Ok(json!({ "load": load.name, "values": load.values(), "bytes": files }))
}

fn write_json(path: &str, value: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}

fn run(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["describe"] => {
            println!("{}", describe());
            Ok(())
        }
        ["loads", settings, folder] => {
            println!("{}", loads(&read_settings(settings)?, Path::new(folder))?);
            Ok(())
        }
        ["measure", settings, output] => write_json(output, &measure(&read_settings(settings)?)?),
        ["faults", output] => write_json(output, &json!({ "build": describe(), "faults": faults::record() })),
        _ => Err("usage: describe | loads <settings> <folder> | measure <settings> <output> | faults <output>".into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("prep-reglages-formats-work: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(read_settings(text).is_ok());
        assert!(read_settings(&text.replace("[10,20]", "[10,-2]")).is_err());
        assert!(read_settings(&text.replace("\"samples\":3,", "")).is_err());
    }
}
