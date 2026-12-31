//! The command line (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.12): `--set name=value` (and
//! `name@track=value`), `--fact name=value`, `--settings-file path`, each also written
//! `--flag=…`. A value is read as JSON when it is JSON (`4`, `true`, `"4"`, `[1, 2]`,
//! `null`), as a text otherwise (`fast`, `24000/1001`): a text that looks like a number is
//! quoted. Its meaning is the reader of the reflection's, as for a file; an argument the
//! engine does not own is left to its host.

use core::fmt::Write as _;

use t3dd_base::{ErrorCode, JSON_EXTENSION, JSON_EXTENSION_NAME, NameKey};
use t3dd_reflect::{TextSpan, ValueEvent};

use crate::codes;
use crate::fact::fact_names::CPU_LEVELS;
use crate::fact::{CpuLevel, FactValue};
use crate::file::json::{self, JsonDocument, JsonKind};
use crate::file::meaning::{EventSink, ValueReader, ValueSyntax};
use crate::file::text::{FLOAT_64_BITS, Plain, json_string, json_value};
use crate::file::{
    AUTHOR_EXTENSION, AUTHOR_EXTENSION_NAME, AUTO, BYTE_ORDER_MARK_TEXT, LineIndex,
    exact_fact_integer, unknown_name_message,
};
use crate::index::{DeclIndex, Lookup};
use crate::own::RegistrySettings;
use crate::registry::CommandLineSetting;

/// The flag of a value of the session.
pub const SET_FLAG: &str = "--set";
/// The flag of a fact given (development).
pub const FACT_FLAG: &str = "--fact";
/// The flag of a file of settings for the session.
pub const FILE_FLAG: &str = "--settings-file";
/// Fixed (format): how deep the value of `cpu.levels` nests: an array of objects.
const LEVELS_DEPTH: usize = 2;

/// The syntax of a file named on the command line, from its extension.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsFileFormat {
    /// `.toml`: a file of the author (`values`, `select`).
    Toml,
    /// `.json`: the syntax of the player's file.
    Json,
}

/// An argument refused: the launch fails with the status 2 of the commands and this message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ArgumentError {
    /// The code.
    pub code: ErrorCode,
    /// The rank of the argument, from 0.
    pub argument: u32,
    /// What, with the range admitted when a value is refused.
    pub message: Box<str>,
}

impl ArgumentError {
    /// The refusal of a file of the author by a build without them (`setting.author_files =
    /// false`), at the argument `argument`: the one writing of its code and its text.
    pub(crate) fn author_files_absent(argument: u32) -> Self {
        Self {
            code: codes::AUTHOR_FILES_ABSENT,
            argument,
            message: Box::from(codes::AUTHOR_FILES_ABSENT_TEXT),
        }
    }
}

/// A file of settings named on the command line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SettingsFileArgument {
    /// Its path, as given.
    pub path: Box<str>,
    /// Its syntax.
    pub format: SettingsFileFormat,
    /// The rank of the argument.
    pub argument: u32,
}

/// What the command line gives the registry.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CommandLineRead {
    /// The values of the session, in the order of the arguments.
    pub settings: Vec<CommandLineSetting>,
    /// The facts given, in order.
    pub facts: Vec<(Box<str>, FactValue)>,
    /// The files of settings, in order.
    pub files: Vec<SettingsFileArgument>,
    /// The arguments refused.
    pub errors: Vec<ArgumentError>,
}

/// The syntax of the file `path`, by its extension, case ignored: `.toml` or `.json`, nothing
/// else; the engine never guesses a format from the content. A build without the files of the
/// author refuses `.toml`.
pub fn settings_file_format(
    path: &str,
    argument: u32,
) -> Result<SettingsFileFormat, ArgumentError> {
    let extension = path
        .rsplit_once('.')
        .filter(|(stem, rest)| !stem.is_empty() && !rest.contains(['/', '\\']))
        .map(|(_, extension)| extension);
    match extension {
        Some(extension) if extension.eq_ignore_ascii_case(JSON_EXTENSION_NAME) => {
            Ok(SettingsFileFormat::Json)
        }
        Some(extension) if extension.eq_ignore_ascii_case(AUTHOR_EXTENSION_NAME) => {
            if cfg!(feature = "author-files") {
                Ok(SettingsFileFormat::Toml)
            } else {
                Err(ArgumentError::author_files_absent(argument))
            }
        }
        _ => Err(ArgumentError {
            code: codes::FILE_FORMAT_UNKNOWN,
            argument,
            message: format!(
                "{path}: a file of settings ends in {AUTHOR_EXTENSION} or {JSON_EXTENSION}"
            )
            .into_boxed_str(),
        }),
    }
}

/// Reads the arguments of the engine in `arguments`, the others left to the host.
pub fn read_command_line(
    arguments: &[&str],
    index: &DeclIndex,
    own: &RegistrySettings,
) -> CommandLineRead {
    let mut read = CommandLineRead::default();
    let mut values = ValueReader::of_many(index, own);
    let mut at = 0;
    while at < arguments.len() {
        let rank = t3dd_base::saturated_u32(at);
        let argument = arguments[at];
        let Some((flag, inline)) = [SET_FLAG, FACT_FLAG, FILE_FLAG]
            .into_iter()
            .find_map(|flag| flag_value(argument, flag).map(|inline| (flag, inline)))
        else {
            at += 1;
            continue;
        };
        let given = match inline {
            Some(given) => given,
            None => {
                at += 1;
                match arguments.get(at) {
                    Some(given) => *given,
                    None => {
                        read.errors.push(ArgumentError {
                            code: codes::ARGUMENT_INVALID,
                            argument: rank,
                            message: format!("{flag} needs a value").into_boxed_str(),
                        });
                        break;
                    }
                }
            }
        };
        at += 1;
        let outcome = match flag {
            SET_FLAG => {
                read_set(given, rank, &mut values, own).map(|setting| read.settings.push(setting))
            }
            FACT_FLAG => read_fact(given, rank).map(|fact| read.facts.push(fact)),
            _ => settings_file_format(given, rank).map(|format| {
                read.files.push(SettingsFileArgument {
                    path: Box::from(given),
                    format,
                    argument: rank,
                });
            }),
        };
        if let Err(error) = outcome {
            read.errors.push(error);
        }
    }
    read
}

/// The value of `argument` when it is `flag`: `Some(None)` for the flag alone, its value
/// following; `Some(Some(value))` for `flag=value`.
pub fn flag_value<'a>(argument: &'a str, flag: &str) -> Option<Option<&'a str>> {
    let rest = argument.strip_prefix(flag)?;
    if rest.is_empty() {
        return Some(None);
    }
    rest.strip_prefix(ASSIGN).map(Some)
}

/// What joins a name to its value: `name=value`, on the command line and in the table of the
/// synthetic machines.
pub(crate) const ASSIGN: char = '=';

/// `name=value`, split at the first `=`.
fn split_assignment(given: &str, argument: u32) -> Result<(&str, &str), ArgumentError> {
    given
        .split_once(ASSIGN)
        .filter(|(name, _)| !name.is_empty())
        .ok_or_else(|| ArgumentError {
            code: codes::ARGUMENT_INVALID,
            argument,
            message: format!("{given}: a value is written `name=value`").into_boxed_str(),
        })
}

/// The first token of a value read as JSON, and its text: the whole value when it is a
/// scalar.
fn first_token(document: Option<&JsonDocument>) -> Option<(JsonKind, &str)> {
    let document = document?;
    let token = document.tokens.first()?;
    Some((token.kind, document.text(token)))
}

/// Reads `--set name=value`.
fn read_set(
    given: &str,
    argument: u32,
    values: &mut ValueReader<'_>,
    own: &RegistrySettings,
) -> Result<CommandLineSetting, ArgumentError> {
    let (target, text) = split_assignment(given, argument)?;
    let index = values.index();
    let name = crate::address::bare_name(target);
    let refused = |code, message: String| ArgumentError {
        code,
        argument,
        message: message.into_boxed_str(),
    };
    let key = match index.lookup(name) {
        Lookup::Found { key, .. } => key,
        Lookup::ModuleAbsent(module) => {
            // The code the registry gives the same entry.
            return Err(refused(
                t3dd_command::codes::MODULE_ABSENT,
                format!(
                    "{name}: a setting of the module {module}, which the project does not take"
                ),
            ));
        }
        Lookup::Unknown => {
            return Err(refused(
                codes::UNKNOWN,
                unknown_name_message(index, own, name),
            ));
        }
    };
    // A byte-order mark is no part of a value, whatever the kind of the setting.
    if text.starts_with(BYTE_ORDER_MARK_TEXT) {
        return Err(refused(
            codes::ARGUMENT_INVALID,
            format!("{target}: the value begins with a byte-order mark (U+FEFF)"),
        ));
    }
    // A value nests no deeper than a setting.
    let document = json::parse(text, index.max_value_depth()).ok();
    if let Some(span) = document
        .as_ref()
        .and_then(|document| document.out_of_range(0))
    {
        let number = text.get(span.start..span.end).unwrap_or(text);
        return Err(refused(
            codes::OUT_OF_RANGE,
            format!(
                "{target}: {number} is past the integers of 64 bits and the range of the floats"
            ),
        ));
    }
    let whole = TextSpan {
        start: 0,
        end: text.len(),
    };
    let emit = |out: &mut EventSink<'_>| match &document {
        Some(document) => document.emit(0, out),
        None => out(ValueEvent::Text(text), whole),
    };
    let is_auto = match first_token(document.as_ref()) {
        Some((JsonKind::Text, quoted)) => quoted == AUTO,
        Some(_) => false,
        None => text == AUTO,
    };
    let syntax = ValueSyntax {
        span: whole,
        is_auto,
        is_empty_table: false,
        emit: &emit,
    };
    let mut errors = Vec::new();
    let lines = LineIndex::new(text);
    match values.read(key, &syntax, (&mut errors, &lines), own.max_list_items) {
        Some(value) => Ok(CommandLineSetting {
            target: Box::from(target),
            value,
            argument,
        }),
        None => {
            let first = errors.into_iter().next();
            Err(match first {
                Some(error) => refused(error.code, format!("{target}: {}", error.message)),
                None => refused(codes::WRONG_TYPE, codes::wrong_type_text(target)),
            })
        }
    }
}

/// Reads `--fact name=value`: a boolean, a count, a real or a text; for `cpu.levels`, the
/// levels of cores, an array of objects (`[{"name": "performance", "available": 8, "max": 8,
/// "l1d_bytes": 131072, "l2_bytes": 16777216, "cores_per_l2": 4, "frame_workers": 8}]`), which
/// simulates a topology, `threads_per_core`, `available_cores` and `frame_workers` read as 0 when
/// absent; `null`, a fact absent. The one
/// reader of a fact written as text: the command line, `setting.fact.simulate` and the table of
/// the synthetic machines.
pub(crate) fn read_fact(
    given: &str,
    argument: u32,
) -> Result<(Box<str>, FactValue), ArgumentError> {
    let (name, text) = split_assignment(given, argument)?;
    if name == CPU_LEVELS {
        let value = read_levels(text).map_err(|message| ArgumentError {
            code: codes::ARGUMENT_INVALID,
            argument,
            message: format!("{CPU_LEVELS}: {message}").into_boxed_str(),
        })?;
        return Ok((Box::from(name), value));
    }
    let refused = || ArgumentError {
        code: codes::OUT_OF_RANGE,
        argument,
        message: format!(
            "{name}: {text} is past what a fact holds exactly (an integer within ±2^53, or a real)"
        )
        .into_boxed_str(),
    };
    // A fact is one scalar: nothing nests.
    let document = json::parse(text, 0).ok();
    let value = match first_token(document.as_ref()) {
        Some((JsonKind::Bool(value), _)) => FactValue::Bool(value),
        Some((JsonKind::Unsigned(value), _)) => {
            exact_fact_integer(i128::from(value)).ok_or_else(refused)?
        }
        Some((JsonKind::Int(value), _)) => {
            exact_fact_integer(i128::from(value)).ok_or_else(refused)?
        }
        Some((JsonKind::OutOfRange, _)) => return Err(refused()),
        Some((JsonKind::Float(value), _)) => FactValue::Float(value),
        Some((JsonKind::Text, quoted)) => FactValue::Text(Box::from(quoted)),
        Some((JsonKind::Null, _)) => FactValue::Absent,
        _ => FactValue::Text(Box::from(text)),
    };
    Ok((Box::from(name), value))
}

/// The text of `value` that `read_fact` reads back to the same value, after `--fact name=`
/// (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`, points
/// 55 (b) and 56 (d)): `null` for a fact absent, as it is read; a boolean, a count, a real that
/// reads back as a real, a text quoted in JSON (a text that looks like a number stays a text); the
/// levels of cores, an array of objects with every key of a level. A real that is no number
/// (infinite, not a number) has no such text: it is shown as Rust writes it, which reads back as a
/// text.
pub(crate) fn fact_text(value: &FactValue) -> String {
    let mut out = String::new();
    match value {
        FactValue::Absent => json_value(&Plain::Null, &mut out),
        FactValue::Bool(value) => json_value(&Plain::Bool(*value), &mut out),
        // Always a number, as `read_fact` reads a count: never the text a file of the player
        // gives an integer past 2⁵³, which would read back as a text.
        FactValue::Unsigned(value) => {
            let _ = write!(out, "{value}");
        }
        FactValue::Float(value) if value.is_finite() => {
            json_value(&Plain::Float(*value, FLOAT_64_BITS), &mut out);
        }
        FactValue::Float(value) => {
            // Writing into a `String` cannot fail.
            let _ = write!(out, "{value}");
        }
        FactValue::Text(text) => json_string(text, &mut out),
        FactValue::Levels(levels) => {
            let [
                name_key,
                available_key,
                max_key,
                l1d_key,
                l2_key,
                per_l2_key,
                threads_key,
                cores_key,
                frame_key,
            ] = LEVEL_KEY_NAMES;
            out.push('[');
            for (at, level) in levels.iter().enumerate() {
                if at > 0 {
                    out.push_str(", ");
                }
                out.push('{');
                json_string(name_key, &mut out);
                out.push_str(": ");
                json_string(level.name.as_str(), &mut out);
                for (key, number) in [
                    (available_key, u64::from(level.available)),
                    (max_key, u64::from(level.max)),
                    (l1d_key, level.l1d_bytes),
                    (l2_key, level.l2_bytes),
                    (per_l2_key, u64::from(level.cores_per_l2)),
                    (threads_key, u64::from(level.threads_per_core)),
                    (cores_key, u64::from(level.available_cores)),
                    (frame_key, u64::from(level.frame_workers)),
                ] {
                    out.push_str(", ");
                    json_string(key, &mut out);
                    out.push_str(": ");
                    let _ = write!(out, "{number}");
                }
                out.push('}');
            }
            out.push(']');
        }
    }
    out
}

/// The value of `cpu.levels`: an array of levels, or `null`; why not otherwise, by the rank
/// of the level and its key.
fn read_levels(text: &str) -> Result<FactValue, String> {
    let document = json::parse(text, LEVELS_DEPTH)
        .map_err(|error| format!("{} at byte {}", error.message, error.at))?;
    let Some(first) = document.tokens.first() else {
        return Err(String::from("no value"));
    };
    match first.kind {
        JsonKind::Null => return Ok(FactValue::Absent),
        JsonKind::Array => {}
        _ => {
            return Err(format!(
                "an array of levels, each with {}",
                level_keys_text()
            ));
        }
    }
    let mut levels = Vec::new();
    let mut at = 1;
    while at < first.end {
        let Some(item) = document.tokens.get(at) else {
            break;
        };
        let rank = levels.len();
        levels.push(read_level(&document, at).map_err(|fault| format!("level {rank}: {fault}"))?);
        at = item.end;
    }
    Ok(FactValue::Levels(levels.into_boxed_slice()))
}

/// Fixed (format): the keys of a level of `cpu.levels`, in the order a refusal says them. An
/// array, not a slice: the reading of a level takes it apart, one name per key, so that a key
/// added here is a key the reading reads
/// (`194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 29). The last three may
/// be left out and read as 0: `threads_per_core` and `available_cores`, which the level then does
/// not say, and `frame_workers`, the frame workers the scheduler puts on the level
/// (`001-socle-du-moteur-et-reglages/217-reglages-decision-038-les-workers-de-frame-de-chaque-niveau-de-curs.md` point 1, `004-monde-entites-et-composants` 52.8), and
/// a fact written before them stays valid; `frame_workers`, written, is at most `max`.
const LEVEL_KEY_NAMES: [&str; 9] = [
    "name",
    "available",
    "max",
    "l1d_bytes",
    "l2_bytes",
    "cores_per_l2",
    "threads_per_core",
    "available_cores",
    "frame_workers",
];

/// The keys of a level, for a refusal: `name, available, …, l2_bytes and cores_per_l2, and
/// optionally threads_per_core, available_cores and frame_workers`, made from their one list on the path of an error alone.
fn level_keys_text() -> String {
    let [head @ .., before, threads, cores, frame] = LEVEL_KEY_NAMES;
    format!(
        "{} and {before}, and optionally {threads}, {cores} and {frame}",
        head.join(", ")
    )
}

/// The level of the object at `index` of `document`, each key once, none other; the key and its
/// fault otherwise
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 42 (b)).
fn read_level(document: &JsonDocument, index: usize) -> Result<CpuLevel, String> {
    if document.tokens.get(index).map(|token| token.kind) != Some(JsonKind::Object) {
        return Err(format!("a level is an object with {}", level_keys_text()));
    }
    let [
        name_key,
        available_key,
        max_key,
        l1d_key,
        l2_key,
        per_l2_key,
        threads_key,
        cores_key,
        frame_key,
    ] = LEVEL_KEY_NAMES;
    let (mut name, mut available, mut max) = (None, None, None);
    let (mut l1d_bytes, mut l2_bytes, mut cores_per_l2) = (None, None, None);
    let (mut threads_per_core, mut available_cores, mut frame_workers) = (None, None, None);
    for member in document.entries(index) {
        let value = member.value;
        let written = document.text(member.key);
        let count = || match value.kind {
            JsonKind::Int(number) => u64::try_from(number).ok(),
            JsonKind::Unsigned(number) => Some(number),
            _ => None,
        };
        let not_a_count = || format!("`{written}`: a count, from 0");
        let units = || {
            count()
                .and_then(|number| u32::try_from(number).ok())
                .ok_or_else(|| format!("`{written}`: a count of 32 bits, from 0"))
        };
        let twice = |held: bool| {
            if held {
                Err(format!("`{written}`: written twice"))
            } else {
                Ok(())
            }
        };
        if written == name_key {
            let read = (value.kind == JsonKind::Text)
                .then(|| NameKey::new(document.text(value)).ok())
                .flatten()
                .ok_or_else(|| {
                    format!("`{written}`: a name of the engine: lowercase letters, digits and `_`")
                })?;
            twice(name.replace(read).is_some())?;
        } else if written == available_key {
            twice(available.replace(units()?).is_some())?;
        } else if written == max_key {
            twice(max.replace(units()?).is_some())?;
        } else if written == l1d_key {
            twice(
                l1d_bytes
                    .replace(count().ok_or_else(not_a_count)?)
                    .is_some(),
            )?;
        } else if written == l2_key {
            twice(l2_bytes.replace(count().ok_or_else(not_a_count)?).is_some())?;
        } else if written == per_l2_key {
            twice(cores_per_l2.replace(units()?).is_some())?;
        } else if written == threads_key {
            twice(threads_per_core.replace(units()?).is_some())?;
        } else if written == cores_key {
            twice(available_cores.replace(units()?).is_some())?;
        } else if written == frame_key {
            twice(frame_workers.replace(units()?).is_some())?;
        } else {
            return Err(format!(
                "`{written}`: not a key of a level ({})",
                level_keys_text()
            ));
        }
    }
    let missing = |key: &str| format!("`{key}`: missing");
    let level = CpuLevel {
        name: name.ok_or_else(|| missing(name_key))?,
        available: available.ok_or_else(|| missing(available_key))?,
        max: max.ok_or_else(|| missing(max_key))?,
        l1d_bytes: l1d_bytes.ok_or_else(|| missing(l1d_key))?,
        l2_bytes: l2_bytes.ok_or_else(|| missing(l2_key))?,
        cores_per_l2: cores_per_l2.ok_or_else(|| missing(per_l2_key))?,
        threads_per_core: threads_per_core.unwrap_or(0),
        available_cores: available_cores.unwrap_or(0),
        frame_workers: frame_workers.unwrap_or(0),
    };
    // A core holds its threads: never more of them than the level has units.
    if level.threads_per_core > level.max {
        return Err(format!(
            "`{threads_key}`: {}, more than the {} units of the level (`{max_key}`)",
            level.threads_per_core, level.max
        ));
    }
    // The cores said hold the units available: as many as them at most, and enough for them.
    if level.available_cores != 0 && level.cores_in_use() != level.available_cores {
        return Err(format!(
            "`{cores_key}`: {}, where {} units of {} per core take {} to {} cores",
            level.available_cores,
            level.units_in_use(),
            level.threads_per_core.max(1),
            level.fewest_cores_in_use(),
            level.units_in_use()
        ));
    }
    // The frame workers of a level take cores of it: never more than the level has.
    if level.frame_workers > level.max {
        return Err(format!(
            "`{frame_key}`: {}, more than the {} cores of the level (`{max_key}`)",
            level.frame_workers, level.max
        ));
    }
    Ok(level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact_names;

    #[test]
    fn files_are_known_by_their_extension_only() {
        assert_eq!(
            settings_file_format("a/b.JSON", 3),
            Ok(SettingsFileFormat::Json)
        );
        for path in ["a/b.yaml", "a/b", "a.d/b", ".json", "settings"] {
            match settings_file_format(path, 3) {
                Err(error) => {
                    assert_eq!(error.code, codes::FILE_FORMAT_UNKNOWN, "{path}");
                    assert_eq!(error.argument, 3);
                    // The end of the message names the two extensions; the path itself may hold
                    // one (`.json`), so a mere `contains` would prove nothing.
                    let end = format!("ends in {AUTHOR_EXTENSION} or {JSON_EXTENSION}");
                    assert!(
                        error.message.starts_with(path) && error.message.ends_with(&end),
                        "{}",
                        error.message
                    );
                }
                Ok(format) => panic!("{path} is refused, not {format:?}"),
            }
        }
        let toml = settings_file_format("b.Toml", 0);
        if cfg!(feature = "author-files") {
            assert_eq!(toml, Ok(SettingsFileFormat::Toml));
        } else {
            assert_eq!(
                toml.map_err(|error| error.code),
                Err(codes::AUTHOR_FILES_ABSENT)
            );
        }
    }

    #[test]
    fn levels_of_cores_simulate_a_topology() {
        let fact = |given| read_fact(given, 0).map(|(_, value)| value);
        let Ok(FactValue::Levels(levels)) = fact(
            "cpu.levels=[{\"name\": \"performance\", \"available\": 2, \"max\": 8, \
             \"l1d_bytes\": 131072, \"l2_bytes\": 16777216, \"cores_per_l2\": 4}, \
             {\"name\": \"efficiency\", \"available\": 4, \"max\": 4, \"l1d_bytes\": 65536, \
             \"l2_bytes\": 4194304, \"cores_per_l2\": 4}]",
        ) else {
            panic!("two levels read");
        };
        assert_eq!(levels.len(), 2);
        assert_eq!(
            (levels[0].name.as_str(), levels[0].available, levels[0].max),
            ("performance", 2, 8)
        );
        assert_eq!(
            (
                levels[1].l1d_bytes,
                levels[1].l2_bytes,
                levels[1].cores_per_l2
            ),
            (65_536, 4_194_304, 4)
        );
        assert_eq!(fact("cpu.levels=null"), Ok(FactValue::Absent));
        // Each refusal says the level, the key and the fault.
        let full = "\"available\": 1, \"max\": 1, \"l1d_bytes\": 1, \"l2_bytes\": 1, \
                    \"cores_per_l2\": 1";
        for (wrong, said) in [
            (String::from("cpu.levels=8"), "an array of levels"),
            (
                String::from("cpu.levels=[{\"name\": \"p\"}]"),
                "level 0: `available`: missing",
            ),
            (
                format!("cpu.levels=[{{\"name\": \"p\", {full}, \"speed\": 3}}]"),
                "level 0: `speed`: not a key of a level",
            ),
            (
                format!("cpu.levels=[{{\"name\": \"Not A Key\", {full}}}]"),
                "level 0: `name`: a name of the engine",
            ),
            (
                format!("cpu.levels=[{{\"name\": \"p\", {full}, \"max\": 2}}]"),
                "level 0: `max`: written twice",
            ),
            (
                String::from(
                    "cpu.levels=[{\"name\": \"p\", \"available\": -1, \"max\": 1, \
                     \"l1d_bytes\": 1, \"l2_bytes\": 1, \"cores_per_l2\": 1}]",
                ),
                "level 0: `available`: a count of 32 bits, from 0",
            ),
            (String::from("cpu.levels=[1, 2"), CPU_LEVELS),
        ] {
            let error = read_fact(&wrong, 0).err();
            assert_eq!(
                error.as_ref().map(|error| error.code),
                Some(codes::ARGUMENT_INVALID),
                "{wrong}"
            );
            assert!(
                error.is_some_and(|error| error.message.contains(said)),
                "{wrong}: {said}"
            );
        }
    }

    #[test]
    fn a_level_without_frame_workers_reads_zero() {
        // A fact written before the field: valid, the field read as 0; written, read as
        // written; written twice, refused like any key.
        let fact = |given: &str| read_fact(given, 0).map(|(_, value)| value);
        let level = "\"name\": \"p\", \"available\": 1, \"max\": 1, \"l1d_bytes\": 1, \
                     \"l2_bytes\": 1, \"cores_per_l2\": 1";
        let Ok(FactValue::Levels(without)) = fact(&format!("cpu.levels=[{{{level}}}]")) else {
            panic!("a level without the field is read");
        };
        assert_eq!(without.first().map(|level| level.frame_workers), Some(0));
        let Ok(FactValue::Levels(with)) =
            fact(&format!("cpu.levels=[{{{level}, \"frame_workers\": 1}}]"))
        else {
            panic!("a level with the field is read");
        };
        assert_eq!(with.first().map(|level| level.frame_workers), Some(1));
        // More frame workers than the cores of the level: refused, as an argument.
        let past = read_fact(
            &format!("cpu.levels=[{{{level}, \"frame_workers\": 2}}]"),
            0,
        );
        let past = past.err();
        assert_eq!(
            past.as_ref().map(|error| error.code),
            Some(codes::ARGUMENT_INVALID)
        );
        assert!(
            past.is_some_and(|error| error
                .message
                .contains("level 0: `frame_workers`: 2, more than the 1 cores of the level")),
            "the refusal says the level, the key and the bound"
        );
        let twice = read_fact(
            &format!("cpu.levels=[{{{level}, \"frame_workers\": 1, \"frame_workers\": 2}}]"),
            0,
        );
        assert!(
            twice
                .err()
                .is_some_and(|error| error.message.contains("`frame_workers`: written twice"))
        );
    }

    /// The threads per core and the cores available of a level: absent, not said (a fact written
    /// before them stays valid); written, read; past what the units of the level admit, refused
    /// by name.
    #[test]
    fn a_level_says_its_threads_per_core_or_not() {
        let read = |more: &str| {
            read_fact(
                &format!(
                    "cpu.levels=[{{\"name\": \"p\", \"available\": 5, \"max\": 8, \
                     \"l1d_bytes\": 1, \"l2_bytes\": 1, \"cores_per_l2\": 1{more}}}]"
                ),
                0,
            )
            .map_err(|error| String::from(&*error.message))
        };
        let cores = |more: &str| match read(more) {
            Ok((_, FactValue::Levels(levels))) => levels
                .first()
                .map(|level| (level.threads_per_core, level.cores_in_use())),
            other => panic!("{more}: {other:?}"),
        };
        // Not said: a unit a core. Two threads: five units take three cores at least.
        assert_eq!(cores(""), Some((0, 5)));
        assert_eq!(cores(", \"threads_per_core\": 2"), Some((2, 3)));
        assert_eq!(
            cores(", \"threads_per_core\": 2, \"available_cores\": 4"),
            Some((2, 4))
        );
        for (more, said) in [
            (
                ", \"threads_per_core\": 9",
                "level 0: `threads_per_core`: 9, more than the 8 units",
            ),
            (
                ", \"threads_per_core\": 2, \"available_cores\": 2",
                "level 0: `available_cores`: 2, where 5 units of 2 per core take 3 to 5 cores",
            ),
            (", \"available_cores\": 6", "level 0: `available_cores`: 6"),
        ] {
            let refused = read(more).err();
            assert!(
                refused.as_ref().is_some_and(|error| error.contains(said)),
                "{more}: {refused:?}"
            );
        }
    }

    #[test]
    fn facts_are_scalars() {
        let fact = |given| read_fact(given, 0).map(|(_, value)| value);
        assert_eq!(fact("os=macos"), Ok(FactValue::Text(Box::from("macos"))));
        assert_eq!(fact("cpu.available_total=8"), Ok(FactValue::Unsigned(8)));
        assert_eq!(
            fact("host.caller_may_wait=false"),
            Ok(FactValue::Bool(false))
        );
        assert_eq!(fact("a.b=0.5"), Ok(FactValue::Float(0.5)));
        assert_eq!(fact("a.b=\"8\""), Ok(FactValue::Text(Box::from("8"))));
        assert!(fact("no_value").is_err());
        // Within ±2⁵³ a negative fact is a real, exactly; past it, refused.
        assert_eq!(
            fact("a.b=-9007199254740992"),
            Ok(FactValue::Float(-9_007_199_254_740_992.0))
        );
        for past in ["a.b=-9007199254740993", "a.b=1e400"] {
            assert_eq!(
                read_fact(past, 4).map_err(|error| (error.code, error.argument)),
                Err((codes::OUT_OF_RANGE, 4)),
                "{past}"
            );
        }
    }

    #[test]
    fn a_fact_written_reads_back() {
        // Every kind of fact, written by its writer, read back by its reader, the same: a fact
        // absent, a text that looks like a number or holds what JSON escapes, a real that is
        // a whole number, the levels of cores with every key; a text with a backslash, an accent
        // that combines, a line break and quotes.
        let big = t3dd_base::test_support::name_key("big");
        let levels = FactValue::Levels(Box::new([CpuLevel {
            name: big,
            available: 3,
            max: 4,
            l1d_bytes: 65_536,
            l2_bytes: 4_194_304,
            cores_per_l2: 2,
            threads_per_core: 2,
            available_cores: 3,
            frame_workers: 3,
        }]));
        for (name, value) in [
            (fact_names::CPU_LEVEL_RATIO, FactValue::Absent),
            (CPU_LEVELS, FactValue::Absent),
            (CPU_LEVELS, levels),
            (fact_names::POWER_LOW_POWER_MODE, FactValue::Bool(true)),
            (
                fact_names::CPU_ALLOWED_UNITS,
                FactValue::Unsigned(9_007_199_254_740_992),
            ),
            (fact_names::CPU_QUOTA, FactValue::Float(1.0)),
            (fact_names::CPU_QUOTA, FactValue::Float(0.1)),
            (fact_names::OS, FactValue::Text(Box::from("8"))),
            (fact_names::OS, FactValue::Text(Box::from("null"))),
            (
                fact_names::USER_CONFIG_DIR,
                FactValue::Text(Box::from("a\\b\\Zoe\u{308}\n\"x\"")),
            ),
        ] {
            let given = format!("{name}={}", fact_text(&value));
            assert_eq!(
                read_fact(&given, 0),
                Ok((Box::from(name), value)),
                "{given}"
            );
        }
    }

    /// A count past ±2⁵³, which no fact read holds, is written as the number it is, and refused
    /// by name when it is given back. Fault seen failing: written quoted, as in a file of the
    /// player, it read back as a text, without a word.
    #[test]
    fn a_count_past_the_exact_floats_is_refused_when_given_back() {
        let written = fact_text(&FactValue::Unsigned(u64::MAX));
        assert_eq!(written, u64::MAX.to_string());
        let given = format!("{}={written}", fact_names::CPU_ALLOWED_UNITS);
        assert!(
            matches!(read_fact(&given, 0), Err(refused) if refused.code == codes::OUT_OF_RANGE),
            "{given}"
        );
    }
}
