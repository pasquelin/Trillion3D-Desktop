//! The entry « version v » of the dated queue of each track: dated at the first step the
//! track has not begun, or at the step the version carries (values imposed by an
//! authority, a replay), applied at the boundary of that step, in the order of dating,
//! without allocation in a steady state (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.4, §3.7 node 1 (c);
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.10, §14). The versions come from the registry of the settings itself,
//! with one set derived as a module derives its own.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the registry of the tests and its reads"
)]
mod l2_common;

use l2_common::settings::{TrialSettings, value_of};
use t3dd_base::test_support::allocations_of;
use t3dd_base::{TickIndex, TrackId};
use t3dd_frame::track::{DatedItem, DatedQueue};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    PublishTarget, PublishedCopies, SettingValue, Settings, SettingsPublisher, SettingsVersion,
};

const FIRST: TrackId = TrackId::MAIN;
const SECOND: TrackId = TrackId::from_raw(1);

/// The settings of the trial: one weight per world, which changes the simulation.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trial.settings", version = 1, default)]
#[settings(domain = "trial", group = none)]
struct DatedTrialSettings {
    /// The weight of a world.
    #[reflect(range(0..=1_000), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a value of the tests",
              scope = track, simulation, sources = "project, session", writer = author)]
    weight: u32,
}

/// The registry of the tests with the trial's set, and two worlds born: their published
/// copies.
fn registry() -> (TrialSettings, PublishedCopies, PublishedCopies) {
    let mut settings = TrialSettings::of(&[("trial", DatedTrialSettings::DECL)]);
    let first = settings.track_born(FIRST, "first");
    let second = settings.track_born(SECOND, "second");
    (settings, first, second)
}

/// The weight `value` written to `name`, in the session: the version the settings task makes.
fn write(settings: &mut TrialSettings, name: &str, value: u64) -> SettingsVersion {
    settings.written(name, value)
}

/// The value of the first world written as `value`, then imposed on the second from step
/// `at`: the version the settings task makes for the second world.
fn imposed(settings: &mut TrialSettings, value: u64, at: TickIndex) -> SettingsVersion {
    let version = write(settings, "trial.weight@first", value);
    settings.give_back_version(version);
    settings
        .impose(FIRST, SECOND, at)
        .unwrap_or_else(|error| panic!("imposed on the second world: {error}"))
}

/// The weight the copies hold.
fn weight(copies: &PublishedCopies) -> Option<SettingValue> {
    value_of(copies, DatedTrialSettings::WEIGHT)
}

/// Node 1 of step `tick`: applies every version due to the world's copies, and gives each
/// buffer back to the registry; the versions applied.
fn boundary(
    queue: &mut DatedQueue,
    tick: TickIndex,
    copies: &mut PublishedCopies,
    settings: &mut TrialSettings,
) -> Vec<u64> {
    let mut applied = Vec::new();
    // Step 1c clears the changed fields once, then applies every version due.
    copies.clear_changed();
    while let Some(entry) = queue.pop_due(tick) {
        assert!(entry.at <= tick);
        let DatedItem::Settings(mut delta) = entry.item;
        applied.push(delta.version());
        copies.apply_delta(&mut delta);
        settings.give_back(delta);
    }
    applied
}

#[test]
fn settings_version_dated_at_first_unbegun_step() {
    let (mut settings, mut first, mut second) = registry();
    let (mut first_queue, mut second_queue) = (DatedQueue::new(), DatedQueue::new());
    // The first world has begun step 9, the second step 2: each gets the version at the
    // first step it has not begun.
    let mut version = write(&mut settings, "trial.weight", 5);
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
    settings.give_back_version(version);
    assert_eq!(first_queue.next_at(), Some(TickIndex(10)));

    // Nothing before its step; the value at its step, in each world.
    assert!(boundary(&mut first_queue, TickIndex(9), &mut first, &mut settings).is_empty());
    assert_eq!(weight(&first), Some(SettingValue::Unsigned(1)));
    assert_eq!(
        boundary(&mut first_queue, TickIndex(10), &mut first, &mut settings).len(),
        1
    );
    assert_eq!(weight(&first), Some(SettingValue::Unsigned(5)));
    assert_eq!(
        boundary(&mut second_queue, TickIndex(3), &mut second, &mut settings).len(),
        1
    );
    assert_eq!(weight(&second), Some(SettingValue::Unsigned(5)));

    // Two versions dated at the same step apply in the order they were dated.
    let mut numbers = Vec::new();
    for value in [6, 7] {
        let mut version = write(&mut settings, "trial.weight@first", value);
        numbers.push(version.number());
        let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
            panic!("a buffer for the first world");
        };
        first_queue.push_settings(delta, TickIndex(12));
        settings.give_back_version(version);
    }
    assert_eq!(
        boundary(&mut first_queue, TickIndex(12), &mut first, &mut settings),
        numbers
    );
    assert_eq!(weight(&first), Some(SettingValue::Unsigned(7)));
    assert!(first_queue.is_empty());
}

#[test]
fn version_forced_at_its_step() {
    let (mut settings, _, mut second) = registry();
    let mut queue = DatedQueue::new();
    // The first world decides; its value is imposed on the second from step 20, the
    // first step neither has begun.
    let mut version = imposed(&mut settings, 9, TickIndex(20));
    let Some(delta) = version.take_delta(PublishTarget::Track(SECOND)) else {
        panic!("a buffer for the second world");
    };
    assert_eq!(delta.at(), Some(TickIndex(20)));
    // The second world has begun step 4 only: the version waits for step 20.
    assert_eq!(queue.push_settings(delta, TickIndex(5)), TickIndex(20));
    settings.give_back_version(version);
    assert!(boundary(&mut queue, TickIndex(19), &mut second, &mut settings).is_empty());
    assert_eq!(
        boundary(&mut queue, TickIndex(20), &mut second, &mut settings).len(),
        1
    );
    assert_eq!(weight(&second), Some(SettingValue::Unsigned(9)));

    // A step already begun cannot be gone back to: the version applies at the first step
    // not begun, and the step given back says so.
    let mut version = imposed(&mut settings, 11, TickIndex(21));
    let Some(delta) = version.take_delta(PublishTarget::Track(SECOND)) else {
        panic!("a buffer for the second world");
    };
    assert_eq!(queue.push_settings(delta, TickIndex(30)), TickIndex(30));
    settings.give_back_version(version);
    assert_eq!(
        boundary(&mut queue, TickIndex(30), &mut second, &mut settings).len(),
        1
    );
    assert_eq!(weight(&second), Some(SettingValue::Unsigned(11)));
}

/// A version dated at a later step, as a replay forces it, then a newer one due now: the newer waits
/// behind it, and its value stays. Fault posed: each at its own step → the older version applies
/// last, and the world keeps the older value.
#[test]
fn a_newer_version_never_applies_before_an_older_one() {
    let (mut settings, mut first, _) = registry();
    let mut queue = DatedQueue::new();
    for (value, due) in [(6, 45), (7, 12)] {
        let mut version = write(&mut settings, "trial.weight@first", value);
        let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
            panic!("a buffer for the first world");
        };
        assert_eq!(queue.push_settings(delta, TickIndex(due)), TickIndex(45));
        settings.give_back_version(version);
    }
    assert!(boundary(&mut queue, TickIndex(44), &mut first, &mut settings).is_empty());
    assert_eq!(
        boundary(&mut queue, TickIndex(45), &mut first, &mut settings).len(),
        2
    );
    assert_eq!(weight(&first), Some(SettingValue::Unsigned(7)));
}

#[test]
fn dated_queue_allocates_nothing_in_steady_state() {
    let (mut settings, mut first, _) = registry();
    let mut queue = DatedQueue::new();
    let mut frame_side = Vec::new();
    for (tick, round) in (0..200_u64).enumerate() {
        let tick = TickIndex(u64::try_from(tick).unwrap_or(u64::MAX));
        let mut version = write(&mut settings, "trial.weight@first", round % 2 + 2);
        let Some(delta) = version.take_delta(PublishTarget::Track(FIRST)) else {
            panic!("a buffer for the first world");
        };
        settings.give_back_version(version);
        // The frame's part: dated, then taken and applied at node 1 of its step.
        let mut delta = Some(delta);
        let alloc = allocations_of!(|| {
            if let Some(delta) = delta.take() {
                queue.push_settings(delta, tick);
            }
            first.clear_changed();
            while let Some(entry) = queue.pop_due(tick) {
                let DatedItem::Settings(mut delta) = entry.item;
                first.apply_delta(&mut delta);
                settings.give_back(delta);
            }
        });
        if round > 0 {
            frame_side.push(alloc);
        }
    }
    assert!(frame_side.iter().all(|count| *count == 0), "{frame_side:?}");
    assert_eq!(weight(&first), Some(SettingValue::Unsigned(3)));
}
