//! The registry of settings, through its public interface: resolution, provenance, profiles
//! and limits, the scopes per world, per output and per user, the facts and the synthetic
//! machines, the values imposed by an authority, the settings task in a steady state.

mod all_projects;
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

use t3dd_base::{HostKind, HostProfile, ModuleName, Nanos, TrackId};
use t3dd_settings::{
    DeclIndex, EntryValue, FactSet, FileEntry, FileError, FileLayer, FilePosition, FreezeReport,
    ParsedSettingsFile, PreparedSource, PublishTarget, Refusal, ReplyOutcome, SettingKey,
    SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, SettingsVersion,
    Source, SourceSnapshot, TrackDelta, VersionOut, WriteOutcome, WriteRequest, codes,
    prepare_source,
};

/// A builder of a development host with every test set.
pub fn builder(profile: HostProfile) -> SettingsBuilder {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
    builder.declare_keys(
        kit::KIT_CHANNELS,
        &kit::KIT_KEYS
            .map(name_key)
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
#[track_caller]
pub fn freeze(builder: SettingsBuilder) -> SettingsRegistry {
    frozen(builder).0
}

/// Freezes, with the report of the freeze, or fails the test.
#[track_caller]
pub fn frozen(builder: SettingsBuilder) -> (SettingsRegistry, FreezeReport) {
    match builder.freeze() {
        Ok(frozen) => frozen,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// Freezes; the judgment refuses one line of the file `path`, the line `line`, at its first
/// column.
#[track_caller]
pub fn frozen_refusing(builder: SettingsBuilder, (path, line): (&str, u32)) -> SettingsRegistry {
    let (registry, report) = frozen(builder);
    assert_eq!(
        refusals(&report.file_errors),
        [(String::from(path), codes::INVALID_COMBINATION, line, 1)]
    );
    registry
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
    setting_key(names.names(), name)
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

use t3dd_base::test_support::name_key;
pub use t3dd_settings::test_support::file_origin;
use t3dd_settings::test_support::{file_with_values, setting_key};

/// A file of `layer` with `values`, each on its own line.
pub fn file(
    registry_index: &t3dd_settings::DeclIndex,
    layer: FileLayer,
    path: &str,
    values: &[(&str, SettingValue)],
) -> ParsedSettingsFile {
    file_with_values(registry_index, file_origin(layer, path), values)
}

/// The position of line `line`, from 0.
pub fn position(line: usize) -> FilePosition {
    FilePosition {
        line: t3dd_base::saturated_u32(line + 1),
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
        .chain(swap.refused.iter().map(|(_, _, error)| error))
        .map(|error| (error.code, error.at.line))
        .collect()
}

/// A file of `layer` with `lines`, each at the line and the column it gives.
pub fn file_at(
    registry_index: &t3dd_settings::DeclIndex,
    (layer, path): (FileLayer, &str),
    lines: &[(&str, SettingValue, u32, u32)],
) -> ParsedSettingsFile {
    let mut parsed = ParsedSettingsFile::new(file_origin(layer, path));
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
    lines: impl IntoIterator<Item = &'r (Box<str>, FileLayer, FileError)>,
) -> Vec<(String, t3dd_base::ErrorCode, u32, u32)> {
    placed(lines.into_iter().map(|(path, _, error)| (path, error)))
}

/// The refusals a birth hands with its copies, each by its file, its code, its line and its
/// column: those of [`refusals`], the layer aside.
pub fn copy_refusals(
    lines: &[(Box<str>, FileError)],
) -> Vec<(String, t3dd_base::ErrorCode, u32, u32)> {
    placed(lines.iter().map(|(path, error)| (path, error)))
}

/// Each refusal by its file, its code, its line and its column.
fn placed<'r>(
    lines: impl Iterator<Item = (&'r Box<str>, &'r FileError)>,
) -> Vec<(String, t3dd_base::ErrorCode, u32, u32)> {
    lines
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

/// Asserts that the one write of `replies` is refused by the judgment of the checks.
#[track_caller]
pub fn assert_judged(replies: &[ReplyOutcome]) {
    assert!(
        matches!(
            replies,
            [ReplyOutcome::Written(Err(
                t3dd_settings::Refusal::Judged { .. }
            ))]
        ),
        "the write is refused by the judgment: {replies:?}"
    );
}

/// The one line the judgment refused to the one write of `replies`: the path of its file
/// (empty for a write, which is in no file) and its error.
#[track_caller]
pub fn the_one_line_judged(replies: &[ReplyOutcome]) -> (&str, &FileError) {
    let [ReplyOutcome::Written(Err(t3dd_settings::Refusal::Judged { refused }))] = replies else {
        panic!("the choice is refused: {replies:?}");
    };
    let [(path, _, error)] = &refused[..] else {
        panic!("one line refused: {refused:?}");
    };
    (path, error)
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
        .filter(|note| note.code == codes::INVALID_COMBINATION)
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
    t3dd_settings::test_support::named_write(source, name, value)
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
        dry_run: true,
        ..t3dd_settings::test_support::named_request(source, name, EntryValue::Value(value))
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

pub use t3dd_settings::test_support::effective_value as value;

/// The buffer `version`, a version published, carries for the world `main`.
#[track_caller]
pub fn main_delta(version: Option<SettingsVersion>) -> TrackDelta {
    let Some(mut version) = version else {
        panic!("a version");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(TrackId::MAIN)) else {
        panic!("a buffer for the world");
    };
    delta
}

/// The value of `name` in the world `world`.
pub fn in_world(registry: &SettingsRegistry, name: &str, world: &str) -> SettingValue {
    let address = t3dd_settings::Address::Track(t3dd_settings::TrackName::Named(name_key(world)));
    registry
        .effective(key(registry, name), address)
        .cloned()
        .unwrap_or_else(|| panic!("{name} has a value in {world}"))
}
