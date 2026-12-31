//! The observers of debugging never change the simulation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, §12): the
//! same game of 200 steps, with and without three observers reading every type in the steps
//! and at the boundaries, gives the same fingerprint `layout` at every step, and its system
//! that reacts to changes sees the same rows at every step.

use t3dd_base::test_support::Outcome;
use t3dd_collections::ContentHash;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{ComponentKey, EcsError, EntityHandle, FingerprintForm, World};
use t3dd_tasks::NodeRank;

use crate::support::{
    Bundle, Position, STRIDE, Velocity, changed, executed, nodes, position_and_velocity_keys, world,
};

/// What one game gives: the fingerprint of each step, and the rows the reacting system saw
/// at each step (none when it slept).
struct Played {
    fingerprints: Vec<ContentHash>,
    reacted: Vec<u64>,
}

/// An observer outside the game: its own version, and what it read.
struct Observer {
    since: WorldVersion,
    read: u64,
}

impl Observer {
    /// Reads the rows of `keys` changed since its version, and the structure log, then keeps
    /// the current version.
    fn observe(&mut self, world: &World, keys: &[ComponentKey]) -> Result<(), EcsError> {
        for &key in keys {
            self.read += changed(world, key, self.since)?;
        }
        self.read += world.log_since(self.since, &mut |_, _| {})?.records;
        self.since = world.version();
        Ok(())
    }
}

/// Plays 200 steps, a command at the boundary every seventh; with `observers`, three
/// observers read every type after node 1, after node 3, and at the boundary after its
/// commands.
fn play(observers: bool) -> Outcome<Played> {
    let mut world = world(4096)?;
    let (position, velocity) = position_and_velocity_keys(&world)?;
    let keys = [position, velocity];
    let mut bodies: Vec<EntityHandle> = Vec::new();
    for rank in 0..300_u16 {
        bodies.push(world.create_now(&mut Bundle::at(f32::from(rank)).velocity(0.0))?);
    }
    world.declare_node_writes(NodeRank(1), &[position])?;
    let mut integrate = QueryState::<(&mut Position, &Velocity)>::new(world.types())?;
    let mut react = QueryState::<&Position, RowsChanged<Position>>::new(world.types())?;
    let mut watch = QueryState::<(&Position, &Velocity)>::new(world.types())?;
    let mut watchers = [0, 1, 2].map(|_| Observer {
        since: WorldVersion(0),
        read: 0,
    });
    let mut last_react = WorldVersion(0);
    let mut played = Played {
        fingerprints: Vec::new(),
        reacted: Vec::new(),
    };
    let mut base = 10_u64;
    for round in 0..200_u64 {
        world.open_step(nodes(base), crate::track::next(&world))?;
        // Node 1: every eleventh body moves, one step in three.
        world.enter_node(WorldVersion(base + 1))?;
        let mut rank = 0_u64;
        world
            .query(&mut integrate, WorldVersion(0))?
            .for_each(|(mut position, _)| {
                if round % 3 == 0 && rank % 11 == round % 11 {
                    position.x += 1.0;
                }
                rank += 1;
            })?;
        if observers {
            for watcher in &mut watchers {
                watcher.observe(&world, &keys)?;
            }
            // A read-only query of its own, with its own version.
            world
                .query(&mut watch, WorldVersion(base))?
                .for_each_changed(WorldVersion(base), |_| {})?;
        }
        // Node 2: reacts when the positions moved since its last run, and keeps what it saw.
        world.enter_node(WorldVersion(base + 2))?;
        let mut seen = 0;
        if world.type_version(position)? > last_react {
            world
                .query(&mut react, last_react)?
                .for_each(|_| seen += 1)?;
            last_react = world.version();
        }
        played.reacted.push(seen);
        // Node 3: one body in five steps goes, a new one comes.
        world.enter_node(WorldVersion(base + 3))?;
        if round % 5 == 4
            && let Some(gone) = bodies.pop()
        {
            world.destroy_now(gone)?;
            bodies.insert(0, world.create_now(&mut Bundle::at(0.0).velocity(0.0))?);
        }
        if observers {
            for watcher in &mut watchers {
                watcher.observe(&world, &keys)?;
            }
        }
        world.written_in(nodes(base), &executed(&[1, 2, 3]));
        // The boundary: a command writes a body at once, then the readers outside the game.
        if round % 7 == 6
            && let Some(&body) = bodies.first()
        {
            world.insert_now(
                body,
                Position {
                    x: -1.0,
                    y: 0.0,
                    z: 0.0,
                },
            )?;
        }
        if observers {
            for watcher in &mut watchers {
                watcher.observe(&world, &keys)?;
            }
        }
        played
            .fingerprints
            .push(world.fingerprint(FingerprintForm::Layout)?);
        base += STRIDE;
    }
    if observers {
        assert!(watchers.iter().all(|watcher| watcher.read > 0));
    }
    Ok(played)
}

#[test]
fn observer_changes_nothing() -> Outcome {
    let alone = play(false)?;
    let watched = play(true)?;
    // The rows the system saw, step by step: an observer that marked or moved a mark, or
    // raised a version, would change them.
    assert_eq!(alone.reacted, watched.reacted);
    let runs = alone.reacted.iter().filter(|&&seen| seen > 0).count();
    assert!(runs > 0 && runs < 200, "{runs} runs");
    assert_eq!(alone.fingerprints, watched.fingerprints);
    Ok(())
}
