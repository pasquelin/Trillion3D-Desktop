//! The passes of a family of several passes per step (docs/design/ecs.md §3.9, amendment 24
//! point 4): one node per pass, each built for its pass, the ranks pass after pass; a pass sees
//! the writes of the one before; the changes of structure of every pass are applied once, at
//! the point of application after the last, in the order of the passes; a pass the step does
//! not make plans nothing. Played on the workers of a scheduler, at 1 and at 9 participants.

use t3dd_ecs::{Component, FingerprintForm};

use crate::runner::{Machine, Runner};
use crate::support::{Body, BornIn, Cadence, Outcome, SETTLE, create, duel, set_cadence, values};

/// The passes compiled for the family.
const PASSES: u32 = 4;

/// What a step left: the places of the bodies, the passes their entities were born in, and the
/// fingerprint of the layout.
type Left = (Vec<f32>, Vec<u32>, t3dd_collections::ContentHash);

/// A world of `bodies` bodies played one step on `workers` workers, the family `settle` in
/// `PASSES` passes, of which the step makes `made`.
fn one_step(workers: u32, bodies: u32, made: u32) -> Result<Left, Box<dyn std::error::Error>> {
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
    let mut machine = Machine::with_passes(&mut runner, world.into_world(), &[&SETTLE], PASSES)?;
    machine.play(1)?;
    let world = machine.world()?;
    let moved = values::<Body>(world)?.iter().map(|body| body.x).collect();
    let born = values::<BornIn>(world)?.iter().map(|born| born.0).collect();
    let layout = world.fingerprint(FingerprintForm::Layout)?;
    Ok((moved, born, layout))
}

#[test]
fn substep_writes_seen_by_next_pass() -> Outcome {
    // Each pass moves the bodies one further from where the pass before left them.
    let (moved, _, _) = one_step(0, 8, PASSES)?;
    let first: Vec<f32> = moved.iter().take(8).copied().collect();
    assert_eq!(first, vec![4.0_f32; 8]);
    // A step of two passes of the four compiled: the two others plan nothing.
    let (moved, born, _) = one_step(0, 8, 2)?;
    let first: Vec<f32> = moved.iter().take(8).copied().collect();
    assert_eq!(first, vec![2.0_f32; 8]);
    assert_eq!(born, [0, 1]);
    Ok(())
}

#[test]
fn substep_structural_changes_apply_in_pass_order() -> Outcome {
    let (moved, born, layout) = one_step(0, 8, PASSES)?;
    // One body per pass, created at the point of application after the last pass, once each,
    // in the order of the passes: none of them moved in the step that made them.
    assert_eq!(born, [0, 1, 2, 3]);
    assert_eq!(moved.len(), 12);
    let made: Vec<f32> = moved.iter().skip(8).copied().collect();
    assert_eq!(made, vec![0.0_f32; 4]);
    // The same world on the workers of a scheduler: the same order, the same fingerprint.
    let (moved_many, born_many, layout_many) = one_step(8, 8, PASSES)?;
    assert_eq!(born_many, born);
    assert_eq!(moved_many, moved);
    assert_eq!(layout_many, layout);
    Ok(())
}
