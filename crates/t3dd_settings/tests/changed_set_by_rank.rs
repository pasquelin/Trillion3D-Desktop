//! A set changed, read by its rank (docs/design/reglages.md §4): the rank a batch gives names
//! the set it changed, with its changed fields and its running values; a rank whose set did
//! not change, or that no set has, reads nothing.

use t3dd_base::{HostKind, HostProfile, ModuleName, Nanos};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    EntryValue, FactSet, SettingSetDecl, SettingTarget, SettingValue, Settings, SettingsBatch,
    SettingsBuilder, SettingsEntry, SettingsRegistry, Source, VersionOut, WriteRequest,
};

/// A first set of the test.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "rank.first", version = 1, default)]
#[settings(domain = "rank", group = none)]
pub struct FirstSettings {
    /// A count.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 4, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub count: u32,
}

/// A second set of the test, of two fields.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "rank.second", version = 1, default)]
#[settings(domain = "rank", group = "second")]
pub struct SecondSettings {
    /// A size.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub size: u32,

    /// A depth.
    #[reflect(range(0..=100), unit = "count(items)")]
    #[setting(default = 2, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = author)]
    pub depth: u32,
}

/// A registry of the two sets.
fn registry() -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for set in [FirstSettings::DECL, SecondSettings::DECL] {
        if let Err(error) = builder.add_set(ModuleName("rank"), set) {
            panic!("the set is taken: {error}");
        }
    }
    builder.add_facts(FactSet::new());
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    }
}

/// Writes `value` to the setting `name`, and gives the ranks of the sets the batch changed.
fn write(registry: &mut SettingsRegistry, name: &str, value: u64) -> Vec<usize> {
    write_all(registry, &[(name, value)])
}

/// Writes each value to its setting, in their order, in one batch, and gives the ranks of the
/// sets the batch changed.
fn write_all(registry: &mut SettingsRegistry, writes: &[(&str, u64)]) -> Vec<usize> {
    let mut batch = SettingsBatch::new();
    batch.now = Nanos(1);
    for (invocation, &(name, value)) in (1..).zip(writes) {
        batch.push(
            invocation,
            SettingsEntry::Write(WriteRequest {
                target: SettingTarget::Name(Box::from(name)),
                value: EntryValue::Value(SettingValue::Unsigned(value)),
                source: Source::Session,
                dry_run: false,
            }),
        );
    }
    let mut out = VersionOut::new();
    let _ = registry.apply_batch(&mut batch, &mut out);
    out.changed_sets
}

#[test]
fn a_changed_set_is_read_by_its_rank() {
    let mut registry = registry();
    let ranks = write(&mut registry, "rank.depth", 9);
    let [rank] = ranks.as_slice() else {
        panic!("one set changed: {ranks:?}");
    };
    let Some((decl, changed, values)) = registry.changed_set(*rank) else {
        panic!("the set changed reads by its rank");
    };
    assert!(core::ptr::eq(decl, SecondSettings::DECL as &SettingSetDecl));
    assert!(!changed.is_clear());
    let Some(second) = t3dd_reflect::value_as::<SecondSettings>(values) else {
        panic!("the values are those of the second set");
    };
    assert_eq!(second.depth, 9);
    // The same reading the walk of every changed set gives.
    let walked: Vec<&str> = registry
        .changed_sets()
        .map(|(walked, _, _)| walked.type_name)
        .collect();
    assert_eq!(walked, [decl.type_name]);
    // Ranks of a set that did not change, and past the last set, read nothing.
    for other in 0..=registry.set_count() {
        if other != *rank {
            assert!(registry.changed_set(other).is_none(), "rank {other}");
        }
    }
}

#[test]
fn the_next_pass_clears_what_a_pass_changed() {
    let mut registry = registry();
    let second = write(&mut registry, "rank.depth", 9);
    assert_eq!(second.len(), 1, "{second:?}");
    // A pass that changes the other set: the set changed before reads nothing any more.
    let first = write(&mut registry, "rank.count", 7);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_ne!(first, second);
    assert!(registry.changed_set(second[0]).is_none());
    assert!(registry.changed_set(first[0]).is_some());
    // A pass that changes nothing: no set reads as changed, no bit stays raised.
    let mut batch = SettingsBatch::new();
    batch.now = Nanos(2);
    let mut out = VersionOut::new();
    assert!(registry.apply_batch(&mut batch, &mut out).is_none());
    assert!(out.changed_sets.is_empty());
    assert_eq!(registry.changed_sets().count(), 0);
    for rank in 0..registry.set_count() {
        assert!(registry.changed_set(rank).is_none(), "rank {rank}");
    }
}

/// The type names of the sets `changed_sets` gives, in its order.
fn changed_names(registry: &SettingsRegistry) -> Vec<&'static str> {
    registry
        .changed_sets()
        .map(|(decl, _, _)| decl.type_name)
        .collect()
}

/// The type names of the sets each rank reads as changed, rank after rank.
fn changed_by_rank(registry: &SettingsRegistry) -> Vec<&'static str> {
    (0..registry.set_count())
        .filter_map(|rank| registry.changed_set(rank))
        .map(|(decl, _, _)| decl.type_name)
        .collect()
}

#[test]
fn the_changed_sets_read_in_the_order_of_their_ranks_whatever_the_order_of_the_writes() {
    let mut registry = registry();
    let (Some(first), Some(second)) = (
        write(&mut registry, "rank.count", 5).first().copied(),
        write(&mut registry, "rank.depth", 5).first().copied(),
    ) else {
        panic!("each write changes its set");
    };
    let (low, high) = if first < second {
        ("rank.count", "rank.depth")
    } else {
        ("rank.depth", "rank.count")
    };
    // The set of the higher rank written first: the batch marks it first.
    let ranks = write_all(&mut registry, &[(high, 8), (low, 8)]);
    assert_eq!(ranks.len(), 2, "{ranks:?}");
    let names = changed_names(&registry);
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names, changed_by_rank(&registry));
    // A pass that changes one set: only it reads as changed, as the reading by rank gives.
    let one = write(&mut registry, "rank.size", 3);
    assert_eq!(one.len(), 1, "{one:?}");
    assert_eq!(changed_names(&registry), [SecondSettings::DECL.type_name]);
    assert_eq!(changed_names(&registry), changed_by_rank(&registry));
    // A pass that changes nothing: nothing reads as changed.
    assert!(write_all(&mut registry, &[]).is_empty());
    assert!(changed_names(&registry).is_empty());
    assert!(changed_by_rank(&registry).is_empty());
}
