//! The registry of settings, through its public interface: resolution, provenance, profiles
//! and limits, the scopes per world, per output and per user, the facts and the synthetic
//! machines, the values imposed by an authority, the settings task in a steady state.

mod allocation;
mod caused;
mod imposed;
mod judged;
mod kit;
mod machines;
mod resolution;
mod scopes;
mod sets;
mod types;
mod writes;

use t3dd_base::{HostKind, HostProfile, ModuleName, Nanos};
use t3dd_collections::ContentHash;
use t3dd_settings::{
    DeclIndex, EntryValue, FactSet, FileEntry, FileError, FileLayer, FileOrigin, FilePosition,
    ParsedSettingsFile, PreparedSource, Refusal, ReplyOutcome, SettingKey, SettingTarget,
    SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, SettingsVersion,
    Source, SourceSnapshot, VersionOut, WriteOutcome, WriteRequest, prepare_source,
};

/// A builder of a development host with every test set.
pub fn builder(profile: HostProfile) -> SettingsBuilder {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
    builder.declare_keys(
        kit::KIT_CHANNELS,
        &kit::KIT_KEYS
            .map(sets::key)
            .map(t3dd_settings::DeclaredKey::from),
    );
    for (module, set) in sets::ALL_SETS {
        if let Err(error) = builder.add_set(ModuleName(module), set) {
            panic!("the set of {module} is declared: {error}");
        }
    }
    builder
}

/// Freezes, or fails the test.
pub fn freeze(builder: SettingsBuilder) -> SettingsRegistry {
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// A registry of a development host with every test set, and `facts`.
pub fn registry_with(facts: FactSet) -> SettingsRegistry {
    let mut builder = builder(HostProfile::Development);
    builder.add_facts(facts);
    freeze(builder)
}

/// What names the settings: a registry, or the index of a builder not frozen.
pub trait Names {
    /// The index of the names.
    fn names(&self) -> &DeclIndex;
}

impl Names for SettingsRegistry {
    fn names(&self) -> &DeclIndex {
        self.decl_index()
    }
}

impl Names for DeclIndex {
    fn names(&self) -> &DeclIndex {
        self
    }
}

/// The index of the names of every test set, without a registry: what a file read before
/// the freeze names its settings with.
pub fn names() -> DeclIndex {
    builder(HostProfile::Development).decl_index().clone()
}

/// The key of `name`.
pub fn key(names: &impl Names, name: &str) -> SettingKey {
    match names.names().lookup(name) {
        t3dd_settings::Lookup::Found { key, .. } => key,
        other => panic!("{name} is declared: {other:?}"),
    }
}

/// Every effective value of `registry` at `address`, by key.
pub fn all_values(
    registry: &SettingsRegistry,
    address: t3dd_settings::Address,
) -> Vec<Option<SettingValue>> {
    (0..registry.len())
        .filter_map(|at| u32::try_from(at).ok())
        .map(|number| registry.effective(SettingKey(number), address).cloned())
        .collect()
}

/// Where a file comes from.
pub fn origin(layer: FileLayer, path: &str) -> FileOrigin {
    FileOrigin {
        layer,
        path: Box::from(path),
        content: ContentHash::of(path.as_bytes()),
    }
}

/// A file of `layer` with `values`, each on its own line.
pub fn file(
    registry_index: &t3dd_settings::DeclIndex,
    layer: FileLayer,
    path: &str,
    values: &[(&str, SettingValue)],
) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(origin(layer, path));
    for (line, (name, value)) in values.iter().enumerate() {
        parsed.push_value(
            registry_index,
            name,
            EntryValue::Value(value.clone()),
            position(line),
        );
    }
    parsed
}

/// The position of line `line`, from 0.
pub fn position(line: usize) -> FilePosition {
    FilePosition {
        line: u32::try_from(line + 1).unwrap_or(u32::MAX),
        column: 1,
    }
}

/// An entry of a file for `name`.
pub fn entry(registry: &impl Names, name: &str, value: SettingValue, line: usize) -> FileEntry {
    FileEntry {
        key: key(registry, name),
        value: EntryValue::Value(value),
        at: position(line),
    }
}

/// A source prepared from `parsed`, compared to nothing.
pub fn prepared(parsed: ParsedSettingsFile) -> Box<PreparedSource> {
    Box::new(prepare_source(&SourceSnapshot::default(), parsed))
}

/// The errors of the one swap of `replies`: code and line.
pub fn swap_errors(replies: &[ReplyOutcome]) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let [ReplyOutcome::Swapped(swap)] = replies else {
        panic!("one swap: {replies:?}");
    };
    swap.errors
        .iter()
        .chain(swap.refused.iter().map(|(_, error)| error))
        .map(|error| (error.code, error.at.line))
        .collect()
}

/// A file of `layer` with `lines`, each at the line and the column it gives.
pub fn file_at(
    registry_index: &t3dd_settings::DeclIndex,
    (layer, path): (FileLayer, &str),
    lines: &[(&str, SettingValue, u32, u32)],
) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(origin(layer, path));
    for (name, value, line, column) in lines {
        parsed.push_value(
            registry_index,
            name,
            EntryValue::Value(value.clone()),
            FilePosition {
                line: *line,
                column: *column,
            },
        );
    }
    parsed
}

/// The lines refused, each by its file, its code, its line and its column: the one reading of
/// a refusal of the judgment, whichever answer carries it.
pub fn refusals<'r>(
    lines: impl IntoIterator<Item = &'r (Box<str>, FileError)>,
) -> Vec<(String, t3dd_base::ErrorCode, u32, u32)> {
    lines
        .into_iter()
        .map(|(path, error)| {
            (
                String::from(&**path),
                error.code,
                error.at.line,
                error.at.column,
            )
        })
        .collect()
}

/// The lines the judgment of the one swap of `replies` refused.
pub fn swap_refused(replies: &[ReplyOutcome]) -> Vec<(String, t3dd_base::ErrorCode, u32, u32)> {
    let [ReplyOutcome::Swapped(swap)] = replies else {
        panic!("one swap: {replies:?}");
    };
    refusals(&swap.refused)
}

/// Swaps in `parsed` compared to `held`, the version before, which it then holds; the
/// replies of the batch.
pub fn swap_held(
    registry: &mut SettingsRegistry,
    held: &mut SourceSnapshot,
    parsed: ParsedSettingsFile,
) -> Vec<ReplyOutcome> {
    let prepared = prepare_source(held, parsed);
    held.clone_from(&prepared.snapshot);
    let (replies, _, _) = run(
        registry,
        vec![SettingsEntry::SwapSource(Box::new(prepared))],
        0,
    );
    replies
}

/// The refusals of the check of a set that `out` notes, by their text: a change no answer
/// carries (a fact, an authority) says them there.
pub fn noted_refusals(out: &VersionOut) -> Vec<&str> {
    out.notes
        .iter()
        .filter(|note| note.code == t3dd_settings::codes::INVALID_COMBINATION)
        .map(|note| &*note.message)
        .collect()
}

/// Two bounds that must stay ordered, the low one under the high one: the refusal names both
/// by their full names, `settings`.
pub fn under<T: PartialOrd>(
    low: Option<T>,
    high: Option<T>,
    settings: &'static [&'static str],
) -> Result<(), t3dd_settings::CombinationError> {
    match (low, high) {
        (Some(low), Some(high)) if low >= high => Err(t3dd_settings::CombinationError {
            settings,
            reason: "the low bound must stay under the high bound",
        }),
        _ => Ok(()),
    }
}

/// Swaps in `parsed`, compared to nothing; the errors of its swap.
pub fn swap_in(
    registry: &mut SettingsRegistry,
    parsed: ParsedSettingsFile,
) -> Vec<(t3dd_base::ErrorCode, u32)> {
    let (replies, _, _) = run(
        registry,
        vec![SettingsEntry::SwapSource(prepared(parsed))],
        0,
    );
    swap_errors(&replies)
}

/// Runs one batch of `entries` at `now`; the replies and the version.
pub fn run(
    registry: &mut SettingsRegistry,
    entries: Vec<SettingsEntry>,
    now: u64,
) -> (Vec<ReplyOutcome>, Option<SettingsVersion>, VersionOut) {
    let mut batch = SettingsBatch::new();
    batch.now = Nanos(now);
    batch.subscribed = true;
    for (invocation, entry) in entries.into_iter().enumerate() {
        batch.push(u64::try_from(invocation + 1).unwrap_or_default(), entry);
    }
    let mut out = VersionOut::new();
    let version = registry.apply_batch(&mut batch, &mut out);
    let replies = out
        .replies
        .iter()
        .map(|reply| reply.outcome.clone())
        .collect();
    (replies, version, out)
}

/// A write of `source`, by name.
pub fn write_in(source: Source, name: &str, value: EntryValue) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value,
        source,
        dry_run: false,
    })
}

/// The verdicts of a dry run of a write of `value` to `name` in `source`: planned outside the
/// settings task (`try_write`), then inside a pass; nothing is posed.
pub fn dry_runs(
    registry: &mut SettingsRegistry,
    source: Source,
    name: &str,
    value: SettingValue,
) -> [Result<WriteOutcome, Refusal>; 2] {
    let request = WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(value),
        source,
        dry_run: true,
    };
    let outside = registry.try_write(&request);
    let (replies, version, _) = run(registry, vec![SettingsEntry::Write(request)], 0);
    assert!(version.is_none(), "a dry run takes no number");
    match replies.into_iter().next() {
        Some(ReplyOutcome::Written(inside)) => [outside, inside],
        other => panic!("a write answers a write: {other:?}"),
    }
}

/// A write of the session, by name.
pub fn set(name: &str, value: SettingValue) -> SettingsEntry {
    write_in(Source::Session, name, EntryValue::Value(value))
}

/// Writes `name` in the session; the answer.
pub fn write(
    registry: &mut SettingsRegistry,
    name: &str,
    value: SettingValue,
) -> Result<WriteOutcome, Refusal> {
    let (replies, _, _) = run(registry, vec![set(name, value)], 0);
    match replies.into_iter().next() {
        Some(ReplyOutcome::Written(outcome)) => outcome,
        other => panic!("a write answers a write: {other:?}"),
    }
}

/// The effective common value of `name`.
pub fn value(registry: &SettingsRegistry, name: &str) -> SettingValue {
    registry
        .effective(key(registry, name), t3dd_settings::Address::Common)
        .cloned()
        .unwrap_or_else(|| panic!("{name} has a value"))
}

/// The value of `name` in the world `world`.
pub fn in_world(registry: &SettingsRegistry, name: &str, world: &str) -> SettingValue {
    let address =
        t3dd_settings::Address::Track(t3dd_settings::TrackName::Named(crate::sets::key(world)));
    registry
        .effective(key(registry, name), address)
        .cloned()
        .unwrap_or_else(|| panic!("{name} has a value in {world}"))
}
