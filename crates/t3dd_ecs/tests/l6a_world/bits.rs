//! The tracked writes compared by their bits (docs/design/ecs.md §3.6, amendment 24 point 6):
//! a NaN written back with its own bits marks nothing; zeros of opposite signs mark; the
//! comparison a derivation writes is the one a person would write.

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{Component, EcsError, ReflectedValues, SameBits, TestWorld, World, component_set};
use t3dd_reflect::Reflect;

use crate::support::{Outcome, rules};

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

/// A variant with data, compared variant then fields.
#[derive(Clone, Copy, Debug, Default, SameBits)]
enum Shape {
    #[default]
    Point,
    Circle(f32),
}

static GAUGE: t3dd_ecs::ComponentSet = component_set!(gauge: Level);

/// A step of one node: writes every level to `next` of its value, returns the rows marked.
fn step(world: &mut World, next: impl Fn(&Level) -> Level) -> Result<u32, EcsError> {
    let start = world.version().0 + 1;
    let range = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 1),
    };
    world.open_step(range)?;
    let mut levels = QueryState::<&mut Level>::new(world.types())?;
    world
        .query(&mut levels, WorldVersion(start - 1))?
        .for_each_chunk(|view| view.split().write_tracked(&next))?;
    let mut changed = QueryState::<&Level, RowsChanged<Level>>::new(world.types())?;
    let mut marked = 0_u32;
    world
        .query(&mut changed, WorldVersion(start - 1))?
        .for_each(|_| marked += 1)?;
    let mut ran = t3dd_ecs::change::NodeSet::with_capacity(1);
    ran.insert(t3dd_tasks::NodeRank(0));
    world.written_in(range, &ran);
    Ok(marked)
}

#[test]
fn tracked_slice_compares_bits() -> Outcome {
    let mut world = TestWorld::new(&[&GAUGE], &[], &rules())?;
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
                rank: level.rank,
            }
        } else {
            *level
        }
    })?;
    assert_eq!(made_nan, 1);
    // The same bits written back, the NaN with them: nothing marked.
    assert_eq!(step(&mut world, |level| *level)?, 0);
    // `+0.0` made `-0.0`: one row marked, the others kept.
    let flipped = step(&mut world, |level| {
        if level.value == 0.0 {
            Level {
                value: -0.0,
                rank: level.rank,
            }
        } else {
            *level
        }
    })?;
    assert_eq!(flipped, 1);
    // Another NaN: its bits changed, its row marked.
    let other_nan = step(&mut world, |level| {
        if level.value.is_nan() {
            Level {
                value: f32::from_bits(0x7FC0_0002),
                rank: level.rank,
            }
        } else {
            *level
        }
    })?;
    assert_eq!(other_nan, 1);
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
    assert!(Shape::Circle(-0.0).same_bits(&Shape::Circle(-0.0)));
    assert!(!Shape::Circle(-0.0).same_bits(&Shape::Circle(0.0)));
    assert!(!Shape::Point.same_bits(&Shape::Circle(0.0)));
    assert!(Shape::Point.same_bits(&Shape::Point));
    Ok(())
}
