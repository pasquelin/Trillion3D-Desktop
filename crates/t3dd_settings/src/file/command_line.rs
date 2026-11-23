//! The command line (`docs/design/reglages.md` §3.12): `--set name=value` (and
//! `name@track=value`), `--fact name=value`, `--settings-file path`, each also written
//! `--flag=…`. A value is read as JSON when it is JSON (`4`, `true`, `"4"`, `[1, 2]`,
//! `null`), as a text otherwise (`fast`, `24000/1001`): a text that looks like a number is
//! quoted. Its meaning is the reader of the reflection's, as for a file; an argument the
//! engine does not own is left to its host.

use t3dd_base::ErrorCode;
use t3dd_reflect::{TextSpan, ValueEvent};

use crate::codes;
use crate::fact::FactValue;
use crate::file::json::{self, JsonDocument, JsonKind};
use crate::file::meaning::{AUTO, EventSink, ValueReader, ValueSyntax};
use crate::file::unknown_name_message;
use crate::index::{DeclIndex, Lookup};
use crate::own::RegistrySettings;
use crate::registry::CommandLineSetting;

/// The flag of a value of the session.
const SET_FLAG: &str = "--set";
/// The flag of a fact given (development).
const FACT_FLAG: &str = "--fact";
/// The flag of a file of settings for the session.
const FILE_FLAG: &str = "--settings-file";
/// The extension of a file of the author.
const TOML_EXTENSION: &str = "toml";
/// The extension of a file of the player.
const JSON_EXTENSION: &str = "json";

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
        Some(extension) if extension.eq_ignore_ascii_case(JSON_EXTENSION) => {
            Ok(SettingsFileFormat::Json)
        }
        Some(extension) if extension.eq_ignore_ascii_case(TOML_EXTENSION) => {
            if cfg!(feature = "author-files") {
                Ok(SettingsFileFormat::Toml)
            } else {
                Err(ArgumentError {
                    code: codes::AUTHOR_FILES_ABSENT,
                    argument,
                    message: Box::from(
                        "this build reads no author file (setting.author_files = false); the player file is the only settings file",
                    ),
                })
            }
        }
        _ => Err(ArgumentError {
            code: codes::FILE_FORMAT_UNKNOWN,
            argument,
            message: format!(
                "{path}: a file of settings ends in .{TOML_EXTENSION} or .{JSON_EXTENSION}"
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
    let mut values = ValueReader::new(index);
    let mut at = 0;
    while at < arguments.len() {
        let rank = u32::try_from(at).unwrap_or(u32::MAX);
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
                            code: codes::FILE_INVALID,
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
fn flag_value<'a>(argument: &'a str, flag: &str) -> Option<Option<&'a str>> {
    let rest = argument.strip_prefix(flag)?;
    if rest.is_empty() {
        return Some(None);
    }
    rest.strip_prefix('=').map(Some)
}

/// `name=value`, split at the first `=`.
fn split_assignment(given: &str, argument: u32) -> Result<(&str, &str), ArgumentError> {
    given
        .split_once('=')
        .filter(|(name, _)| !name.is_empty())
        .ok_or_else(|| ArgumentError {
            code: codes::FILE_INVALID,
            argument,
            message: format!("{given}: a value is written `name=value`").into_boxed_str(),
        })
}

/// The JSON of a value given, when it is JSON; a value nests no deeper than a setting.
fn value_document(text: &str, depth: usize) -> Option<JsonDocument> {
    json::parse(text, depth).ok()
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
    let name = target.split_once('@').map_or(target, |(name, _)| name);
    let refused = |code, message: String| ArgumentError {
        code,
        argument,
        message: message.into_boxed_str(),
    };
    let key = match index.lookup(name) {
        Lookup::Found { key, .. } => key,
        Lookup::ModuleAbsent(module) => {
            return Err(refused(
                codes::UNKNOWN,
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
    let depth = values.max_value_depth();
    let document = value_document(text, depth);
    let whole = TextSpan {
        start: 0,
        end: text.len(),
    };
    let emit = |out: &mut EventSink<'_>| match &document {
        Some(document) => document.emit(0, out),
        None => out(ValueEvent::Text(text), whole),
    };
    let is_text = document
        .as_ref()
        .and_then(|document| document.tokens.first())
        .is_none_or(|token| token.kind == JsonKind::Text);
    let as_text = document
        .as_ref()
        .and_then(|document| document.tokens.first().map(|token| document.text(token)))
        .unwrap_or(text);
    let syntax = ValueSyntax {
        span: whole,
        is_auto: is_text && as_text == AUTO,
        is_empty_table: false,
        emit: &emit,
    };
    let mut errors = Vec::new();
    match values.read(key, &syntax, &mut errors) {
        Some(value) => Ok(CommandLineSetting {
            target: Box::from(target),
            value,
            argument,
        }),
        None => {
            let first = errors.into_iter().next();
            Err(match first {
                Some(error) => refused(error.code, format!("{target}: {}", error.message)),
                None => refused(
                    codes::WRONG_TYPE,
                    format!("{target}: a value it does not hold"),
                ),
            })
        }
    }
}

/// Reads `--fact name=value`: a boolean, a count, a real or a text.
fn read_fact(given: &str, argument: u32) -> Result<(Box<str>, FactValue), ArgumentError> {
    let (name, text) = split_assignment(given, argument)?;
    // A fact is one scalar: nothing nests.
    let document = value_document(text, 0);
    let value = match document.as_ref().and_then(|document| {
        document
            .tokens
            .first()
            .map(|token| (token.kind, document.text(token)))
    }) {
        Some((JsonKind::Bool(value), _)) => FactValue::Bool(value),
        Some((JsonKind::Unsigned(value), _)) => FactValue::Unsigned(value),
        Some((JsonKind::Int(value), _)) => match u64::try_from(value) {
            Ok(value) => FactValue::Unsigned(value),
            // A fact counts or measures: a negative one is a real.
            Err(_) => FactValue::Float(value as f64),
        },
        Some((JsonKind::Float(value), _)) => FactValue::Float(value),
        Some((JsonKind::Text, quoted)) => FactValue::Text(Box::from(quoted)),
        Some((JsonKind::Null, _)) => FactValue::Absent,
        _ => FactValue::Text(Box::from(text)),
    };
    Ok((Box::from(name), value))
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    assert!(error.message.contains(".toml") && error.message.contains(".json"));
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
    }
}
