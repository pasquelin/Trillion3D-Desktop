//! The types and the worlds the tests share, in two modules (`test` and `extra`): their
//! reflection derived, as a game derives it, the tuples of one value reflected by hand.

#[path = "../common/read_value.rs"]
mod read_value;
pub use read_value::read;
use t3dd_ecs::test_support::types_of;
pub use t3dd_ecs::test_support::{Nothing, One, Two, type_key};
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, EcsError, EntityHandle, FrozenTypes, GroupKey,
    OnTargetDestroyed, RelationDecl, RelationOrder, RelationTargets, Role, Storage, Tracking,
    World,
};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor,
    boxed_default, value_as, visit_composite,
};

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A tuple of one `u32`, reflected by hand: made from itself or from a `u32` (the carrier of
/// its kind), its field within `$field` (a `FieldDesc` of `u32`).
macro_rules! number_tuple {
    ($ty:ident, $name:literal, $fields:ident) => {
        number_tuple!($ty, $name, $fields, FieldDesc::of::<u32>("0"));
    };
    ($ty:ident, $name:literal, $fields:ident, $field:expr) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
        pub struct $ty(pub u32);

        const $fields: &[FieldDesc] = &[$field];

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple(
                core::any::TypeId::of::<Self>(),
                $name,
                1,
                $fields,
                Some(boxed_default::<$ty>),
            );

            fn starting() -> Option<Self> {
                Some(Self::default())
            }

            fn from_reflected(value: &dyn Reflect) -> Option<Self> {
                value_as::<Self>(value)
                    .copied()
                    .or_else(|| value_as::<u32>(value).copied().map(Self))
            }
        }

        impl Reflect for $ty {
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
    };
}

/// A place, in three coordinates.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "test.position")]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A speed, in three coordinates.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "test.velocity")]
pub struct Velocity {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// A mood, keyed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "test.mood")]
pub struct Mood {
    pub level: f32,
}

/// A wind, of the module `extra`.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "extra.wind")]
pub struct Wind {
    pub speed: f32,
}

/// A mark that is never cloned.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "test.frozen")]
pub struct Frozen;

/// A mark that switches on and off.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "test.visible")]
pub struct Visible;

/// A link to many targets, dropped from a target that goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "test.holds")]
pub struct Holds;

/// A link to one target, kept dangling when it goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "test.leash")]
pub struct Leash;

/// A link to many targets, whose source goes with them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "test.follows")]
pub struct Follows;
number_tuple!(Zone, "test.zone", ZONE_FIELDS);
number_tuple!(Rank, "test.rank", RANK_FIELDS);
number_tuple!(
    Gauge,
    "test.gauge",
    GAUGE_FIELDS,
    FieldDesc::of::<u32>("0").with_range(NumericRange::Unsigned { min: 0, max: 100 })
);

/// A reference to another entity, a field of an entity handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Aim(pub EntityHandle);

const AIM_FIELDS: &[FieldDesc] = &[FieldDesc::of::<EntityHandle>("0")];

impl Reflected for Aim {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.aim",
        1,
        AIM_FIELDS,
        None,
    );

    fn starting() -> Option<Self> {
        None
    }

    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        value_as::<Self>(value).copied()
    }
}

impl Reflect for Aim {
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

impl GroupKey for Zone {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

impl RelationOrder for Rank {
    fn order_key(&self) -> u32 {
        self.0
    }
}

impl Component for Position {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Position>()
        .with_role(Role::Authored)
        .with_tracking(Tracking::Rows);
}

impl Component for Velocity {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Velocity>();
}

impl Component for Mood {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Mood>().with_storage(Storage::Keyed);
}

impl Component for Wind {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Wind>().with_role(Role::Authored);
}

impl Component for Frozen {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Frozen>();
}

impl Component for Visible {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Visible>().toggled();
}

impl Component for Zone {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Zone>().with_group_key::<Zone>();
}

impl Component for Holds {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Holds>().with_relation(
        RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::Remove),
    );
}

impl Component for Leash {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Leash>().with_relation(
        RelationDecl::unordered(RelationTargets::One, OnTargetDestroyed::KeepDangling),
    );
}

impl Component for Follows {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Follows>().with_relation(
        RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::DestroySource),
    );
}

impl Component for Gauge {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Gauge>();
}

impl Component for Aim {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Aim>();
}

impl Component for Rank {
    const DECL: &'static ComponentDecl = &ComponentDecl::of::<Rank>()
        .with_ordered_relation::<Rank>(RelationTargets::Many, OnTargetDestroyed::Remove);
}

/// The types of the module `test`.
pub static TEST_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[
        Position::DECL,
        Velocity::DECL,
        Mood::DECL,
        Frozen::DECL,
        Visible::DECL,
        Zone::DECL,
        Holds::DECL,
        Leash::DECL,
        Follows::DECL,
        Rank::DECL,
        Gauge::DECL,
        Aim::DECL,
    ],
};

/// The types of the module `extra`.
pub static EXTRA_TYPES: ComponentSet = ComponentSet {
    module: "extra",
    components: &[Wind::DECL],
};

/// A signal, replicated.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "net.signal")]
pub struct Signal {
    pub strength: f32,
}

/// A stance, predicted.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "net.stance")]
pub struct Stance {
    pub lean: f32,
}

/// A lamp, keyed and switched: refused by the freeze.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "lamp.lamp")]
pub struct Lamp {
    pub glow: f32,
}

impl Component for Signal {
    // Marked per chunk unless the replication is built, whatever the build gives a type
    // that says nothing.
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Signal>()
        .replicated()
        .with_tracking(Tracking::Chunks);
}

impl Component for Stance {
    // Marked per chunk unless the rollback is built, whatever the build gives a type that
    // says nothing.
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Stance>()
        .predicted()
        .with_tracking(Tracking::Chunks);
}

impl Component for Lamp {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Lamp>()
        .with_storage(Storage::Keyed)
        .toggled();
}

/// The types of the module `net`: one replicated, one predicted, neither `authored`.
pub static NET_TYPES: ComponentSet = ComponentSet {
    module: "net",
    components: &[Signal::DECL, Stance::DECL],
};

/// A switch on a keyed type: refused by the freeze.
pub static LAMP_TYPES: ComponentSet = ComponentSet {
    module: "lamp",
    components: &[Lamp::DECL],
};

/// A lantern, once named `alias.lamp`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "alias.lantern", alias("alias.lamp"))]
pub struct Lantern;

/// A torch, once named `alias.lamp` too.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "alias.torch", alias("alias.lamp"))]
pub struct Torch;

/// A candle, once named as the lantern is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "alias.candle", alias("alias.lantern"))]
pub struct Candle;

impl Component for Lantern {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Lantern>();
}

impl Component for Torch {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Torch>();
}

impl Component for Candle {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Candle>();
}

/// A type known by a former name.
pub static ALIASED_TYPES: ComponentSet = ComponentSet {
    module: "alias",
    components: &[Lantern::DECL],
};

/// Two types of the same former name: refused by the freeze.
pub static TWICE_ALIASED_TYPES: ComponentSet = ComponentSet {
    module: "alias",
    components: &[Lantern::DECL, Torch::DECL],
};

/// A former name that is the name of another type: refused by the freeze.
pub static ALIAS_ON_A_NAME_TYPES: ComponentSet = ComponentSet {
    module: "alias",
    components: &[Lantern::DECL, Candle::DECL],
};

pub use crate::machine::{facts, rules, rules_with_chunk};

/// The frozen types of the module `test`.
pub fn test_types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&TEST_TYPES])
}

/// The frozen types of the modules `extra`, then `test`: other keys for the same types.
pub fn types_with_extra_first() -> Result<FrozenTypes, EcsError> {
    types_of(&[&EXTRA_TYPES, &TEST_TYPES])
}

/// A world of the module `test`, with the default rules.
pub fn test_world() -> Result<World, EcsError> {
    World::new(&test_types()?, &rules())
}

/// A position whose three coordinates are `value`.
pub fn at(value: f32) -> Position {
    Position {
        x: value,
        y: value,
        z: value,
    }
}

/// The position of `entity`, read through the reflection.
pub fn position_of(world: &World, entity: t3dd_ecs::EntityHandle) -> Result<Position, EcsError> {
    let value = world.read_reflected(entity, type_key::<Position>(world)?)?;
    value_as::<Position>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}
