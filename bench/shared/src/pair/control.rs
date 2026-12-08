//! The control « A against A » of a session: a run whose two builds hold the same crate, read by
//! the same rule, which must read no gap beyond the noise on any path; and the conditions under
//! which its result serves a measure (`bench/ordonnanceur/README.md`, « La mesure ne tranche
//! qu'avec un contrôle passé », conditions 1 to 13; docs/design/ordonnanceur.md, amendment 34,
//! point 36). Each condition only refuses more: at worst a session played again, never a wrong
//! verdict.

use serde_json::{Value, json};
use std::path::Path;

use super::Frame;
use crate::{MachineSettings, Stop, hide_personal, machine_facts, utc_now};

/// Fixed (format): the characters of a date (`2026-12-03`) at the head of an RFC 3339 text.
const DAY_CHARS: usize = 10;

/// What the rule knows of the control « A against A » of the session.
#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    /// This run is the control: its two builds hold the same crate.
    ThisRun,
    /// A measure whose control is read and passed: the file it was read from, as given, which
    /// is not kept once the result is versed; and what the measure keeps of it, so that its
    /// result holds its control whole.
    Passed {
        /// The file, as given.
        file: String,
        /// What the measure keeps of it.
        kept: Value,
    },
    /// A measure without a passed control: the file named, when one was, and why it does not
    /// serve.
    Missing {
        /// The file named, when one was.
        file: Option<String>,
        /// Why it does not serve.
        why: Vec<String>,
    },
}

/// What the control of a measure is judged against: the measure, read in clear; the rule hides
/// its personal folders as its result writes them.
pub struct Measure<'a> {
    /// The commit of the bench the measure runs at: the control must have run at it.
    pub commit: &'a str,
    /// Its settings by variable, as in force.
    pub settings: &'a Value,
    /// The settings of its machine side, as in force.
    pub machine: &'a Value,
    /// The machine it runs on, as [`machine_facts`] reads it at its start: the control must have
    /// run on the same.
    pub machine_facts: &'a Value,
    /// Its start, in UTC, in RFC 3339: the control must be of its day.
    pub now: &'a str,
}

/// `value` as a result file writes it, the personal folders and names hidden: what the measure
/// reads in clear is compared with what the control's envelope wrote masked, under the same mask.
fn as_written(value: &Value) -> Result<Value, String> {
    serde_json::from_str(&hide_personal(&value.to_string()))
        .map_err(|e| format!("hiding the personal folders of {value}: {e}"))
}

impl Control {
    /// The control of a measure of `frame` that names no file of a control.
    pub fn unset(frame: &Frame) -> Control {
        Control::Missing {
            file: None,
            why: vec![format!(
                "{} unset: name the result of the control « A against A » of this session",
                frame.control
            )],
        }
    }

    /// Why a measure has no passed control, the file named first when one was: none for a
    /// control passed or for the control itself.
    pub fn missing_because(&self) -> Option<String> {
        let Control::Missing { file, why } = self else {
            return None;
        };
        let why = why.join("; ");
        Some(match file {
            Some(file) => format!("{file}: {why}"),
            None => why,
        })
    }

    /// The control of a measure of `frame` from the result file `file` of a control, as read
    /// (`envelope`), against the `measure`.
    pub fn judged(frame: &Frame, file: &str, envelope: &Value, measure: &Measure) -> Control {
        let why = refusals(frame, envelope, measure);
        if why.is_empty() {
            Control::Passed {
                file: file.to_owned(),
                kept: kept(envelope),
            }
        } else {
            Control::Missing {
                file: Some(file.to_owned()),
                why,
            }
        }
    }

    /// The control as the settings of a run write it.
    pub fn written(&self) -> Value {
        match self {
            Control::ThisRun => json!({ "this_run_is_the_control": true }),
            Control::Passed { file, kept } => {
                json!({ "read_from": file, "accepted": true, "control": kept })
            }
            Control::Missing { file, why } => {
                json!({ "read_from": file, "accepted": false, "why_not": why })
            }
        }
    }
}

/// What a measure keeps of the result `envelope` of its control, in its own result: the file of
/// the control lives in the raw folder and goes with it once the result is versed, so the result
/// holds what its decision rests on: the control's date, its commit of the bench, its head, its
/// decision, and for each path its readings at p50 and at p99.
fn kept(envelope: &Value) -> Value {
    let result = &envelope["result"];
    let paths: Vec<Value> = result["paths"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|path| json!({ "path": path["path"], "p50": path["p50"], "p99": path["p99"] }))
        .collect();
    json!({
        "date_utc": envelope["date_utc"],
        "commit": envelope["commit"],
        "head": envelope["bench_settings"]["head"],
        "decision": result["decision"],
        "paths": paths,
    })
}

/// The day of a date in RFC 3339 (`2026-12-03` of `2026-12-03T08:00:00Z`); none when it is too
/// short to hold one.
fn day_of(date: &str) -> Option<&str> {
    date.get(..DAY_CHARS)
}

/// Why the result `envelope` of a control does not serve the measure, empty when it does: it is
/// not a result of the bench of `frame`; it ran at another commit of the bench; it does not say
/// « control passed »; the machine side set its run aside (`integrity_problems`); its run was not
/// at rest; its reference is not its head; one of its settings differs from the measure's, but
/// the reference and the control's file (its head among them: another head); the settings of its
/// machine side differ; it ran on another machine; it is not of the measure's day. What the
/// measure reads in clear is compared under the mask its result is written with.
fn refusals(frame: &Frame, envelope: &Value, measure: &Measure) -> Vec<String> {
    let mut why = Vec::new();
    let mut written = |value: &Value| {
        as_written(value).unwrap_or_else(|e| {
            why.push(e);
            Value::Null
        })
    };
    // Every value of the measure compared with the envelope goes under the envelope's mask, the
    // texts as much as the objects: a commit or a date holds what a user's name may be made of.
    let (settings, machine, facts) = (
        written(measure.settings),
        written(measure.machine),
        written(measure.machine_facts),
    );
    let (bench, commit, now) = (
        written(&json!(frame.bench)),
        written(&json!(measure.commit)),
        written(&json!(measure.now)),
    );
    let day = now.as_str().and_then(day_of);
    if envelope["bench"] != bench {
        why.push(format!(
            "it is not a result of this bench: {}",
            envelope["bench"]
        ));
    }
    if envelope["commit"] != commit {
        why.push(format!(
            "it ran at the commit {} of the bench, not at the measure's {}: the rule it checked \
             is not the one that decides",
            envelope["commit"], measure.commit
        ));
    }
    let decision = &envelope["result"]["decision"];
    if decision["control"]["passed"] != json!(true) {
        why.push(format!(
            "it does not say « control passed »: {}",
            decision["words"]
        ));
    }
    if envelope["integrity_problems"]
        .as_array()
        .is_none_or(|problems| !problems.is_empty())
    {
        why.push(format!(
            "the machine side set its run aside: {}",
            envelope["integrity_problems"]
        ));
    }
    if envelope["machine_at_rest"] != json!(true) {
        why.push(format!(
            "its run was not at rest: {}",
            envelope["not_at_rest_because"]
        ));
    }
    let its = &envelope["bench_settings"]["settings_by_variable"];
    if its.as_object().is_none() {
        // Neither its reference nor any setting can be read: one reason, not one per setting.
        why.push("it writes no settings by variable".to_owned());
    } else {
        why.extend(settings_refusals(frame, its, &settings));
    }
    if envelope["settings"] != machine {
        why.push(format!(
            "the settings of its machine side differ from the measure's: {} (the measure: \
             {machine})",
            envelope["settings"]
        ));
    }
    if envelope["machine"] != facts {
        why.push(format!(
            "it ran on another machine, or on this one before its system changed: {} (the \
             measure: {facts}); the rule holds on this machine on this day only",
            envelope["machine"]
        ));
    }
    let its_day = envelope["date_utc"].as_str().and_then(day_of);
    if day.is_none() || its_day != day {
        why.push(format!(
            "it is of {}, not of the measure's day {} (UTC)",
            envelope["date_utc"],
            day.unwrap_or("unread")
        ));
    }
    why
}

/// Why the settings by variable of a control, `its`, do not serve the measure's, `settings`: its
/// reference is not its head; a setting differs, but the reference and the control's file (its
/// head among them: another head).
fn settings_refusals(frame: &Frame, its: &Value, settings: &Value) -> Vec<String> {
    let (head, reference) = (frame.head, frame.reference);
    let not_compared = [frame.reference, frame.control];
    let mut why = Vec::new();
    if its[reference].is_null() || its[reference] != its[head] {
        why.push(format!(
            "its reference {} is not its head {}",
            its[reference], its[head]
        ));
    }
    let mut names: Vec<&str> = its
        .as_object()
        .into_iter()
        .chain(settings.as_object())
        .flat_map(|object| object.keys().map(String::as_str))
        .filter(|name| !not_compared.contains(name))
        .collect();
    names.sort_unstable();
    names.dedup();
    let differing: Vec<String> = names
        .into_iter()
        .filter(|&name| its[name] != settings[name])
        .map(|name| format!("{name} {} (the measure: {})", its[name], settings[name]))
        .collect();
    if !differing.is_empty() {
        why.push(format!(
            "its settings differ from the measure's: {}",
            differing.join(", ")
        ));
    }
    why
}

/// The control of a measure of `frame`: the result file `named` (relative to the current folder,
/// as `--output`), read and judged against the measure: the commit of the bench `bench_commit`,
/// its settings `by_variable`, those of the machine side in force, the machine it runs on and the
/// day of today (UTC), read in clear. Missing, unread, or not serving: the measure decides
/// nothing.
fn read(
    frame: &Frame,
    named: Option<&str>,
    bench_commit: &str,
    by_variable: &Value,
) -> Result<Control, Stop> {
    let Some(named) = named else {
        return Ok(Control::unset(frame));
    };
    let file = std::env::current_dir()
        .map_err(|e| Stop::Usage(e.to_string()))?
        .join(named);
    let envelope = match read_json(&file) {
        Ok(envelope) => envelope,
        Err(why) => {
            return Ok(Control::Missing {
                file: Some(named.to_owned()),
                why: vec![format!("it could not be read: {why}")],
            });
        }
    };
    let measure = Measure {
        commit: bench_commit,
        settings: by_variable,
        machine: &MachineSettings::from_environment()?.to_json(),
        machine_facts: &machine_facts(),
        now: &utc_now()?,
    };
    Ok(Control::judged(frame, named, &envelope, &measure))
}

/// The JSON of `file`, or why it is not read.
fn read_json(file: &Path) -> Result<Value, String> {
    std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// The control of a run of `frame`: this run when its two builds hold the same crate
/// (`same_crate`), else the file `named` read and judged ([`read`]). A measure without a passed
/// control is warned of at once: it will decide nothing.
pub fn of_the_run(
    frame: &Frame,
    same_crate: bool,
    named: Option<&str>,
    bench_commit: &str,
    by_variable: &Value,
) -> Result<Control, Stop> {
    let control = if same_crate {
        Control::ThisRun
    } else {
        read(frame, named, bench_commit, by_variable)?
    };
    if let Some(because) = control.missing_because() {
        eprintln!(
            "{}: warning: no passed control « A against A » ({because}); this measure will \
             decide nothing (issue 3)",
            frame.bench
        );
    }
    Ok(control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pair::tests::FRAME;

    fn envelope(reference: &str, day: &str) -> Value {
        json!({
            "bench": "test",
            "commit": "c",
            "date_utc": day,
            "machine_at_rest": true,
            "integrity_problems": [],
            "settings": {},
            "machine": {},
            "bench_settings": { "settings_by_variable": {
                "T3DD_TEST_HEAD": "h", "T3DD_TEST_REFERENCE": reference,
            }},
            "result": { "decision": { "control": { "passed": true } }, "paths": [] },
        })
    }

    fn judged(envelope: &Value) -> Control {
        let settings = json!({ "T3DD_TEST_HEAD": "h", "T3DD_TEST_REFERENCE": "r" });
        let measure = Measure {
            commit: "c",
            settings: &settings,
            machine: &json!({}),
            machine_facts: &json!({}),
            now: "2026-12-08T10:00:00Z",
        };
        Control::judged(&FRAME, "f", envelope, &measure)
    }

    /// A control of the bench, its reference its head, of the measure's day, serves; another
    /// reference or another day does not.
    #[test]
    fn a_control_serves_its_measure_only() {
        assert!(matches!(
            judged(&envelope("h", "2026-12-08T09:00:00Z")),
            Control::Passed { .. }
        ));
        let other_reference = judged(&envelope("r", "2026-12-08T09:00:00Z"));
        assert!(other_reference.missing_because().is_some());
        let other_day = judged(&envelope("h", "2026-12-07T09:00:00Z"));
        assert!(other_day.missing_because().is_some());
    }
}
