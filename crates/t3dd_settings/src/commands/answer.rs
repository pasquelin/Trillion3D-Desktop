//! What the commands `setting.*` share (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`): the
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

use crate::address::{Address, TrackName};
use crate::codes;
use crate::commands::catalog::{SettingsCatalog, reload_word};
use crate::commands::search::SettingsSearch;
use crate::commands::service::SettingsService;
use crate::decl::{DefaultRule, ReloadTarget, Source, TakesEffect};
use crate::file::{ListCapText, ValueReader, json_value, read_command_line};
use crate::index::{DeclIndex, SettingKey};
use crate::own::RegistrySettings;
use crate::registry::SettingsRegistry;
use crate::registry::device::LimitOrigin;
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::registry::publish::PublishTarget;
use crate::registry::types::{Position, Refusal, line_refusal_text};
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

/// The error a refusal of the registry gives a command that named `name`: the name, then the
/// text of the refusal; a refusal judged line by line names its own lines.
pub(crate) fn refusal_error(
    registry: &SettingsRegistry,
    name: &str,
    refusal: &Refusal,
) -> CommandError {
    let code = refusal.code().unwrap_or(t3dd_command::codes::MODULE_ABSENT);
    let close: Vec<&str> = if let Refusal::Unknown { suggestions } = refusal {
        suggestions.iter().map(|key| registry.name(key)).collect()
    } else {
        Vec::new()
    };
    let text = refusal_text(Some(registry), refusal, &close);
    if matches!(refusal, Refusal::Judged { .. }) {
        failure(code, text)
    } else {
        failure(code, format!("{name}: {text}"))
    }
}

/// The text of a refusal, without the name of its setting: what it admits, or what to do
/// instead. One text for the commands and the refusals of the freeze; `close` are the names
/// close to an unknown one; without `registry` (the freeze), a platform is named by its rank.
/// Made only for a refusal.
pub(crate) fn refusal_text(
    registry: Option<&SettingsRegistry>,
    refusal: &Refusal,
    close: &[&str],
) -> String {
    match refusal {
        Refusal::Unknown { .. } => {
            if close.is_empty() {
                String::from("no setting of this name; setting.search finds one by its words")
            } else {
                format!("no setting of this name; close names: {}", close.join(", "))
            }
        }
        Refusal::ModuleAbsent { module } => {
            format!("a setting of the module {module}, which the project does not take")
        }
        Refusal::SourceNotAllowed { allowed } => {
            format!("this source does not give it a value; it comes from {allowed}")
        }
        Refusal::NotWritableByPlayer => {
            String::from("a shipped game writes only the settings declared for the player")
        }
        Refusal::WrongType { expected } => format!(
            "a value of another kind; it holds {}, never converted",
            kind_text(*expected)
        ),
        Refusal::OutOfRange { admitted } => {
            format!("out of its bounds; it admits {}", admitted_text(*admitted))
        }
        Refusal::NotInChoices => {
            String::from("not one of its choices; setting.describe lists them")
        }
        Refusal::ProfileUnknown => {
            String::from("no file declares this profile; setting.profile.list lists them")
        }
        Refusal::BeyondDeviceLimit {
            min,
            max,
            origin,
            value,
        } => {
            let side = |side: &Option<SettingValue>| {
                side.as_ref()
                    .map_or_else(|| String::from("-"), ToString::to_string)
            };
            let (why, reader) = match origin {
                LimitOrigin::Fact { name, value } => {
                    (format!("{name} is {value} here"), "setting.fact.list")
                }
                LimitOrigin::Platform { .. } => (
                    format!("the {} sets it", limit_origin_text(registry, origin)),
                    "setting.platform.list",
                ),
            };
            format!(
                "{value} is past what this machine allows: {why}; it admits {} to {} ({reader})",
                side(min),
                side(max)
            )
        }
        Refusal::BuildTime => String::from(
            "fixed by the build; project.build_setting.set changes the configuration of the build",
        ),
        Refusal::InvalidCombination { error } => error.to_string(),
        Refusal::Judged { refused } => refused
            .iter()
            .map(|(path, _, error)| line_refusal_text(path, error))
            .collect::<Vec<_>>()
            .join("; "),
        Refusal::TextTooLong { max } => {
            format!(
                "a text past {max} bytes ({setting})",
                setting = crate::RegistrySettings::MAX_TEXT_BYTES_NAME
            )
        }
        Refusal::ListTooLong { max } => ListCapText { max: *max }.to_string(),
        Refusal::NotPerTrack => String::from("no value per world; write it without `@`"),
        Refusal::UnknownTrack => String::from("no live world of this name or number"),
        Refusal::NotPerOutput => String::from("no value per output stage"),
        Refusal::UnknownOutput => String::from("no live output stage of this name"),
        Refusal::NotPerUser => String::from("no value per user profile"),
        Refusal::UnknownUser => {
            String::from("no live user profile of this name; setting.user.list lists them")
        }
        Refusal::ImposedByAuthority { authority } => {
            format!("imposed on this world by the world {authority}, which decides")
        }
        Refusal::AddressInvalid => crate::address::AddressInvalid.to_string(),
    }
}

/// Where a side of a limit of the device comes from: `fact memory.allowed_bytes`,
/// `platform low_end, line 12`.
pub(crate) fn limit_origin_text(
    registry: Option<&SettingsRegistry>,
    origin: &LimitOrigin,
) -> String {
    match origin {
        LimitOrigin::Fact { name, .. } => format!("fact {name}"),
        LimitOrigin::Platform { platform, at } => {
            let named = registry.and_then(|registry| {
                registry
                    .platforms
                    .iter()
                    .find(|state| state.rank == Some(*platform))
            });
            match named {
                Some(state) => format!("platform {}, line {}", state.name, at.line),
                None => format!("platform of rank {platform}, line {}", at.line),
            }
        }
    }
}

/// What a note `setting.clamped` says of the value `value` of a setting, in the context of its
/// target: what its source keeps, and the limit `side` it was brought to.
pub(crate) fn clamp_text(
    registry: &SettingsRegistry,
    (key, target): (SettingKey, Option<PublishTarget>),
    value: &SettingValue,
    side: Option<&(SettingValue, LimitOrigin)>,
) -> String {
    let mut text = String::from(registry.name(key));
    text.push_str(&target_text(target));
    if let Some((bound, origin)) = side {
        text.push_str(&format!(
            ": {value} is brought to {bound} ({}); its source keeps it",
            limit_origin_text(Some(registry), origin)
        ));
    }
    text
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

/// The refusal of an argument of the command line: its code and its message.
pub(crate) fn argument_failure(error: crate::file::ArgumentError) -> CommandError {
    failure(error.code, String::from(error.message))
}

/// The error of a file of settings that cannot be read, edited or written.
pub fn settings_file_error(error: &crate::file::SettingsFileError) -> CommandError {
    failure(error.code(), error.to_string())
}

/// The refusal of a build without the files of the author (`setting.author_files = false`), as
/// a command answers it: [`crate::file::SettingsFileError::author_files_absent`].
pub(crate) fn author_files_absent() -> CommandError {
    settings_file_error(&crate::file::SettingsFileError::author_files_absent())
}

/// The refusal of a command aimed at the source for all the projects where this host has none
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 8): its profile named.
pub(crate) fn all_projects_absent(registry: &SettingsRegistry) -> CommandError {
    failure(
        codes::ALL_PROJECTS_ABSENT,
        codes::all_projects_absent_text(registry.profile),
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
        return Err(argument_failure(error));
    }
    read.settings
        .into_iter()
        .next()
        .map(|setting| setting.value)
        .ok_or_else(|| failure(codes::WRONG_TYPE, codes::wrong_type_text(target)))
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

/// What gives `key` a value: its source, the platform, the profile, the default, or the build
/// when it compiled another value than the default.
pub(crate) fn position_text(
    registry: &SettingsRegistry,
    key: SettingKey,
    position: Position,
) -> String {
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
                // The file for all the projects lies outside the project: its path is said, so
                // that a person finds the file of a value that is not the project's.
                Source::AllProjects => registry.all_projects.origin.as_ref().map_or_else(
                    || String::from(source.as_str()),
                    |origin| format!("{}, {}", source.as_str(), origin.path),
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
        Position::Default { derived: false } => {
            let by_build = registry.info(key).is_some_and(|info| {
                matches!(info.decl.default, DefaultRule::Built { declared }
                    if declared() != info.declared)
            });
            String::from(if by_build {
                "default, by the build"
            } else {
                "default"
            })
        }
    }
}

/// The world, output stage or user profile a value is for, as an address after a name:
/// `@<world>`, `@output:<stage>`, `@user:<profile>`; empty for the common value. Written by the
/// address itself, the one writing of its form.
pub(crate) fn target_text(target: Option<PublishTarget>) -> String {
    let address = match target {
        None => Address::Common,
        Some(PublishTarget::Track(track)) => Address::Track(TrackName::Id(track)),
        Some(PublishTarget::Output(stage)) => Address::Output(stage),
        Some(PublishTarget::User(profile)) => Address::User(profile),
    };
    address.to_string()
}

/// The text of what reloads, in the words of the answers: `resource <name>`, or the schema word
/// `scene`/`module`/`host`.
pub(crate) fn reload_text(target: ReloadTarget) -> String {
    match target {
        ReloadTarget::Resource(name) => format!("resource {name}"),
        other => String::from(reload_word(other)),
    }
}

/// The words of a value that takes effect at the next step, in the answers and the manual.
pub(crate) const NEXT_STEP_TEXT: &str = "next step";

/// The words of a value that takes effect when the host restarts, in the answers and the
/// manual.
pub(crate) const RESTART_TEXT: &str = "restart of the program";

/// The words of a value fixed by the build, in the answers and the manual.
pub(crate) const BUILD_TEXT: &str = "build";

/// The words of a value that takes effect when `what` reloads, in the answers and the manual:
/// `what` is the scene, the module, or the name of a resource, its underscores said as spaces.
///
/// One allocation, of the final length; the pieces between the underscores are copied whole,
/// a space between two.
pub(crate) fn reload_effect_text(what: &str) -> String {
    let mut text = String::with_capacity(RELOAD_OF_THE.len() + what.len());
    push_reload_effect(&mut text, what);
    text
}

/// What starts the words of a reload, before what reloads; the manual writes it before a target
/// the schema does not name.
pub(crate) const RELOAD_OF: &str = "reload of ";

/// What starts the words of a reload of a target the schema names.
const RELOAD_OF_THE: &str = t3dd_base::joined_text!(RELOAD_OF, "the ");

/// Writes the words of [`reload_effect_text`] at the end of `text`, which holds room for them.
fn push_reload_effect(text: &mut String, what: &str) {
    text.push_str(RELOAD_OF_THE);
    for (at, piece) in what.split('_').enumerate() {
        if at > 0 {
            text.push(' ');
        }
        text.push_str(piece);
    }
}

/// The length of the words of [`reload_target_effect_text`] for `target`, in bytes.
pub(crate) const fn reload_target_effect_len(target: ReloadTarget) -> usize {
    match target {
        ReloadTarget::Host => RESTART_TEXT.len(),
        other => RELOAD_OF_THE.len() + reload_word(other).len(),
    }
}

/// Writes the words of [`reload_target_effect_text`] for `target` at the end of `text`, which
/// holds room for them ([`reload_target_effect_len`]).
pub(crate) fn push_reload_target_effect(text: &mut String, target: ReloadTarget) {
    match target {
        ReloadTarget::Host => text.push_str(RESTART_TEXT),
        other => push_reload_effect(text, reload_word(other)),
    }
}

/// The words of a value that takes effect when `target` reloads, in the answers, the manual and
/// the plan of a session: the restart of the program for the host, the reload of the scene, of
/// the module or of a named resource otherwise. One allocation, of the final length.
pub(crate) fn reload_target_effect_text(target: ReloadTarget) -> String {
    let mut text = String::with_capacity(reload_target_effect_len(target));
    push_reload_target_effect(&mut text, target);
    text
}

/// When a new value takes effect, in the words of the manual of the settings.
pub(crate) fn effect_text(effect: TakesEffect) -> String {
    match effect {
        TakesEffect::NextBoundary => String::from(NEXT_STEP_TEXT),
        TakesEffect::Reload { target, .. } => reload_target_effect_text(target),
        TakesEffect::Build { .. } => String::from(BUILD_TEXT),
    }
}

/// What a setting of names of the engine holds, for a person, in the answers and the manual.
pub(crate) const NAME_KEY_TEXT: &str = "name key";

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
        ScalarKind::NameKey => String::from(NAME_KEY_TEXT),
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
        if crate::address::addressed_name(name).is_some() {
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
