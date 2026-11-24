//! The types and the worlds the tests of the lot L4 share: components written by hand, as the
//! derivation will write them.

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentSet, EcsError,
    EcsFacts, EcsRules, FrozenTypes, GroupKey, Role, Tracking, TypeRegistry, World,
};
use t3dd_reflect::{
    FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor, boxed_default,
    value_as, visit_composite,
};
use t3dd_tasks::NodeRank;

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A structure of `f32` fields, reflected by hand.
macro_rules! float_struct {
    ($ty:ident, $name:literal, $fields:ident, [$($field:ident),+]) => {
        #[derive(Clone, Copy, PartialEq, Debug, Default)]
        pub struct $ty {
            $(pub $field: f32),+
        }

        const $fields: &[FieldDesc] = &[$(FieldDesc::of::<f32>(stringify!($field))),+];

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc =
                &TypeDesc::structure($name, 1, $fields, Some(boxed_default::<$ty>));

            fn starting() -> Option<Self> {
                Some(Self::default())
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value).copied()
            }
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                [$(&self.$field as &dyn Reflect),+].get(index).copied()
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                [$(&mut self.$field as &mut dyn Reflect),+].into_iter().nth(index)
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
                Ok(())
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    };
}

/// A structure without fields, reflected by hand.
macro_rules! unit_struct {
    ($ty:ident, $name:literal) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
        pub struct $ty;

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc =
                &TypeDesc::structure($name, 1, &[], Some(boxed_default::<$ty>));

            fn starting() -> Option<Self> {
                Some(Self)
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value).copied()
            }
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, _index: usize) -> Option<&dyn Reflect> {
                None
            }

            fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
                None
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                value_as::<Self>(other)
                    .map(drop)
                    .ok_or(ReflectError::TypeMismatch)
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    };
}

float_struct!(Position, "move.position", POSITION_FIELDS, [x, y, z]);
float_struct!(Velocity, "move.velocity", VELOCITY_FIELDS, [x, y, z]);
unit_struct!(Moving, "move.moving");
unit_struct!(Frozen, "move.frozen");

/// The cell of an entity, a key that groups the rows of its archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cell(pub u32);

const CELL_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u32>("0")];

impl Reflected for Cell {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc =
        &TypeDesc::tuple("move.cell", 1, CELL_FIELDS, Some(boxed_default::<Cell>));

    fn starting() -> Option<Self> {
        Some(Self::default())
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for Cell {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.0),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.0),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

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
