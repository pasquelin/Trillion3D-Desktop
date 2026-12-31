//! The families of systems with a cadence and a budget (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` §3.16): one step in
//! n spread entity by entity, n passes per step in their order and read from the module's setting,
//! the quota of the family shared among its nodes, its weight read at the boundary, a name taken
//! twice refused.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{PERMILLE, Rate, TickIndex, TrackId};
use t3dd_ecs::{
    AuthorityCheck, Component, DeferredWriter, EcsError, Query, ReflectedValues, WakeAt, World,
    system,
};
use t3dd_frame::clock::SimClock;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::family::{
    FAMILY_BUDGET_DEFAULT_PERMILLE, FAMILY_BUDGET_PERMILLE, Families, FamilyCadence, FamilyPasses,
    FamilySteps, StepQuota, SystemFamily, codes,
};
use t3dd_frame::settings::FrameFamilySettings;
use t3dd_frame::step::{STEP_GRAPH, StepSystem, StepTemplate};
use t3dd_frame::test_support::declare_test_family;
use t3dd_frame::track::TrackState;
use t3dd_settings::{SettingSetValue, SettingValue};

use super::trial::{Mark, TestSettings, add_track_in, play, trial_world, trial_world_with_l1d};
use crate::l2_common::settings::{TrialTrack, as_u32};
use crate::l2_common::{Rig, STEP_120, within};

/// What the systems of the families saw: their name, the step, the pass, their share.
static SEEN: Mutex<Vec<(&'static str, u64, u32, u32)>> = Mutex::new(Vec::new());

/// The entities the system of the spread family served: the step, the index.
static SERVED: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());

/// Writes what `name` saw, and serves its share.
fn saw(name: &'static str, quota: &StepQuota<'_>) {
    SEEN.locked()
        .push((name, quota.tick().0, quota.pass(), quota.units()));
    quota.served(quota.units());
}

/// What the systems whose name starts with `prefix` saw, in their order.
fn seen(prefix: &str) -> Vec<(&'static str, u64, u32, u32)> {
    SEEN.locked()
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
                SERVED.locked().push((tick, entity.raw().index()));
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

/// Serves its units, apart from what the other systems saw.
#[system(module = "trial", family = "trial_logged")]
fn logged(quota: StepQuota<'_>) {
    quota.served(quota.units());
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
    if let Err(error) = declare_test_family(
        &mut families,
        t3dd_base::ModuleName("trial"),
        name_key(text),
        cadence,
        passes,
    ) {
        panic!("a family of the tests: {error}");
    }
    families
}

/// A rig with a track whose systems are `systems`, of the families `declared`.
fn track(systems: &[StepSystem], declared: Families) -> (Rig, TrackId) {
    track_in(2, systems, declared, trial_world())
}

/// A rig of `workers` workers with a track of the world `world`, whose systems are `systems`,
/// of the families `declared`.
fn track_in(
    workers: u32,
    systems: &[StepSystem],
    declared: Families,
    world: World,
) -> (Rig, TrackId) {
    let mut rig = Rig::new(workers, &FrameSettings::default());
    let template = StepTemplate::ordinary().with_families(declared);
    let service = super::trial::idle(&rig);
    let (track, _) = add_track_in(
        &mut rig,
        "l3.family",
        template,
        systems,
        false,
        service,
        world,
    );
    (rig, track)
}

/// Creates `count` marks in the world of `track`, at home, of the values 0 to `count`.
fn add_marks(rig: &mut Rig, track: TrackId, count: u64) {
    let lot = rig.home_lot(track);
    for value in 0..count {
        let made = lot
            .world
            .create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]));
        assert!(made.is_ok());
    }
}

/// The state of the families in the world of `track`, at home, read by `read`.
fn steps_of<T>(rig: &mut Rig, track: TrackId, read: impl Fn(&FamilySteps) -> T) -> T {
    let lot = rig.home_lot(track);
    match lot.world.resource::<FamilySteps>() {
        Ok(steps) => read(&steps),
        Err(error) => panic!("the state of the families: {error}"),
    }
}

#[test]
fn family_cadence_spreads_by_phase() {
    within(|| {
        let declared = family("trial_spread", FamilyCadence::OneIn(count(4)), None);
        let (mut rig, track) = track(&[StepSystem::core(&SPREAD)], declared);
        add_marks(&mut rig, track, 400);
        let start = rig.conductor.time();
        play(&mut rig, start, 0..8);
        let served = SERVED.locked().clone();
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
        let (mut rig, track) = track(
            &[StepSystem::core(&PASSES_A), StepSystem::core(&PASSES_B)],
            declared,
        );
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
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
    as_u32(&copy.read(TrialTrack::WEIGHT.field))
}

#[test]
fn family_substeps_follow_their_setting() {
    within(|| {
        let passes = FamilyPasses {
            set: TrialTrack::DECL,
            read: passes_of,
        };
        let declared = family(
            "trial_setting",
            FamilyCadence::SubSteps(count(3)),
            Some(passes),
        );
        let (mut rig, track) = track(&[StepSystem::core(&SETTING_A)], declared);
        let mut settings = TestSettings::new(&[("trial", TrialTrack::DECL)]);
        settings.born(&mut rig, track, "family");
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@family",
            SettingValue::Unsigned(2),
        );
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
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
        play(&mut rig, start, 2..3);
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
        let (mut rig, track) = track(
            &[StepSystem::core(&SOLVE_A), StepSystem::core(&SOLVE_B)],
            declared,
        );
        let start = rig.conductor.time();
        for step in 0..12 {
            play(&mut rig, start, step..step + 1);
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

/// The quota of a family is written in the history of its track at its first step and at each
/// change only, read by `frame.history.read` with the kind `quota`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` `002-architecture-conducteur-et-lots.md` A17.158):
/// the quota in force at each step is the last written before it.
#[test]
fn family_quota_is_written_when_it_changes() {
    within(|| {
        let declared = family("trial_logged", FamilyCadence::SubSteps(count(3)), None);
        let (mut rig, track) = track(&[StepSystem::core(&LOGGED)], declared);
        let (board, reader) = t3dd_frame::commands::StatusBoard::new();
        rig.conductor.set_status_board(Some(Box::new(board)));
        let registry = t3dd_command::test_support::test_registry(
            &[&t3dd_frame::commands::FRAME_SET],
            vec![Box::new(reader)],
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let mut settings = TestSettings::new(&[("frame", FrameFamilySettings::DECL)]);
        settings.born(&mut rig, track, "logged");
        let start = rig.conductor.time();
        let mut quotas = Vec::new();
        for step in 0..12 {
            if step == 6 {
                // A weight halved: the quota changes at the next boundary, whatever the time.
                settings.write_project(
                    &mut rig,
                    track,
                    FrameFamilySettings::QUOTA_WEIGHT_NAME,
                    SettingValue::Float(FrameFamilySettings::default().quota_weight / 2.0),
                );
            }
            play(&mut rig, start, step..step + 1);
            quotas.push(steps_of(&mut rig, track, |steps| {
                steps.quota("trial_logged")
            }));
        }
        let page: t3dd_frame::commands::HistoryPage = t3dd_command::test_support::result_now(
            &registry,
            t3dd_frame::commands::FrameHistoryReadCommand::NAME,
            &format!(r#"{{"track":"{}","kind":"quota"}}"#, track.to_raw()),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        assert!(page.records.is_empty() && page.images.is_empty());
        let written: Vec<(u64, u32)> = page
            .quotas
            .iter()
            .map(|entry| {
                assert_eq!(entry.family, 0, "one family: {page:?}");
                (entry.tick, entry.quota)
            })
            .collect();
        assert_eq!(written.first().map(|first| first.0), Some(0), "{written:?}");
        assert!(
            written.len() >= 2 && quotas.first() != quotas.last(),
            "the weight changed the quota, written: {written:?} {quotas:?}"
        );
        // Each record is a change, and the last written before each step is its quota.
        assert!(
            written.windows(2).all(|pair| pair[0].1 != pair[1].1),
            "{written:?}"
        );
        for (step, quota) in quotas.iter().enumerate() {
            let step = u64::try_from(step).unwrap_or(u64::MAX);
            let in_force = written
                .iter()
                .rev()
                .find(|(tick, _)| *tick <= step)
                .map(|(_, quota)| *quota);
            assert_eq!(in_force, *quota, "step {step}: {written:?}");
        }
    });
}

#[test]
fn quota_weight_changes_at_the_next_boundary() {
    within(|| {
        let declared = family("trial_weight", FamilyCadence::EveryStep, None);
        let (mut rig, track) = track(&[StepSystem::core(&WEIGHED)], declared);
        let mut settings = TestSettings::new(&[("frame", FrameFamilySettings::DECL)]);
        settings.born(&mut rig, track, "weight");
        let start = rig.conductor.time();
        play(&mut rig, start, 0..1);
        let declared_weight = FrameFamilySettings::default().quota_weight;
        assert_eq!(
            steps_of(&mut rig, track, FamilySteps::quota_weight),
            declared_weight
        );
        settings.write_project(
            &mut rig,
            track,
            FrameFamilySettings::QUOTA_WEIGHT_NAME,
            SettingValue::Float(0.5),
        );
        // Deposited, not yet applied: the weight before holds until the next boundary.
        assert_eq!(
            steps_of(&mut rig, track, FamilySteps::quota_weight),
            declared_weight
        );
        play(&mut rig, start, 1..2);
        assert_eq!(steps_of(&mut rig, track, FamilySteps::quota_weight), 0.5);
    });
}

#[test]
fn family_duplicate_refused() {
    let mut declared = family("trial_once", FamilyCadence::EveryStep, None);
    let again = declare_test_family(
        &mut declared,
        t3dd_base::ModuleName("trial"),
        name_key("trial_once"),
        FamilyCadence::OneIn(count(2)),
        None,
    );
    assert!(matches!(again, Err(error) if error.code == codes::FAMILY_DUPLICATE));
    assert_eq!(declared.iter().count(), 1);
    // A budget out of its bounds is refused, by its code; its two bounds are admitted.
    // Each default made by hand, the expression that gives it as its text: no constant holds
    // a value out of the bounds.
    macro_rules! by_hand {
        ($expression:expr) => {
            ($expression, stringify!($expression))
        };
    }
    for (name, (budget, text), admitted) in [
        ("trial_none", by_hand!(0), false),
        (
            "trial_least",
            by_hand!(*FAMILY_BUDGET_PERMILLE.start()),
            true,
        ),
        ("trial_most", by_hand!(*FAMILY_BUDGET_PERMILLE.end()), true),
        (
            "trial_past",
            by_hand!(FAMILY_BUDGET_PERMILLE.end() + 1),
            false,
        ),
    ] {
        let declared_now = declared.declare(SystemFamily {
            name: name_key(name),
            cadence: FamilyCadence::EveryStep,
            default_budget: t3dd_settings::KeyDefault {
                value: t3dd_settings::SettingType::to_value(&budget),
                module: t3dd_base::ModuleName("trial"),
                text,
            },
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
    let world = trial_world();
    let refused = StepTemplate::ordinary().assemble(
        &t3dd_frame::step::StepTarget::of(&world),
        &[StepSystem::core(&SPREAD)],
    );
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
    CUT_SERVED
        .locked()
        .push((quota.tick().0, share, served, from));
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
            CUT_SERVED.locked().clear();
            CUT_CURSOR.store(0, Ordering::Release);
            let (mut rig, track) = track_in(
                workers,
                &[StepSystem::core(&CUT)],
                family("trial_cut", FamilyCadence::EveryStep, None),
                trial_world_with_l1d(l1d),
            );
            add_marks(&mut rig, track, CUT_MARKS);
            let start = rig.conductor.time();
            play(&mut rig, start, 0..6);
            let served = CUT_SERVED.locked().clone();
            // One call per step, whatever the cut of the query: the share served once, never
            // once per block; the system stops at its share.
            let ticks: Vec<u64> = served.iter().map(|(tick, _, _, _)| *tick).collect();
            assert_eq!(
                ticks,
                (0..6).collect::<Vec<_>>(),
                "{workers} workers, {l1d} bytes"
            );
            let marks = t3dd_base::saturated_u32_of(CUT_MARKS);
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

/// The share of the slot `slot` among `nodes` nodes of a family whose quota is `quota`,
/// counted here, apart from the engine: the quota shared evenly, the remainder one unit each to
/// the first slots in the order of their ranks.
fn share_counted_apart(quota: u32, nodes: u32, slot: u32) -> u32 {
    quota / nodes + u32::from(slot < quota % nodes)
}

#[system(module = "trial", family = "trial_left")]
fn left_out(quota: StepQuota<'_>, deferred: &mut DeferredWriter<'_>) {
    // Changes of structure that say nothing of what they touch: a system of the authority.
    deferred.create(&mut ReflectedValues(&[(Mark::DECL, &Mark { value: 0 })]));
    saw("left.out", &quota);
}

#[system(module = "trial", family = "trial_left")]
fn left_in(quota: StepQuota<'_>) {
    saw("left.in", &quota);
}

#[test]
fn a_member_left_out_leaves_no_empty_place() {
    within(|| {
        // A world whose authority is elsewhere leaves out the first member of the family.
        let mut world = trial_world();
        assert!(world.set_authority_check(AuthorityCheck::Remote).is_ok());
        let declared = family("trial_left", FamilyCadence::SubSteps(count(2)), None);
        let (mut rig, track) = track_in(
            2,
            &[StepSystem::core(&LEFT_OUT), StepSystem::core(&LEFT_IN)],
            declared,
            world,
        );
        let start = rig.conductor.time();
        for step in 0..3 {
            play(&mut rig, start, step..step + 1);
            let quota =
                steps_of(&mut rig, track, |steps| steps.quota("trial_left")).unwrap_or_default();
            // The member placed plays each pass of the step with a share, and the shares hold
            // the whole quota: no place is kept for the member left out.
            let given: u32 = seen("left.in")
                .iter()
                .filter(|(_, tick, _, _)| *tick == step)
                .map(|(_, _, pass, share)| {
                    assert!(*share > 0, "step {step} pass {pass}");
                    *share
                })
                .sum();
            assert_eq!(given, quota, "step {step}");
        }
        // The three steps and both their passes, in their order, and no other.
        let played: Vec<(u64, u32)> = seen("left.in")
            .iter()
            .map(|(_, tick, pass, _)| (*tick, *pass))
            .collect();
        assert_eq!(played, vec![(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
        assert!(seen("left.out").is_empty());
    });
}

#[system(module = "trial", family = "trial_never")]
fn never_a(quota: StepQuota<'_>) {
    saw("never.a", &quota);
}

#[system(module = "trial", family = "trial_never", after = "trial.never_a")]
fn never_b(quota: StepQuota<'_>) {
    saw("never.b", &quota);
}

#[test]
fn family_never_slows_the_step() {
    within(|| {
        // Two systems, three passes: six nodes, whose shares together hold the quota of the
        // family, the budget of the step, never more.
        let (members, passes) = (2, 3);
        let nodes = members * passes;
        let declared = family("trial_never", FamilyCadence::SubSteps(count(passes)), None);
        let (mut rig, track) = track(
            &[StepSystem::core(&NEVER_A), StepSystem::core(&NEVER_B)],
            declared,
        );
        let start = rig.conductor.time();
        // The budget of the family in nanoseconds, counted here: its share by default (per mille,
        // the engine's constant) of the nominal step.
        let budget_ns = STEP_120 * u64::from(FAMILY_BUDGET_DEFAULT_PERMILLE) / PERMILLE;
        for step in 0..12 {
            play(&mut rig, start, step..step + 1);
            let (quota, mean_ns) = steps_of(&mut rig, track, |steps| {
                (steps.quota("trial_never"), steps.mean_ns("trial_never"))
            });
            let quota = quota.unwrap_or_default();
            // The quota holds no more units than the budget at the mean duration measured, but
            // the least unit of each node.
            let held = match mean_ns {
                Some(mean) if mean > 0.0 => (budget_ns as f64 / mean) as u32,
                _ => 0,
            };
            assert!(
                quota <= held.max(nodes),
                "step {step}: a quota of {quota} past the budget, which holds {held}"
            );
            let given: Vec<(&str, u32, u32)> = seen("never.")
                .iter()
                .filter(|(_, tick, _, _)| *tick == step)
                .map(|(name, _, pass, share)| (*name, *pass, *share))
                .collect();
            assert_eq!(
                given.len(),
                usize::try_from(nodes).unwrap_or_default(),
                "step {step}"
            );
            for (name, pass, share) in &given {
                let member = u32::from(*name == "never.b");
                let slot = pass * members + member;
                assert_eq!(
                    *share,
                    share_counted_apart(quota, nodes, slot),
                    "step {step}, {name} pass {pass}"
                );
            }
            assert_eq!(given.iter().map(|(_, _, share)| share).sum::<u32>(), quota);
        }
    });
}

/// A member of a family whose passes follow a setting: at its second pass alone, it asks to be
/// called back at the next step.
#[system(module = "trial", family = "trial_shut_pass")]
fn shut_pass_asker(quota: StepQuota<'_>, mut wake: WakeAt<'_>) {
    if quota.pass() == 1 {
        wake.after(1);
    }
}

/// The steps the test of the gate shut without a reopening plays once the pass is shut.
const SHUT_PASS_STEPS: u64 = 12;

/// The invariant the promise of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `006-systemes-ressources-et-couts.md` precision 24 point 37 (b) stands on (`004-detection-de-changement-et-requetes.md` precision 77
/// point 1): a gate shut without a step it reopens at (here a pass past the passes of the step)
/// gives no deadline, and its family keeps its track awake meanwhile. Were a family to let its
/// track sleep, the deadline its node keeps would never be served without a wake: the test
/// breaks there.
#[test]
fn a_family_keeps_its_track_awake_while_a_gate_shut_without_reopening_holds_a_deadline() {
    within(|| {
        let passes = FamilyPasses {
            set: TrialTrack::DECL,
            read: passes_of,
        };
        let declared = family(
            "trial_shut_pass",
            FamilyCadence::SubSteps(count(2)),
            Some(passes),
        );
        let (mut rig, track) = track(&[StepSystem::core(&SHUT_PASS_ASKER)], declared);
        let mut settings = TestSettings::new(&[("trial", TrialTrack::DECL)]);
        settings.born(&mut rig, track, "shut_pass");
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@shut_pass",
            SettingValue::Unsigned(2),
        );
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        // One pass from the next boundary: the node of the second pass is shut past the
        // deadline it asked, without a step it reopens at.
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@shut_pass",
            SettingValue::Unsigned(1),
        );
        for step in 2..2 + SHUT_PASS_STEPS {
            play(&mut rig, start, step..step + 1);
            assert_eq!(
                steps_of(&mut rig, track, |steps| steps.passes("trial_shut_pass")),
                Some(1)
            );
            assert_eq!(rig.home_lot(track).world.next_deadline(STEP_GRAPH), None);
            assert_eq!(
                rig.track_state(track),
                TrackState::Awake,
                "asleep after step {step}"
            );
        }
    });
}

/// The steps `reopen_asker` ran at.
static REOPEN_CALLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The rate of the family of the test of the reopening: one step in four of a track at 120
/// steps a second.
const REOPEN_RATE_HZ: u32 = 30;

/// The steps of the family of the test of the reopening between two of its openings.
const REOPEN_PERIOD: u64 = 4;

/// The steps the test of the reopening plays: three openings of the family.
const REOPEN_STEPS: u64 = 3 * REOPEN_PERIOD;

/// A member of a family at a rate of its own that asks, at each run, to be called back at the
/// next step: a step its family is shut at.
#[system(module = "trial", family = "trial_reopen")]
fn reopen_asker(quota: StepQuota<'_>, mut wake: WakeAt<'_>) {
    REOPEN_CALLS.locked().push(quota.tick().0);
    wake.after(1);
}

#[test]
fn a_deadline_its_family_shuts_waits_for_the_step_it_reopens_at() {
    within(|| {
        let rate = Rate::whole(REOPEN_RATE_HZ);
        let declared = family("trial_reopen", FamilyCadence::Rate(rate), None);
        let (mut rig, track) = track(&[StepSystem::core(&REOPEN_ASKER)], declared);
        let start = rig.conductor.time();
        // After each step: the step, and the deadline the end of the step reads.
        let mut read = Vec::new();
        for step in 0..REOPEN_STEPS {
            play(&mut rig, start, step..step + 1);
            let world = &rig.home_lot(track).world;
            let tick = world
                .resource::<SimClock>()
                .map_or(u64::MAX, |clock| clock.tick.0);
            read.push((tick, world.next_deadline(STEP_GRAPH)));
        }
        let calls = REOPEN_CALLS.locked().clone();
        assert!(calls.len() >= 2, "{calls:?}");
        let (first, second) = (calls[0], calls[1]);
        // The family opens one step in four; the deadline it shut is the step it reopens at,
        // never the next one, from the step past the deadline on.
        assert_eq!(second - first, REOPEN_PERIOD, "{calls:?}");
        for &(tick, deadline) in &read {
            if tick > first && tick < second {
                assert_eq!(
                    deadline,
                    Some(TickIndex(second)),
                    "after step {tick}: {read:?}"
                );
            }
        }
    });
}
