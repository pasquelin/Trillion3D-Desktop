//! F7: what each candidate says of a faulty file. A record, not a figure: for a syntax error,
//! whether the parser gives its position; for a value of the wrong kind, the kind the format
//! gives it and whether the reader has the value's position, so that the engine's reader can
//! name its line (EX-18) and convert nothing in silence (`AUT-F21`).

use crate::data::Format;
use crate::tally::{Lines, Position, ROOT, Scalar, Sink, extend};
use serde_json::{Value, json};

/// The settings of the small file, their kind as the engine's reader expects it, and their
/// value in each format.
const SCHEMA: [(&str, &str); 4] = [
    ("render.quality.level", "integer"),
    ("render.shadow.bias", "float"),
    ("audio.master.enabled", "boolean"),
    ("ui.font.name", "text"),
];
/// The line of the first setting, the same in every format (see [`file`]).
const FIRST_LINE: usize = 4;

/// The values of a sound file, in `format`.
fn sound(format: Format) -> [String; 4] {
    let enabled = if format == Format::Kdl {
        "#true"
    } else {
        "true"
    };
    ["3".into(), "0.5".into(), enabled.into(), "\"sans\"".into()]
}

/// A faulty file: the setting changed, the text that replaces its value (or the value of a
/// second line for the same key).
struct Fault {
    name: &'static str,
    setting: usize,
    value: &'static str,
    duplicate: bool,
}

const FAULTS: [Fault; 6] = [
    Fault {
        name: "duplicate key",
        setting: 0,
        value: "4",
        duplicate: true,
    },
    Fault {
        name: "abc, unquoted, for an integer",
        setting: 0,
        value: "abc",
        duplicate: false,
    },
    Fault {
        name: "\"abc\" for an integer",
        setting: 0,
        value: "\"abc\"",
        duplicate: false,
    },
    Fault {
        name: "2.7 for an integer",
        setting: 0,
        value: "2.7",
        duplicate: false,
    },
    Fault {
        name: "\"On\" for a boolean",
        setting: 2,
        value: "\"On\"",
        duplicate: false,
    },
    Fault {
        name: "unclosed quote",
        setting: 3,
        value: "\"sans",
        duplicate: false,
    },
];

/// The file in `format`: the format line on line 1, the settings from line [`FIRST_LINE`],
/// one per line; `entries` as (key, value text).
fn file(format: Format, entries: &[(&str, String)]) -> String {
    let mut lines: Vec<String> = Vec::new();
    match format {
        Format::Toml => {
            lines.extend([
                "format = \"t3dd.settings.v1\"".into(),
                String::new(),
                "[values]".into(),
            ]);
            lines.extend(entries.iter().map(|(k, v)| format!("\"{k}\" = {v}")));
        }
        Format::Kdl => {
            lines.extend([
                "format \"t3dd.settings.v1\"".into(),
                String::new(),
                "values {".into(),
            ]);
            lines.extend(entries.iter().map(|(k, v)| format!("    \"{k}\" {v}")));
            lines.push("}".into());
        }
        Format::Json | Format::Ron => {
            lines.extend([
                "{".into(),
                "    \"format\": \"t3dd.settings.v1\",".into(),
                "    \"values\": {".into(),
            ]);
            let last = entries.len().saturating_sub(1);
            lines.extend(entries.iter().enumerate().map(|(i, (k, v))| {
                let comma = if format == Format::Ron || i < last {
                    ","
                } else {
                    ""
                };
                format!("        \"{k}\": {v}{comma}")
            }));
            let comma = if format == Format::Ron { "," } else { "" };
            lines.extend([format!("    }}{comma}"), "}".into()]);
        }
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// The faulty file of `fault` in `format`, and the line of the fault.
fn faulty(fault: &Fault, format: Format) -> (String, usize) {
    let values = sound(format);
    let mut entries: Vec<(&str, String)> = SCHEMA
        .iter()
        .zip(values)
        .map(|((k, _), v)| (*k, v))
        .collect();
    let line = if fault.duplicate {
        entries.push((SCHEMA[fault.setting].0, fault.value.into()));
        FIRST_LINE + entries.len() - 1
    } else {
        entries[fault.setting].1 = fault.value.into();
        FIRST_LINE + fault.setting
    };
    (file(format, &entries), line)
}

/// The values a reader gave, with their path and position: the trial reader of F7.
#[derive(Default)]
struct Seen {
    values: Vec<(u64, &'static str, Option<Position>)>,
}

impl Sink for Seen {
    fn value(&mut self, path: u64, value: Scalar<'_>, at: Option<Position>) {
        self.values.push((path, value.kind(), at));
    }
}

/// A syntax error as a candidate reports it: its message and its position, when it has one.
struct SyntaxError {
    message: String,
    at: Option<Position>,
    count: usize,
}

/// One candidate of F7: its parse, which reports a syntax error with its position, then its
/// walk, which refuses a value that is none of the four kinds (a unit, a null…).
type Check = fn(&str, &mut dyn Sink) -> Result<Result<(), String>, SyntaxError>;

fn one(message: String, at: Option<Position>) -> SyntaxError {
    SyntaxError {
        message,
        at,
        count: 1,
    }
}

fn toml_edit_check(text: &str, sink: &mut dyn Sink) -> Result<Result<(), String>, SyntaxError> {
    if let Err(e) = toml_edit::Document::parse(text) {
        let at = e.span().map(|s| Lines::new(text).at(s.start));
        return Err(one(e.message().to_owned(), at));
    }
    Ok(crate::read::toml_edit(text, sink))
}

fn toml_check(text: &str, sink: &mut dyn Sink) -> Result<Result<(), String>, SyntaxError> {
    if let Err(e) = toml::from_str::<toml::Table>(text) {
        let at = e.span().map(|s| Lines::new(text).at(s.start));
        return Err(one(e.message().to_owned(), at));
    }
    Ok(crate::read::toml_serde(text, sink))
}

fn json_check(text: &str, sink: &mut dyn Sink) -> Result<Result<(), String>, SyntaxError> {
    if let Err(e) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text) {
        let at = Position {
            line: e.line(),
            column: e.column(),
        };
        return Err(one(e.to_string(), Some(at)));
    }
    Ok(crate::read::json(text, sink))
}

fn ron_check(text: &str, sink: &mut dyn Sink) -> Result<Result<(), String>, SyntaxError> {
    if let Err(e) = ron::from_str::<std::collections::BTreeMap<String, ron::Value>>(text) {
        let at = Position {
            line: e.span.start.line,
            column: e.span.start.col,
        };
        return Err(one(e.code.to_string(), Some(at)));
    }
    Ok(crate::read::ron_serde(text, sink))
}

fn kdl_check(text: &str, sink: &mut dyn Sink) -> Result<Result<(), String>, SyntaxError> {
    if let Err(e) = kdl::KdlDocument::parse_v2(text) {
        let lines = Lines::new(text);
        return Err(SyntaxError {
            message: crate::read::kdl_error_text(&e),
            at: e.diagnostics.first().map(|d| lines.at(d.span.offset())),
            count: e.diagnostics.len(),
        });
    }
    Ok(crate::read::kdl(text, sink))
}

/// The candidates of this build.
fn candidates() -> Vec<(&'static str, Format, Check)> {
    let mut all: Vec<(&'static str, Format, Check)> = vec![
        ("toml_edit", Format::Toml, toml_edit_check),
        (crate::read::KDL, Format::Kdl, kdl_check),
    ];
    if !cfg!(feature = "kdl-span") {
        all.extend([
            ("toml", Format::Toml, toml_check as Check),
            ("serde_json", Format::Json, json_check),
            ("ron", Format::Ron, ron_check),
        ]);
    }
    all
}

/// The record of F7 for the candidates of this build.
pub fn record() -> Value {
    let section = extend(ROOT, "values");
    let mut out = Vec::new();
    for (candidate, format, check) in candidates() {
        for fault in &FAULTS {
            let (text, fault_line) = faulty(fault, format);
            let (key, expected) = SCHEMA[fault.setting];
            let mut seen = Seen::default();
            let mut entry = json!({
                "candidate": candidate,
                "format": format.name(),
                "fault": fault.name,
                "fault_line": fault_line,
                "file": text,
            });
            match check(&text, &mut seen) {
                Err(e) => {
                    entry["parsed"] = json!(false);
                    entry["error"] = json!({
                        "message": e.message,
                        "line": e.at.map(|a| a.line),
                        "column": e.at.map(|a| a.column),
                        "diagnostics": e.count,
                        "names_the_fault_line": e.at.is_some_and(|a| a.line == fault_line),
                    });
                }
                Ok(Err(refused)) => {
                    entry["parsed"] = json!(true);
                    entry["walk_refused"] = json!(refused);
                }
                Ok(Ok(())) => {
                    let path = extend(section, key);
                    let of_key: Vec<Value> = seen
                        .values
                        .iter()
                        .filter(|(p, _, _)| *p == path)
                        .map(|(_, kind, at)| {
                            json!({
                                "kind": kind,
                                "line": at.map(|a| a.line),
                                "column": at.map(|a| a.column),
                            })
                        })
                        .collect();
                    let flagged = of_key.iter().any(|v| v["kind"] != expected);
                    let positioned = of_key.iter().all(|v| !v["line"].is_null());
                    entry["parsed"] = json!(true);
                    entry["setting"] = json!({
                        "key": key,
                        "expected_kind": expected,
                        "values_given": of_key,
                        "kind_differs_so_a_strict_reader_refuses": flagged,
                        "value_position_given": positioned,
                        "points_to_fault_line": of_key.iter().any(|v| v["line"] == fault_line),
                        "duplicate_kept_in_silence": fault.duplicate && of_key.len() < 2,
                    });
                }
            }
            out.push(entry);
        }
    }
    json!(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tally::Tally;

    #[test]
    fn the_sound_file_reads_in_every_format() {
        for (candidate, format, check) in candidates() {
            let values = sound(format);
            let entries: Vec<(&str, String)> = SCHEMA
                .iter()
                .zip(values)
                .map(|((k, _), v)| (*k, v))
                .collect();
            let mut tally = Tally::default();
            let read = check(&file(format, &entries), &mut tally);
            assert!(matches!(read, Ok(Ok(()))), "{candidate}");
            assert_eq!(tally.values, 5, "{candidate}");
        }
    }

    #[test]
    fn the_fault_lines_are_those_of_the_files() {
        for fault in &FAULTS {
            for format in Format::ALL {
                let (text, line) = faulty(fault, format);
                let at = text.lines().nth(line - 1).unwrap_or("");
                assert!(at.contains(SCHEMA[fault.setting].0), "{format:?}: {at}");
                assert!(at.contains(fault.value), "{format:?}: {at}");
            }
        }
    }
}
