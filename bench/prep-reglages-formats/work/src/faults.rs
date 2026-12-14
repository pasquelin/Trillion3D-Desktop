//! F7: what each candidate says of a faulty file. A record, not a figure: for a syntax error,
//! whether the parser gives its position; for a value of the wrong kind, the kind the format
//! gives it and whether the reader has the value's position, so that the engine's reader can
//! name its line (EX-18) and convert nothing in silence (`AUT-F21`).

use crate::data::{FORMAT_KEY, FORMAT_VALUE, Format, Val};
use crate::fields;
use crate::tally::{Lines, Position, ROOT, Scalar, Sink, extend};
use crate::verdicts;
use serde_json::{Value, json};

/// The keys of the settings of the small file.
const KEYS: [&str; 4] = [
    "render.quality.level",
    "render.shadow.bias",
    "audio.master.enabled",
    "ui.font.name",
];
/// The line of the first setting, the same in every format (see [`file`]).
const FIRST_LINE: usize = 4;

/// The values of a sound file, one per key of [`KEYS`]: their kind is the one the engine's
/// reader expects.
fn sound() -> [Val; 4] {
    [
        Val::Int(3),
        Val::Float(0.5),
        Val::Bool(true),
        Val::Text("sans".into()),
    ]
}

/// The settings of a sound file in `format`, as (key, value text).
fn sound_entries(format: Format) -> Vec<(&'static str, String)> {
    KEYS.iter()
        .zip(sound())
        .map(|(k, v)| (*k, v.text(format)))
        .collect()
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
                format!("{FORMAT_KEY} = \"{FORMAT_VALUE}\""),
                String::new(),
                "[values]".into(),
            ]);
            lines.extend(entries.iter().map(|(k, v)| format!("\"{k}\" = {v}")));
        }
        Format::Kdl => {
            lines.extend([
                format!("{FORMAT_KEY} \"{FORMAT_VALUE}\""),
                String::new(),
                "values {".into(),
            ]);
            lines.extend(entries.iter().map(|(k, v)| format!("    \"{k}\" {v}")));
            lines.push("}".into());
        }
        Format::Json | Format::Ron => {
            lines.extend([
                "{".into(),
                format!("    \"{FORMAT_KEY}\": \"{FORMAT_VALUE}\","),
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
    let mut entries = sound_entries(format);
    let line = if fault.duplicate {
        entries.push((KEYS[fault.setting], fault.value.into()));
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
        return Err(one(
            e.to_string(),
            Some(json_position(text, e.line(), e.column())),
        ));
    }
    Ok(crate::read::json(text, sink))
}

/// The position `serde_json` gives, its columns counted from 1 as [`Position`] counts them:
/// after it has read a line feed, `serde_json` says column 0 of the next line; that is the
/// line feed itself, the byte after the last one of the line before.
fn json_position(text: &str, line: usize, column: usize) -> Position {
    if column == 0 && line > 1 {
        let before = text.lines().nth(line - 2).unwrap_or("");
        Position {
            line: line - 1,
            column: before.len() + 1,
        }
    } else {
        Position { line, column }
    }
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
        (fields::TOML_EDIT, Format::Toml, toml_edit_check),
        (crate::read::KDL, Format::Kdl, kdl_check),
    ];
    if !cfg!(feature = "kdl-span") {
        all.extend([
            (fields::TOML, Format::Toml, toml_check as Check),
            (fields::SERDE_JSON, Format::Json, json_check),
            (fields::RON, Format::Ron, ron_check),
        ]);
    }
    all
}

/// The record of F7 for the candidates of this build.
pub fn record() -> Value {
    let section = extend(ROOT, fields::VALUES);
    let mut out = Vec::new();
    for (candidate, format, check) in candidates() {
        for fault in &FAULTS {
            let (text, fault_line) = faulty(fault, format);
            let key = KEYS[fault.setting];
            let expected = sound()[fault.setting].scalar().kind();
            let mut seen = Seen::default();
            let mut entry = json!({
                fields::CANDIDATE: candidate,
                "format": format.name(),
                "fault": fault.name,
                fields::DUPLICATE: fault.duplicate,
                "fault_line": fault_line,
                "file": text,
            });
            match check(&text, &mut seen) {
                Err(e) => {
                    entry[fields::PARSED] = json!(false);
                    entry[fields::ERROR] = json!({
                        "message": e.message,
                        "line": e.at.map(|a| a.line),
                        "column": e.at.map(|a| a.column),
                        "diagnostics": e.count,
                        verdicts::NAMES_THE_FAULT_LINE: e.at.is_some_and(|a| a.line == fault_line),
                    });
                }
                Ok(Err(refused)) => {
                    entry[fields::PARSED] = json!(true);
                    entry[verdicts::WALK_REFUSED] = json!(refused);
                }
                Ok(Ok(())) => {
                    let path = extend(section, key);
                    let of_key: Vec<Value> = seen
                        .values
                        .iter()
                        .filter(|(p, _, _)| *p == path)
                        .map(|(_, kind, at)| {
                            json!({
                                fields::KIND: kind,
                                "line": at.map(|a| a.line),
                                "column": at.map(|a| a.column),
                            })
                        })
                        .collect();
                    let flagged = of_key.iter().any(|v| v[fields::KIND] != expected);
                    let positioned = of_key.iter().all(|v| !v["line"].is_null());
                    entry[fields::PARSED] = json!(true);
                    entry[fields::SETTING] = json!({
                        "key": key,
                        fields::EXPECTED_KIND: expected,
                        "values_given": of_key,
                        verdicts::KIND_DIFFERS: flagged,
                        verdicts::VALUE_POSITION_GIVEN: positioned,
                        verdicts::POINTS_TO_FAULT_LINE: of_key.iter().any(|v| v["line"] == fault_line),
                        verdicts::DUPLICATE_KEPT_IN_SILENCE: fault.duplicate && of_key.len() < 2,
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
            let mut tally = Tally::default();
            let read = check(&file(format, &sound_entries(format)), &mut tally);
            assert!(matches!(read, Ok(Ok(()))), "{candidate}");
            assert_eq!(tally.values, 5, "{candidate}");
        }
    }

    #[test]
    fn a_json_position_after_a_line_feed_is_that_line_feed() {
        let text = "{\n  \"a\": \"sans\n}\n";
        assert_eq!(
            json_position(text, 3, 0),
            Position {
                line: 2,
                column: 13
            }
        );
        assert_eq!(json_position(text, 2, 4), Position { line: 2, column: 4 });
        let unclosed = &FAULTS[5];
        let (text, line) = faulty(unclosed, Format::Json);
        let read = json_check(&text, &mut Seen::default());
        assert!(
            matches!(&read, Err(e) if e.at.is_some_and(|a| a.line == line)),
            "{text}"
        );
    }

    #[test]
    fn abc_unquoted_is_read_by_each_format_as_recorded() {
        let unquoted = &FAULTS[1];
        assert_eq!(unquoted.value, "abc");
        let run = |format: Format, check: Check| {
            let (text, line) = faulty(unquoted, format);
            let mut seen = Seen::default();
            (check(&text, &mut seen), seen, line)
        };
        // A syntax error on the line of the fault, in TOML (both readers) and in JSON.
        for (format, check) in [
            (Format::Toml, toml_edit_check as Check),
            (Format::Toml, toml_check),
            (Format::Json, json_check),
        ] {
            let (read, _, line) = run(format, check);
            assert!(
                matches!(&read, Err(e) if e.at.is_some_and(|a| a.line == line)),
                "{format:?}"
            );
        }
        // RON reads it as a unit, without a syntax error; the walk refuses the unit.
        let (read, _, _) = run(Format::Ron, ron_check);
        assert!(
            matches!(&read, Ok(Err(refused)) if refused.contains("Unit")),
            "{:?}",
            read.as_ref().err().map(|e| &e.message)
        );
        // KDL 2 reads it as a text.
        let (read, seen, _) = run(Format::Kdl, kdl_check);
        assert!(matches!(read, Ok(Ok(()))));
        let path = extend(extend(ROOT, "values"), KEYS[unquoted.setting]);
        let kinds: Vec<&str> = seen
            .values
            .iter()
            .filter(|(p, _, _)| *p == path)
            .map(|(_, kind, _)| *kind)
            .collect();
        assert_eq!(kinds, ["text"]);
    }

    #[test]
    fn the_fault_lines_are_those_of_the_files() {
        for fault in &FAULTS {
            for format in Format::ALL {
                let (text, line) = faulty(fault, format);
                let at = text.lines().nth(line - 1).unwrap_or("");
                assert!(at.contains(KEYS[fault.setting]), "{format:?}: {at}");
                assert!(at.contains(fault.value), "{format:?}: {at}");
            }
        }
    }
}
