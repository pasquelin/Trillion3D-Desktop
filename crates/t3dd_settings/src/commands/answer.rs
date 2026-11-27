//! What the commands `setting.*` share (`docs/design/reglages.md` §9, amendment 16): the
//! service they reach at S2, the catalogue they read anywhere, a refusal of the registry said
//! as an error of the command, a value read from the text a call gives and written back as the
//! player's file writes it, the texts of a position, a target and a kind.
//!
//! A value travels as text both ways: written as on the command line (`4`, `true`, `"fast"`,
//! `[1, 2]`, `auto`, or a plain text such as `fast` or `24000/1001`), read back as the player's
//! file writes it. One reader and one writer for the files, the command line and the commands:
//! what a command answers can be given back to it, or written in a file, as it is.

use t3dd_base::{ErrorCode, MessageTemplate};
use t3dd_command::{CommandError, ObserveCtx, Registry, published};
use t3dd_reflect::{Admitted, NumericRange};

use crate::codes;
use crate::commands::catalog::SettingsCatalog;
use crate::commands::search::SettingsSearch;
use crate::commands::service::SettingsService;
use crate::decl::{ReloadTarget, Source, TakesEffect};
use crate::file::{ValueReader, json_value, read_command_line};
use crate::index::{DeclIndex, SettingKey};
use crate::own::RegistrySettings;
use crate::registry::SettingsRegistry;
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::registry::publish::PublishTarget;
use crate::registry::types::{Position, Refusal};
use crate::source::EntryValue;
use crate::value::SettingValue;

/// The one template of the errors whose text a command builds, off the frame.
static TEXT: MessageTemplate = MessageTemplate::checked("{what}", &["what"], None, None);

/// An error of `code` whose text is built, off the frame: every command `setting.*` runs on a
/// thread of the service batch or of a job, never in a step.
pub(crate) fn failure(code: ErrorCode, text: String) -> CommandError {
    CommandError::built(code, &TEXT, text, Vec::new())
}

/// Whether the registry runs in a shipped game: only the settings of the player are written
/// there, and the facts of the machine are never simulated.
pub(crate) fn shipped(registry: &SettingsRegistry) -> bool {
    registry.profile == t3dd_base::HostProfile::ShippedGame
}

/// The error of a state the lot does not lend: never seen once the facade lends the service.
pub(crate) fn no_service() -> CommandError {
    failure(
        t3dd_command::codes::UNAVAILABLE,
        String::from(
            "the settings service is not lent to this call: the commands setting.* run in the service batch of the main track",
        ),
    )
}

/// The state `T` the facade published with the registry of commands, `what` for a person;
/// unavailable before it does.
pub(crate) fn published_or_unavailable<'r, T: core::any::Any + Send + Sync>(
    commands: &'r Registry,
    what: &str,
) -> Result<&'r T, CommandError> {
    published::<T>(commands).ok_or_else(|| {
        failure(
            t3dd_command::codes::UNAVAILABLE,
            format!(
                "the {what} of the settings is not published: the facade publishes it with the registry of commands"
            ),
        )
    })
}

/// The catalogue the facade published with the registry of commands.
pub(crate) fn catalog(commands: &Registry) -> Result<&SettingsCatalog, CommandError> {
    published_or_unavailable(commands, "catalogue")
}

/// The search the facade published with the registry of commands.
pub(crate) fn search(commands: &Registry) -> Result<&SettingsSearch, CommandError> {
    published_or_unavailable(commands, "search")
}

/// Calls `f` with the service the lot lends, to read: a command that observes, at S2.
pub(crate) fn read_service<R>(
    ctx: &ObserveCtx<'_>,
    f: impl FnOnce(&SettingsService) -> Result<R, CommandError>,
) -> Result<R, CommandError> {
    ctx.with_module_state::<SettingsService, _>(f)
        .map_err(|_| no_service())?
}

/// What a line the judgment of a change refused says: its file and its place when a file holds
/// it, then why (`docs/design/reglages.md`, amendment 19, point 47 (c)).
pub(crate) fn line_refusal_text(path: &str, error: &crate::source::FileError) -> String {
    if path.is_empty() {
        String::from(&*error.message)
    } else {
        format!(
            "{path} (line {}, column {}): {}",
            error.at.line, error.at.column, error.message
        )
    }
}

/// The error a refusal of the registry gives a command that named `name`.
pub(crate) fn refusal_error(
    registry: &SettingsRegistry,
    name: &str,
    refusal: &Refusal,
) -> CommandError {
    let code = refusal.code().unwrap_or(t3dd_command::codes::MODULE_ABSENT);
    let text = match refusal {
        Refusal::Unknown { suggestions } => {
            let close: Vec<&str> = suggestions.iter().map(|key| registry.name(key)).collect();
            if close.is_empty() {
                format!("{name}: no setting of this name; setting.search finds one by its words")
            } else {
                format!(
                    "{name}: no setting of this name; close names: {}",
                    close.join(", ")
                )
            }
        }
        Refusal::ModuleAbsent { module } => {
            format!("{name}: a setting of the module {module}, which the project does not take")
        }
        Refusal::SourceNotAllowed { allowed } => {
            format!("{name}: this source does not give it a value; it comes from {allowed}")
        }
        Refusal::NotWritableByPlayer => {
            format!("{name}: a shipped game writes only the settings declared for the player")
        }
        Refusal::WrongType { expected } => format!(
            "{name}: a value of another kind; it holds {}, never converted",
            kind_text(*expected)
        ),
        Refusal::OutOfRange { admitted } => {
            format!(
                "{name}: out of its bounds; it admits {}",
                admitted_text(*admitted)
            )
        }
        Refusal::NotInChoices => {
            format!("{name}: not one of its choices; setting.describe lists them")
        }
        Refusal::ProfileUnknown => {
            format!("{name}: no file declares this profile; setting.profile.list lists them")
        }
        Refusal::BeyondDeviceLimit { min, max, .. } => format!(
            "{name}: beyond the limit of this device ({} to {}); setting.platform.list says which file sets it",
            min.as_ref()
                .map_or_else(|| String::from("-"), ToString::to_string),
            max.as_ref()
                .map_or_else(|| String::from("-"), ToString::to_string),
        ),
        Refusal::BuildTime => format!(
            "{name}: fixed by the build; project.build_setting.set changes the configuration of the build"
        ),
        Refusal::InvalidCombination { error } => format!("{name}: {error}"),
        Refusal::Judged { refused } => refused
            .iter()
            .map(|(path, error)| line_refusal_text(path, error))
            .collect::<Vec<_>>()
            .join("; "),
        Refusal::TextTooLong { max } => {
            format!("{name}: a text past {max} bytes (setting.max_text_bytes)")
        }
        Refusal::ListTooLong { max } => {
            format!("{name}: a list past {max} items (setting.max_list_items)")
        }
        Refusal::NotPerTrack => format!("{name}: no value per world; write it without `@`"),
        Refusal::UnknownTrack => format!("{name}: no live world of this name or number"),
        Refusal::NotPerOutput => format!("{name}: no value per output stage"),
        Refusal::UnknownOutput => format!("{name}: no live output stage of this name"),
        Refusal::NotPerUser => format!("{name}: no value per user profile"),
        Refusal::UnknownUser => {
            format!("{name}: no live user profile of this name; setting.user.list lists them")
        }
        Refusal::ImposedByAuthority { authority } => {
            format!("{name}: imposed on this world by the world {authority}, which decides")
        }
        Refusal::AddressInvalid => format!("{name}: {}", crate::address::AddressInvalid),
    };
    failure(code, text)
}

/// What a field admits, for a person: `1 to 64`, `a length of 1 to 256`, `a text matching …`,
/// `a value of kind u32`.
fn admitted_text(admitted: Admitted) -> String {
    match admitted {
        Admitted::Range(NumericRange::Signed { min, max }) => format!("{min} to {max}"),
        Admitted::Range(NumericRange::Unsigned { min, max }) => format!("{min} to {max}"),
        Admitted::Range(NumericRange::Float { min, max }) => format!("{min} to {max}"),
        Admitted::Length(length) => format!("a length of {} to {}", length.min, length.max),
        Admitted::Pattern(pattern) => format!("a text matching {pattern}"),
        Admitted::Form(form) => String::from(form),
        Admitted::Kind(kind) => format!("a value of kind {}", kind.label()),
        Admitted::Nothing => String::from("what its kind holds"),
    }
}

/// The error of a file of settings that cannot be read, edited or written.
pub(crate) fn settings_file_error(error: &crate::file::SettingsFileError) -> CommandError {
    failure(error.code(), error.to_string())
}

/// What a build without the files of the author says of them.
pub(crate) const AUTHOR_FILES_ABSENT_TEXT: &str = "this build reads no author file (setting.author_files = false); the player file is the only settings file";

/// The refusal of a build without the files of the author (`setting.author_files = false`).
pub(crate) fn author_files_absent() -> CommandError {
    failure(
        codes::AUTHOR_FILES_ABSENT,
        String::from(AUTHOR_FILES_ABSENT_TEXT),
    )
}

/// Reads the value `text` of the setting `target` (`name`, `name@world`…), written as on the
/// command line: JSON when it is JSON, a plain text otherwise, `auto` for the rule of a derived
/// default. Its kind, its width and its bounds are the reader of the reflection's; the rest
/// (the source, the limits of the device, the check of the set) is the registry's.
pub(crate) fn read_value(
    index: &DeclIndex,
    own: &RegistrySettings,
    target: &str,
    text: &str,
) -> Result<EntryValue, CommandError> {
    let argument = format!("--set={target}={text}");
    let read = read_command_line(&[argument.as_str()], index, own);
    if let Some(error) = read.errors.into_iter().next() {
        return Err(failure(error.code, String::from(error.message)));
    }
    read.settings
        .into_iter()
        .next()
        .map(|setting| setting.value)
        .ok_or_else(|| {
            failure(
                codes::WRONG_TYPE,
                format!("{target}: a value it does not hold"),
            )
        })
}

/// Writes values as the player's file writes them: the text a command, a file and the command
/// line read back.
pub(crate) struct ValueTexts<'i> {
    values: ValueReader<'i>,
}

impl<'i> ValueTexts<'i> {
    /// The writer of the values of the settings of `index`.
    pub(crate) fn new(index: &'i DeclIndex) -> Self {
        Self {
            values: ValueReader::new(index),
        }
    }

    /// The text of `value`, a value of `key`; its canonical text when the setting does not
    /// hold it (never the case for a value the registry resolved).
    pub(crate) fn value(&mut self, key: SettingKey, value: &SettingValue) -> String {
        match self.values.plain(key, value) {
            Some(plain) => {
                let mut text = String::new();
                json_value(&plain, &mut text);
                text
            }
            None => value.to_string(),
        }
    }

    /// The text of an entry: `"auto"`, or its value.
    pub(crate) fn entry(&mut self, key: SettingKey, entry: &EntryValue) -> String {
        match entry {
            EntryValue::Auto => String::from("\"auto\""),
            EntryValue::Value(value) => self.value(key, value),
        }
    }
}

/// What gives a value: its source, the platform, the profile, the default.
pub(crate) fn position_text(registry: &SettingsRegistry, position: Position) -> String {
    match position {
        Position::Imposed { authority } => format!("imposed by the world {authority}"),
        Position::Direct {
            source,
            addressed,
            platform,
            auto,
        } => {
            let mut text = match source {
                Source::Platform => registry
                    .platforms
                    .iter()
                    .find(|state| state.rank == Some(platform))
                    .map_or_else(
                        || String::from("platform"),
                        |state| format!("platform {}", state.name),
                    ),
                other => String::from(other.as_str()),
            };
            if addressed {
                text.push_str(", its own entry");
            }
            if auto {
                text.push_str(", rule of the default");
            }
            text
        }
        Position::Profile { source, selector } => format!(
            "profile chosen by {} in the {}",
            registry.name(selector),
            source.as_str()
        ),
        Position::Default { derived: true } => String::from("default, by its rule"),
        Position::Default { derived: false } => String::from("default"),
    }
}

/// The world, output stage or user profile a value is for, as an address after a name:
/// `@<world>`, `@output:<stage>`, `@user:<profile>`; empty for the common value.
pub(crate) fn target_text(target: Option<PublishTarget>) -> String {
    match target {
        None => String::new(),
        Some(PublishTarget::Track(track)) => format!("@{track}"),
        Some(PublishTarget::Output(stage)) => format!("@output:{stage}"),
        Some(PublishTarget::User(profile)) => format!("@user:{profile}"),
    }
}

/// The text of what reloads.
pub(crate) fn reload_text(target: ReloadTarget) -> String {
    match target {
        ReloadTarget::Resource(name) => format!("resource {name}"),
        ReloadTarget::Scene => String::from("scene"),
        ReloadTarget::Module => String::from("module"),
        ReloadTarget::Host => String::from("host"),
    }
}

/// When a new value takes effect, in the words of the manual of the settings.
pub(crate) fn effect_text(effect: TakesEffect) -> String {
    match effect {
        TakesEffect::NextBoundary => String::from("next step"),
        TakesEffect::Reload {
            target: ReloadTarget::Host,
            ..
        } => String::from("restart of the program"),
        TakesEffect::Reload {
            target: ReloadTarget::Resource(name),
            ..
        } => format!("reload of the {}", name.replace('_', " ")),
        TakesEffect::Reload { target, .. } => format!("reload of the {}", reload_text(target)),
        TakesEffect::Build { .. } => String::from("build"),
    }
}

/// What a setting holds, for a person: `u32`, `list of text`, `optional f64`…
pub(crate) fn kind_text(kind: SettingKind) -> String {
    let scalar = match kind.scalar {
        ScalarKind::Bool => String::from("bool"),
        ScalarKind::Int { bits, signed } => format!("{}{bits}", if signed { 'i' } else { 'u' }),
        ScalarKind::Float { bits } => format!("f{bits}"),
        ScalarKind::Choice { .. } => String::from("choice"),
        ScalarKind::ColorSpace => String::from("color space"),
        ScalarKind::Rate => String::from("rate"),
        ScalarKind::Name => String::from("profile name"),
        ScalarKind::NameKey => String::from("name key"),
        ScalarKind::Vector { lanes } => format!("vector of {lanes}"),
        ScalarKind::Text => String::from("text"),
    };
    match kind.shape {
        Shape::One => scalar,
        Shape::Optional => format!("optional {scalar}"),
        Shape::List => format!("list of {scalar}"),
    }
}

/// The settings `names` and `prefix` name, in the order of the registry: each name looked up
/// (a refusal for an unknown one), then every setting under the prefix. These are common
/// values: a name with an address (`name@1`) is refused.
pub(crate) fn named_keys(
    registry: &SettingsRegistry,
    names: &[String],
    prefix: Option<&str>,
) -> Result<Vec<SettingKey>, CommandError> {
    let mut keys = Vec::with_capacity(names.len());
    for name in names {
        if name.contains('@') {
            return Err(failure(
                codes::ADDRESS_INVALID,
                format!(
                    "{name}: the call moves the common values of the session; name it without `@`"
                ),
            ));
        }
        match registry.decl_index().lookup(name) {
            crate::index::Lookup::Found { key, .. } => keys.push(key),
            crate::index::Lookup::ModuleAbsent(module) => {
                return Err(refusal_error(
                    registry,
                    name,
                    &Refusal::ModuleAbsent { module },
                ));
            }
            crate::index::Lookup::Unknown => {
                return Err(refusal_error(registry, name, &registry.unknown(name)));
            }
        }
    }
    if let Some(prefix) = prefix {
        keys.extend(
            (0..registry.len())
                .filter_map(crate::registry::key_at)
                .filter(|key| registry.name(*key).starts_with(prefix)),
        );
    }
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}

/// The refusal of a call that names neither settings, nor a prefix, nor `all`.
pub(crate) fn nothing_named() -> CommandError {
    failure(
        t3dd_command::codes::INVALID_ARGUMENTS,
        String::from("name the settings: `names`, `prefix` or `all`"),
    )
}
