//! The types and the worlds the tests of the lot L4 share: their reflection derived, their
//! declarations written by hand, as the derivation of `Component` will write them.

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentKey,
    ComponentSet, EcsError, EcsFacts, EcsRules, FrozenTypes, GroupKey, Role, Tracking,
    TypeRegistry, World,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A place.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "move.position")]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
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
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Velocity>();
}

/// A switch per row.
impl Component for Moving {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Moving>().toggled();
}

/// A marker, only in the archetype.
impl Component for Frozen {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Frozen>();
}

impl Component for Cell {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Cell>().with_group_key::<Cell>();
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
    ],
};

/// The default rules on a machine of a cache of 128 KiB, its chunks aiming at `target_bytes`
/// from 64 rows.
pub fn rules(target_bytes: u32) -> EcsRules {
    let mut rules = EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
    });
    rules.chunk_target_bytes = Some(target_bytes);
    rules.chunk_min_rows = 64;
    rules
}

/// The frozen types of the module `move`.
pub fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&MOVE_TYPES);
    registry.freeze()
}

/// A world of the module `move`, its chunks of `target_bytes` bytes.
pub fn world(target_bytes: u32) -> Result<World, EcsError> {
    World::new(&types()?, &rules(target_bytes))
}

/// A bundle of values, moved: each `Some` is given.
pub struct Bundle {
    pub position: Option<Position>,
    pub velocity: Option<Velocity>,
    pub moving: Option<Moving>,
    pub frozen: Option<Frozen>,
    pub cell: Option<Cell>,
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
            velocity: None,
            moving: None,
            frozen: None,
            cell: None,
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
    }
}

/// The rows of the type of `key` changed after `since`, as `changed_rows` reads them.
pub fn changed(world: &World, key: ComponentKey, since: u64) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, WorldVersion(since))
        .for_each(&mut |_, _| {})?
        .rows_read)
}

/// The versions of the step of base `base` and `nodes` nodes.
pub fn step(base: u64, nodes: u64) -> VersionRange {
    VersionRange {
        start: WorldVersion(base),
        end: WorldVersion(base + nodes),
    }
}

/// The set of the nodes of ranks `ranks`, in a graph of `nodes` nodes.
pub fn executed(nodes: u32, ranks: &[u32]) -> NodeSet {
    let mut set = NodeSet::with_capacity(nodes);
    for &rank in ranks {
        set.insert(NodeRank(rank));
    }
    set
}
