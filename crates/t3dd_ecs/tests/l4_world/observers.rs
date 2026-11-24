//! The observers of debugging never change the simulation (docs/design/ecs.md §3.6, §12): the
//! same game of 200 steps, with and without three observers reading every type, gives the same
//! fingerprint `layout` at every step and the same counts of runs of each system.

use t3dd_collections::ContentHash;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{ComponentKey, EcsError, EntityHandle, FingerprintForm, World};
use t3dd_tasks::NodeRank;

use crate::support::{Bundle, Outcome, Position, Velocity, executed, step, world};

/// The nodes of a step: 1 writes the positions, 2 reacts to them, 3 changes the structure.
const NODES: u32 = 4;

/// What one game gives: the fingerprint of each step, and the runs of each system.
struct Played {
    fingerprints: Vec<ContentHash>,
    runs: [u32; 2],
}

/// An observer outside the game: its own version, and what it read.
struct Observer {
    since: WorldVersion,
    read: u64,
}

impl Observer {
    /// Reads the rows of `keys` changed since its version, and the structure log, then moves
    /// its version on.
    fn observe(&mut self, world: &World, keys: &[ComponentKey]) -> Result<(), EcsError> {
        for &key in keys {
            self.read += world
                .changed_rows(key, self.since)
                .for_each(&mut |_, _| {})?
                .rows_read;
        }
        self.read += world.log_since(self.since, &mut |_, _| {})?.records;
        self.since = world.version();
        Ok(())
    }
}

/// Plays 200 steps; with `observers`, three observers read every type after each node.
fn play(observers: bool) -> Result<Played, Box<dyn std::error::Error>> {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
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
        runs: [0, 0],
    };
    let mut base = 10_u64;
    for round in 0..200_u64 {
        world.open_step(step(base, 4))?;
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
        played.runs[0] += 1;
        if observers {
            for watcher in &mut watchers {
                watcher.observe(&world, &keys)?;
            }
            // A read-only query of its own, with its own version.
            world
                .query(&mut watch, WorldVersion(0))?
                .for_each_changed(WorldVersion(base), |_| {})?;
        }
        // Node 2: reacts when the positions moved since its last run.
        world.enter_node(WorldVersion(base + 2))?;
        if world.type_version(position)? > last_react {
            let mut seen = 0;
            world
                .query(&mut react, last_react)?
                .for_each(|_| seen += 1)?;
            last_react = world.version();
            played.runs[1] += 1;
        }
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
        world.written_in(step(base, 4), &executed(NODES, &[1, 2, 3]));
        played
            .fingerprints
            .push(world.fingerprint(FingerprintForm::Layout)?);
        base += 4;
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
    assert_eq!(alone.runs, watched.runs);
    assert!(alone.runs[1] > 0 && alone.runs[1] < 200, "{:?}", alone.runs);
    assert_eq!(alone.fingerprints, watched.fingerprints);
    Ok(())
}
