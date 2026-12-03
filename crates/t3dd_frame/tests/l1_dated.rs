//! The entry « version v » of the dated queue of each track: dated at the first step the
//! track has not begun, or at the step the version carries (values imposed by an
//! authority, a replay), applied at the boundary of that step, in the order of dating,
//! without allocation in a steady state (`docs/design/frame.md` §3.4, §3.7 node 1 (c);
//! `reglages.md` §3.10, §14). The versions come from the registry of the settings itself,
//! with one set declared by hand as its derivation would write it.

use t3dd_base::{HostKind, HostProfile, ModuleName, NameKey, TickIndex, TrackId};
use t3dd_frame::track::{DatedItem, DatedQueue};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, Unit, ValueKind,
    ValueVisitor, boxed_default, copy_value, visit_composite,
};
use t3dd_settings::{
    DefaultOrigin, DefaultRule, EntryValue, FieldIndex, GroupName, KindMismatch, MachineRule,
    OnlyIn, PublishTarget, PublishedCopies, Scope, SettingDecl, SettingSetDecl, SettingSetValue,
    SettingTarget, SettingType, SettingValue, SettingsBatch, SettingsBuilder, SettingsEntry,
    SettingsPublisher, SettingsRegistry, SettingsVersion, Source, SourceSet, TakesEffect,
    VersionOut, WriteRequest, Writer,
};

const FIRST: TrackId = TrackId::from_raw(0);
const SECOND: TrackId = TrackId::from_raw(1);

/// The settings of the trial: one weight per world, which changes the simulation.
#[derive(Clone, Debug, PartialEq)]
struct TrialSettings {
    weight: u32,
}

impl Default for TrialSettings {
    fn default() -> Self {
        Self { weight: 1 }
    }
}

const TRIAL_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u32>("weight")
    .with_range(NumericRange::Unsigned { min: 0, max: 1_000 })
    .with_unit(Unit::None)];

static TRIAL_SET: SettingSetDecl = SettingSetDecl {
    domain: "trial",
    type_name: "trial.settings",
    group: GroupName::None,
    settings: &[SettingDecl {
        name: "trial.weight",
        path: &[0],
        default: DefaultRule::Fixed,
        machine: MachineRule::None,
        origin: DefaultOrigin::Reasoning("a value of the tests"),
        sources: SourceSet::of(&[Source::Project, Source::Session]),
        writer: Writer::Author,
        scope: Scope::Track,
        simulation: true,
        admin: false,
        takes_effect: TakesEffect::NextBoundary,
        group: None,
        selects: None,
        keys: None,
        rebuilds: &[],
        since: None,
        renamed_from: &[],
        deprecated: None,
        only_in: OnlyIn::All,
    }],
    new_default: |_| Box::new(TrialSettings::default()),
    check: None,
};

impl Reflected for TrialSettings {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        "trial.settings",
        1,
        TRIAL_FIELDS,
        Some(boxed_default::<TrialSettings>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for TrialSettings {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        (index == 0).then_some(&self.weight as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        (index == 0).then_some(&mut self.weight as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

impl SettingSetValue for TrialSettings {
    fn decl(&self) -> &'static SettingSetDecl {
        &TRIAL_SET
    }

    fn read(&self, field: FieldIndex) -> SettingValue {
        match field.0 {
            0 => self.weight.to_value(),
            _ => SettingValue::Empty,
        }
    }

    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.weight.assign(value),
            _ => Err(KindMismatch),
        }
    }

    fn swap(&mut self, field: FieldIndex, value: &mut SettingValue) -> Result<(), KindMismatch> {
        match field.0 {
            0 => self.weight.swap_value(value),
            _ => Err(KindMismatch),
        }
    }

    fn clone_set(&self) -> Box<dyn SettingSetValue> {
        Box::new(self.clone())
    }
}

/// A registry with the trial's set, and two worlds born: their published copies.
fn registry() -> (SettingsRegistry, PublishedCopies, PublishedCopies) {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    if let Err(error) = builder.add_set(ModuleName("trial"), &TRIAL_SET) {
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
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Name(Box::from(name)),
        value: EntryValue::Value(SettingValue::Unsigned(weight)),
        source: Source::Session,
        dry_run: false,
    })
}

/// The weight a world's copies hold.
fn weight(copies: &PublishedCopies) -> SettingValue {
    copies
        .get(&TRIAL_SET)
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
