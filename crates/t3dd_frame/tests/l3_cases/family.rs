//! The families of systems with a cadence and a budget (`docs/design/frame.md` §3.16 point 9,
//! amendment 10 point 36, amendment 12 points 66, 67 and 70 (c), (f)): one step in n spread
//! entity by entity, n passes per step in their order and read from the module's setting, the
//! quota of the family shared among its nodes, its weight read at the boundary, a name taken
//! twice refused.

use core::num::NonZeroU32;
use std::sync::Mutex;

use t3dd_base::{Nanos, TrackId};
use t3dd_ecs::{Component, EcsError, Query, ReflectedValues, system};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::family::{
    FAMILY_BUDGET_PERMILLE, Families, FamilyCadence, FamilyPasses, FamilySteps, StepQuota,
    SystemFamily, codes,
};
use t3dd_frame::settings::FrameFamilySettings;
use t3dd_frame::step::{StepSystem, StepTemplate};
use t3dd_settings::{FieldIndex, SettingSetValue, SettingValue};

use core::sync::atomic::{AtomicU32, Ordering};

use super::trial::{Mark, TestSettings, add_track_in, add_track_of, core, trial_world_with_l1d};
use crate::l2_common::settings::{TRIAL_TRACK_SET, key};
use crate::l2_common::{Rig, STEP_120, locked, within};

/// What the systems of the families saw: their name, the step, the pass, their share.
static SEEN: Mutex<Vec<(&'static str, u64, u32, u32)>> = Mutex::new(Vec::new());

/// The entities the system of the spread family served: the step, the index.
static SERVED: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());

/// Writes what `name` saw, and serves its share.
fn saw(name: &'static str, quota: &StepQuota<'_>) {
    locked(&SEEN).push((name, quota.tick().0, quota.pass(), quota.units()));
    quota.served(quota.units());
}

/// What the systems whose name starts with `prefix` saw, in their order.
fn seen(prefix: &str) -> Vec<(&'static str, u64, u32, u32)> {
    locked(&SEEN)
        .iter()
        .filter(|(name, _, _, _)| name.starts_with(prefix))
        .copied()
        .collect()
}

/// Serves the marks due at this step.
#[system(module = "trial", family = "trial_spread")]
fn spread(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    let tick = quota.tick().0;
    let mut served = 0;
    marks.for_each_chunk(|view| {
        for &entity in view.entities() {
            if quota.is_due(entity) {
                locked(&SERVED).push((tick, entity.raw().index()));
                served += 1;
            }
        }
    })?;
    quota.served(served);
    Ok(())
}

#[system(module = "trial", family = "trial_passes")]
fn passes_a(quota: StepQuota<'_>) {
    saw("passes.a", &quota);
}

#[system(module = "trial", family = "trial_passes", after = "trial.passes_a")]
fn passes_b(quota: StepQuota<'_>) {
    saw("passes.b", &quota);
}

#[system(module = "trial", family = "trial_setting")]
fn setting_a(quota: StepQuota<'_>) {
    saw("setting.a", &quota);
}

#[system(module = "trial", family = "trial_solve")]
fn solve_a(quota: StepQuota<'_>) {
    saw("solve.a", &quota);
}

#[system(module = "trial", family = "trial_solve", after = "trial.solve_a")]
fn solve_b(quota: StepQuota<'_>) {
    saw("solve.b", &quota);
}

#[system(module = "trial", family = "trial_weight")]
fn weighed(quota: StepQuota<'_>) {
    quota.served(quota.units());
}

/// A count known not to be zero.
fn count(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN)
}

/// The family `text` of `cadence`, its passes read where `passes` says.
fn family(text: &str, cadence: FamilyCadence, passes: Option<FamilyPasses>) -> Families {
    let mut families = Families::new();
    if let Err(error) = families.declare(SystemFamily {
        name: key(text),
        cadence,
        default_budget_permille: 100,
        passes,
    }) {
        panic!("a family of the tests: {error}");
    }
    families
}

/// A rig with a track whose systems are `systems`, of the families `declared`.
fn track(systems: &[StepSystem], declared: Families) -> (Rig, TrackId) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let template = StepTemplate::ordinary().with_families(declared);
    let service = super::trial::idle(&rig);
    let (track, _) = add_track_of(&mut rig, "l3.family", template, systems, false, service);
    (rig, track)
}

/// Plays the steps `from` to `to` (excluded) of the track of `rig`.
fn play(rig: &mut Rig, start: Nanos, from: u64, to: u64) {
    for step in from..to {
        rig.settle(Nanos(start.0 + step * STEP_120));
    }
}

/// The state of the families in the world of `track`, at home, read by `read`.
fn steps_of<T>(rig: &mut Rig, track: TrackId, read: impl Fn(&FamilySteps) -> T) -> T {
    let Some(lot) = rig.conductor.track_lot(track) else {
        panic!("the track is home");
    };
    match lot.world.resource::<FamilySteps>() {
        Ok(steps) => read(&steps),
        Err(error) => panic!("the state of the families: {error}"),
    }
}

#[test]
fn family_cadence_spreads_by_phase() {
    within(|| {
        let declared = family("trial_spread", FamilyCadence::OneIn(count(4)), None);
        let (mut rig, track) = track(&[core(&SPREAD)], declared);
        let Some(lot) = rig.conductor.track_lot(track) else {
            panic!("the track is home");
        };
        for value in 0..400 {
            let made = lot
                .world
                .create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]));
            assert!(made.is_ok());
        }
        let start = rig.conductor.time();
        play(&mut rig, start, 0, 8);
        let served = locked(&SERVED).clone();
        // One system alone: a quarter of the entities at each step, each entity once in four
        // steps, at its own step.
        for tick in 0..8 {
            let at = served.iter().filter(|(of, _)| *of == tick).count();
            assert_eq!(at, 100, "step {tick}");
        }
        for index in 0..400 {
            let ticks: Vec<u64> = served
                .iter()
                .filter(|(_, of)| *of == index)
                .map(|(tick, _)| *tick)
                .collect();
            assert_eq!(ticks.len(), 2, "entity {index}");
            assert_eq!(ticks[1] - ticks[0], 4);
            assert_eq!((u64::from(index) + ticks[0]) % 4, 0);
        }
    });
}

#[test]
fn family_substeps_run_n_times() {
    within(|| {
        let declared = family("trial_passes", FamilyCadence::SubSteps(count(3)), None);
        let (mut rig, track) = track(&[core(&PASSES_A), core(&PASSES_B)], declared);
        let start = rig.conductor.time();
        play(&mut rig, start, 0, 2);
        let seen: Vec<(&str, u64, u32)> = seen("passes.")
            .into_iter()
            .map(|(name, tick, pass, _)| (name, tick, pass))
            .collect();
        let mut expected = Vec::new();
        for tick in 0..2 {
            for pass in 0..3 {
                expected.push(("passes.a", tick, pass));
                expected.push(("passes.b", tick, pass));
            }
        }
        // Three passes at each step, pass by pass, each in the order of the family.
        assert_eq!(seen, expected);
        assert_eq!(
            steps_of(&mut rig, track, |steps| steps.passes("trial_passes")),
            Some(3)
        );
    });
}

/// The passes of the family `trial_setting`: the value of the set of the tests.
fn passes_of(copy: &dyn SettingSetValue) -> Option<u32> {
    match copy.read(FieldIndex(0)) {
        SettingValue::Unsigned(passes) => u32::try_from(passes).ok(),
        _ => None,
    }
}

#[test]
fn family_substeps_follow_their_setting() {
    within(|| {
        let passes = FamilyPasses {
            set: &TRIAL_TRACK_SET,
            read: passes_of,
        };
        let declared = family(
            "trial_setting",
            FamilyCadence::SubSteps(count(3)),
            Some(passes),
        );
        let (mut rig, track) = track(&[core(&SETTING_A)], declared);
        let mut settings = TestSettings::new(&[("trial", &TRIAL_TRACK_SET)]);
        settings.born(&mut rig, track, "family");
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@family",
            SettingValue::Unsigned(2),
        );
        let start = rig.conductor.time();
        play(&mut rig, start, 0, 2);
        // Read at the boundary of step 0: two passes of the three compiled, the third shut.
        let passes: Vec<u32> = seen("setting.")
            .iter()
            .filter(|(_, tick, _, _)| *tick == 1)
            .map(|(_, _, pass, _)| *pass)
            .collect();
        assert_eq!(passes, vec![0, 1]);
        assert_eq!(
            steps_of(&mut rig, track, |steps| steps.passes("trial_setting")),
            Some(2)
        );
        // Out of the bound compiled: the passes before stay.
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@family",
            SettingValue::Unsigned(9),
        );
        play(&mut rig, start, 2, 3);
        assert_eq!(
            steps_of(&mut rig, track, |steps| steps.passes("trial_setting")),
            Some(2)
        );
    });
}

#[test]
fn family_quota_shared_among_its_nodes() {
    within(|| {
        let declared = family("trial_solve", FamilyCadence::SubSteps(count(3)), None);
        let (mut rig, track) = track(&[core(&SOLVE_A), core(&SOLVE_B)], declared);
        let start = rig.conductor.time();
        for step in 0..12 {
            play(&mut rig, start, step, step + 1);
            let quota = steps_of(&mut rig, track, |steps| steps.quota("trial_solve"));
            let shares: Vec<u32> = seen("solve.")
                .iter()
                .filter(|(_, tick, _, _)| *tick == step)
                .map(|(_, _, _, share)| *share)
                .collect();
            // The six nodes of the step share the quota of the family, in the order of their
            // ranks: never the whole quota each, whatever the number of systems and passes.
            assert_eq!(
                Some(shares.iter().sum::<u32>()),
                quota,
                "step {step}: {shares:?}"
            );
            let (most, least) = (
                shares.iter().copied().max().unwrap_or(0),
                shares.iter().copied().min().unwrap_or(0),
            );
            assert!(most - least <= 1, "step {step}: {shares:?}");
            assert!(
                shares.windows(2).all(|pair| pair[0] >= pair[1]),
                "{shares:?}"
            );
        }
    });
}

#[test]
fn quota_weight_changes_at_the_next_boundary() {
    within(|| {
        let declared = family("trial_weight", FamilyCadence::EveryStep, None);
        let (mut rig, track) = track(&[core(&WEIGHED)], declared);
        let mut settings = TestSettings::new(&[("frame", FrameFamilySettings::DECL)]);
        settings.born(&mut rig, track, "weight");
        let start = rig.conductor.time();
        play(&mut rig, start, 0, 1);
        let declared_weight = FrameFamilySettings::default().quota_weight;
        assert_eq!(
            steps_of(&mut rig, track, FamilySteps::quota_weight),
            declared_weight
        );
        settings.write_project(
            &mut rig,
            track,
            "frame.family.quota_weight",
            SettingValue::Float(0.5),
        );
        // Deposited, not yet applied: the weight before holds until the next boundary.
        assert_eq!(
            steps_of(&mut rig, track, FamilySteps::quota_weight),
            declared_weight
        );
        play(&mut rig, start, 1, 2);
        assert_eq!(steps_of(&mut rig, track, FamilySteps::quota_weight), 0.5);
    });
}

#[test]
fn family_duplicate_refused() {
    let mut declared = family("trial_once", FamilyCadence::EveryStep, None);
    let again = declared.declare(SystemFamily {
        name: key("trial_once"),
        cadence: FamilyCadence::OneIn(count(2)),
        default_budget_permille: 10,
        passes: None,
    });
    assert!(matches!(again, Err(error) if error.code == codes::FAMILY_DUPLICATE));
    assert_eq!(declared.iter().count(), 1);
    // A budget out of its bounds is refused, by its code; its two bounds are admitted.
    for (name, budget, admitted) in [
        ("trial_none", 0, false),
        ("trial_least", *FAMILY_BUDGET_PERMILLE.start(), true),
        ("trial_most", *FAMILY_BUDGET_PERMILLE.end(), true),
        ("trial_past", FAMILY_BUDGET_PERMILLE.end() + 1, false),
    ] {
        let declared_now = declared.declare(SystemFamily {
            name: key(name),
            cadence: FamilyCadence::EveryStep,
            default_budget_permille: budget,
            passes: None,
        });
        match declared_now {
            Ok(()) => assert!(admitted, "{name}"),
            Err(error) => {
                assert!(!admitted, "{name}");
                assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
            }
        }
    }
    // A system of a family no module declared is refused when the step is assembled.
    let world = super::trial::trial_world();
    let refused = StepTemplate::ordinary()
        .assemble(&t3dd_frame::step::StepTarget::of(&world), &[core(&SPREAD)]);
    assert!(matches!(refused, Err(error) if error.code == codes::FAMILY_UNKNOWN));
}

/// What the system of the cut served at each call: the step, the units of its share, the rows
/// it served, and the row it started from.
static CUT_SERVED: Mutex<Vec<(u64, u32, u32, u32)>> = Mutex::new(Vec::new());

/// The row the system of the cut serves next, kept from one step to the next.
static CUT_CURSOR: AtomicU32 = AtomicU32::new(0);

/// Serves its share of the marks, from the cursor, in the order of the rows of its query: it
/// stops at its share, and the next step goes on from there.
#[system(module = "trial", family = "trial_cut")]
fn cut(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    let share = quota.units();
    let from = CUT_CURSOR.load(Ordering::Acquire);
    let mut row = 0_u32;
    let mut served = 0_u32;
    marks.for_each(|_| {
        if row >= from && served < share {
            served += 1;
        }
        row += 1;
    })?;
    let next = if row == 0 { 0 } else { (from + served) % row };
    CUT_CURSOR.store(next, Ordering::Release);
    locked(&CUT_SERVED).push((quota.tick().0, share, served, from));
    quota.served(served);
    Ok(())
}

/// The size of the test: the marks of the world of the cut, many blocks of a query.
const CUT_MARKS: u64 = 20_000;

#[test]
fn family_share_served_once_whatever_the_cut() {
    within(|| {
        // One and four workers, two sizes of the blocks of a query.
        for (workers, l1d) in [
            (1, 128 * 1024),
            (4, 128 * 1024),
            (1, 4 * 1024),
            (4, 4 * 1024),
        ] {
            locked(&CUT_SERVED).clear();
            CUT_CURSOR.store(0, Ordering::Release);
            let mut rig = Rig::new(workers, &FrameSettings::default());
            let template = StepTemplate::ordinary().with_families(family(
                "trial_cut",
                FamilyCadence::EveryStep,
                None,
            ));
            let service = super::trial::idle(&rig);
            let world = trial_world_with_l1d(l1d);
            let (track, _) = add_track_in(
                &mut rig,
                "l3.cut",
                template,
                &[core(&CUT)],
                false,
                service,
                world,
            );
            let Some(lot) = rig.conductor.track_lot(track) else {
                panic!("the track is home");
            };
            for value in 0..CUT_MARKS {
                let made = lot
                    .world
                    .create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]));
                assert!(made.is_ok());
            }
            let start = rig.conductor.time();
            play(&mut rig, start, 0, 6);
            let served = locked(&CUT_SERVED).clone();
            // One call per step, whatever the cut of the query: the share served once, never
            // once per block; the system stops at its share.
            let ticks: Vec<u64> = served.iter().map(|(tick, _, _, _)| *tick).collect();
            assert_eq!(
                ticks,
                (0..6).collect::<Vec<_>>(),
                "{workers} workers, {l1d} bytes"
            );
            let marks = u32::try_from(CUT_MARKS).unwrap_or(u32::MAX);
            for (tick, share, rows, from) in &served {
                let left = marks - from;
                assert_eq!(
                    *rows,
                    (*share).min(left),
                    "step {tick}, {workers} workers, {l1d} bytes"
                );
            }
            // The next step goes on where the step before stopped.
            for pair in served.windows(2) {
                let (before, after) = (pair[0], pair[1]);
                assert_eq!((before.3 + before.2) % marks, after.3);
            }
        }
    });
}
