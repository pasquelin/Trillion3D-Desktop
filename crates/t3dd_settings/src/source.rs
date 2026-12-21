//! A source of values in the form the registry holds it: what a file gives once its syntax
//! and its meaning are read (off the frame, by a background task), and what the registry
//! swaps in one move (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/167-reglages-lire-sans-cout.md` §3.10, §3.11). The syntax of the files is in
//! the module `file`; here, only typed tables.

use core::fmt::Write as _;

use t3dd_base::{ErrorCode, NameKey, TrackId};
use t3dd_collections::ContentHash;

use crate::address::UserProfileId;
use crate::codes;
use crate::fact::FactValue;
use crate::index::{DeclIndex, Lookup, SettingKey};
use crate::registry::shape::CompiledShape;
use crate::value::SettingValue;

/// A place in a text: line and column, from 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct FilePosition {
    /// The line.
    pub line: u32,
    /// The column.
    pub column: u32,
}

/// Which source of the registry a file feeds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FileLayer {
    /// The file of the person for all the projects on this computer, outside every project
    /// (`setting.all_projects_file`): values and choices of profiles only.
    AllProjects,
    /// `settings/project.toml`.
    Project,
    /// `settings/platforms/<name>.toml`.
    Platform(NameKey),
    /// A file of profiles shipped with the engine or a module: replaced, never edited.
    EngineProfiles,
    /// A file of profiles of the project.
    ProjectProfiles,
    /// The file of the user.
    User,
    /// The file of one user profile.
    UserProfile(UserProfileId),
    /// The table of settings of the root document of the scene of a track.
    Scene(TrackId),
    /// A file given on the command line: the session.
    Session,
}

/// Where a file comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileOrigin {
    /// The source it feeds.
    pub layer: FileLayer,
    /// Its logical path, as the provenance gives it.
    pub path: Box<str>,
    /// The hash of its content: a file saved unchanged changes nothing.
    pub content: ContentHash,
}

/// A value of an entry: a value, or `auto`, the rule of a derived default at this position.
#[derive(Clone, PartialEq, Debug)]
pub enum EntryValue {
    /// A value.
    Value(SettingValue),
    /// The rule of the derived default.
    Auto,
}

/// Where a value of a source was posed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ValueOrigin {
    /// Not said: a value built in code (a test, an engine table).
    #[default]
    Code,
    /// A line of the file of its source.
    File(FilePosition),
    /// A command, by its invocation.
    Invocation(u64),
    /// An argument of the command line, by its rank.
    Argument(u32),
}

impl ValueOrigin {
    /// Its place in its file; no place (line 0, column 0) for a value given otherwise.
    pub fn place(self) -> FilePosition {
        match self {
            ValueOrigin::File(place) => place,
            _ => FilePosition::default(),
        }
    }
}

/// An entry of a source.
#[derive(Clone, PartialEq, Debug)]
pub struct SourceEntry {
    /// Its value.
    pub value: EntryValue,
    /// Where it was posed.
    pub origin: ValueOrigin,
}

/// An entry of a file.
#[derive(Clone, PartialEq, Debug)]
pub struct FileEntry {
    /// The setting.
    pub key: SettingKey,
    /// Its value.
    pub value: EntryValue,
    /// Where it is written.
    pub at: FilePosition,
}

/// A profile written in a file (`[profiles.<selector>.<name>]`).
#[derive(Clone, PartialEq, Debug)]
pub struct ProfileDef {
    /// The selector that chooses it.
    pub selector: SettingKey,
    /// Its name.
    pub name: NameKey,
    /// Its parent, whose values lie under its own.
    pub extends: Option<NameKey>,
    /// For a free profile: the free profiles it comes after, on the settings both set.
    pub after: Vec<NameKey>,
    /// Its values.
    pub values: Vec<FileEntry>,
    /// Where it is written.
    pub at: FilePosition,
    /// Where it is written inline, when it is: it reads, but an edit refuses it, and the dry run
    /// of an edit refuses it alike (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
    pub inline: Option<InlineWriting>,
}

/// The first table on the way to a profile that a file writes inline (`<part> = { … }`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InlineWriting {
    /// The section, its keys joined by `.`, up to the table written inline.
    pub section: Box<str>,
    /// The key of the table written inline.
    pub part: Box<str>,
}

/// A test of a condition of a platform file on a fact.
#[derive(Clone, PartialEq, Debug)]
pub enum ConditionTest {
    /// The fact equals this value.
    Equals(FactValue),
    /// The fact is a number within these bounds, inclusive.
    Within {
        /// The least value.
        min: Option<f64>,
        /// The greatest value.
        max: Option<f64>,
    },
}

/// A condition of a platform file (`[match]`).
#[derive(Clone, PartialEq, Debug)]
pub struct FileCondition {
    /// The fact.
    pub fact: Box<str>,
    /// The test.
    pub test: ConditionTest,
    /// Where it is written.
    pub at: FilePosition,
}

/// A limit of a platform file (`[limits]`): it narrows the bounds of a setting on the device,
/// for every source.
#[derive(Clone, PartialEq, Debug)]
pub struct FileLimit {
    /// The setting.
    pub key: SettingKey,
    /// The least value.
    pub min: Option<SettingValue>,
    /// The greatest value.
    pub max: Option<SettingValue>,
    /// Where it is written.
    pub at: FilePosition,
}

/// An error of a file, with its place: one per sort of fault of a wrong entry, the file read to
/// its end. The further faults of the same sort, at other items of the same list, are kept
/// compact beside it, their text written only when a report is.
#[derive(Clone, PartialEq, Debug)]
pub struct FileError {
    /// The stable code.
    pub code: ErrorCode,
    /// Where.
    pub at: FilePosition,
    /// What, for a person.
    pub message: Box<str>,
    /// The setting whose entry is refused, when the error is one entry's: what a caller names
    /// the refusal by, never read back from the message.
    pub key: Option<SettingKey>,
    /// The rank of the item of a list this fault is at, when it is one.
    pub element: Option<u32>,
    /// The further faults of the same entry with the same sort as this one (the same error,
    /// what is admitted, the same path under the item), at other items: their code, text and
    /// path are this one's, but for the item. Empty for any other.
    pub further: Vec<ElementFault>,
}

/// A further fault of a list, of the same sort as the first fault its error keeps: its item and
/// its place, twelve bytes, no text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ElementFault {
    /// The rank of its item in the list.
    pub rank: u32,
    /// Where.
    pub at: FilePosition,
}

impl FileError {
    /// An error of the whole file, at its start (line 1, column 1): no entry, no item, no
    /// further fault.
    pub(crate) fn at_start(code: ErrorCode, message: impl Into<Box<str>>) -> Self {
        Self::of_entry(
            code,
            FilePosition { line: 1, column: 1 },
            message.into(),
            None,
        )
    }

    /// An error at no place of a text: line 0, column 0 ([`FilePosition::default`]), which no text
    /// has, its places counting from 1. What is refused is not written in a file: a copy refused
    /// for its name, a combination of values, a shape not compiled. No entry, no item, no further
    /// fault.
    pub(crate) fn unplaced(code: ErrorCode, message: impl Into<Box<str>>) -> Self {
        Self::of_entry(code, FilePosition::default(), message.into(), None)
    }

    /// An error at a place of a file, of `code` at `at`: of the entry of `key` when it is one's;
    /// `None` for a fault of the text, or a name the registry does not know. No item, no further
    /// fault.
    pub fn of_entry(
        code: ErrorCode,
        at: FilePosition,
        message: Box<str>,
        key: Option<SettingKey>,
    ) -> Self {
        Self {
            code,
            at,
            message,
            key,
            element: None,
            further: Vec::new(),
        }
    }

    /// Writes the text of each further fault, in order, with its place: the text of this fault,
    /// said of its own item. The one writing of these texts, which each report of the errors of a
    /// file calls, so that each fault has its line there; nothing is written while a file is read.
    pub fn write_further(&self, each: &mut dyn FnMut(FilePosition, &str)) {
        let Some(first) = self.element else {
            return;
        };
        let mut text = String::new();
        for fault in &self.further {
            text.clear();
            let _ = write!(
                text,
                "item {}, the same fault as item {first}: {}",
                fault.rank, self.message
            );
            each(fault.at, &text);
        }
    }
}

/// An entry of a domain of a module absent from the project: kept in the file, not
/// applied, applied again once the module is added.
#[derive(Clone, PartialEq, Debug)]
pub struct KeptEntry {
    /// The name, as written.
    pub name: Box<str>,
    /// Where.
    pub at: FilePosition,
}

/// A file, read: syntax and meaning, every entry typed and named by key.
#[derive(Clone, PartialEq, Debug)]
pub struct ParsedSettingsFile {
    /// Where it comes from.
    pub origin: FileOrigin,
    /// The values (`[values]`) and the choices of profiles (`[select]`): a choice is a value
    /// of a selector.
    pub values: Vec<FileEntry>,
    /// The order of the platforms (`[platforms] order`), in the file of the project.
    pub platform_order: Option<Vec<NameKey>>,
    /// The profiles.
    pub profiles: Vec<ProfileDef>,
    /// The conditions of a platform file.
    pub conditions: Vec<FileCondition>,
    /// The limits of a platform file.
    pub limits: Vec<FileLimit>,
    /// The entries of modules absent from the project, kept.
    pub kept: Vec<KeptEntry>,
    /// The errors.
    pub errors: Vec<FileError>,
    /// Whether the file could not be read as settings at all (its text not read, not of the
    /// format, of a newer engine): nothing of it applies, its one error says why.
    pub whole_refused: bool,
}

impl ParsedSettingsFile {
    /// An empty file from `origin`.
    pub fn new(origin: FileOrigin) -> Self {
        Self {
            origin,
            values: Vec::new(),
            platform_order: None,
            profiles: Vec::new(),
            conditions: Vec::new(),
            limits: Vec::new(),
            kept: Vec::new(),
            errors: Vec::new(),
            whole_refused: false,
        }
    }

    /// A file of `origin` that could not be read as settings at all: its one error, of `code` at
    /// its start, says why.
    pub fn refused_whole(origin: FileOrigin, error: FileError) -> Self {
        let mut parsed = Self::new(origin);
        parsed.errors.push(error);
        parsed.whole_refused = true;
        parsed
    }

    /// Adds the entry `name = value`, named through `index`: a name of an absent module is
    /// kept, an unknown name is an error at its place.
    pub fn push_value(
        &mut self,
        index: &DeclIndex,
        name: &str,
        value: EntryValue,
        at: FilePosition,
    ) {
        match index.lookup(name) {
            Lookup::Found { key, .. } => self.values.push(FileEntry { key, value, at }),
            Lookup::ModuleAbsent(_) => self.kept.push(KeptEntry {
                name: Box::from(name),
                at,
            }),
            Lookup::Unknown => self.errors.push(FileError::of_entry(
                codes::UNKNOWN,
                at,
                Box::from(name),
                None,
            )),
        }
    }
}

/// A source in the form the registry holds it: its values sorted by key, its profiles, its
/// conditions and limits. Swapped in one move by the settings task; the former one leaves to
/// be freed off the frame.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct SourceSnapshot {
    /// The file it was read from.
    pub origin: Option<FileOrigin>,
    /// The values, sorted by key, one per key.
    pub values: Vec<(SettingKey, SourceEntry)>,
    /// The order of the platforms, from the file of the project.
    pub platform_order: Option<Vec<NameKey>>,
    /// The profiles.
    pub profiles: Vec<ProfileDef>,
    /// The conditions of a platform file.
    pub conditions: Vec<FileCondition>,
    /// The limits of a platform file, sorted by key.
    pub limits: Vec<FileLimit>,
}

impl SourceSnapshot {
    /// The entry of `key`.
    pub fn get(&self, key: SettingKey) -> Option<&SourceEntry> {
        crate::registry::sorted_get(&self.values, key)
    }

    /// The entry of `key`, to change: the same search as `get`.
    pub(crate) fn get_mut(&mut self, key: SettingKey) -> Option<&mut SourceEntry> {
        crate::registry::sorted_at(&self.values, key)
            .and_then(|at| self.values.get_mut(at))
            .map(|(_, entry)| entry)
    }

    /// Whether the profiles, conditions, limits or order differ, their places in the file
    /// aside: what the registry rebuilds when it changes.
    fn shape_differs(&self, other: &Self) -> bool {
        let profile_same = |a: &ProfileDef, b: &ProfileDef| {
            a.selector == b.selector
                && a.name == b.name
                && a.extends == b.extends
                && a.after == b.after
                && a.values.len() == b.values.len()
                && a.values
                    .iter()
                    .zip(&b.values)
                    .all(|(a, b)| a.key == b.key && a.value == b.value)
        };
        let condition_same =
            |a: &FileCondition, b: &FileCondition| a.fact == b.fact && a.test == b.test;
        let limit_same =
            |a: &FileLimit, b: &FileLimit| a.key == b.key && a.min == b.min && a.max == b.max;
        self.platform_order != other.platform_order
            || !same_by(&self.profiles, &other.profiles, profile_same)
            || !same_by(&self.conditions, &other.conditions, condition_same)
            || !same_by(&self.limits, &other.limits, limit_same)
    }

    /// Whether the places of the profiles, conditions or limits in the file moved.
    fn places_differ(&self, other: &Self) -> bool {
        !self
            .profiles
            .iter()
            .flat_map(profile_places)
            .eq(other.profiles.iter().flat_map(profile_places))
            || !self
                .conditions
                .iter()
                .map(|condition| condition.at)
                .eq(other.conditions.iter().map(|condition| condition.at))
            || !self
                .limits
                .iter()
                .map(|limit| limit.at)
                .eq(other.limits.iter().map(|limit| limit.at))
    }
}

/// The places of a profile and of its values.
fn profile_places(profile: &ProfileDef) -> impl Iterator<Item = FilePosition> + '_ {
    core::iter::once(profile.at).chain(profile.values.iter().map(|entry| entry.at))
}

/// Whether two lists hold the same items, two by two, as `same` compares them.
fn same_by<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// A source ready to swap: the new snapshot, and the settings whose entry changed, computed
/// off the frame.
#[derive(Clone, PartialEq, Debug)]
pub struct PreparedSource {
    /// The source it replaces.
    pub layer: FileLayer,
    /// The new content.
    pub snapshot: SourceSnapshot,
    /// The settings whose entry differs from the former content, sorted.
    pub changed: Vec<SettingKey>,
    /// Whether profiles, conditions, limits or the order of the platforms changed: the
    /// registry then rebuilds what depends on them.
    pub shape_changed: bool,
    /// Whether, the shape the same, the lines of its profiles, conditions or limits moved:
    /// the registry then reads their places again, and nothing else.
    pub moved: bool,
    /// The shape of the files once this one is in, compiled off the frame by the
    /// `ProfileCompiler` of the task that reads the files: what the settings task swaps in.
    pub shape: Option<Box<CompiledShape>>,
    /// The errors of the file, kept for `setting.file.check`.
    pub errors: Vec<FileError>,
    /// The entries of absent modules, kept.
    pub kept: Vec<KeptEntry>,
    /// Whether the file could not be read as settings at all: nothing of it applies.
    pub whole_refused: bool,
    /// For a file of the session, each setting it gives a list, sorted, with the path of the
    /// file, made off the frame: the swap moves the path of each list it poses into the table
    /// of the files of the lists of the session, without a copy. Empty for any other source.
    pub(crate) session_lists: Vec<(SettingKey, Box<str>)>,
}

impl PreparedSource {
    /// A source of `layer` with nothing in it.
    pub fn empty(layer: FileLayer) -> Self {
        Self {
            layer,
            snapshot: SourceSnapshot::default(),
            changed: Vec::new(),
            shape_changed: false,
            moved: false,
            shape: None,
            errors: Vec::new(),
            kept: Vec::new(),
            whole_refused: false,
            session_lists: Vec::new(),
        }
    }
}

/// Compares a file read to the content its source holds, off the frame: the settings task
/// then recomputes only what changed. Two entries of one key in a file: the later is an
/// error, the earlier holds.
pub fn prepare_source(old: &SourceSnapshot, new: ParsedSettingsFile) -> PreparedSource {
    let ParsedSettingsFile {
        origin,
        values,
        platform_order,
        profiles,
        conditions,
        mut limits,
        kept,
        mut errors,
        whole_refused,
    } = new;
    let layer = origin.layer;
    let mut sorted: Vec<(SettingKey, SourceEntry)> = Vec::with_capacity(values.len());
    let mut written = values;
    written.sort_by_key(|entry| (entry.key, entry.at));
    for entry in written {
        if sorted.last().is_some_and(|(key, _)| *key == entry.key) {
            errors.push(FileError::of_entry(
                codes::FILE_INVALID,
                entry.at,
                Box::from("the setting is given twice"),
                Some(entry.key),
            ));
            continue;
        }
        sorted.push((
            entry.key,
            SourceEntry {
                value: entry.value,
                origin: ValueOrigin::File(entry.at),
            },
        ));
    }
    limits.sort_by_key(|limit| (limit.key, limit.at));
    // Two limits of one key (a former name beside the current one): the later is an error, the
    // earlier holds, as for a value; the limits of two platforms still narrow each other.
    limits.dedup_by(|later, earlier| {
        let twice = later.key == earlier.key;
        if twice {
            errors.push(FileError::of_entry(
                codes::FILE_INVALID,
                later.at,
                Box::from("the limit of the setting is given twice"),
                Some(later.key),
            ));
        }
        twice
    });
    // A list is the only value the cap of every list refuses: the only one whose file the
    // session keeps.
    let session_lists = if layer == FileLayer::Session {
        sorted
            .iter()
            .filter(|(_, entry)| matches!(entry.value, EntryValue::Value(SettingValue::List(_))))
            .map(|(key, _)| (*key, origin.path.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let snapshot = SourceSnapshot {
        origin: Some(origin),
        values: sorted,
        platform_order,
        profiles,
        conditions,
        limits,
    };
    let changed = changed_keys(&old.values, &snapshot.values);
    let shape_changed = snapshot.shape_differs(old);
    let moved = !shape_changed && snapshot.places_differ(old);
    PreparedSource {
        layer,
        snapshot,
        changed,
        shape_changed,
        moved,
        shape: None,
        errors,
        kept,
        whole_refused,
        session_lists,
    }
}

/// The keys whose value differs between two sorted tables (the origin of an entry is not a
/// difference).
fn changed_keys(
    old: &[(SettingKey, SourceEntry)],
    new: &[(SettingKey, SourceEntry)],
) -> Vec<SettingKey> {
    let mut changed = Vec::new();
    let (mut a, mut b) = (old.iter().peekable(), new.iter().peekable());
    loop {
        match (a.peek(), b.peek()) {
            (None, None) => return changed,
            (Some((key, _)), None) | (None, Some((key, _))) => {
                changed.push(*key);
                if a.peek().is_some() {
                    a.next();
                } else {
                    b.next();
                }
            }
            (Some((left, old)), Some((right, new))) => {
                if left < right {
                    changed.push(*left);
                    a.next();
                } else if right < left {
                    changed.push(*right);
                    b.next();
                } else {
                    if old.value != new.value {
                        changed.push(*left);
                    }
                    a.next();
                    b.next();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PROJECT_FILE;

    fn entry(key: u32, value: u64) -> (SettingKey, SourceEntry) {
        (
            SettingKey(key),
            SourceEntry {
                value: EntryValue::Value(SettingValue::Unsigned(value)),
                origin: ValueOrigin::Code,
            },
        )
    }

    #[test]
    fn only_changed_keys_are_listed() {
        let old = [entry(1, 10), entry(2, 20), entry(4, 40)];
        let new = [entry(1, 10), entry(2, 21), entry(3, 30)];
        assert_eq!(
            changed_keys(&old, &new),
            [SettingKey(2), SettingKey(3), SettingKey(4)]
        );
        assert!(changed_keys(&old, &old).is_empty());
    }

    #[test]
    fn a_key_given_twice_keeps_the_first() {
        let origin = FileOrigin {
            layer: FileLayer::Project,
            path: Box::from(PROJECT_FILE),
            content: ContentHash::of(b""),
        };
        let mut file = ParsedSettingsFile::new(origin);
        for (line, value) in [(3, 1), (5, 2)] {
            file.values.push(FileEntry {
                key: SettingKey(0),
                value: EntryValue::Value(SettingValue::Unsigned(value)),
                at: FilePosition { line, column: 1 },
            });
        }
        let prepared = prepare_source(&SourceSnapshot::default(), file);
        assert_eq!(prepared.snapshot.values.len(), 1);
        assert_eq!(
            prepared
                .snapshot
                .get(SettingKey(0))
                .map(|entry| &entry.value),
            Some(&EntryValue::Value(SettingValue::Unsigned(1)))
        );
        assert_eq!(prepared.errors.len(), 1);
        assert_eq!(prepared.changed, [SettingKey(0)]);
        assert!(!prepared.shape_changed);
    }

    #[test]
    fn lines_moved_are_no_change_of_shape() {
        let origin = FileOrigin {
            layer: FileLayer::Platform(t3dd_base::test_support::name_key("small")),
            path: Box::from("small.toml"),
            content: ContentHash::of(b""),
        };
        let with_limit_at = |line| {
            let mut file = ParsedSettingsFile::new(origin.clone());
            file.limits.push(FileLimit {
                key: SettingKey(0),
                min: None,
                max: Some(SettingValue::Unsigned(3)),
                at: FilePosition { line, column: 1 },
            });
            file
        };
        let held = prepare_source(&SourceSnapshot::default(), with_limit_at(3)).snapshot;
        let moved = prepare_source(&held, with_limit_at(9));
        assert!(moved.moved && !moved.shape_changed);
        let same = prepare_source(&held, with_limit_at(3));
        assert!(!same.moved && !same.shape_changed);
        let mut other = with_limit_at(3);
        other.limits[0].max = Some(SettingValue::Unsigned(4));
        let reshaped = prepare_source(&held, other);
        assert!(reshaped.shape_changed && !reshaped.moved);
    }
}
