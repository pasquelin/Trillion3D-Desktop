//! The systems in a graph of the scheduler, on real workers (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9, `011-api-publique.md` precision 20 point 19):
//! the same world as the same systems run alone, one after the other, on the
//! calling thread; the same world whatever the count of workers.

use t3dd_base::test_support::Outcome;
use t3dd_collections::ContentHash;
use t3dd_ecs::{EcsError, SystemDecl, World};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner};
use crate::support::{ADVANCE, ANNOUNCE, GREET, HASTEN, LISTEN, STEER, Tally, WRAP, flock};
use t3dd_ecs::FingerprintForm;

/// The steps of the tests.
const STEPS: u64 = 12;

/// The movers of the tests: several chunks of one page.
const MOVERS: u32 = 1500;

/// The systems of the comparison with the systems run alone: `greet` keeps from one run to
/// the next the version it read the log at.
const ALONE: [&SystemDecl; 4] = [&ADVANCE, &STEER, &WRAP, &GREET];

/// What a world is, for the comparisons: its layout and what its systems counted.
#[derive(PartialEq, Eq, Debug)]
struct Sight {
    layout: ContentHash,
    tally: Tally,
}

/// What `world` is.
fn sight(world: &World) -> Result<Sight, EcsError> {
    Ok(Sight {
        layout: world.fingerprint(FingerprintForm::Layout)?,
        tally: *world.resource::<Tally>()?,
    })
}

/// The world `decls` give after `steps` steps run alone: each system in turn, at its rank of
/// the graph, kept from one step to the next, then the changes applied.
fn alone(decls: &[&'static SystemDecl], steps: u64) -> Result<Sight, EcsError> {
    let mut world = flock(MOVERS)?;
    for _ in 0..steps {
        for (at, decl) in decls.iter().enumerate() {
            let rank = NodeRank(1 + u32::try_from(at).map_err(|_| EcsError::Full)?);
            world.run_alone_at(decl, rank)?;
        }
        world.write_queued_now()?;
    }
    sight(&world)
}

/// The world `decls` give after `steps` steps played by `workers` workers, in two lots.
fn played(workers: u32, decls: &[&'static SystemDecl], steps: u64) -> Outcome<Sight> {
    let mut runner = Runner::start(workers)?;
    let world = flock(MOVERS)?.into_world();
    let mut machine = Machine::new(&mut runner, world, decls)?;
    machine.play(steps / 2)?;
    machine.play(steps - steps / 2)?;
    let seen = sight(machine.world()?)?;
    machine.release()?;
    Ok(seen)
}

#[test]
fn run_system_alone_matches_graph() -> Outcome {
    let reference = alone(&ALONE, STEPS)?;
    assert_eq!(played(0, &ALONE, STEPS)?, reference);
    // Something happened: movers wrapped back to the start, and were greeted once each.
    assert_ne!(alone(&ALONE, 0)?, reference);
    assert!(reference.tally.greeted > 0);
    assert_eq!(reference.tally.lost, 0);
    Ok(())
}

#[test]
fn systems_on_real_workers_match_alone() -> Outcome {
    let reference = alone(&ALONE, STEPS)?;
    for workers in [1, 3, 8] {
        assert_eq!(
            played(workers, &ALONE, STEPS)?,
            reference,
            "{workers} workers"
        );
    }
    // With events: emitted through an outbox and a deferred writer, heard by an inbox; the
    // same counts at any count of workers.
    let with_events: [&SystemDecl; 4] = [&ADVANCE, &WRAP, &ANNOUNCE, &LISTEN];
    let one = played(0, &with_events, STEPS)?;
    assert!(one.tally.heard > 0);
    for workers in [1, 8] {
        assert_eq!(
            played(workers, &with_events, STEPS)?,
            one,
            "{workers} workers"
        );
    }
    Ok(())
}

#[test]
fn second_writing_query_runs_as_one_task() -> Outcome {
    // `hasten` is cut by the blocks of its first query, which reads; its second writes every
    // speed: walked by each task, it would be written as many times as there are tasks, or
    // refused to one of two tasks at once (`task.access_conflict`).
    let decls: [&SystemDecl; 2] = [&ADVANCE, &HASTEN];
    let reference = alone(&decls, STEPS)?;
    for workers in [1, 8] {
        assert_eq!(
            played(workers, &decls, STEPS)?,
            reference,
            "{workers} workers"
        );
    }
    Ok(())
}
