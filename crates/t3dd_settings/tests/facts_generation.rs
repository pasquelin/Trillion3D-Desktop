//! The generation of the facts (docs/design/reglages.md §3.10, §4): it moves when an entry of
//! facts changes a value, or when a fact that waited matures, and never otherwise.

use t3dd_base::{HostKind, HostProfile, Nanos};
use t3dd_settings::{
    FactSet, FactValue, SettingsBatch, SettingsBuilder, SettingsEntry, SettingsRegistry, VersionOut,
};

/// The bytes the process may use, a fact that applies at once when it falls and waits when it
/// grows.
const ALLOWED: &str = t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES;

/// Applies `facts` (none: a batch of nothing) at the instant `now`.
fn apply(registry: &mut SettingsRegistry, facts: Option<FactSet>, now: u64) {
    let mut batch = SettingsBatch::new();
    batch.now = Nanos(now);
    if let Some(facts) = facts {
        batch.push(1, SettingsEntry::Facts(facts));
    }
    let mut out = VersionOut::new();
    let _ = registry.apply_batch(&mut batch, &mut out);
}

fn allowed(bytes: u64) -> Option<FactSet> {
    Some(FactSet::new().with(ALLOWED, FactValue::Unsigned(bytes)))
}

#[test]
fn facts_generation_moves_only_on_a_change() {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_facts(FactSet::new().with(ALLOWED, FactValue::Unsigned(4 << 30)));
    let mut registry = match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    let start = registry.facts_generation();

    apply(&mut registry, allowed(4 << 30), 0);
    apply(&mut registry, None, 0);
    assert_eq!(
        registry.facts_generation(),
        start,
        "the same value is no change"
    );

    apply(&mut registry, allowed(1 << 30), 0);
    assert_eq!(
        registry.facts_generation(),
        start + 1,
        "less memory applies at once"
    );

    apply(&mut registry, allowed(8 << 30), 1_000);
    assert_eq!(registry.facts_generation(), start + 1, "more memory waits");
    let Some(due) = registry.next_fact_due() else {
        panic!("a fact waits");
    };
    apply(&mut registry, None, due.0 - 1);
    assert_eq!(registry.facts_generation(), start + 1);
    apply(&mut registry, None, due.0);
    assert_eq!(registry.facts_generation(), start + 2, "the fact matured");
    apply(&mut registry, None, due.0 + 1);
    assert_eq!(registry.facts_generation(), start + 2);
}
