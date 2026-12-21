//! The passes of a family of several passes per step (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9, amendment 24
//! point 4): one node per pass, each built for its pass, the ranks pass after pass, each node
//! of a pass after each node of the pass before; a pass sees the writes of the one before, by
//! its versions too; the changes of structure of every pass are applied once, at the point of
//! application after the last, in the order of the passes; a pass the step does not make plans
//! nothing. Played on the workers of a scheduler, at 1 and at 9 participants.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{Component, FingerprintForm};

use crate::runner::{Machine, Runner, Shape};
use crate::support::{
    Body, BornIn, Cadence, SETTLE, TRACE, Trail, create, duel, set_cadence, values,
};

/// The passes compiled for the family.
const PASSES: u32 = 4;

/// What a step left: the places of the bodies, the passes their entities were born in, the
/// fingerprint of the layout, and what each pass of `trace` saw.
type Left = (Vec<f32>, Vec<u32>, t3dd_collections::ContentHash, Trail);

/// A world of `bodies` bodies played one step on `workers` workers, the family `settle`, then
/// `trace`, in `PASSES` passes, of which the step makes `made`.
fn one_step(workers: u32, bodies: u32, made: u32) -> Outcome<Left> {
    steps(workers, bodies, made, 1)
}

/// `one_step`, `count` steps in one lot.
fn steps(workers: u32, bodies: u32, made: u32, count: u64) -> Outcome<Left> {
    let mut world = duel()?;
    create(&mut world, bodies, &[(Body::DECL, &Body { x: 0.0 })])?;
    set_cadence(
        &mut world,
        Cadence {
            due: true,
            quota: 1,
            passes: made,
        },
    )?;
    let mut runner = Runner::start(workers)?;
    let family = [&SETTLE, &TRACE];
    let shape = Shape {
        passes: PASSES,
        ..Shape::of(&family)
    };
    let mut machine = Machine::with_shape(&mut runner, world.into_world(), shape)?;
    machine.play(count)?;
    let world = machine.world()?;
    let moved = values::<Body>(world)?.iter().map(|body| body.x).collect();
    let born = values::<BornIn>(world)?.iter().map(|born| born.0).collect();
    let layout = world.fingerprint(FingerprintForm::Layout)?;
    let trail = world.resource::<Trail>()?.clone();
    machine.release()?;
    Ok((moved, born, layout, trail))
}

#[test]
fn substep_writes_seen_by_next_pass() -> Outcome {
    // Each pass moves the bodies one further from where the pass before left them, and the
    // member that runs only when the bodies changed since its own last run sees each pass's
    // write. Two steps: at the second, the last node of `trace` has run already, after the last
    // write of the first step; it runs only if its versions show it the write of the last pass
    // of `settle` of the second step.
    let (moved, _, _, trail) = steps(0, 8, PASSES, 2)?;
    let first: Vec<f32> = moved.iter().take(8).copied().collect();
    assert_eq!(first, vec![8.0_f32; 8]);
    assert_eq!(trail.passes, [0, 1, 2, 3, 0, 1, 2, 3]);
    assert_eq!(trail.places, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    // Steps of two passes of the four compiled: the two others plan nothing, for either
    // member.
    let (moved, born, _, trail) = steps(0, 8, 2, 2)?;
    let first: Vec<f32> = moved.iter().take(8).copied().collect();
    assert_eq!(first, vec![4.0_f32; 8]);
    // `settle` makes one body per call, and is called once per block: at the second step, the
    // bodies born at the first make a second archetype, so a second block.
    assert_eq!(born, [0, 1, 0, 0, 1, 1]);
    assert_eq!(trail.passes, [0, 1, 0, 1]);
    assert_eq!(trail.places, [1.0, 2.0, 3.0, 4.0]);
    Ok(())
}

#[test]
fn substep_structural_changes_apply_in_pass_order() -> Outcome {
    let (moved, born, layout, trail) = one_step(0, 8, PASSES)?;
    // One body per pass, created at the point of application after the last pass, once each,
    // in the order of the passes: none of them moved in the step that made them.
    assert_eq!(born, [0, 1, 2, 3]);
    assert_eq!(moved.len(), 12);
    let made: Vec<f32> = moved.iter().skip(8).copied().collect();
    assert_eq!(made, vec![0.0_f32; 4]);
    // The same world on the workers of a scheduler: the same order, the same fingerprint, the
    // same passes seen.
    let (moved_many, born_many, layout_many, trail_many) = one_step(8, 8, PASSES)?;
    assert_eq!(born_many, born);
    assert_eq!(moved_many, moved);
    assert_eq!(layout_many, layout);
    assert_eq!(trail_many, trail);
    Ok(())
}
