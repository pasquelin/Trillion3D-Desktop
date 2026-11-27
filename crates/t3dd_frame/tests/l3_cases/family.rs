//! The families of systems with a cadence and a budget (`docs/design/frame.md` §3.16 point 9,
//! amendment 10 point 36): one step in n spread by phase, n passes per step in their order, a
//! name taken twice refused.

use core::num::NonZeroU32;
use std::sync::Mutex;

use t3dd_base::{NameKey, Nanos};
use t3dd_ecs::system;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::family::{
    Families, FamilyCadence, FrameFamilySettings, StepQuota, SystemFamily, codes,
};
use t3dd_frame::step::{StepTemplate, place_step_hooks};

use super::trial::{add_track_of, core};
use crate::l2_common::{Rig, STEP_120, idle_service, locked, within};

/// What the systems of the families saw: their name, the step, the pass.
static SEEN: Mutex<Vec<(&'static str, u64, u32)>> = Mutex::new(Vec::new());

/// Writes what `name` saw.
fn saw(name: &'static str, quota: &StepQuota<'_>) {
    locked(&SEEN).push((name, quota.tick().0, quota.pass()));
    quota.served(1);
}

/// What the systems whose name starts with `prefix` saw, in their order.
fn seen(prefix: &str) -> Vec<(&'static str, u64, u32)> {
    locked(&SEEN)
        .iter()
        .filter(|(name, _, _)| name.starts_with(prefix))
        .copied()
        .collect()
}

#[system(module = "trial", family = "trial_spread")]
fn spread_a(quota: StepQuota<'_>) {
    saw("spread.a", &quota);
}

#[system(module = "trial", family = "trial_spread")]
fn spread_b(quota: StepQuota<'_>) {
    saw("spread.b", &quota);
}

#[system(module = "trial", family = "trial_spread")]
fn spread_c(quota: StepQuota<'_>) {
    saw("spread.c", &quota);
}

#[system(module = "trial", family = "trial_spread")]
fn spread_d(quota: StepQuota<'_>) {
    saw("spread.d", &quota);
}

#[system(module = "trial", family = "trial_passes")]
fn passes_a(quota: StepQuota<'_>) {
    saw("passes.a", &quota);
}

#[system(module = "trial", family = "trial_passes", after = "trial.passes_a")]
fn passes_b(quota: StepQuota<'_>) {
    saw("passes.b", &quota);
}

/// A key of a name, known to be valid.
fn name(text: &str) -> NameKey {
    NameKey::new(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

/// The families `declared`.
fn families(declared: &[(&str, FamilyCadence)]) -> Families {
    let mut families = Families::new();
    for (text, cadence) in declared {
        let family = SystemFamily {
            name: name(text),
            cadence: *cadence,
            default_budget_permille: 100,
        };
        if let Err(error) = families.declare(family) {
            panic!("a family of the tests: {error}");
        }
    }
    families
}

/// A count known not to be zero.
fn count(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN)
}

/// Plays `steps` steps of a track whose systems are `systems`, of the families `declared`.
fn play(systems: &[t3dd_frame::step::StepSystem], declared: Families, steps: u64) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    assert!(place_step_hooks(&mut rig.conductor));
    let template =
        StepTemplate::ordinary().with_families(declared, &FrameFamilySettings::default());
    let service = idle_service(&rig.scheduler);
    let _ = add_track_of(&mut rig, "l3.family", template, systems, false, service);
    let start = rig.conductor.time();
    for step in 0..steps {
        rig.settle(Nanos(start.0 + step * STEP_120));
    }
}

#[test]
fn family_cadence_spreads_by_phase() {
    within(|| {
        let declared = families(&[("trial_spread", FamilyCadence::OneIn(count(4)))]);
        let systems = [
            core(&SPREAD_A),
            core(&SPREAD_B),
            core(&SPREAD_C),
            core(&SPREAD_D),
        ];
        play(&systems, declared, 8);
        let seen = seen("spread.");
        // One step in four for each system, each at its own phase: one system per step.
        for tick in 0..8 {
            let at = seen.iter().filter(|(_, at, _)| *at == tick).count();
            assert_eq!(at, 1, "step {tick}: {seen:?}");
        }
        for system in ["spread.a", "spread.b", "spread.c", "spread.d"] {
            let ticks: Vec<u64> = seen
                .iter()
                .filter(|(name, _, _)| *name == system)
                .map(|(_, tick, _)| *tick)
                .collect();
            assert_eq!(ticks.len(), 2, "{system}: {seen:?}");
            assert_eq!(ticks[1] - ticks[0], 4);
        }
    });
}

#[test]
fn family_substeps_run_n_times() {
    within(|| {
        let declared = families(&[("trial_passes", FamilyCadence::SubSteps(count(3)))]);
        let systems = [core(&PASSES_A), core(&PASSES_B)];
        play(&systems, declared, 2);
        let seen = seen("passes.");
        let mut expected = Vec::new();
        for tick in 0..2 {
            for pass in 0..3 {
                expected.push(("passes.a", tick, pass));
                expected.push(("passes.b", tick, pass));
            }
        }
        // Three passes at each step, pass by pass, each in the order of the family.
        assert_eq!(seen, expected);
    });
}

#[test]
fn family_duplicate_refused() {
    let mut declared = families(&[("trial_once", FamilyCadence::EveryStep)]);
    let again = declared.declare(SystemFamily {
        name: name("trial_once"),
        cadence: FamilyCadence::OneIn(count(2)),
        default_budget_permille: 10,
    });
    assert!(matches!(again, Err(error) if error.code == codes::FAMILY_DUPLICATE));
    assert_eq!(declared.iter().count(), 1);
    // A system of a family no module declared is refused when the step is assembled.
    let world = super::trial::trial_world();
    let refused = StepTemplate::ordinary().assemble(&world, &[core(&SPREAD_A)]);
    assert!(matches!(refused, Err(error) if error.code == codes::FAMILY_UNKNOWN));
}
