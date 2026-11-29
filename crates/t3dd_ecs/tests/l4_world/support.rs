//! The types and the worlds the tests of the lot L4 share: their reflection derived, their
//! declarations written by hand, as the derivation of `Component` will write them.

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentKey,
    ComponentSet, EcsError, EcsRules, FrozenTypes, GroupKey, OnTargetDestroyed, RelationDecl,
    RelationTargets, Role, SameBits, Storage, StorageShare, Tracking, TypeRegistry, World,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, SameBits)]
#[reflect(name = "move.position")]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, SameBits)]
#[reflect(name = "move.velocity")]
pub struct Velocity {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A switch: the entity moves while it is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "move.moving")]
pub struct Moving;

/// A marker, without a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "move.frozen")]
pub struct Frozen;

/// The cell of an entity, a key that groups the rows of its archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "move.cell")]
pub struct Cell(pub u32);

/// A heading, of the role `authored` alone: marked row by row by its role, without a tracking
/// declared.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "move.heading")]
pub struct Heading {
    pub angle: f32,
}

/// A mood, kept by key, outside the archetypes.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "move.mood")]
pub struct Mood {
    pub level: f32,
}

/// A link: the source holds its targets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "move.holds")]
pub struct Holds;

impl GroupKey for Cell {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// Marked row by row: a type the scene writes.
impl Component for Position {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Position>()
        .with_role(Role::Authored)
        .with_tracking(Tracking::Rows);
}

/// Marked by chunk, the default.
impl Component for Velocity {
    // Marked per chunk whatever the build gives a type that says nothing: the tests of the
    // marks read its chunks.
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Velocity>().with_tracking(Tracking::Chunks);
}

/// A switch per row.
impl Component for Moving {
    // A switch marked per chunk, whatever the build gives a type that says nothing.
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Moving>()
        .toggled()
        .with_tracking(Tracking::Chunks);
}

/// A marker, only in the archetype.
impl Component for Frozen {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Frozen>();
}

impl Component for Cell {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Cell>().with_group_key::<Cell>();
}

/// Marked row by row by its role only.
impl Component for Heading {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Heading>().with_role(Role::Authored);
}

impl Component for Mood {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Mood>().with_storage(Storage::Keyed);
}

impl Component for Holds {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of::<Holds>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
        });
}

/// The types of the module `move`.
pub static MOVE_TYPES: ComponentSet = ComponentSet {
    module: "move",
    components: &[
        Position::DECL,
        Velocity::DECL,
        Moving::DECL,
        Frozen::DECL,
        Cell::DECL,
        Heading::DECL,
        Mood::DECL,
        Holds::DECL,
    ],
};

/// Gauges with a column each, for a filter that tests more types than a query holds beside
/// the types it reads.
macro_rules! gauges {
    ($(($ty:ident, $name:literal)),+) => {
        $(
            /// A gauge with a column.
            #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
            #[reflect(name = $name)]
            pub struct $ty(pub u32);

            impl Component for $ty {
                const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<$ty>();
            }
        )+

        /// The types of the module `gauge`.
        pub static GAUGE_TYPES: ComponentSet = ComponentSet {
            module: "gauge",
            components: &[$($ty::DECL),+],
        };
    };
}

gauges!(
    (Gauge0, "gauge.g0"),
    (Gauge1, "gauge.g1"),
    (Gauge2, "gauge.g2"),
    (Gauge3, "gauge.g3"),
    (Gauge4, "gauge.g4"),
    (Gauge5, "gauge.g5"),
    (Gauge6, "gauge.g6"),
    (Gauge7, "gauge.g7"),
    (Gauge8, "gauge.g8")
);

/// The default rules on a machine of a cache of 128 KiB, its chunks aiming at `target_bytes`
/// (a page at least: 4 KiB, 16 KiB) from 64 rows.
pub fn rules(target_bytes: u32) -> EcsRules {
    crate::machine::rules_with_chunk(target_bytes, 64)
}

/// The frozen types of the modules `move` and `gauge`.
pub fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&MOVE_TYPES);
    registry.declare(&GAUGE_TYPES);
    registry.freeze()
}

/// A share of the storage of `world`, its binding given back at once: the share stays, as a
/// node keeps it from one step to the next.
pub fn share_of(world: &World) -> Result<StorageShare, EcsError> {
    Ok(world.storage_binding()?.share())
}

/// A world of the modules `move` and `gauge`, its chunks of `target_bytes` bytes.
pub fn world(target_bytes: u32) -> Result<World, EcsError> {
    World::new(&types()?, &rules(target_bytes))
}

/// A bundle of values, moved: each `Some` is given.
#[derive(Default)]
pub struct Bundle {
    pub position: Option<Position>,
    pub velocity: Option<Velocity>,
    pub moving: Option<Moving>,
    pub frozen: Option<Frozen>,
    pub cell: Option<Cell>,
    pub heading: Option<Heading>,
}

impl Bundle {
    /// A bundle of a position only.
    pub fn at(value: f32) -> Self {
        Self {
            position: Some(Position {
                x: value,
                y: value,
                z: value,
            }),
            ..Self::default()
        }
    }

    /// With a velocity.
    pub fn velocity(mut self, value: f32) -> Self {
        self.velocity = Some(Velocity {
            x: value,
            y: 0.0,
            z: 0.0,
        });
        self
    }

    /// With the switch `Moving`.
    pub fn moving(mut self) -> Self {
        self.moving = Some(Moving);
        self
    }

    /// With the marker `Frozen`.
    pub fn frozen(mut self) -> Self {
        self.frozen = Some(Frozen);
        self
    }

    /// In the cell `cell`.
    pub fn cell(mut self, cell: u32) -> Self {
        self.cell = Some(Cell(cell));
        self
    }

    /// With a heading.
    pub fn heading(mut self, angle: f32) -> Self {
        self.heading = Some(Heading { angle });
        self
    }
}

impl ComponentBundle for Bundle {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        if self.position.is_some() {
            visitor.component(Position::DECL, BundleValue::Moved(&mut self.position));
        }
        if self.velocity.is_some() {
            visitor.component(Velocity::DECL, BundleValue::Moved(&mut self.velocity));
        }
        if self.moving.is_some() {
            visitor.component(Moving::DECL, BundleValue::Moved(&mut self.moving));
        }
        if self.frozen.is_some() {
            visitor.component(Frozen::DECL, BundleValue::Moved(&mut self.frozen));
        }
        if self.cell.is_some() {
            visitor.component(Cell::DECL, BundleValue::Moved(&mut self.cell));
        }
        if self.heading.is_some() {
            visitor.component(Heading::DECL, BundleValue::Moved(&mut self.heading));
        }
    }
}

/// The rows of the type of `key` changed after `since`, as `changed_rows` reads them.
pub fn changed(world: &World, key: ComponentKey, since: WorldVersion) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, since)
        .for_each(&mut |_, _| {})?
        .rows_read)
}

/// The nodes of the steps of these tests.
pub const NODES: u32 = 4;

/// The versions from the base of a step to the base of the next: its nodes, then the version
/// of the boundary between the two, which no step holds.
pub const STRIDE: u64 = NODES as u64 + 1;

/// The versions of the step of base `base` and `nodes` nodes.
pub fn step(base: u64, nodes: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + nodes),
    }
}

/// The versions of the step of base `base` and `NODES` nodes: every step of these tests but
/// those that need another count.
pub fn nodes(base: u64) -> VersionRange {
    step(base, u64::from(NODES))
}

/// Opens the step of base `base` and `NODES` nodes, then enters its node of rank `rank`.
pub fn in_node(world: &mut World, base: u64, rank: u64) -> Result<(), EcsError> {
    world.open_step(nodes(base), crate::track::next(world))?;
    world.enter_node(WorldVersion(base + rank))
}

/// The set of the nodes of ranks `ranks`, in a graph of `NODES` nodes.
pub fn executed(ranks: &[u32]) -> NodeSet {
    let mut set = NodeSet::with_capacity(NODES);
    for &rank in ranks {
        set.insert(NodeRank(rank));
    }
    set
}
