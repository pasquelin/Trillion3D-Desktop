//! The graph of a step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.15): its fixed order, the phase
//! `send` without a node, the variants that add nothing when empty, the pause decided before
//! the step opens, the step a failed run leaves, and the systems of a module absent.

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::TEST_MODULE;
use t3dd_base::{NanoDuration, TickIndex};
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{AuthorityCheck, Component, EcsError, Query, ReflectedValues, World, system};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::step::{
    ActionFeed, ActionSource, SideNodes, StepGraph, StepSystem, StepTarget, StepTemplate,
    StepVariant, codes,
};
use t3dd_frame::track::{FrameError, TrackState};
use t3dd_settings::{PublishTarget, SettingValue};
use t3dd_tasks::{ExclusiveOutcome, ModulePresence, NodeKind, NodeSpec, TaskFault};

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::trial::node_names;
use super::trial::{
    BREAK, BREAKER, BROKE, FIRST, Mark, SECOND, SENDER, STRAY, THIRD, TestSettings, add_track,
    add_track_of, assemble, order, ran, trial_world,
};
use crate::l2_common::settings::{TrialSettings, TrialTrack, world_value};
use crate::l2_common::{Rig, STEP_120, wait_for, within};
use t3dd_tasks::test_support::exclusive_task;

/// A system `cosmetic` that writes a type that is not.
#[system(module = "trial", cosmetic)]
fn smudge(mut marks: Query<'_, &mut Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn a_refused_system_says_why_at_assembly() {
    within(|| {
        let world = trial_world();
        let Err(error) = try_assemble(&world, &[StepSystem::core(&SMUDGE)]) else {
            panic!("a system cosmetic that writes a type that is not is refused");
        };
        // The author of the game reads the system and the type in cause, not a code alone.
        assert_eq!(error.code, t3dd_ecs::codes::COSMETIC_WRITE_REFUSED);
        let text = error.to_string();
        assert!(
            text.contains("trial.smudge") && text.contains("trial.mark"),
            "{text}"
        );
    });
}

/// The ordinary graph of the steps of `world` with `systems`, or why it is refused.
fn try_assemble(world: &World, systems: &[StepSystem]) -> Result<StepGraph, FrameError> {
    StepTemplate::ordinary().assemble(&StepTarget::of(world), systems)
}

#[test]
fn step_order_is_fixed() {
    within(|| {
        let systems = [
            StepSystem::core(&FIRST),
            StepSystem::core(&SECOND),
            StepSystem::core(&THIRD),
        ];
        let a = trial_world();
        let b = trial_world();
        let first = node_names(&assemble(&a, &systems, StepVariant::default()));
        // The same systems give the same graph in another world, and in another order of the
        // list: here their constraint and their phases order them (two systems without a
        // constraint keep the order of the list, `order_ties_follow_the_declaration_order`).
        let reversed = [
            StepSystem::core(&THIRD),
            StepSystem::core(&SECOND),
            StepSystem::core(&FIRST),
        ];
        assert_eq!(
            first,
            node_names(&assemble(&b, &reversed, StepVariant::default()))
        );
        let at = |name: &str| first.iter().position(|node| *node == name);
        assert_eq!(first.first().copied(), Some("frame.step.boundary"));
        assert_eq!(first.last().copied(), Some("frame.step.close"));
        // The phases in their order; a constraint of order inside the phase.
        assert!(at("trial.second") < at("trial.first"));
        assert!(at("trial.first") < at("ecs.apply.simulate.plan"));
        assert!(at("ecs.apply.simulate.entities") < at("trial.third"));
        assert!(at("trial.third") < at("ecs.apply.react.plan"));
        // Played: the same order at each step of each lot.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let (_, world) = add_track(&mut rig, "l3.order", &systems, false);
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let once = ["trial.second", "trial.first", "trial.third"];
        assert_eq!(order(world), once.repeat(3));
        assert_eq!(ran(world, "trial.third"), vec![0, 1, 2]);
    });
}

#[test]
fn send_phase_has_no_node_without_net() {
    within(|| {
        let world = trial_world();
        let without = assemble(&world, &[StepSystem::core(&SECOND)], StepVariant::default());
        let with = assemble(
            &world,
            &[StepSystem::core(&SECOND), StepSystem::core(&SENDER)],
            StepVariant::default(),
        );
        // Without a system that sends, the phase has no node: one node less, and nothing
        // between the reactions' point of application and the closing node.
        assert_eq!(with.spec().nodes.len(), without.spec().nodes.len() + 1);
        let with_names = node_names(&with);
        let sends = with_names.iter().position(|name| *name == "trial.sender");
        assert_eq!(sends, Some(with_names.len() - 2));
        let without_names = node_names(&without);
        let react_end = without_names
            .iter()
            .position(|name| *name == "ecs.apply.react.entities");
        assert_eq!(react_end, Some(without_names.len() - 2));
        // A phase the template does not have is refused, with its code.
        let refused = try_assemble(&world, &[StepSystem::core(&STRAY)]);
        assert!(matches!(refused, Err(error) if error.code == codes::UNKNOWN_PHASE));
    });
}

#[test]
fn empty_variant_adds_no_node() {
    within(|| {
        let world = trial_world();
        let systems = [
            StepSystem::core(&FIRST),
            StepSystem::core(&SECOND),
            StepSystem::core(&THIRD),
        ];
        // The graph of the default variant is the graph of the template, node for node: two
        // nodes of its own, the systems the world brings itself (the propagation of the
        // placement, in every world), the systems, the two points of application; no node for
        // a hook.
        let ordinary = node_names(&assemble(&world, &systems, StepVariant::default()));
        let points = ordinary
            .iter()
            .filter(|name| name.starts_with("ecs.apply."))
            .count();
        let foundation = t3dd_ecs::foundation_systems().len();
        assert_eq!(ordinary.len(), 2 + foundation + systems.len() + points);
        // A side node is the variant's: placed beside the publication, before the closing node.
        let side = NodeSpec::new(
            "trial.side",
            TEST_MODULE,
            NodeKind::Exclusive(exclusive_task(|_, _| Ok(ExclusiveOutcome::Continue))),
        );
        let variant = StepVariant {
            side_nodes: SideNodes(vec![side]),
            ..StepVariant::default()
        };
        let sided = node_names(&assemble(&world, &systems, variant));
        assert_eq!(sided.len(), ordinary.len() + 1);
        assert_eq!(sided.get(sided.len() - 2).copied(), Some("trial.side"));
    });
}

#[test]
fn paused_run_never_opens_step() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let (track, world) = add_track(&mut rig, "l3.paused", &[StepSystem::core(&SECOND)], true);
        let mut settings = TrialSettings::new();
        let copies = settings.track_born(track, "paused");
        let lot = rig.home_lot(track);
        assert!(
            lot.world
                .install_settings(copies, settings.decl_index())
                .is_ok()
        );
        let mut version = settings.written("trial.track.weight@paused", 9);
        let Some(delta) = version.take_delta(PublishTarget::Track(track)) else {
            panic!("a buffer for the track");
        };
        assert!(lot.mailbox.push(delta, TickIndex(0)).is_ok());
        let start = rig.conductor.time();
        rig.settle(start);
        // A lot of no step applied the version, and the step was never opened: no system ran,
        // the world came back out of a step, the track still paused at its step 0.
        assert_eq!(rig.conductor.status().holds.settings_only_lots, 1);
        assert!(order(world).is_empty());
        let lot = rig.home_lot(track);
        assert!(lot.world.step().is_none());
        assert!(lot.mailbox.is_empty());
        assert_eq!(lot.returns.len(), 1);
        assert_eq!(
            world_value(&lot.world, TrialTrack::WEIGHT),
            Some(SettingValue::Unsigned(9))
        );
        assert!(matches!(
            rig.track_state(track),
            TrackState::Paused { at: TickIndex(0) }
        ));
        settings.give_back_version(version);
    });
}

/// Checks that the world of `track` came back out of its step, a binding of its storage free to
/// take again, and the track paused: the end of a run that stopped inside its step.
#[track_caller]
fn assert_paused_out_of_step(rig: &mut Rig, track: t3dd_base::TrackId) {
    let lot = rig.home_lot(track);
    assert!(lot.world.step().is_none());
    assert!(lot.world.storage_binding().is_ok());
    assert!(matches!(rig.track_state(track), TrackState::Paused { .. }));
}

#[test]
fn failed_step_closed_before_world_returns() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let (track, world) = add_track(&mut rig, "l3.failed", &[StepSystem::core(&BREAKER)], false);
        BREAK.locked().push(world);
        let start = rig.conductor.time();
        rig.settle(start);
        wait_for("the breaker ran", || {
            BROKE.load(core::sync::atomic::Ordering::Acquire)
        });
        rig.settle(start);
        // The run failed in its step: the hook left the step on the worker, so the world came
        // back out of it, and a binding of its storage can be taken again.
        assert_paused_out_of_step(&mut rig, track);
        assert_eq!(ran(world, "trial.breaker"), vec![0]);
    });
}

#[test]
fn disabled_module_has_no_node() {
    within(|| {
        let world = trial_world();
        // A module not chosen gives no system: its nodes are not in the graph.
        let with = node_names(&assemble(
            &world,
            &[StepSystem::core(&SECOND), StepSystem::core(&THIRD)],
            StepVariant::default(),
        ));
        let without = node_names(&assemble(
            &world,
            &[StepSystem::core(&SECOND)],
            StepVariant::default(),
        ));
        assert!(with.contains(&"trial.third"));
        assert!(!without.contains(&"trial.third"));
        assert_eq!(with.len(), without.len() + 1);
        // A module stopped in a running graph: its node ends on the spot, never runs.
        let mut rig = Rig::new(2, &FrameSettings::default());
        let stopped = ModulePresence::new_absent();
        let systems = [
            StepSystem::core(&SECOND),
            StepSystem {
                decl: &THIRD,
                presence: Some(stopped.clone()),
            },
        ];
        let (_, world) = add_track(&mut rig, "l3.stopped", &systems, false);
        let start = rig.conductor.time();
        for step in 0..2 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert_eq!(ran(world, "trial.second"), vec![0, 1]);
        assert!(ran(world, "trial.third").is_empty());
        stopped.set_present();
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        assert_eq!(ran(world, "trial.third"), vec![2]);
    });
}

/// While set, `trial.toucher` writes every mark once, then clears it.
static TOUCH: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// While set, `trial.fail_once` fails its step once, then clears it.
static FAIL: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The rows changed `trial.seer` saw, at each of its runs.
static SEEN_CHANGED: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Writes every mark, once, when `TOUCH` is set.
#[system(module = "trial", exclusive)]
fn toucher(world: &mut World) -> Result<(), EcsError> {
    if !TOUCH.swap(false, core::sync::atomic::Ordering::AcqRel) {
        return Ok(());
    }
    let mut state = QueryState::<&mut Mark>::new(world.types())?;
    let since = world.version();
    world
        .query(&mut state, since)?
        .for_each(|mut mark| mark.value += 1)
}

/// Counts the marks changed since its last run: what a reader of changes keeps between steps.
#[system(module = "trial", phase = "send")]
fn seer(mut marks: Query<'_, &Mark, RowsChanged<Mark>>) -> Result<(), EcsError> {
    let mut changed = 0;
    marks.for_each(|_| changed += 1)?;
    SEEN_CHANGED.locked().push(changed);
    Ok(())
}

/// Fails its step once when `FAIL` is set: after the last point of application.
#[system(module = "trial", exclusive, phase = "send", after = "trial.seer")]
fn fail_once(_world: &mut World) -> Result<(), EcsError> {
    if FAIL.swap(false, core::sync::atomic::Ordering::AcqRel) {
        return Err(EcsError::Full);
    }
    Ok(())
}

#[test]
fn failed_step_gives_systems_back_their_state() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let systems = [
            StepSystem::core(&TOUCHER),
            StepSystem::core(&SEER),
            StepSystem::core(&FAIL_ONCE),
        ];
        let (track, _) = add_track(&mut rig, "l3.given_back", &systems, false);
        let lot = rig.home_lot(track);
        for value in 0..3 {
            let made = lot
                .world
                .create_now(&mut ReflectedValues(&[(Mark::DECL, &Mark { value })]));
            assert!(made.is_ok());
        }
        let start = rig.conductor.time();
        // Step 0: the first run of the reader sees every row (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7).
        rig.settle(start);
        // Step 1: the marks written are seen, then the step fails after the last point of
        // application.
        TOUCH.store(true, core::sync::atomic::Ordering::Release);
        FAIL.store(true, core::sync::atomic::Ordering::Release);
        let next = start.saturating_add(NanoDuration(STEP_120));
        rig.settle(next);
        assert!(matches!(rig.track_state(track), TrackState::Paused { .. }));
        // Step 1 again: the reader of changes took back its state of before its plan, and sees
        // the changes of the step left again.
        if let Some(sim) = rig.conductor.track_mut(track) {
            sim.resume(next);
        }
        rig.settle(next);
        assert_eq!(SEEN_CHANGED.locked().clone(), vec![3, 3, 3]);
        assert_eq!(rig.conductor.track_steps(track), Some(2));
    });
}

/// Must run after a reaction, from the simulation: an order the phases contradict.
#[system(module = "trial", exclusive, after = "trial.third")]
fn early(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

#[test]
fn order_across_phases_that_cannot_hold_is_refused() {
    within(|| {
        let world = trial_world();
        let Err(error) = try_assemble(
            &world,
            &[StepSystem::core(&THIRD), StepSystem::core(&EARLY)],
        ) else {
            panic!("an order the phases contradict is refused");
        };
        // The system, the system it names and the two phases.
        assert_eq!(error.code, codes::ORDER_CYCLE);
        let text = error.to_string();
        let said = ["trial.early", "trial.third", "simulate", "react"];
        assert!(said.iter().all(|name| text.contains(name)), "{text}");
        // After a system of an earlier phase: the order of the phases holds it.
        let held = try_assemble(
            &world,
            &[
                StepSystem::core(&FIRST),
                StepSystem::core(&SECOND),
                StepSystem::core(&THIRD),
            ],
        );
        assert!(held.is_ok());
    });
}

/// The steps the source of the actions of the tests fed.
static FED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// A source of actions that writes each step it feeds.
struct Feeder;

impl ActionFeed for Feeder {
    fn feed(&self, _world: &mut World, tick: TickIndex) -> Result<(), TaskFault> {
        FED.locked().push(tick.0);
        Ok(())
    }
}

#[test]
fn lot_without_step_feeds_no_action() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let variant = StepVariant {
            actions: ActionSource::Provided(Box::new(Feeder)),
            ..StepVariant::default()
        };
        let service = super::trial::idle(&rig);
        let (track, _) = add_track_of(
            &mut rig,
            "l3.fed",
            StepTemplate::new(variant),
            &[StepSystem::core(&SECOND)],
            true,
            service,
        );
        // Paused: a version of the settings waits, which a lot of no step applies; that lot
        // feeds nothing.
        let mut settings = TestSettings::new(&[("trial", TrialTrack::DECL)]);
        settings.born(&mut rig, track, "fed");
        settings.write(
            &mut rig,
            track,
            "trial.track.weight@fed",
            SettingValue::Unsigned(7),
        );
        let start = rig.conductor.time();
        for step in 0..3 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert_eq!(
            world_value(&rig.home_lot(track).world, TrialTrack::WEIGHT),
            Some(SettingValue::Unsigned(7)),
            "a lot of no step ran"
        );
        assert!(FED.locked().is_empty());
        // Running: each step opened is fed once, at its own step.
        let later = start.saturating_add(NanoDuration(3 * STEP_120));
        if let Some(sim) = rig.conductor.track_mut(track) {
            sim.resume(later);
        }
        rig.settle(later);
        rig.settle(later.saturating_add(NanoDuration(STEP_120)));
        let fed = FED.locked().clone();
        assert!(!fed.is_empty());
        assert_eq!(fed, ran_steps(&rig, track));
    });
}

/// The steps a track played, from 0.
fn ran_steps(rig: &Rig, track: t3dd_base::TrackId) -> Vec<u64> {
    (0..rig.conductor.track_steps(track).unwrap_or(0)).collect()
}

/// While set, the side node of the test ends the run inside the step.
static END_INSIDE: AtomicBool = AtomicBool::new(false);

#[test]
fn ended_in_an_open_step_comes_back_out_of_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let side = NodeSpec::new(
            "trial.ender",
            TEST_MODULE,
            NodeKind::Exclusive(exclusive_task(|_, _| {
                if END_INSIDE.swap(false, Ordering::AcqRel) {
                    Ok(ExclusiveOutcome::EndRun)
                } else {
                    Ok(ExclusiveOutcome::Continue)
                }
            })),
        );
        let variant = StepVariant {
            side_nodes: SideNodes(vec![side]),
            ..StepVariant::default()
        };
        let service = super::trial::idle(&rig);
        let (track, _) = add_track_of(
            &mut rig,
            "l3.ended",
            StepTemplate::new(variant),
            &[StepSystem::core(&SECOND)],
            false,
            service,
        );
        END_INSIDE.store(true, Ordering::Release);
        let start = rig.conductor.time();
        rig.settle(start);
        // The run ended inside its step: the hook left the step, the track paused as after a
        // failure.
        assert_paused_out_of_step(&mut rig, track);
        assert_eq!(rig.conductor.status().stage_failed[0], 1);
    });
}

#[test]
fn step_graph_built_under_remote_binds_under_remote() {
    within(|| {
        // A world whose authority is elsewhere, and a graph with no system: only its points of
        // application compare the mode they were built for with the world's, at the binding.
        let mut world = trial_world();
        assert!(world.set_authority_check(AuthorityCheck::Remote).is_ok());
        let rig = Rig::new(1, &FrameSettings::default());
        let graph = assemble(&world, &[], StepVariant::default());
        let compiled = match graph.compile(&rig.scheduler, None) {
            Ok(compiled) => compiled,
            Err(error) => panic!("the step compiles: {error}"),
        };
        if let Err(refused) = compiled.bind(&mut world) {
            panic!(
                "a graph built for the world's mode binds: {}",
                refused.error
            );
        }
    });
}
