//! The origin of a published value: whether the rule of its setting gives it, carried by the
//! copies and said apart from a change of value (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/170-reglages-api-publique.md` §4).

use t3dd_base::test_support::name_key;
use t3dd_base::{HostProfile, ModuleName, TrackId};
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::user_profile;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, EntryValue, FactView, FieldBits, PublishTarget,
    PublishedCopies, ReloadTarget, Reloaded, SettingKey, SettingRef, SettingTarget, SettingValue,
    Settings, SettingsEntry, SettingsPublisher, SettingsRegistry, SettingsVersion, Source,
    VersionOut,
};

use crate::{builder, dry_runs, freeze, key, main_delta, run, set, write_in};

/// A seed, and the sizes its rules give: in the common value, per world, per output, per user.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "origin.settings", version = 1, default)]
#[settings(domain = "origin", group = none)]
pub struct OriginSettings {
    /// What the rule reads.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 5, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub seed: u32,
    /// A size by the rule, taken at once.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(twice_the_seed, reads = ["origin.seed"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub size: u32,
    /// A size by the rule, taken at a reload.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(twice_the_seed, reads = ["origin.seed"]), origin = "reasoning: a test",
              sources = "project, session", writer = player,
              takes_effect = reload(resource("origin"), reason = "a test"))]
    pub kept: u32,
    /// A size by a rule that reads the one taken at a reload, itself taken at once.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(the_size_kept, reads = ["origin.kept"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub follower: u32,
    /// A size by the rule, per world, taken at once.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(twice_the_seed, reads = ["origin.seed"]), origin = "reasoning: a test",
              scope = track, sources = "project, session", writer = player)]
    pub per_world: u32,
    /// A size by the rule, per output, taken at once.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(twice_the_seed, reads = ["origin.seed"]), origin = "reasoning: a test",
              scope = output, sources = "project, session", writer = player)]
    pub per_output: u32,
    /// A size by the rule, per user profile, taken at once.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(twice_the_seed, reads = ["origin.seed"]), origin = "reasoning: a test",
              scope = user, sources = "user, session", writer = player)]
    pub per_person: u32,
}

/// The rule of the size that follows `origin.kept`.
fn the_size_kept(view: &FactView<'_>) -> SettingValue {
    let kept = view
        .setting("origin.kept")
        .and_then(SettingValue::as_unsigned);
    SettingValue::Unsigned(kept.unwrap_or_default())
}

/// The rule of both sizes.
fn twice_the_seed(view: &FactView<'_>) -> SettingValue {
    let seed = view
        .setting("origin.seed")
        .and_then(SettingValue::as_unsigned)
        .unwrap_or_default();
    SettingValue::Unsigned(seed.saturating_mul(2))
}

const SIZE: &str = "origin.size";
const KEPT: &str = "origin.kept";
const FOLLOWER: &str = "origin.follower";

/// A registry that holds the set, and the copies of the main world born of it.
fn born() -> (SettingsRegistry, PublishedCopies) {
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("origin"), OriginSettings::DECL) {
        panic!("the set is declared: {error}");
    }
    let mut registry = freeze(start);
    let copies = registry.track_born(TrackId::MAIN, None, None);
    (registry, copies)
}

/// Clears the session entry of `name`.
fn clear(name: &str) -> SettingsEntry {
    SettingsEntry::Clear(ClearRequest {
        what: ClearWhat::One(SettingTarget::Name(Box::from(name))),
        source: Source::Session,
    })
}

/// What `copies` say of `at`: its value, whether its rule gives it, whether it changed.
fn said(copies: &PublishedCopies, at: SettingRef) -> (Option<u64>, bool, bool) {
    let decl = OriginSettings::DECL;
    let holds = |bits: Option<&FieldBits>| bits.is_some_and(|bits| bits.contains(at.field));
    (
        copies
            .get(decl)
            .and_then(|copy| copy.read(at.field).as_unsigned()),
        holds(copies.by_rule(decl)),
        holds(copies.changed(decl)),
    )
}

/// Applies the version of the main world to `copies`, as a step does.
fn apply(copies: &mut PublishedCopies, version: Option<SettingsVersion>) {
    copies.clear_changed();
    copies.apply_delta(&mut main_delta(version));
}

/// No event of value, no set said changed: a rank told is the one of an origin alone.
#[track_caller]
fn no_value_moved(registry: &SettingsRegistry, out: &VersionOut) {
    assert!(out.events.is_empty(), "{:?}", out.events);
    let changed = |rank: &usize| registry.changed_set(*rank).is_some();
    assert!(!out.changed_sets.iter().any(changed));
    assert_eq!(registry.changed_sets().count(), 0);
}

#[test]
fn a_value_written_equal_to_the_rule_publishes_its_origin_alone() {
    let (mut registry, mut copies) = born();
    assert_eq!(said(&copies, OriginSettings::SIZE), (Some(10), true, false));
    // Written, then left to the rule, by a clear then by `auto`: the value never moves.
    let steps = [
        (set(SIZE, SettingValue::Unsigned(10)), false),
        (clear(SIZE), true),
        (set(SIZE, SettingValue::Unsigned(10)), false),
        (write_in(Source::Session, SIZE, EntryValue::Auto), true),
    ];
    for (entry, by_rule) in steps {
        let (_, version, out) = run(&mut registry, vec![entry], 0);
        no_value_moved(&registry, &out);
        let mut delta = main_delta(version);
        assert!((0..delta.set_count()).all(|run| !delta.moves_values(run)));
        copies.clear_changed();
        copies.apply_delta(&mut delta);
        assert_eq!(
            said(&copies, OriginSettings::SIZE),
            (Some(10), by_rule, false)
        );
        assert_eq!(
            registry.running_by_rule(key(&registry, SIZE), Address::Common),
            Some(by_rule)
        );
    }
    // `auto` over the rule of the default: the same origin, nothing to publish.
    let (_, version, _) = run(&mut registry, vec![clear(SIZE)], 0);
    assert!(version.is_none());
}

#[test]
fn a_rule_whose_value_moves_publishes_a_value_of_the_rule() {
    let (mut registry, mut copies) = born();
    let (_, version, out) = run(
        &mut registry,
        vec![set("origin.seed", SettingValue::Unsigned(7))],
        0,
    );
    assert!(!out.events.is_empty());
    apply(&mut copies, version);
    assert_eq!(said(&copies, OriginSettings::SIZE), (Some(14), true, true));
    // Another value written: a value that moves, no longer the rule's.
    let (_, version, _) = run(&mut registry, vec![set(SIZE, SettingValue::Unsigned(9))], 0);
    apply(&mut copies, version);
    assert_eq!(said(&copies, OriginSettings::SIZE), (Some(9), false, true));
    // A world born now holds the same origin.
    let late = registry.track_born(TrackId::from_raw(2), None, None);
    assert_eq!(said(&late, OriginSettings::SIZE), (Some(9), false, false));
}

#[test]
fn a_value_moved_then_its_origin_in_one_pass_is_a_value_that_moved() {
    let (mut registry, mut copies) = born();
    let entries = vec![
        set("origin.seed", SettingValue::Unsigned(7)),
        set(SIZE, SettingValue::Unsigned(14)),
    ];
    let (_, version, _) = run(&mut registry, entries, 0);
    apply(&mut copies, version);
    assert_eq!(said(&copies, OriginSettings::SIZE), (Some(14), false, true));
}

#[test]
fn a_value_that_waits_leaves_the_origin_of_the_one_that_runs() {
    let (mut registry, mut copies) = born();
    // Another value written waits for the reload: what runs is still the rule's.
    let (_, version, _) = run(
        &mut registry,
        vec![set(KEPT, SettingValue::Unsigned(12))],
        0,
    );
    assert!(version.is_none());
    let late = registry.track_born(TrackId::from_raw(2), None, None);
    assert_eq!(said(&late, OriginSettings::KEPT), (Some(10), true, false));
    // The rule comes to give what waits, and takes it over: the origin of what waits moves, not
    // that of what runs. Nothing is published for it.
    let (_, version, _) = run(
        &mut registry,
        vec![set("origin.seed", SettingValue::Unsigned(6))],
        0,
    );
    apply(&mut copies, version);
    let (_, version, _) = run(&mut registry, vec![clear(KEPT)], 0);
    assert!(version.is_none());
    assert_eq!(said(&copies, OriginSettings::KEPT), (Some(10), true, false));
    // Back to the value that runs, written now: its origin alone, without a reload.
    let (_, version, _) = run(
        &mut registry,
        vec![set(KEPT, SettingValue::Unsigned(10))],
        0,
    );
    apply(&mut copies, version);
    assert_eq!(
        said(&copies, OriginSettings::KEPT),
        (Some(10), false, false)
    );
    // Left to the rule at the same value: at once too, nothing waits.
    let (_, version, _) = run(
        &mut registry,
        vec![set("origin.seed", SettingValue::Unsigned(5))],
        0,
    );
    apply(&mut copies, version);
    let (_, version, out) = run(&mut registry, vec![clear(KEPT)], 0);
    no_value_moved(&registry, &out);
    apply(&mut copies, version);
    assert_eq!(said(&copies, OriginSettings::KEPT), (Some(10), true, false));
    // A value that waited takes its origin with it at the reload.
    let (_, version, _) = run(
        &mut registry,
        vec![set(KEPT, SettingValue::Unsigned(12))],
        0,
    );
    assert!(version.is_none());
    let reloaded = SettingsEntry::Reloaded(Reloaded {
        target: ReloadTarget::Resource("origin"),
        module: None,
        track: None,
    });
    let (_, version, _) = run(&mut registry, vec![reloaded], 0);
    apply(&mut copies, version);
    assert_eq!(said(&copies, OriginSettings::KEPT), (Some(12), false, true));
}

/// A value its rule makes wait for a setting it reads runs at once when a person writes that
/// same value: what is written waits for nothing.
#[test]
fn a_value_written_equal_to_the_one_its_rule_makes_wait_runs_at_once() {
    let (mut registry, mut copies) = born();
    let entry = set(KEPT, SettingValue::Unsigned(12));
    let (_, version, _) = run(&mut registry, vec![entry], 0);
    assert!(version.is_none(), "both wait for the reload");
    let source = Source::Session;
    for tried in dry_runs(&mut registry, source, FOLLOWER, SettingValue::Unsigned(12)) {
        assert_eq!(tried.map(|outcome| outcome.pending), Ok(None));
    }
    let entry = set(FOLLOWER, SettingValue::Unsigned(12));
    let (_, version, _) = run(&mut registry, vec![entry], 0);
    apply(&mut copies, version);
    assert_eq!(
        said(&copies, OriginSettings::FOLLOWER),
        (Some(12), false, true)
    );
    assert_eq!(said(&copies, OriginSettings::KEPT), (Some(10), true, false));
}

#[test]
fn an_origin_applied_alone_allocates_nothing() {
    let (mut registry, mut copies) = born();
    let (_, version, _) = run(
        &mut registry,
        vec![set(SIZE, SettingValue::Unsigned(10))],
        0,
    );
    let mut delta = main_delta(version);
    let counted = allocation_counter::measure(|| copies.apply_delta(&mut delta));
    assert_eq!(counted.count_total, 0);
    assert!(!said(&copies, OriginSettings::SIZE).1);
}

/// A value written as its fixed default gives it, then given back: no value moves, and the pass
/// tells the rank of its set once, whose changed fields stay down; the same write again, or a
/// pass at rest, tells nothing.
#[test]
fn an_origin_moved_marks_its_set_without_a_changed_field() {
    let (mut registry, _copies) = born();
    let mut out = VersionOut::new();
    let default = || EntryValue::Value(SettingValue::Unsigned(5));
    let seed = || write_in(Source::Session, "origin.seed", default());
    for (entry, told) in [
        (seed(), true),
        (seed(), false),
        (clear("origin.seed"), true),
        (clear("origin.seed"), false),
    ] {
        let _outcome = registry.apply_entry(1, entry, &mut out);
        assert!(registry.close_pass(&mut out).is_none(), "no value moved");
        assert!(out.events.is_empty(), "{:?}", out.events);
        assert_eq!(out.changed_sets.len(), usize::from(told));
        let marked: Vec<_> = registry.marked_decls().collect();
        assert_eq!(marked.len(), usize::from(told));
        assert_eq!(registry.changed_sets().count(), 0);
        for &rank in &out.changed_sets {
            assert!(registry.changed_set(rank).is_none());
            let decl = registry.set_decl(rank);
            assert!(decl.is_some_and(|decl| core::ptr::eq(decl, OriginSettings::DECL)));
        }
    }
}

/// A value written equal to its fixed default, then cleared: the value never moves, its origin
/// does. A follower of `setting.origin.changed` hears each move once, with its source and a number
/// newer than the one before; `setting.changed` stays silent; without a follower, nothing is made.
/// Fault seen failing: an origin moved alone that no event said (a window kept its former origin).
#[test]
fn an_origin_moved_alone_tells_its_followers_only() {
    let (mut registry, _copies) = born();
    let mut out = VersionOut::new();
    let seed = || {
        write_in(
            Source::Session,
            "origin.seed",
            EntryValue::Value(SettingValue::Unsigned(5)),
        )
    };
    let seed_key = key(&registry, "origin.seed");
    registry.follow_origins(true);
    let mut last = 0;
    for (entry, heard) in [
        (seed(), Some(Source::Session)),
        (seed(), None),
        (clear("origin.seed"), Some(Source::Declared)),
        (clear("origin.seed"), None),
    ] {
        let _outcome = registry.apply_entry(1, entry, &mut out);
        assert!(registry.close_pass(&mut out).is_none(), "no value moved");
        assert!(out.events.is_empty(), "{:?}", out.events);
        let said: Vec<_> = out
            .origin_events
            .iter()
            .map(|event| {
                (
                    event.key,
                    event.position.source(),
                    event.old.is_none(),
                    event.new.is_none(),
                )
            })
            .collect();
        let expected: Vec<_> = heard
            .map(|source| (seed_key, source, true, true))
            .into_iter()
            .collect();
        assert_eq!(said, expected);
        for event in &out.origin_events {
            assert!(event.version > last, "{} after {last}", event.version);
            last = event.version;
        }
    }
    // Without a follower: the same moves, no event.
    registry.follow_origins(false);
    for entry in [seed(), clear("origin.seed")] {
        let _outcome = registry.apply_entry(1, entry, &mut out);
        let _version = registry.close_pass(&mut out);
        assert!(out.origin_events.is_empty(), "{:?}", out.origin_events);
    }
}

/// What the origin events of `out` say: the key, the target, the source, whether the rule gives
/// the value, and that no value is carried.
fn origin_heard(out: &VersionOut) -> Vec<(SettingKey, Option<PublishTarget>, Source, bool)> {
    out.origin_events
        .iter()
        .map(|event| {
            assert!(event.old.is_none() && event.new.is_none(), "{event:?}");
            (
                event.key,
                event.target,
                event.position.source(),
                event.position.by_rule(),
            )
        })
        .collect()
}

/// A value written equal to what its rule gives, then `auto` over that rule, in the common value,
/// in one world, one output and one user profile: the value never moves, its origin does, and a
/// follower of `setting.origin.changed` hears each move once, with its target; `auto` again
/// tells nothing.
#[test]
fn an_origin_moved_alone_by_auto_or_in_each_target_tells_its_target() {
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("origin"), OriginSettings::DECL) {
        panic!("the set is declared: {error}");
    }
    let mut registry = freeze(start);
    let world = TrackId::from_raw(1);
    let wall = name_key("wall");
    let person = user_profile("p1");
    let _world = registry.track_born(world, Some(name_key("preview")), None);
    let _output = registry.output_born(wall);
    let _person = registry.user_born(person, None);
    registry.follow_origins(true);
    let targets = [
        (SIZE, SIZE, None),
        (
            "origin.per_world",
            "origin.per_world@preview",
            Some(PublishTarget::Track(world)),
        ),
        (
            "origin.per_output",
            "origin.per_output@output:wall",
            Some(PublishTarget::Output(wall)),
        ),
        (
            "origin.per_person",
            "origin.per_person@user:p1",
            Some(PublishTarget::User(person)),
        ),
    ];
    let mut out = VersionOut::new();
    for (name, address, target) in targets {
        let setting = key(&registry, name);
        let auto = || write_in(Source::Session, address, EntryValue::Auto);
        for (entry, heard) in [
            (
                set(address, SettingValue::Unsigned(10)),
                vec![(setting, target, Source::Session, false)],
            ),
            (auto(), vec![(setting, target, Source::Session, true)]),
            (auto(), vec![]),
        ] {
            let _outcome = registry.apply_entry(1, entry, &mut out);
            // A version may go out: it carries the origin of a value of the rule, no value.
            let _version = registry.close_pass(&mut out);
            assert!(out.events.is_empty(), "{address}: {:?}", out.events);
            assert_eq!(origin_heard(&out), heard, "{address}");
        }
    }
}
