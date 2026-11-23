//! The types and the worlds the tests share: components written by hand, as the derivation
//! will write them, in two modules (`test` and `extra`).

use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentSet, EcsError,
    EcsFacts, EcsRules, EntityHandle, FrozenTypes, GroupKey, OnTargetDestroyed, RelationDecl,
    RelationOrder, RelationTargets, Role, Storage, Tracking, TypeRegistry, World,
};
use t3dd_reflect::{
    FieldDesc, NumericRange, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor,
    boxed_default, value_as, visit_composite,
};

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

/// A structure without fields, reflected by hand, with its former names.
macro_rules! unit_struct {
    ($ty:ident, $name:literal) => {
        unit_struct!($ty, $name, &[]);
    };
    ($ty:ident, $name:literal, $aliases:expr) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
        pub struct $ty;

        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = ValueKind::Composite;
            const TYPE_DESC: &'static TypeDesc =
                &TypeDesc::structure($name, 1, &[], Some(boxed_default::<$ty>))
                    .with_aliases($aliases);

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
            const TYPE_DESC: &'static TypeDesc =
                &TypeDesc::tuple($name, 1, $fields, Some(boxed_default::<$ty>));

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

float_struct!(Position, "test.position", POSITION_FIELDS, [x, y, z]);
float_struct!(Velocity, "test.velocity", VELOCITY_FIELDS, [x, y, z]);
float_struct!(Mood, "test.mood", MOOD_FIELDS, [level]);
float_struct!(Wind, "extra.wind", WIND_FIELDS, [speed]);
unit_struct!(Frozen, "test.frozen");
unit_struct!(Visible, "test.visible");
unit_struct!(Holds, "test.holds");
unit_struct!(Leash, "test.leash");
unit_struct!(Follows, "test.follows");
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
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple("test.aim", 1, AIM_FIELDS, None);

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
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of::<Holds>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
        });
}

impl Component for Leash {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of::<Leash>().with_relation(RelationDecl {
            targets: RelationTargets::One,
            on_target_destroyed: OnTargetDestroyed::KeepDangling,
            ordered: false,
        });
}

impl Component for Follows {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of::<Follows>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::DestroySource,
            ordered: false,
        });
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

float_struct!(Signal, "net.signal", SIGNAL_FIELDS, [strength]);
float_struct!(Stance, "net.stance", STANCE_FIELDS, [lean]);
float_struct!(Lamp, "lamp.lamp", LAMP_FIELDS, [glow]);

impl Component for Signal {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Signal>().replicated();
}

impl Component for Stance {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Stance>().predicted();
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

unit_struct!(Lantern, "alias.lantern", &["alias.lamp"]);
unit_struct!(Torch, "alias.torch", &["alias.lamp"]);
unit_struct!(Candle, "alias.candle", &["alias.lantern"]);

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

/// The facts of a machine: a first-level cache of `l1d_bytes`, pages of 4 KiB, 16 GiB
/// allowed (pages of 4 KiB), memory that returns to the system, a budget of 8 GiB.
pub fn facts(l1d_bytes: Option<u32>) -> EcsFacts {
    EcsFacts {
        l1d_bytes,
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
    }
}

/// The default rules on a machine of a cache of 128 KiB.
pub fn rules() -> EcsRules {
    EcsRules::with_rules(facts(Some(128 * 1024)))
}

/// Rules whose chunks aim at `target_bytes` and hold from `min_rows`.
pub fn rules_with_chunk(target_bytes: u32, min_rows: u32) -> EcsRules {
    let mut rules = rules();
    rules.chunk_target_bytes = Some(target_bytes);
    rules.chunk_min_rows = min_rows;
    rules
}

/// The frozen types of the module `test`.
pub fn test_types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&TEST_TYPES);
    registry.freeze()
}

/// The frozen types of the modules `extra`, then `test`: other keys for the same types.
pub fn types_with_extra_first() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&EXTRA_TYPES);
    registry.declare(&TEST_TYPES);
    registry.freeze()
}

/// A world of the module `test`, with the default rules.
pub fn test_world() -> Result<World, EcsError> {
    World::new(&test_types()?, &rules())
}

/// A bundle of one value, moved.
pub struct One<A>(pub Option<A>);

impl<A: Component> ComponentBundle for One<A> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        visitor.component(A::DECL, BundleValue::Moved(&mut self.0));
    }
}

/// A bundle of two values, moved.
pub struct Two<A, B>(pub Option<A>, pub Option<B>);

impl<A: Component, B: Component> ComponentBundle for Two<A, B> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        visitor.component(A::DECL, BundleValue::Moved(&mut self.0));
        visitor.component(B::DECL, BundleValue::Moved(&mut self.1));
    }
}

/// A bundle of no value.
pub struct Nothing;

impl ComponentBundle for Nothing {
    fn visit(&mut self, _visitor: &mut dyn BundleVisitor) {}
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
    let key = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    value_as::<Position>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}
