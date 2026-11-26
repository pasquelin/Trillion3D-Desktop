//! The tracked writes compared by their bits (docs/design/ecs.md §3.6, amendment 24 point 6):
//! a NaN written back with its own bits marks nothing, and the step's write summary says the
//! step wrote nothing; zeros of opposite signs mark; the comparison a derivation writes is the
//! one a person would write.

use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{Component, EcsError, ReflectedValues, SameBits, TestWorld, World, component_set};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

use crate::support::{Outcome, close_step, open_step, rules};

/// A level marked row by row: what a reader of the changes follows.
#[derive(Clone, Copy, Debug, Default, Reflect, Component)]
#[reflect(name = "gauge.level")]
#[component(tracking = "rows")]
struct Level {
    value: f32,
    rank: u8,
}

/// The same fields, compared by hand.
#[derive(Clone, Copy, Debug, Default)]
struct ByHand {
    value: f32,
    rank: u8,
}

impl SameBits for ByHand {
    fn same_bits(&self, other: &Self) -> bool {
        self.value.to_bits() == other.value.to_bits() && self.rank == other.rank
    }
}

static GAUGE: t3dd_ecs::ComponentSet = component_set!(gauge: Level);

/// A step of one node, the rank 0 of the graph 0, which writes the levels: writes every level
/// to `next` of its value; the rows marked, and whether the step's write summary says the step
/// wrote.
fn step(world: &mut World, next: impl Fn(&Level) -> Level) -> Result<(u32, bool), EcsError> {
    let since = world.version();
    let range = open_step(world)?;
    let mut levels = QueryState::<&mut Level>::new(world.types())?;
    world
        .query(&mut levels, since)?
        .for_each_chunk(|view| view.split().write_tracked(&next))?;
    let mut changed = QueryState::<&Level, RowsChanged<Level>>::new(world.types())?;
    let mut marked = 0_u32;
    world
        .query(&mut changed, since)?
        .for_each(|_| marked += 1)?;
    Ok((marked, close_step(world, range)))
}

#[test]
fn tracked_slice_compares_bits() -> Outcome {
    let mut world = TestWorld::new(&[&GAUGE], &[], &rules())?;
    let level = world
        .types()
        .key_of::<Level>()
        .ok_or(EcsError::UnknownType)?;
    world.declare_node_writes(NodeRank(0), &[level])?;
    let quiet_nan = f32::from_bits(0x7FC0_0001);
    // A value the reflection refuses is never created: the NaN is written by a step.
    let placeholder = 2.5;
    for value in [placeholder, 0.0, 1.0] {
        world.create_now(&mut ReflectedValues(&[(
            Level::DECL,
            &Level { value, rank: 1 },
        )]))?;
    }
    let made_nan = step(&mut world, |level| {
        if level.value == placeholder {
            Level {
                value: quiet_nan,
                ..*level
            }
        } else {
            *level
        }
    })?;
    assert_eq!(made_nan, (1, true));
    // The same bits written back, the NaN with them: nothing marked, and the step wrote
    // nothing.
    assert_eq!(step(&mut world, |level| *level)?, (0, false));
    // `+0.0` made `-0.0`: one row marked, the others kept.
    let flipped = step(&mut world, |level| {
        if level.value == 0.0 {
            Level {
                value: -0.0,
                ..*level
            }
        } else {
            *level
        }
    })?;
    assert_eq!(flipped, (1, true));
    // Another NaN: its bits changed, its row marked.
    let other_nan = step(&mut world, |level| {
        if level.value.is_nan() {
            Level {
                value: f32::from_bits(0x7FC0_0002),
                ..*level
            }
        } else {
            *level
        }
    })?;
    assert_eq!(other_nan, (1, true));
    // The derivation compares as the hand does.
    let pairs = [
        (1.0_f32, 1.0_f32, 2_u8, 2_u8),
        (0.0, -0.0, 1, 1),
        (quiet_nan, quiet_nan, 1, 1),
        (quiet_nan, f32::from_bits(0x7FC0_0002), 1, 1),
        (1.0, 1.0, 1, 2),
    ];
    for (left, right, rank_left, rank_right) in pairs {
        let derived = Level {
            value: left,
            rank: rank_left,
        }
        .same_bits(&Level {
            value: right,
            rank: rank_right,
        });
        let by_hand = ByHand {
            value: left,
            rank: rank_left,
        }
        .same_bits(&ByHand {
            value: right,
            rank: rank_right,
        });
        assert_eq!(derived, by_hand, "{left} {right} {rank_left} {rank_right}");
    }
    Ok(())
}
