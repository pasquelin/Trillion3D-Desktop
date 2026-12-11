//! The entry « version v » of the dated queue of each track: dated at the first step the
//! track has not begun, or at the step the version carries (values imposed by an
//! authority, a replay), applied at the boundary of that step, in the order of dating,
//! without allocation in a steady state (`docs/design/frame.md` §3.4, §3.7 node 1 (c);
//! `reglages.md` §3.10, §14). The versions come from the registry of the settings itself,
//! with one set derived as a module derives its own.

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey, TickIndex, TrackId};
use t3dd_frame::track::{DatedItem, DatedQueue};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    EntryValue, FieldIndex, PublishTarget, PublishedCopies, SettingValue, Settings, SettingsBatch,
    SettingsBuilder, SettingsEntry, SettingsPublisher, SettingsRegistry, SettingsVersion, Source,
    VersionOut,
};

const FIRST: TrackId = TrackId::from_raw(0);
const SECOND: TrackId = TrackId::from_raw(1);

/// The settings of the trial: one weight per world, which changes the simulation.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trial.settings", version = 1, default)]
#[settings(domain = "trial", group = none)]
struct TrialSettings {
    /// The weight of a world.
    #[reflect(range(0..=1_000), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a value of the tests",
              scope = track, simulation, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    weight: u32,
}

/// A registry with the trial's set, and two worlds born: their published copies.
fn registry() -> (SettingsRegistry, PublishedCopies, PublishedCopies) {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    if let Err(error) = builder.add_set(ModuleName("trial"), TrialSettings::DECL) {
        panic!("the trial's set is declared: {error}");
    }
    let mut registry = match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry freezes: {error}"),
    };
    let name = |text| NameKey::new(text).unwrap_or_else(|error| panic!("{error:?}"));
    let first = registry.track_born(FIRST, Some(name("first")), None);
    let second = registry.track_born(SECOND, Some(name("second")), None);
    (registry, first, second)
}

/// The settings task runs `entries`: the version it gives.
fn run(
    registry: &mut SettingsRegistry,
    batch: &mut SettingsBatch,
    out: &mut VersionOut,
    entries: Vec<SettingsEntry>,
) -> Option<SettingsVersion> {
    for (invocation, entry) in (1..).zip(entries) {
        batch.push(invocation, entry);
    }
    registry.apply_batch(batch, out)
}

/// A write of the session.
fn set(name: &str, weight: u64) -> SettingsEntry {
    t3dd_settings::test_support::named_write(
        Source::Session,
        name,
        EntryValue::Value(SettingValue::Unsigned(weight)),
    )
}

/// The weight a world's copies hold.
fn weight(copies: &PublishedCopies) -> SettingValue {
    copies
        .get(TrialSettings::DECL)
        .map_or(SettingValue::Empty, |set| set.read(FieldIndex(0)))
}

/// Node 1 of step `tick`: applies every version due to the world's copies, and gives each
/// buffer back to the registry; the versions applied.
fn boundary(
    queue: &mut DatedQueue,
    tick: TickIndex,
    copies: &mut PublishedCopies,
    batch: &mut SettingsBatch,
) -> Vec<u64> {
    let mut applied = Vec::new();
    // Step 1c clears the changed fields once, then applies every version due.
    copies.clear_changed();
    while let Some(entry) = queue.pop_due(tick) {
        assert!(entry.at <= tick);
        let DatedItem::Settings(mut delta) = entry.item;
        applied.push(delta.version());
        copies.apply_delta(&mut delta);
        batch.give_back(delta);
    }
    applied
}

#[test]
fn settings_version_dated_at_first_unbegun_step() {
    let (mut registry, mut first, mut second) = registry();
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    let (mut first_queue, mut second_queue) = (DatedQueue::new(), DatedQueue::new());
    // The first world has begun step 9, the second step 2: each gets the version at the
    // first step it has not begun.
    let Some(mut version) = run(
        &mut registry,
        &mut batch,
        &mut out,
        vec![set("trial.weight", 5)],
    ) else {
        panic!("a version");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
        panic!("a buffer for the first world");
    };
    assert_eq!(
        first_queue.push_settings(delta, TickIndex(10)),
        TickIndex(10)
    );
    let Some(delta) = version.take_delta(PublishTarget::Track(SECOND)) else {
        panic!("a buffer for the second world");
    };
    assert_eq!(
        second_queue.push_settings(delta, TickIndex(3)),
        TickIndex(3)
    );
    batch.give_back_version(version);
    assert_eq!(first_queue.next_at(), Some(TickIndex(10)));

    // Nothing before its step; the value at its step, in each world.
    assert!(boundary(&mut first_queue, TickIndex(9), &mut first, &mut batch).is_empty());
    assert_eq!(weight(&first), SettingValue::Unsigned(1));
    assert_eq!(
        boundary(&mut first_queue, TickIndex(10), &mut first, &mut batch).len(),
        1
    );
    assert_eq!(weight(&first), SettingValue::Unsigned(5));
    assert_eq!(
        boundary(&mut second_queue, TickIndex(3), &mut second, &mut batch).len(),
        1
    );
    assert_eq!(weight(&second), SettingValue::Unsigned(5));

    // Two versions dated at the same step apply in the order they were dated.
    let mut numbers = Vec::new();
    for value in [6, 7] {
        let Some(mut version) = run(
            &mut registry,
            &mut batch,
            &mut out,
            vec![set("trial.weight@first", value)],
        ) else {
            panic!("a version");
        };
        numbers.push(version.number());
        let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
            panic!("a buffer for the first world");
        };
        first_queue.push_settings(delta, TickIndex(12));
        batch.give_back_version(version);
    }
    assert_eq!(
        boundary(&mut first_queue, TickIndex(12), &mut first, &mut batch),
        numbers
    );
    assert_eq!(weight(&first), SettingValue::Unsigned(7));
    assert!(first_queue.is_empty());
}

#[test]
fn version_forced_at_its_step() {
    let (mut registry, _, mut second) = registry();
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    let mut queue = DatedQueue::new();
    // The first world decides; its value is imposed on the second from step 20, the
    // first step neither has begun.
    run(
        &mut registry,
        &mut batch,
        &mut out,
        vec![set("trial.weight@first", 9)],
    );
    let values = registry.simulation_values(FIRST);
    if let Err(error) = registry.impose(SECOND, &values, TickIndex(20)) {
        panic!("imposed: {error}");
    }
    let Some(mut version) = run(&mut registry, &mut batch, &mut out, vec![]) else {
        panic!("a version for the second world");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(SECOND)) else {
        panic!("a buffer for the second world");
    };
    assert_eq!(delta.at(), Some(TickIndex(20)));
    // The second world has begun step 4 only: the version waits for step 20.
    assert_eq!(queue.push_settings(delta, TickIndex(5)), TickIndex(20));
    batch.give_back_version(version);
    assert!(boundary(&mut queue, TickIndex(19), &mut second, &mut batch).is_empty());
    assert_eq!(
        boundary(&mut queue, TickIndex(20), &mut second, &mut batch).len(),
        1
    );
    assert_eq!(weight(&second), SettingValue::Unsigned(9));

    // A step already begun cannot be gone back to: the version applies at the first step
    // not begun, and the step given back says so.
    run(
        &mut registry,
        &mut batch,
        &mut out,
        vec![set("trial.weight@first", 11)],
    );
    let values = registry.simulation_values(FIRST);
    if let Err(error) = registry.impose(SECOND, &values, TickIndex(21)) {
        panic!("imposed: {error}");
    }
    let Some(mut version) = run(&mut registry, &mut batch, &mut out, vec![]) else {
        panic!("a version for the second world");
    };
    let Some(delta) = version.take_delta(PublishTarget::Track(SECOND)) else {
        panic!("a buffer for the second world");
    };
    assert_eq!(queue.push_settings(delta, TickIndex(30)), TickIndex(30));
    batch.give_back_version(version);
    assert_eq!(
        boundary(&mut queue, TickIndex(30), &mut second, &mut batch).len(),
        1
    );
    assert_eq!(weight(&second), SettingValue::Unsigned(11));
}

#[test]
fn dated_queue_allocates_nothing_in_steady_state() {
    let (mut registry, mut first, _) = registry();
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    let mut queue = DatedQueue::new();
    let mut frame_side = Vec::new();
    for (tick, round) in (0..200_u64).enumerate() {
        let tick = TickIndex(u64::try_from(tick).unwrap_or(u64::MAX));
        let Some(mut version) = run(
            &mut registry,
            &mut batch,
            &mut out,
            vec![set("trial.weight@first", round % 2 + 2)],
        ) else {
            panic!("a version");
        };
        let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
            panic!("a buffer for the first world");
        };
        batch.give_back_version(version);
        // The frame's part: dated, then taken and applied at node 1 of its step.
        let mut delta = Some(delta);
        let alloc = allocation_counter::measure(|| {
            if let Some(delta) = delta.take() {
                queue.push_settings(delta, tick);
            }
            first.clear_changed();
            while let Some(entry) = queue.pop_due(tick) {
                let DatedItem::Settings(mut delta) = entry.item;
                first.apply_delta(&mut delta);
                batch.give_back(delta);
            }
        });
        if round > 0 {
            frame_side.push(alloc.count_total);
        }
    }
    assert!(frame_side.iter().all(|count| *count == 0), "{frame_side:?}");
    assert_eq!(weight(&first), SettingValue::Unsigned(3));
}
