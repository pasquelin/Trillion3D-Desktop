//! The order of a phase (`docs/design/frame.md` §3.7, amendment 13 points 74, 77 and 88 (a)):
//! a family of several passes is one unit, placed pass by pass; an edge goes to the last node
//! of a name; a name of one segment names a module, whose systems of the phase it aims at; a
//! cycle, inside a phase or through a family, is refused; ties keep the order of the list; a
//! phase unknown is said before any constraint; a family of several passes holds in one phase.

use core::num::NonZeroU32;

use t3dd_ecs::{EcsError, Query, system};
use t3dd_frame::family::{Families, FamilyCadence, StepQuota, SystemFamily, codes as family_codes};
use t3dd_frame::step::{StepGraph, StepSystem, StepTarget, StepTemplate, codes};
use t3dd_frame::track::FrameError;
use t3dd_tasks::OrderConstraint;

use super::trial::{Mark, STRAY, core, trial_world};
use crate::l2_common::settings::key;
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

/// The families of the tests: two passes each.
fn families() -> Families {
    let mut families = Families::new();
    for name in ["trial_order", "trial_split"] {
        let declared = families.declare(SystemFamily {
            name: key(name),
            cadence: FamilyCadence::SubSteps(NonZeroU32::MIN.saturating_add(1)),
            default_budget: t3dd_settings::key_default!(
                t3dd_base::ModuleName("trial"),
                t3dd_frame::family::FAMILY_BUDGET_DEFAULT_PERMILLE
            ),
            passes: None,
        });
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
        let graph = assembled(&[core(&SA), core(&X)]);
        let last_pass = place(&graph, "trial.sa", 1);
        let x = place(&graph, "trial.x", 0);
        assert!(x > last_pass);
        assert!(follows(&graph, x, last_pass));
    });
}

#[test]
fn before_a_substep_system_precedes_its_first_pass() {
    within(|| {
        let graph = assembled(&[core(&SA), core(&Z)]);
        let z = place(&graph, "trial.z", 0);
        let first_pass = place(&graph, "trial.sa", 0);
        assert!(z < first_pass);
        assert!(follows(&graph, first_pass, z));
    });
}

#[test]
fn member_after_member_in_the_same_pass() {
    within(|| {
        let graph = assembled(&[core(&SB), core(&SA)]);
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
        for systems in [
            [core(&SA), core(&X), core(&SC)],
            [core(&X), core(&SA), core(&SC)],
            [core(&SC), core(&X), core(&SA)],
        ] {
            let refused = try_assemble(&systems);
            let Err(error) = refused else {
                panic!("a system between two members of a family of passes is refused");
            };
            assert_eq!(error.code, codes::ORDER_CYCLE);
            let text = error.to_string();
            assert!(
                text.contains("trial_order") && text.contains("trial.x"),
                "{text}"
            );
        }
    });
}

#[test]
fn order_cycle_in_a_phase_is_refused() {
    within(|| {
        let refused = try_assemble(&[core(&P), core(&Q)]);
        assert!(matches!(refused, Err(error) if error.code == codes::ORDER_CYCLE));
    });
}

#[test]
fn order_ties_follow_the_declaration_order() {
    within(|| {
        let graph = assembled(&[core(&U), core(&V)]);
        assert!(place(&graph, "trial.u", 0) < place(&graph, "trial.v", 0));
        let graph = assembled(&[core(&V), core(&U)]);
        assert!(place(&graph, "trial.v", 0) < place(&graph, "trial.u", 0));
    });
}

#[test]
fn unknown_phase_named_before_order() {
    within(|| {
        // `w` must run before a system of a phase the step does not have: the phase is said.
        let refused = try_assemble(&[core(&W), core(&STRAY)]);
        assert!(matches!(refused, Err(error) if error.code == codes::UNKNOWN_PHASE));
    });
}

#[test]
fn family_across_phases_refused() {
    within(|| {
        let refused = try_assemble(&[core(&SS), core(&SR)]);
        let Err(error) = refused else {
            panic!("a family of passes over two phases is refused");
        };
        assert_eq!(error.code, family_codes::FAMILY_ACROSS_PHASES);
        let text = error.to_string();
        assert!(
            text.contains("trial_split") && text.contains("trial.ss"),
            "{text}"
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
        let refused = try_assemble(&[core(&SELFISH)]);
        assert!(matches!(refused, Err(error) if error.code == codes::ORDER_CYCLE));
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
        let graph = assembled(&[core(&AFTER_BODY), core(&BODY_A), core(&BODY_B)]);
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
        let graph = assembled(&[core(&BODY_A), core(&BODY_B), core(&BEFORE_BODY)]);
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
        let graph = assembled(&[core(&AFTER_GONE), core(&U)]);
        let gone = place(&graph, "trial.after_gone", 0);
        assert!(gone < place(&graph, "trial.u", 0));
        // After a module whose systems run in an earlier phase: no edge to them.
        let graph = assembled(&[core(&BODY_A), core(&LATE_AFTER_BODY)]);
        let late = place(&graph, "trial.late_after_body", 0);
        assert!(!follows(
            &graph,
            late,
            place(&graph, "trial_body.body_a", 0)
        ));
        // Before a module whose systems run in a later phase: no edge from them.
        let graph = assembled(&[core(&BEFORE_BODY), core(&BODY_LATE)]);
        let late = place(&graph, "trial_body.body_late", 0);
        assert!(!follows(
            &graph,
            late,
            place(&graph, "trial.before_body", 0)
        ));
        // After a module with no system in the phase, one of whose systems the order of the
        // phases already puts before and one after: not refused (`assembled` would fail).
        assembled(&[core(&BODY_A), core(&BODY_PUBLISHED), core(&LATE_AFTER_BODY)]);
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
                [core(&AFTER_BODY), core(&BODY_LATE)],
                "trial.after_body",
                ["simulate", "react"],
            ),
            (
                [core(&BODY_A), core(&LATE_BEFORE_BODY)],
                "trial.late_before_body",
                ["react", "simulate"],
            ),
        ] {
            let Err(error) = try_assemble(&systems) else {
                panic!("{system}: a constraint the order of the phases contradicts is refused");
            };
            assert_eq!(error.code, codes::ORDER_CYCLE);
            let text = error.to_string();
            let said = [system, "trial_body", phases[0], phases[1]];
            assert!(said.iter().all(|name| text.contains(name)), "{text}");
        }
    });
}

#[test]
fn system_ordered_against_its_own_module_is_refused() {
    within(|| {
        for systems in [
            vec![core(&BODY_INWARD)],
            vec![core(&BODY_A), core(&BODY_INWARD)],
        ] {
            let refused = try_assemble(&systems);
            let Err(error) = refused else {
                panic!("a system ordered against its own module is refused");
            };
            assert_eq!(error.code, codes::ORDER_CYCLE);
            let text = error.to_string();
            assert!(
                text.contains("trial_body.body_inward") && text.contains("own module trial_body"),
                "{text}"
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
        let graph = assembled(&[core(&AFTER_SOLID), core(&SOLID)]);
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
        let Err(error) =
            try_assemble(&[core(&AFTER_BODY), core(&BODY_LATE), core(&BODY_PUBLISHED)])
        else {
            panic!("a constraint the order of the phases contradicts is refused");
        };
        assert_eq!(error.code, codes::ORDER_CYCLE);
        let text = error.to_string();
        assert!(text.contains("(the nearest: react)"), "{text}");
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
        let graph = assembled(&[core(&SOLID), core(&BEFORE_SOLID)]);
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
        let Err(error) = try_assemble(&[core(&SOLID), core(&SA), core(&WEDGE)]) else {
            panic!("a system between two members of a family of passes is refused");
        };
        assert_eq!(error.code, codes::ORDER_CYCLE);
        let text = error.to_string();
        assert!(
            text.contains("trial_order") && text.contains("trial.wedge"),
            "{text}"
        );
    });
}
