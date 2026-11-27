//! The index of the names of the settings: built once, at the freeze, for the commands and
//! the files; never on the path of a read (`docs/design/reglages.md` §6). A copy of it goes to
//! the background tasks that read files, so that a parsed file names its settings by key.

use t3dd_base::{KnownModule, ModuleName, NAME_MAX_BYTES, NameKey};
use t3dd_collections::{FastMap, FastSet};

use t3dd_reflect::{FieldDesc, TypeDesc, TypeKind, ValueKind};

use crate::decl::{DefaultContext, FieldIndex, SettingDecl, SettingSetDecl};
use crate::value::SettingValue;

/// Fixed (structure): the most names an unknown name is answered with, the places of the
/// array of `Suggestions`, which allocates nothing; the greatest bound of `setting.suggestions`
/// reads it.
pub(crate) const SUGGESTIONS_MAX: u32 = 16;

/// The places of the array of `Suggestions`: `SUGGESTIONS_MAX`, as a length.
const SUGGESTION_SLOTS: usize = SUGGESTIONS_MAX as usize;

/// A setting of one registry, by number: dense, from zero, in the order the sets were added.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SettingKey(pub u32);

impl SettingKey {
    /// The number, to index a slice.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// What the index knows of one setting.
#[derive(Clone, Debug)]
struct IndexEntry {
    set: &'static SettingSetDecl,
    field: FieldIndex,
    /// For a setting per key: the rank of its key.
    slot: Option<u32>,
    module: ModuleName,
    name: Box<str>,
}

/// A setting about to enter the index.
struct Planned {
    field: FieldIndex,
    slot: Option<u32>,
    name: Box<str>,
    former: Vec<Box<str>>,
}

/// One key of a set of keys (`SettingsBuilder::declare_keys`), with the default its module
/// gives it, if any (`docs/design/reglages.md`, amendment 20).
#[derive(Clone, Debug, PartialEq)]
pub struct DeclaredKey {
    /// The key.
    pub key: NameKey,
    /// Its own default; none: the key takes the default of the declaration of its setting.
    pub default: Option<KeyDefault>,
}

impl DeclaredKey {
    /// A key without a default of its own.
    pub const fn plain(key: NameKey) -> Self {
        Self { key, default: None }
    }

    /// A key with the default `default`, given by a module.
    pub fn with_default(key: NameKey, default: KeyDefault) -> Self {
        Self {
            key,
            default: Some(default),
        }
    }
}

impl From<NameKey> for DeclaredKey {
    fn from(key: NameKey) -> Self {
        Self::plain(key)
    }
}

/// The default a module gives one key: its value, the module, and the text of the expression
/// that gives it, so that a check finds the constant it names (`Setting default (<key>):`).
/// Written by `key_default!`, which takes the value and the text from one expression.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyDefault {
    /// The value, checked at the freeze against the kind and the bounds of the setting.
    pub value: SettingValue,
    /// The module that gives it.
    pub module: ModuleName,
    /// The expression that gives it, as written: the path of a constant.
    pub text: &'static str,
}

/// The default a module gives one key, from one constant: its value and its path, taken from
/// the same tokens (`key_default!(ModuleName("your_module"), your_crate::YOUR_KEY_DEFAULT)`).
#[macro_export]
macro_rules! key_default {
    ($module:expr, $constant:path) => {
        $crate::KeyDefault {
            value: $crate::SettingType::to_value(&$constant),
            module: $module,
            text: stringify!($constant),
        }
    };
}

/// The answer to a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lookup {
    /// A setting, by its name or, `renamed`, by one of its former names.
    Found {
        /// The setting.
        key: SettingKey,
        /// Whether the name is a former name.
        renamed: bool,
    },
    /// A name of the domain of a known module that the project does not take: its settings
    /// do not exist (`command.module_absent` for a command; an entry of a file is kept).
    ModuleAbsent(ModuleName),
    /// No setting of this name.
    Unknown,
}

/// The names an unknown name is answered with: at most `SUGGESTIONS_MAX`, in order of
/// distance, then of name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Suggestions {
    keys: [SettingKey; SUGGESTION_SLOTS],
    count: u8,
}

impl Default for Suggestions {
    fn default() -> Self {
        Self {
            keys: [SettingKey(0); SUGGESTION_SLOTS],
            count: 0,
        }
    }
}

impl Suggestions {
    /// The settings proposed.
    pub fn iter(&self) -> impl Iterator<Item = SettingKey> + '_ {
        self.keys.iter().take(usize::from(self.count)).copied()
    }

    /// Whether nothing is proposed.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn push(&mut self, key: SettingKey) {
        let at = usize::from(self.count);
        if at < SUGGESTION_SLOTS && !self.keys[..at].contains(&key) {
            self.keys[at] = key;
            self.count += 1;
        }
    }
}

/// The index of the names of the settings of a registry.
#[derive(Clone, Debug, Default)]
pub struct DeclIndex {
    entries: Vec<IndexEntry>,
    names: FastMap<Box<str>, SettingKey>,
    former: FastMap<Box<str>, SettingKey>,
    directory: &'static [KnownModule],
    present: Vec<ModuleName>,
    /// The host the registry is built for: the defaults a value read from a text starts from
    /// (`docs/design/reglages.md`, amendment 14, point 10).
    host: Option<DefaultContext>,
    /// The deepest value a declared setting holds, in nested tables and lists: computed once,
    /// as each set is declared, for the readers of the files (amendment 14, point 8).
    value_depth: usize,
    /// The sets of keys, each with its keys in order and the defaults its modules give them:
    /// kept after the freeze, for the commands that describe and for a registry made again.
    key_sets: Vec<(&'static str, Box<[DeclaredKey]>)>,
}

/// Why a declaration cannot enter the index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum IndexRefusal {
    /// The name breaks the grammar.
    BadName(&'static str),
    /// Two settings, or a setting and a former name, share a name.
    Duplicate(&'static str),
}

impl DeclIndex {
    pub(crate) fn new(directory: &'static [KnownModule], host: DefaultContext) -> Self {
        Self {
            directory,
            host: Some(host),
            ..Self::default()
        }
    }

    /// The host the registry is built for: the defaults a value read from a text starts from.
    pub fn host(&self) -> Option<DefaultContext> {
        self.host
    }

    /// The deepest value a declared setting holds, in nested tables and lists (a list of
    /// vectors is 2); for a setting per key, the depth of one key.
    pub fn max_value_depth(&self) -> usize {
        self.value_depth
    }

    /// The depth of the values of the settings of `set` that enter, once, from the
    /// descriptors of the reflection.
    fn note_depth(&mut self, set: &'static SettingSetDecl, planned: &[Planned]) {
        let Some(host) = self.host else {
            return;
        };
        let desc = (set.new_default)(&host).type_desc();
        for plan in planned {
            let Some(setting) = set.settings.get(plan.field.index()) else {
                continue;
            };
            let mut at: &'static TypeDesc = desc;
            let mut found = true;
            for rank in setting.path {
                match usize::try_from(*rank)
                    .ok()
                    .and_then(|rank| at.fields.get(rank))
                {
                    Some(field) => at = field.type_desc(),
                    None => found = false,
                }
            }
            if !found {
                continue;
            }
            let mut depth = type_depth(at, 0);
            // A key of a setting per key holds one item of its list.
            if plan.slot.is_some() {
                depth = depth.saturating_sub(1);
            }
            self.value_depth = self.value_depth.max(depth);
        }
    }

    /// Adds the set of keys `name` and its `keys`, in their order.
    pub(crate) fn add_key_set(&mut self, name: &'static str, keys: &[DeclaredKey]) {
        self.key_sets.push((name, Box::from(keys)));
    }

    /// The keys of the set of keys `name`, when it is declared.
    pub(crate) fn keys_of(&self, name: &str) -> Option<&[DeclaredKey]> {
        self.key_set(self.key_set_rank(name)?)
    }

    /// The rank of the set of keys `name` among those declared: found once by its name, then
    /// read by `key_set` without a search.
    pub(crate) fn key_set_rank(&self, name: &str) -> Option<usize> {
        self.key_sets.iter().position(|(held, _)| *held == name)
    }

    /// The keys of the set of keys of rank `rank`.
    pub(crate) fn key_set(&self, rank: usize) -> Option<&[DeclaredKey]> {
        self.key_sets.get(rank).map(|(_, keys)| &**keys)
    }

    /// The sets of keys, in the order they were declared.
    pub(crate) fn key_sets(&self) -> impl Iterator<Item = (&'static str, &[DeclaredKey])> {
        self.key_sets.iter().map(|(name, keys)| (*name, &**keys))
    }

    /// The default a module gives the key of `key`, a setting per key, if any.
    pub(crate) fn key_default(&self, key: SettingKey) -> Option<&KeyDefault> {
        let keys = self.keys_of(self.decl(key)?.keys?)?;
        let slot = usize::try_from(self.key_slot(key)?).ok()?;
        keys.get(slot)?.default.as_ref()
    }

    /// Adds the settings of `set`, declared by `module`: a setting per key once per key of
    /// its set of keys, declared before. Nothing is added when one is refused.
    pub(crate) fn add_set(
        &mut self,
        module: ModuleName,
        set: &'static SettingSetDecl,
        keep: impl Fn(&SettingDecl) -> bool,
    ) -> Result<Vec<SettingKey>, IndexRefusal> {
        // Every name, current and former, with what it names: checked before anything enters.
        let mut planned: Vec<Planned> = Vec::new();
        for (rank, setting) in set.settings.iter().enumerate() {
            if !keep(setting) {
                continue;
            }
            let refused = IndexRefusal::BadName(setting.name);
            let field = FieldIndex(u16::try_from(rank).map_err(|_| refused)?);
            let Some(set_of_keys) = setting.keys else {
                if !is_setting_name(setting.name) {
                    return Err(refused);
                }
                planned.push(Planned {
                    field,
                    slot: None,
                    name: Box::from(setting.name),
                    former: setting
                        .renamed_from
                        .iter()
                        .map(|name| Box::from(*name))
                        .collect(),
                });
                continue;
            };
            let stars = setting
                .name
                .split('.')
                .filter(|segment| *segment == "*")
                .count();
            if stars != 1 || !is_setting_name(&setting.name.replace('*', "key")) {
                return Err(refused);
            }
            for (slot, declared) in self
                .keys_of(set_of_keys)
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                let slot = u32::try_from(slot).map_err(|_| refused)?;
                let key = declared.key;
                let expand = |template: &str| Box::<str>::from(template.replace('*', key.as_str()));
                let name = expand(setting.name);
                if !is_setting_name(&name) {
                    return Err(refused);
                }
                planned.push(Planned {
                    field,
                    slot: Some(slot),
                    name,
                    former: setting
                        .renamed_from
                        .iter()
                        .map(|name| expand(name))
                        .collect(),
                });
            }
        }
        let mut seen: FastSet<&str> = FastSet::default();
        for plan in &planned {
            for text in core::iter::once(&plan.name).chain(&plan.former) {
                let text: &str = text;
                if self.names.contains_key(text)
                    || self.former.contains_key(text)
                    || !seen.insert(text)
                {
                    return Err(IndexRefusal::Duplicate(declared_name(set, plan.field)));
                }
            }
        }
        drop(seen);
        self.note_depth(set, &planned);
        let mut added = Vec::with_capacity(planned.len());
        for plan in planned {
            let number = u32::try_from(self.entries.len())
                .map_err(|_| IndexRefusal::BadName(declared_name(set, plan.field)))?;
            let key = SettingKey(number);
            self.names.insert(plan.name.clone(), key);
            for former in plan.former {
                self.former.insert(former, key);
            }
            self.entries.push(IndexEntry {
                set,
                field: plan.field,
                slot: plan.slot,
                module,
                name: plan.name,
            });
            added.push(key);
        }
        if !self.present.contains(&module) {
            self.present.push(module);
        }
        Ok(added)
    }

    /// The count of settings.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the index holds no setting.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// What `name` names.
    pub fn lookup(&self, name: &str) -> Lookup {
        if let Some(key) = self.names.get(name) {
            return Lookup::Found {
                key: *key,
                renamed: false,
            };
        }
        if let Some(key) = self.former.get(name) {
            return Lookup::Found {
                key: *key,
                renamed: true,
            };
        }
        let domain = name.split_once('.').map_or(name, |(domain, _)| domain);
        self.directory
            .iter()
            .find(|module| module.name.0 == domain || module.extra_domains.contains(&domain))
            .filter(|module| !self.present.contains(&module.name))
            .map_or(Lookup::Unknown, |module| Lookup::ModuleAbsent(module.name))
    }

    /// The declaration of the set and the rank of the setting `key`.
    pub fn location(&self, key: SettingKey) -> Option<(&'static SettingSetDecl, FieldIndex)> {
        self.entries
            .get(key.index())
            .map(|entry| (entry.set, entry.field))
    }

    /// The declaration of the setting `key`.
    pub fn decl(&self, key: SettingKey) -> Option<&'static SettingDecl> {
        let (set, field) = self.location(key)?;
        set.settings.get(field.index())
    }

    /// The module that declared the setting `key`.
    pub fn module(&self, key: SettingKey) -> Option<ModuleName> {
        self.entries.get(key.index()).map(|entry| entry.module)
    }

    /// The name of the setting `key`: for a setting per key, with its key.
    pub fn name(&self, key: SettingKey) -> &str {
        self.entries
            .get(key.index())
            .map_or("", |entry| &entry.name)
    }

    /// For a setting per key: the rank of its key.
    pub fn key_slot(&self, key: SettingKey) -> Option<u32> {
        self.entries.get(key.index()).and_then(|entry| entry.slot)
    }

    /// The names close to `name`: of its domain or former names, within `max_distance` edits
    /// of one letter (insertion, removal, replacement, swap of two neighbours), at most
    /// `count`. Allocates nothing.
    pub fn suggest(&self, name: &str, count: usize, max_distance: usize) -> Suggestions {
        let mut best: [(usize, SettingKey); SUGGESTION_SLOTS] =
            [(usize::MAX, SettingKey(u32::MAX)); SUGGESTION_SLOTS];
        // The places of the array, never past them, whatever a caller without a registry asks.
        let count = count.min(SUGGESTION_SLOTS);
        let domain = name.split_once('.').map_or(name, |(domain, _)| domain);
        let current = self
            .names
            .iter()
            .filter(|(candidate, _)| candidate.split_once('.').is_some_and(|(d, _)| d == domain));
        for (candidate, key) in current.chain(self.former.iter()) {
            let Some(distance) = edit_distance(name.as_bytes(), candidate.as_bytes(), max_distance)
            else {
                continue;
            };
            let rank = (distance, *key);
            // A setting reached by its name and by a former name takes one place, the nearer.
            if let Some(held) = best[..count].iter().position(|(_, held)| held == key) {
                if best[held] <= rank {
                    continue;
                }
                best[held..count].rotate_left(1);
                best[count - 1] = (usize::MAX, SettingKey(u32::MAX));
            }
            if let Some(slot) = best[..count].iter().position(|held| rank < *held) {
                best[slot..count].rotate_right(1);
                best[slot] = rank;
            }
        }
        let mut suggestions = Suggestions::default();
        best[..count]
            .iter()
            .filter(|(distance, _)| *distance != usize::MAX)
            .for_each(|(_, key)| suggestions.push(*key));
        suggestions
    }
}

/// Fixed (format): the tables a variant with fields nests in a file: the one that names it,
/// then the one of its fields.
const VARIANT_TABLES: usize = 2;

/// Fixed (math): how far back a swap of two neighbours reaches, in letters.
const SWAP_REACH: usize = 2;

/// How deep a value of `desc` nests tables and lists. `guard` stops a type that would hold
/// itself (none of the admitted types does).
fn type_depth(desc: &'static TypeDesc, guard: usize) -> usize {
    if guard > t3dd_base::FIELD_PATH_BYTES {
        return guard;
    }
    let fields_depth = |fields: &'static [FieldDesc]| {
        fields
            .iter()
            .map(|field| type_depth(field.type_desc(), guard + 1))
            .max()
            .unwrap_or(0)
    };
    match (desc.kind, desc.value_kind) {
        (_, ValueKind::Optional) => desc
            .item()
            .map_or(0, |item| type_depth(item.type_desc(), guard + 1)),
        (_, ValueKind::List { .. }) => {
            1 + desc
                .item()
                .map_or(0, |item| type_depth(item.type_desc(), guard + 1))
        }
        (_, ValueKind::WorldPosition) => 1,
        (TypeKind::Enum, _) => desc
            .variants
            .iter()
            .map(|variant| {
                if variant.fields.is_empty() {
                    0
                } else if variant.is_wrapper() {
                    1 + fields_depth(variant.fields)
                } else {
                    VARIANT_TABLES + fields_depth(variant.fields)
                }
            })
            .max()
            .unwrap_or(0),
        (TypeKind::Struct | TypeKind::Tuple, _) if desc.is_wrapper() => fields_depth(desc.fields),
        (TypeKind::Struct | TypeKind::Tuple, _) => 1 + fields_depth(desc.fields),
        (TypeKind::Opaque, _) => 0,
    }
}

/// The declared name of the setting at `field`, for an error.
fn declared_name(set: &'static SettingSetDecl, field: FieldIndex) -> &'static str {
    set.settings
        .get(field.index())
        .map_or(set.type_name, |setting| setting.name)
}

/// Whether `name` follows the grammar of the names of settings: lower `snake_case` segments
/// joined by dots, at least two, 64 bytes at most.
pub(crate) fn is_setting_name(name: &str) -> bool {
    name.len() <= NAME_MAX_BYTES
        && name.contains('.')
        && name.split('.').all(t3dd_base::is_name_segment)
}

/// The edits that turn `a` into `b` (insertion, removal, replacement, swap of two
/// neighbours), when at most `limit`; `None` past it. Three rows on the stack: names are 64
/// bytes at most, and a longer one is never near.
fn edit_distance(a: &[u8], b: &[u8], limit: usize) -> Option<usize> {
    const ROW: usize = NAME_MAX_BYTES + 1;
    if a.len() >= ROW || b.len() >= ROW || a.len().abs_diff(b.len()) > limit {
        return None;
    }
    let mut before = [0_usize; ROW];
    let mut previous = [0_usize; ROW];
    let mut current = [0_usize; ROW];
    for (at, cell) in previous.iter_mut().enumerate().take(b.len() + 1) {
        *cell = at;
    }
    for i in 1..=a.len() {
        current[0] = i;
        let mut row_best = current[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut cell = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i >= SWAP_REACH
                && j >= SWAP_REACH
                && a[i - 1] == b[j - SWAP_REACH]
                && a[i - SWAP_REACH] == b[j - 1]
            {
                cell = cell.min(before[j - SWAP_REACH] + 1);
            }
            current[j] = cell;
            row_best = row_best.min(cell);
        }
        if row_best > limit {
            return None;
        }
        before = previous;
        previous = current;
    }
    let distance = previous[b.len()];
    (distance <= limit).then_some(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_count_one_letter_edits() {
        assert_eq!(edit_distance(b"shadow", b"shadow", 2), Some(0));
        assert_eq!(edit_distance(b"shadow", b"shadwo", 2), Some(1));
        assert_eq!(edit_distance(b"shadow", b"shado", 2), Some(1));
        assert_eq!(edit_distance(b"shadow", b"shxdwo", 2), Some(2));
        assert_eq!(edit_distance(b"shadow", b"light", 2), None);
        assert_eq!(edit_distance(b"", b"ab", 2), Some(2));
    }

    #[test]
    fn names_follow_the_grammar() {
        assert!(is_setting_name("shadow.atlas_size"));
        assert!(is_setting_name("frame.sim.rate_hz"));
        assert!(!is_setting_name("shadow"));
        assert!(!is_setting_name("Shadow.size"));
        assert!(!is_setting_name("shadow..size"));
        assert!(!is_setting_name(&format!(
            "a.{}",
            "b".repeat(NAME_MAX_BYTES)
        )));
    }
}
