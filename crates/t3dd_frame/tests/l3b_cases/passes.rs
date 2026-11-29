//! A system declared in passes (`docs/design/frame.md` §3.7): compiled in n nodes, one per
//! pass, ranked pass by pass, each after the one before, n the value of its setting read when
//! the graph is compiled; without the settings of the build, refused.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{Nanos, Rate};
use t3dd_ecs::{World, system};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{FrameSettings, TrackGraphs};
use t3dd_frame::step::{StepGraph, StepSettings, StepTarget, StepTemplate};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    Address, ReplyOutcome, SettingKey, SettingValue, Settings, SettingsBatch, SettingsRegistry,
    VersionOut,
};
use t3dd_tasks::OrderConstraint;

use super::trial::{core, idle, trial_world};
use crate::l2_common::facts::{registry_of, session_write};
use crate::l2_common::{Rig, STEP_120, spec, within};

/// The count of passes of the tests.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tally.passes_settings", version = 1, default)]
#[settings(domain = "tally.passes", group = none)]
pub struct TallyPassesSettings {
    /// The passes of `tally.spread` in a step.
    #[reflect(range(1..=8), unit = "count(passes)")]
    #[setting(default = 3, machine = none, origin = "reasoning: a value of the tests",
              sources = "project, session", writer = author,
              takes_effect = reload(module, reason = "the graph of the step is compiled for it"))]
    pub count: u32,
}

/// The runs of `tally.spread`.
static SPREAD_RUNS: AtomicU64 = AtomicU64::new(0);

/// A system in the passes of `tally.passes.count`.
#[system(module = "tally", always, passes = "tally.passes.count")]
fn spread() {
    SPREAD_RUNS.fetch_add(1, Ordering::Relaxed);
}

/// The registry of the settings of the tests of the passes.
fn passes_registry() -> SettingsRegistry {
    registry_of(&[("tally", TallyPassesSettings::DECL)])
}

/// The value of the setting of `key` in `registry`, its common one.
fn count_in(registry: &SettingsRegistry, key: SettingKey) -> Option<u32> {
    match registry.effective(key, Address::Common) {
        Some(SettingValue::Unsigned(count)) => u32::try_from(*count).ok(),
        _ => None,
    }
}

/// The graph of the steps of `world` with `tally.spread`, its passes read in `registry`.
fn assemble(world: &World, registry: &SettingsRegistry) -> StepGraph {
    let count = |key| count_in(registry, key);
    let settings = StepSettings {
        index: registry.decl_index(),
        count: &count,
    };
    let target = StepTarget::of(world).with_settings(settings);
    match StepTemplate::ordinary().assemble(&target, &[core(&SPREAD)]) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    }
}

/// The passes the test writes, another count than the declared one.
const PASSES: u32 = 5;

#[test]
fn passes_system_runs_n_nodes_in_order() {
    within(|| {
        // A count written in the session: the graph takes it, not the declared one.
        let mut registry = passes_registry();
        assert_ne!(PASSES, TallyPassesSettings::default().count);
        let mut batch = SettingsBatch::new();
        let value = SettingValue::Unsigned(u64::from(PASSES));
        batch.push(1, session_write("tally.passes.count", value));
        let mut out = VersionOut::new();
        let _ = registry.apply_batch(&mut batch, &mut out);
        assert!(
            matches!(
                out.replies.first().map(|reply| &reply.outcome),
                Some(ReplyOutcome::Written(Ok(_)))
            ),
            "the count written is taken"
        );
        let mut world = trial_world();
        let graph = assemble(&world, &registry);
        let nodes = &graph.spec().nodes;
        // One node per pass, at ranks that follow each other, each after the one before.
        let places: Vec<usize> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.name == "tally.spread")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(places.len(), usize::try_from(PASSES).unwrap_or(0));
        for pair in places.windows(2) {
            assert_eq!(pair[1], pair[0] + 1);
            assert!(
                nodes[pair[1]]
                    .order
                    .contains(&OrderConstraint::After(pair[0])),
                "the pass at {} follows the one at {}",
                pair[1],
                pair[0]
            );
        }
        // Without the settings of the build, the system is refused.
        let refused = StepTemplate::ordinary().assemble(&StepTarget::of(&world), &[core(&SPREAD)]);
        let Err(error) = refused else {
            panic!("a system in passes without the settings of the build is refused");
        };
        assert_eq!(error.code, t3dd_ecs::codes::PASSES_REFUSED);
        // Its reason, whole: where the count is read, and what to give.
        let text = error.to_string();
        assert!(
            text.contains("tally.spread")
                && text.contains("compiled without the settings of the build")
                && text.contains("StepTarget::with_settings"),
            "{text}"
        );
        // Each step plays the n passes.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let compiled = match graph.compile(&rig.scheduler, None) {
            Ok(compiled) => compiled,
            Err(error) => panic!("the step compiles: {error}"),
        };
        let step = match compiled.bind(&mut world) {
            Ok(bound) => bound,
            Err(refused) => panic!("the step is bound: {}", refused.error),
        };
        let graphs = TrackGraphs {
            step,
            service: idle(&rig),
            more: Vec::new(),
        };
        let spec = spec("l3b.passes", Rate::whole(120), StepMode::Fixed, false);
        if let Err(error) = rig.conductor.add_track(&rig.scheduler, spec, world, graphs) {
            panic!("the track: {error}");
        }
        let start = rig.conductor.time().0;
        let steps = 4;
        for step in 0..steps {
            rig.settle(Nanos(start + step * STEP_120));
        }
        assert_eq!(
            SPREAD_RUNS.load(Ordering::Relaxed),
            steps * u64::from(PASSES)
        );
    });
}
