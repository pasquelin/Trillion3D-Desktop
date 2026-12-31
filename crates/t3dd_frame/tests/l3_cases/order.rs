//! The order of a phase (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7):
//! a family of several passes is one unit, placed pass by pass; an edge goes to the last node
//! of a name; a name of one segment names a module, whose systems of the phase it aims at; a
//! cycle, inside a phase or through a family, is refused; ties keep the order of the list; a
//! phase unknown is said before any constraint; a family of several passes holds in one phase.

use core::num::NonZeroU32;

use t3dd_base::ErrorCode;
use t3dd_base::test_support::name_key;
use t3dd_ecs::{
    AuthorityCheck, Component, DeferredWriter, EcsError, Query, ReflectedValues, system,
};
use t3dd_frame::family::{Families, FamilyCadence, StepQuota, codes as family_codes};
use t3dd_frame::step::{StepGraph, StepSystem, StepTarget, StepTemplate, codes};
use t3dd_frame::test_support::declare_test_family;
use t3dd_frame::track::FrameError;
use t3dd_tasks::OrderConstraint;

use super::trial::{Mark, STRAY, trial_world};
use crate::l2_common::within;

#[system(module = "trial", family = "trial_order")]
fn sa(_quota: StepQuota<'_>) {}

#[system(module = "trial", family = "trial_order", after = "trial.sa")]
fn sb(_quota: StepQuota<'_>) {}

#[system(module = "trial", family = "trial_order", after = "trial.x")]
fn sc(_quota: StepQuota<'_>) {}

#[system(module = "trial", family = "trial_split", phase = "react")]
fn sr(_quota: StepQuota<'_>) {}

#[system(module = "trial", family = "trial_split")]
fn ss(_quota: StepQuota<'_>) {}

#[system(module = "trial", after = "trial.sa")]
fn x(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", before = "trial.sa")]
fn z(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", after = "trial.q")]
fn p(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", after = "trial.p")]
fn q(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial")]
fn u(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial")]
fn v(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", before = "trial.stray")]
fn w(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

/// Left out by a world whose authority is elsewhere: changes of structure that say nothing of what
/// they touch.
#[system(module = "trial", after = "trial.u")]
fn gone(deferred: &mut DeferredWriter<'_>) {
    deferred.create(&mut ReflectedValues(&[(Mark::DECL, &Mark { value: 0 })]));
}

#[system(module = "trial", after = "trial.gone")]
fn gone_too(deferred: &mut DeferredWriter<'_>) {
    deferred.create(&mut ReflectedValues(&[(Mark::DECL, &Mark { value: 0 })]));
}

#[system(module = "trial", after = "trial.gone_too")]
fn behind(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

/// The families of the tests: two passes each.
fn families() -> Families {
    let mut families = Families::new();
    for name in ["trial_order", "trial_split"] {
        let declared = declare_test_family(
            &mut families,
            t3dd_base::ModuleName("trial"),
            name_key(name),
            FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(1)),
            None,
        );
        assert!(declared.is_ok());
    }
    families
}

/// The graph of `systems` with the families of the tests, or why it is refused.
fn try_assemble(systems: &[StepSystem]) -> Result<StepGraph, FrameError> {
    let world = trial_world();
    StepTemplate::ordinary()
        .with_families(families())
        .assemble(&StepTarget::of(&world), systems)
}

/// The graph of `systems`, assembled.
fn assembled(systems: &[StepSystem]) -> StepGraph {
    match try_assemble(systems) {
        Ok(graph) => graph,
        Err(error) => panic!("the step is assembled: {error}"),
    }
}

/// The place of the `nth` node named `name`.
fn place(graph: &StepGraph, name: &str, nth: usize) -> usize {
    graph
        .spec()
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.name == name)
        .nth(nth)
        .map_or_else(|| panic!("{name} #{nth}"), |(at, _)| at)
}

/// Asserts that the graph of `systems` is refused by `code`, its message naming each of
/// `named` (none to check the code alone); `why` says the case.
#[track_caller]
fn assert_refused_naming(systems: &[StepSystem], code: ErrorCode, named: &[&str], why: &str) {
    let Err(error) = try_assemble(systems) else {
        panic!("{why}");
    };
    assert_eq!(error.code, code, "{why}");
    let text = error.to_string();
    assert!(
        named.iter().all(|name| text.contains(name)),
        "{why}: {text}"
    );
}

/// Whether the node at `at` runs after the node at `first` by an edge of its own.
fn follows(graph: &StepGraph, at: usize, first: usize) -> bool {
    graph.spec().nodes.get(at).is_some_and(|node| {
        node.order
            .iter()
            .any(|edge| matches!(edge, OrderConstraint::After(of) if *of == first))
    })
}

#[test]
fn after_a_substep_system_follows_its_last_pass() {
    within(|| {
        let graph = assembled(&[StepSystem::core(&SA), StepSystem::core(&X)]);
        let last_pass = place(&graph, "trial.sa", 1);
        let x = place(&graph, "trial.x", 0);
        assert!(x > last_pass);
        assert!(follows(&graph, x, last_pass));
    });
}

#[test]
fn before_a_substep_system_precedes_its_first_pass() {
    within(|| {
        let graph = assembled(&[StepSystem::core(&SA), StepSystem::core(&Z)]);
        let z = place(&graph, "trial.z", 0);
        let first_pass = place(&graph, "trial.sa", 0);
        assert!(z < first_pass);
        assert!(follows(&graph, first_pass, z));
    });
}

/// The systems on the two sides of systems left out keep their order: `behind`, after `gone_too`,
/// after `gone`, after `u`, follows `u` in a world that leaves out the two between.
#[test]
fn a_system_left_out_keeps_the_order_of_its_two_sides() {
    within(|| {
        let mut world = trial_world();
        assert!(world.set_authority_check(AuthorityCheck::Remote).is_ok());
        let graph = StepTemplate::ordinary()
            .assemble(
                &StepTarget::of(&world),
                &[
                    StepSystem::core(&BEHIND),
                    StepSystem::core(&GONE_TOO),
                    StepSystem::core(&GONE),
                    StepSystem::core(&U),
                ],
            )
            .unwrap_or_else(|error| panic!("the step is assembled: {error}"));
        let names: Vec<_> = graph.spec().nodes.iter().map(|node| node.name).collect();
        assert!(!names.contains(&"trial.gone") && !names.contains(&"trial.gone_too"));
        let (u, behind) = (
            place(&graph, "trial.u", 0),
            place(&graph, "trial.behind", 0),
        );
        assert!(follows(&graph, behind, u));
    });
}

#[test]
fn member_after_member_in_the_same_pass() {
    within(|| {
        let graph = assembled(&[StepSystem::core(&SB), StepSystem::core(&SA)]);
        for pass in 0..2 {
            let a = place(&graph, "trial.sa", pass);
            let b = place(&graph, "trial.sb", pass);
            assert!(a < b, "pass {pass}");
            assert!(follows(&graph, b, a), "pass {pass}");
        }
        // Each pass after the whole pass before.
        assert!(place(&graph, "trial.sb", 0) < place(&graph, "trial.sa", 1));
    });
}

#[test]
fn system_splitting_a_family_is_refused() {
    within(|| {
        // `x` after `sa`, `sc` after `x`: `x` would sit between two members of one block. The
        // family is named whatever the order of the declarations.
        for (case, systems) in [
            [
                StepSystem::core(&SA),
                StepSystem::core(&X),
                StepSystem::core(&SC),
            ],
            [
                StepSystem::core(&X),
                StepSystem::core(&SA),
                StepSystem::core(&SC),
            ],
            [
                StepSystem::core(&SC),
                StepSystem::core(&X),
                StepSystem::core(&SA),
            ],
        ]
        .into_iter()
        .enumerate()
        {
            assert_refused_naming(
                &systems,
                codes::ORDER_CYCLE,
                &["trial_order", "trial.x"],
                &format!("a system between two members of a family of passes is refused ({case})"),
            );
        }
    });
}

#[test]
fn order_cycle_in_a_phase_is_refused() {
    within(|| {
        // The search of the cycle may name either member: one of the two is enough.
        let Err(error) = try_assemble(&[StepSystem::core(&P), StepSystem::core(&Q)]) else {
            panic!("a cycle of order in a phase is refused");
        };
        assert_eq!(error.code, codes::ORDER_CYCLE);
        let text = error.to_string();
        assert!(
            text.contains("trial.p") || text.contains("trial.q"),
            "the refusal names a member of the cycle: {text}"
        );
    });
}

#[test]
fn order_ties_follow_the_declaration_order() {
    within(|| {
        let graph = assembled(&[StepSystem::core(&U), StepSystem::core(&V)]);
        assert!(place(&graph, "trial.u", 0) < place(&graph, "trial.v", 0));
        let graph = assembled(&[StepSystem::core(&V), StepSystem::core(&U)]);
        assert!(place(&graph, "trial.v", 0) < place(&graph, "trial.u", 0));
    });
}

#[test]
fn unknown_phase_named_before_order() {
    within(|| {
        // `w` must run before a system of a phase the step does not have: the phase is said.
        assert_refused_naming(
            &[StepSystem::core(&W), StepSystem::core(&STRAY)],
            codes::UNKNOWN_PHASE,
            &["elsewhere"],
            "an order to a phase the step does not have is refused",
        );
    });
}

#[test]
fn family_across_phases_refused() {
    within(|| {
        assert_refused_naming(
            &[StepSystem::core(&SS), StepSystem::core(&SR)],
            family_codes::FAMILY_ACROSS_PHASES,
            &["trial_split", "trial.ss"],
            "a family of passes over two phases is refused",
        );
    });
}

#[system(module = "trial", after = "trial.selfish")]
fn selfish(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn system_after_itself_is_refused() {
    within(|| {
        assert_refused_naming(
            &[StepSystem::core(&SELFISH)],
            codes::ORDER_CYCLE,
            &[],
            "a system after itself is refused",
        );
    });
}

#[system(module = "trial_body")]
fn body_a(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial_body")]
fn body_b(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial_body", phase = "react")]
fn body_late(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial_body", phase = "publish")]
fn body_published(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", after = "trial_body")]
fn after_body(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", before = "trial_body")]
fn before_body(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", phase = "react", after = "trial_body")]
fn late_after_body(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", phase = "react", before = "trial_body")]
fn late_before_body(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial", after = "trial_gone")]
fn after_gone(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[system(module = "trial_body", after = "trial_body")]
fn body_inward(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn after_a_module_follows_its_last_system() {
    within(|| {
        // Declared first, it runs after both systems of the module, each by an edge.
        let graph = assembled(&[
            StepSystem::core(&AFTER_BODY),
            StepSystem::core(&BODY_A),
            StepSystem::core(&BODY_B),
        ]);
        let after = place(&graph, "trial.after_body", 0);
        for name in ["trial_body.body_a", "trial_body.body_b"] {
            let aimed = place(&graph, name, 0);
            assert!(after > aimed, "{name}");
            assert!(follows(&graph, after, aimed), "{name}");
        }
    });
}

#[test]
fn before_a_module_precedes_its_first_system() {
    within(|| {
        // Declared last, it runs before both systems of the module, each by an edge.
        let graph = assembled(&[
            StepSystem::core(&BODY_A),
            StepSystem::core(&BODY_B),
            StepSystem::core(&BEFORE_BODY),
        ]);
        let before = place(&graph, "trial.before_body", 0);
        for name in ["trial_body.body_a", "trial_body.body_b"] {
            let aimed = place(&graph, name, 0);
            assert!(before < aimed, "{name}");
            assert!(follows(&graph, aimed, before), "{name}");
        }
    });
}

#[test]
fn order_to_a_module_absent_or_of_another_phase_binds_nothing() {
    within(|| {
        // A module the project does not hold: the order of the declarations.
        let graph = assembled(&[StepSystem::core(&AFTER_GONE), StepSystem::core(&U)]);
        let gone = place(&graph, "trial.after_gone", 0);
        assert!(gone < place(&graph, "trial.u", 0));
        // After a module whose systems run in an earlier phase: no edge to them.
        let graph = assembled(&[
            StepSystem::core(&BODY_A),
            StepSystem::core(&LATE_AFTER_BODY),
        ]);
        let late = place(&graph, "trial.late_after_body", 0);
        assert!(!follows(
            &graph,
            late,
            place(&graph, "trial_body.body_a", 0)
        ));
        // Before a module whose systems run in a later phase: no edge from them.
        let graph = assembled(&[StepSystem::core(&BEFORE_BODY), StepSystem::core(&BODY_LATE)]);
        let late = place(&graph, "trial_body.body_late", 0);
        assert!(!follows(
            &graph,
            late,
            place(&graph, "trial.before_body", 0)
        ));
        // After a module with no system in the phase, one of whose systems the order of the
        // phases already puts before and one after: not refused (`assembled` would fail).
        assembled(&[
            StepSystem::core(&BODY_A),
            StepSystem::core(&BODY_PUBLISHED),
            StepSystem::core(&LATE_AFTER_BODY),
        ]);
    });
}

#[test]
fn order_to_a_module_of_a_contradicted_phase_is_refused() {
    within(|| {
        // After a module all of whose systems run in a later phase, before one all of whose
        // systems run in an earlier phase: refused by the code of a cycle, the message naming
        // the system, the module and the two phases, as for a system so named.
        for (systems, system, phases) in [
            (
                [StepSystem::core(&AFTER_BODY), StepSystem::core(&BODY_LATE)],
                "trial.after_body",
                ["simulate", "react"],
            ),
            (
                [
                    StepSystem::core(&BODY_A),
                    StepSystem::core(&LATE_BEFORE_BODY),
                ],
                "trial.late_before_body",
                ["react", "simulate"],
            ),
        ] {
            assert_refused_naming(
                &systems,
                codes::ORDER_CYCLE,
                &[system, "trial_body", phases[0], phases[1]],
                &format!("{system}: a constraint the order of the phases contradicts is refused"),
            );
        }
    });
}

#[test]
fn system_ordered_against_its_own_module_is_refused() {
    within(|| {
        for systems in [
            vec![StepSystem::core(&BODY_INWARD)],
            vec![StepSystem::core(&BODY_A), StepSystem::core(&BODY_INWARD)],
        ] {
            assert_refused_naming(
                &systems,
                codes::ORDER_CYCLE,
                &["trial_body.body_inward", "own module trial_body"],
                &format!(
                    "a system ordered against its own module is refused ({} systems)",
                    systems.len()
                ),
            );
        }
    });
}

#[system(module = "trial_solid", family = "trial_order")]
fn solid(_quota: StepQuota<'_>) {}

#[system(module = "trial", after = "trial_solid")]
fn after_solid(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn after_a_module_with_a_substep_family_follows_its_last_pass() {
    within(|| {
        // Declared first, after a module whose system is a family of two passes: it follows
        // the last pass, by an edge.
        let graph = assembled(&[StepSystem::core(&AFTER_SOLID), StepSystem::core(&SOLID)]);
        let last_pass = place(&graph, "trial_solid.solid", 1);
        let after = place(&graph, "trial.after_solid", 0);
        assert!(after > last_pass);
        assert!(follows(&graph, after, last_pass));
    });
}

#[test]
fn order_to_a_module_contradicted_on_two_phases_names_the_nearest() {
    within(|| {
        // After a module whose systems run in `react` and in `publish`, from `simulate`: the
        // message names `react`, the nearest.
        assert_refused_naming(
            &[
                StepSystem::core(&AFTER_BODY),
                StepSystem::core(&BODY_LATE),
                StepSystem::core(&BODY_PUBLISHED),
            ],
            codes::ORDER_CYCLE,
            &["(the nearest: react)"],
            "a constraint the order of the phases contradicts is refused",
        );
    });
}

#[system(module = "trial", before = "trial_solid")]
fn before_solid(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn before_a_module_with_a_substep_family_precedes_its_first_pass() {
    within(|| {
        // Declared last, before a module whose system is a family of two passes: it precedes
        // the first pass, which follows it by an edge.
        let graph = assembled(&[StepSystem::core(&SOLID), StepSystem::core(&BEFORE_SOLID)]);
        let before = place(&graph, "trial.before_solid", 0);
        let first_pass = place(&graph, "trial_solid.solid", 0);
        assert!(before < first_pass);
        assert!(follows(&graph, first_pass, before));
    });
}

#[system(module = "trial", after = "trial_solid", before = "trial.sa")]
fn wedge(mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    marks.for_each_chunk(|_| {})
}

#[test]
fn order_through_a_module_splitting_a_family_is_refused() {
    within(|| {
        // `solid`, of the module `trial_solid`, and `sa` are one block, the family of two
        // passes `trial_order`: after the module and before `sa`, `wedge` would sit inside it.
        assert_refused_naming(
            &[
                StepSystem::core(&SOLID),
                StepSystem::core(&SA),
                StepSystem::core(&WEDGE),
            ],
            codes::ORDER_CYCLE,
            &["trial_order", "trial.wedge"],
            "a system between two members of a family of passes is refused",
        );
    });
}
