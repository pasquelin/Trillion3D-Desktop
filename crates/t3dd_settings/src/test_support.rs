//! What the tests of this crate and of the crates that declare settings share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the origin of a file of the tests, a file that gives values, the effective common value
//! of a setting, an interned name, the key of a declared setting, the edge of the shadow
//! atlas the test sets derive, the facts of a machine's memory, a write of the session (an entry,
//! or applied to a service by name), the profile of a person, a file written by hand, the registry
//! of the sets of a crate, a builder frozen or the test failed, the facts of a synthetic machine,
//! the waits of a reload a lot said, the rows of `setting.pending.list`, a list of notes long
//! enough to meet a cap of lists, a path of the project, the settings service of a registry of
//! the tests (reglages.md amendment 43), a chain of derived defaults under a check, the entry that
//! swaps in a project file, and the frees a measure of the allocations counted (`frees_counted`,
//! reglages.md amendment 67).

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey};
use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_command::{CallSource, MemoryStorage, StoragePath, StorageRoot};
use t3dd_reflect::Reflect;

use crate::{
    Address, DeclIndex, EntryValue, FactSet, FactValue, FactView, FileLayer, FileOrigin,
    FilePosition, FreezeReport, Lookup, ParsedSettingsFile, SettingKey, SettingRef, SettingSetDecl,
    SettingTarget, SettingValue, SettingsBuilder, SettingsEntry, SettingsError, SettingsRegistry,
    Source, UserProfileId, WriteRequest,
};
use crate::{CombinationError, FieldIndex, SettingSetValue, Settings};

/// The origin of the file `path` of `layer`, its content named by its path.
pub fn file_origin(layer: FileLayer, path: &str) -> FileOrigin {
    FileOrigin {
        layer,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    }
}

/// The file of `origin` giving `values`, each on its own line from the first, named through
/// `index`.
pub fn file_with_values(
    index: &DeclIndex,
    origin: FileOrigin,
    values: &[(&str, SettingValue)],
) -> ParsedSettingsFile {
    file_with_owned_values(
        index,
        origin,
        values.iter().map(|(name, value)| (*name, value.clone())),
    )
}

/// [`file_with_values`], the values moved into the file, never copied: a list of a million
/// items, past the cap of every list.
pub(crate) fn file_with_owned_values<'a>(
    index: &DeclIndex,
    origin: FileOrigin,
    values: impl IntoIterator<Item = (&'a str, SettingValue)>,
) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(origin);
    for (line, (name, value)) in (1..).zip(values) {
        parsed.push_value(
            index,
            name,
            EntryValue::Value(value),
            FilePosition { line, column: 1 },
        );
    }
    parsed
}

/// The project file of the tests giving `values`, named through `index`.
pub fn project_file(index: &DeclIndex, values: &[(&str, SettingValue)]) -> ParsedSettingsFile {
    file_with_values(
        index,
        file_origin(FileLayer::Project, crate::PROJECT_FILE),
        values,
    )
}

/// The entry that swaps in the project file of the tests giving `values`, named through `index`,
/// its content told apart by `made`: a file whose content differs from the one held is never
/// taken as unchanged. How a running program takes new values of the settings of the project,
/// the one writing of it for the tests of every crate (core.md amendment 71).
pub fn project_swap(
    index: &DeclIndex,
    values: &[(&str, SettingValue)],
    made: u64,
) -> SettingsEntry {
    let origin = FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(crate::PROJECT_FILE),
        content: ContentHash::of(&made.to_le_bytes()),
    };
    let file = file_with_values(index, origin, values);
    SettingsEntry::SwapSource(Box::new(crate::prepare_source(
        &crate::SourceSnapshot::default(),
        file,
    )))
}

/// The registry of a `host` in development with each set of `sets` under its module, the facts
/// `facts`, and, when `values` is given, the project file of the tests giving them
/// ([`project_file`], even empty): the registry the tests of a crate that declares sets build.
pub fn registry_of_sets(
    host: HostKind,
    sets: &[(&'static str, &'static SettingSetDecl)],
    facts: FactSet,
    values: Option<&[(&str, SettingValue)]>,
) -> Result<SettingsRegistry, SettingsError> {
    let mut builder = SettingsBuilder::new(&[], host, HostProfile::Development);
    for (module, set) in sets {
        builder.add_set(ModuleName(module), set)?;
    }
    builder.add_facts(facts);
    if let Some(values) = values {
        let parsed = project_file(builder.decl_index(), values);
        builder.add_source_file(parsed);
    }
    builder.freeze().map(|(registry, _)| registry)
}

/// [`registry_of_sets`] without facts nor file, or fails the test: the registry of a test that
/// only declares sets.
#[track_caller]
pub fn frozen_sets(
    host: HostKind,
    sets: &[(&'static str, &'static SettingSetDecl)],
) -> SettingsRegistry {
    or_fail(
        registry_of_sets(host, sets, FactSet::new(), None),
        "the sets are declared and the registry freezes",
    )
}

/// Freezes `builder`, with the report of the freeze, or fails the test.
#[track_caller]
pub fn frozen(builder: SettingsBuilder) -> (SettingsRegistry, FreezeReport) {
    or_fail(builder.freeze(), "the registry freezes")
}

/// Freezes `builder`, or fails the test.
#[track_caller]
pub fn freeze(builder: SettingsBuilder) -> SettingsRegistry {
    frozen(builder).0
}

/// What a freeze gave, or the failure of the test that says `said` and names its error: the
/// one writing of it.
#[track_caller]
fn or_fail<T>(frozen: Result<T, SettingsError>, said: &str) -> T {
    match frozen {
        Ok(frozen) => frozen,
        Err(error) => panic!("{said}: {error}"),
    }
}

/// Each of `decls` is declared, and marked `admin`; the failure names it.
pub fn all_marked_admin(decls: &[Option<&crate::SettingDecl>]) {
    for &decl in decls {
        assert!(
            decl.is_some_and(|decl| decl.admin),
            "{:?} is marked admin",
            decl.map(|decl| decl.name)
        );
    }
}

/// The effective common value of `name` in `registry`; `None` when no setting has that name
/// or it has no value.
pub fn common_value(registry: &SettingsRegistry, name: &str) -> Option<SettingValue> {
    let Lookup::Found { key, .. } = registry.decl_index().lookup(name) else {
        return None;
    };
    registry.effective(key, Address::Common).cloned()
}

/// The effective common value of `name` in `registry`; panics when no setting has that name
/// or it has no value: what a test reads of a setting it declared.
pub fn effective_value(registry: &SettingsRegistry, name: &str) -> SettingValue {
    common_value(registry, name).unwrap_or_else(|| panic!("{name} has a value"))
}

/// The profile of the person `name`; panics when `name` is not a key.
pub fn user_profile(name: &str) -> UserProfileId {
    // Not `t3dd_base::test_support::name_key`: an option of the tests turns on no other.
    match NameKey::new(name) {
        Ok(key) => UserProfileId(key),
        Err(error) => panic!("{name} is a key: {error:?}"),
    }
}

/// Writes `text` at `path` of `storage`, as a person editing the file by hand; panics when the
/// storage refuses.
pub fn put_text(storage: &MemoryStorage, path: &StoragePath, text: &str) {
    if let Err(error) = storage.write(path, text.as_bytes()) {
        panic!("{} written: {error:?}", path.to_text());
    }
}

/// The text of the file at `path` of `storage`; `None` when it is absent or not UTF-8: what a
/// test reads back of a file written (reglages.md amendment 70).
pub fn text_at(storage: &MemoryStorage, path: &StoragePath) -> Option<String> {
    storage
        .read(path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

/// The name `text`, interned; panics when it does not intern.
pub fn interned(text: &str) -> NameId {
    match intern(text) {
        Ok(id) => id,
        Err(error) => panic!("the name {text} interns: {error:?}"),
    }
}

/// The key of the setting `name`, declared in `index`; panics when it is not declared.
pub fn setting_key(index: &DeclIndex, name: &str) -> SettingKey {
    match index.lookup(name) {
        Lookup::Found { key, .. } => key,
        other => panic!("{name} is declared: {other:?}"),
    }
}

/// The edge of the shadow atlas of the test sets: one pixel per mebibyte the process may use,
/// within 256 and 16 384; 2048 when the machine does not say.
pub fn atlas_edge_rule(view: &FactView<'_>) -> SettingValue {
    const MIB: u64 = 1 << 20;
    SettingValue::Unsigned(
        view.unsigned(crate::fact_names::MEMORY_ALLOWED_BYTES)
            .map_or(2_048, |bytes| (bytes / MIB).clamp(256, 16_384)),
    )
}

/// The facts of a machine whose process may use `bytes`.
pub fn memory_facts(bytes: u64) -> FactSet {
    FactSet::new().with(
        crate::fact_names::MEMORY_ALLOWED_BYTES,
        FactValue::Unsigned(bytes),
    )
}

/// The write of `value` into the setting named `name`, from `source`: the request a test makes
/// of a registry or a service by the name of a setting.
pub fn named_request(source: Source, name: &str, value: EntryValue) -> WriteRequest {
    WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value,
        source,
        dry_run: false,
    }
}

/// [`named_request`], as an entry of a batch.
pub fn named_write(source: Source, name: &str, value: EntryValue) -> SettingsEntry {
    SettingsEntry::Write(named_request(source, name, value))
}

/// Fixed (structure): the invocation of the writes of [`write_in_session`], which no command
/// makes.
const WRITE_INVOCATION: u64 = 1;

/// Writes `value` into the setting named `name` in the session of `service` ([`named_write`]),
/// then closes its pass under `commands`.
///
/// # Errors
///
/// The reply, said with `name`, when the write is not taken; the pass is then left open.
pub fn write_in_session(
    service: &mut crate::commands::SettingsService,
    commands: &t3dd_command::Registry,
    name: &str,
    value: SettingValue,
) -> Result<(), String> {
    let written = service.apply(
        WRITE_INVOCATION,
        named_write(Source::Session, name, EntryValue::Value(value)),
    );
    if !matches!(written, crate::ReplyOutcome::Written(Ok(_))) {
        return Err(format!("{name}: {written:?}"));
    }
    service.close_pass(commands);
    Ok(())
}

/// A write of the session by constant: no name to read, no text.
pub fn session_write(
    reference: SettingRef,
    address: Address,
    value: SettingValue,
) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Ref(reference, address),
        value: EntryValue::Value(value),
        source: Source::Session,
        dry_run: false,
    })
}

/// The facts of the synthetic machine named `name` ([`crate::synthetic_machines`]); a failure of
/// the test when the table has none of that name.
#[cfg(feature = "author-files")]
pub fn synthetic_facts(name: &str) -> FactSet {
    match crate::synthetic_machines()
        .into_iter()
        .find(|machine| machine.name == name)
    {
        Some(machine) => machine.facts,
        None => panic!("the synthetic machine {name}"),
    }
}

/// The waits of `target` the last lot of `service` said: each world and the value that waits.
pub fn reload_waits(
    service: &crate::commands::SettingsService,
    target: crate::ReloadTarget,
) -> Vec<(t3dd_base::TrackId, Option<u64>)> {
    service
        .pending_reloads(target)
        .iter()
        .map(|reload| {
            (
                reload.track,
                reload.value.as_ref().and_then(SettingValue::as_unsigned),
            )
        })
        .collect()
}

/// Each row `setting.pending.list` answers on `service`, as the command writes it: the name of
/// the setting and what it waits for (`resource <name>`, `module`, …).
pub fn pending_rows(service: &crate::commands::SettingsService) -> Vec<(String, String)> {
    crate::commands::pending_list(service)
        .rows
        .into_iter()
        .map(|row| (row.name, row.waits_for))
        .collect()
}

/// A list of `count` short texts, as JSON: a list value long enough to meet a cap of lists.
pub fn notes_json(count: usize) -> String {
    format!("[{}]", vec!["\"n\""; count].join(","))
}

/// The path `relative` in the project, made for a test: a text `StoragePath::new` refuses
/// (empty, a part that is empty, `.` or `..`, a backslash, a colon, a control character) stops
/// the test.
pub fn project_path(relative: &str) -> StoragePath {
    match StoragePath::new(StorageRoot::Project, relative) {
        Some(path) => path,
        None => panic!("{relative} is a path"),
    }
}

/// Fixed (structure): the number of the source of calls of the interface the settings service of
/// the tests keeps for its saves, which no test makes.
pub const TEST_SAVES_SOURCE: u32 = 7;

/// The settings service of `registry`, its compiler of the profiles that of the registry, its
/// saves on the source of calls `saves` of the interface ([`TEST_SAVES_SOURCE`] unless the test
/// needs another): the one making of the service of the tests of every crate.
pub fn test_settings_service(
    registry: SettingsRegistry,
    saves: u32,
) -> crate::commands::SettingsService {
    let compiler = registry.profile_compiler();
    crate::commands::SettingsService::new(registry, compiler, CallSource::interface(saves).id())
}

/// A chain of derived defaults under a check, for the dry runs that recompute them: `cx.half`
/// reads `cx.top`, `cx.low` reads `cx.half`, and `cx.low` stays under `cx.top`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "cx.settings", version = 1, default)]
#[settings(domain = "cx", group = none, check = chain_valid)]
pub struct ChainSettings {
    /// What the chain starts from.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 20, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub top: u32,
    /// Half of `cx.top`.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(half_of_top, reads = ["cx.top"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub half: u32,
    /// `cx.half` again: a rule that reads another rule.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(low_of_half, reads = ["cx.half"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub low: u32,
}

/// The check of the chain: its end strictly under its start.
fn chain_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(ChainSettings::LOW.field).as_unsigned(),
        set.read(ChainSettings::TOP.field).as_unsigned(),
    ) {
        (Some(low), Some(top)) if low >= top => Err(CombinationError {
            settings: &["cx.low", "cx.top"],
            reason: "the end of the chain stays under its start",
        }),
        _ => Ok(()),
    }
}

/// Two values that must differ, the high one read when the host starts: for the check of a
/// value a stronger source masks while its resolved value waits for a reload.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ap.settings", version = 1, default)]
#[settings(domain = "ap", group = none, check = apart_valid)]
pub struct ApartSettings {
    /// The low value.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub low: u32,
    /// The high value, read when the host starts.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player,
              takes_effect = reload(host, reason = "read when the host starts"))]
    pub high: u32,
}

/// The check of the pair: its two values differ.
fn apart_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match (
        set.read(ApartSettings::LOW.field).as_unsigned(),
        set.read(ApartSettings::HIGH.field).as_unsigned(),
    ) {
        (Some(low), Some(high)) if low == high => Err(CombinationError {
            settings: &["ap.low", "ap.high"],
            reason: "the two values differ",
        }),
        _ => Ok(()),
    }
}

/// A value and the least value that acts in its place, the least one a rule on the value:
/// for what a write says of the pair once the rule is resolved again.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "fl.settings", version = 1, default)]
#[settings(domain = "fl", group = none, outweighs = floor_outweighs)]
pub struct FloorRuleSettings {
    /// The value asked.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub wanted: u32,
    /// The least value that acts: 5 under a value asked of 5, none (0) from 5 up.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(floor_of_wanted, reads = ["fl.wanted"]),
              origin = "reasoning: a test", sources = "project, session", writer = player)]
    pub least: u32,
}

/// The least value of `fl.wanted`.
const FLOOR_OF_WANTED: u64 = 5;

/// `fl.least` acts in place of a `fl.wanted` under it.
fn floor_outweighs(set: &dyn SettingSetValue, field: FieldIndex) -> Option<FieldIndex> {
    let (wanted, least) = (
        FloorRuleSettings::WANTED.field,
        FloorRuleSettings::LEAST.field,
    );
    let whole = |field| set.read(field).as_unsigned();
    (field == wanted && whole(wanted)? < whole(least)?).then_some(least)
}

/// 5 under a value asked of 5, 0 from 5 up.
fn floor_of_wanted(view: &FactView<'_>) -> SettingValue {
    let wanted = view
        .setting("fl.wanted")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(if wanted < FLOOR_OF_WANTED {
        FLOOR_OF_WANTED
    } else {
        0
    })
}

/// Half of `cx.top`.
fn half_of_top(view: &FactView<'_>) -> SettingValue {
    let top = view
        .setting("cx.top")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(top / 2)
}

/// `cx.half` again.
fn low_of_half(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(
        view.setting("cx.half")
            .and_then(SettingValue::as_unsigned)
            .unwrap_or_default(),
    )
}

/// The frees a measure of the allocations counted: the `count_total` allocations it made, less
/// the `count_current` it still holds (a count past what `i64` holds saturates). The one writing
/// of the frees the tests of the settings prove absent (reglages.md amendment 67).
#[must_use]
pub fn frees_counted(count_total: u64, count_current: i64) -> i64 {
    i64::try_from(count_total)
        .unwrap_or(i64::MAX)
        .saturating_sub(count_current)
}
