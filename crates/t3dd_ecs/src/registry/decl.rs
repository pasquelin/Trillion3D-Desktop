//! The declaration of a type of component: static, made at compile time by the derivation
//! (or written by hand, as the socle types are), never registered at start.

use core::any::{Any, TypeId};

use t3dd_alloc::MemoryAccount;
use t3dd_reflect::{Reflect, Reflected, TypeDesc, value_as};
use t3dd_settings::SettingChoice;

use crate::deferred::values::{ValueQueue, value_queue_cloned_for, value_queue_for};
use crate::entity::keyed::{KeyedColumn, keyed_column_for};
use crate::entity::pairs::{PairColumn, pair_column_for};
use crate::query::SameBits;
use crate::registry::detached::{DetachedColumn, detached_cloned_for, detached_moved_for};
use crate::registry::error::EcsError;
use crate::settings::DEFAULT_TRACKING;
use crate::storage::{ColumnBox, Switches, column_for};

/// What reads the group value of a row from the value of its group key, behind `Any`.
pub(crate) type GroupOf = fn(&dyn Any) -> Option<u128>;

/// Where the rows of a type live.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Storage {
    /// A column of the archetype, in chunks (the default).
    Dense,
    /// A store keyed by entity, outside the archetype: what is added and removed often, or
    /// lives on few entities. Adding or removing moves no entity.
    Keyed,
}

/// What the world marks when a row of a type changes; the choice of the build setting
/// `ecs.change.default_tracking`, the marks of a type that does not say its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, SettingChoice, Reflect)]
#[reflect(name = "ecs.tracking")]
pub enum Tracking {
    /// A mark per row, as well as per chunk.
    Rows,
    /// A mark per chunk only: the default of `ecs.change.default_tracking`.
    Chunks,
}

/// What a type of component is to its module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Role {
    /// The data of the author, written in the scene; kept when its module stops.
    Authored,
    /// The working state of its module, rebuilt at start; removed when its module stops.
    Runtime,
    /// Computed from other components.
    Derived,
}

/// How many targets a source holds through a type of link.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RelationTargets {
    /// One: a second link from the same source replaces the first.
    One,
    /// Any number.
    Many,
}

/// What becomes of a link when its target is destroyed: the default of the keyed setting
/// `ecs.relation.on_target_destroyed.*` its type declares, and the choices of that setting.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "ecs.on_target_destroyed", version = 1, default)]
#[setting_choice(table, read, byte, crate)]
pub enum OnTargetDestroyed {
    /// The link is removed.
    #[default]
    Remove,
    /// The source is destroyed too, at the same point.
    DestroySource,
    /// The link stays, its target `EntityHandle::DANGLING`.
    KeepDangling,
}

/// The declaration of a type of link between entities: a component stored as pairs, outside
/// the archetypes, so that it fragments none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RelationDecl {
    /// One target or many.
    pub targets: RelationTargets,
    /// The rule when the target is destroyed.
    pub on_target_destroyed: OnTargetDestroyed,
    /// Whether the sources of a target are kept in the order of the key of their payload,
    /// then in the order they were linked. Only `with_ordered_relation` gives that key: a
    /// link said ordered through `with_relation` is refused when the types are frozen.
    pub ordered: bool,
    /// The key of the type in the setting `ecs.relation.on_target_destroyed.*`, when the type
    /// gives one (`#[component(relation(setting_key = "…"))]`); its stable name, each `.` made
    /// `_`, otherwise.
    pub setting_key: Option<&'static str>,
}

impl RelationDecl {
    /// A link whose sources keep the order they were linked in: what `with_relation` takes
    /// (`with_ordered_relation` gives the other).
    pub const fn unordered(
        targets: RelationTargets,
        on_target_destroyed: OnTargetDestroyed,
    ) -> Self {
        Self {
            targets,
            on_target_destroyed,
            ordered: false,
            setting_key: None,
        }
    }
}

/// The value of a key that groups the rows of an archetype (`group_key`): an unsigned
/// integer of 32 bits at most, or the key of a cell. The order of the groups is that of this
/// value.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is declared `group_key` and does not say its value",
    note = "implement `GroupKey` on it: the value of the key, an unsigned integer of 32 bits at most or the key of a cell, widened"
)]
pub trait GroupKey: Copy + 'static {
    /// The value, widened.
    fn group_value(&self) -> u128;
}

impl GroupKey for u8 {
    fn group_value(&self) -> u128 {
        u128::from(*self)
    }
}

impl GroupKey for u16 {
    fn group_value(&self) -> u128 {
        u128::from(*self)
    }
}

impl GroupKey for u32 {
    fn group_value(&self) -> u128 {
        u128::from(*self)
    }
}

/// The payload of an ordered link: the key that orders the sources of a target.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is declared an `ordered` link and does not say its key of order",
    note = "implement `RelationOrder` on it: the key that orders the sources of a target"
)]
pub trait RelationOrder: 'static {
    /// The key of order.
    fn order_key(&self) -> u32;
}

/// A value handed to the world for a component: moved, as an `Option<T>` the store takes, or
/// read through the reflection and converted (bounds checked).
pub enum BundleValue<'a> {
    /// An `Option<T>` holding the value, behind `Any`; the store takes it out.
    Moved(&'a mut dyn Any),
    /// A value read through the reflection: the type's own, or the carrier of its kind.
    Reflected(&'a dyn Reflect),
}

/// The functions made for one type when its declaration is written: what the registry and
/// the storage call for it, without being generic.
#[derive(Clone, Copy)]
pub(crate) struct ComponentOps {
    /// The identity of the type in this binary.
    pub(crate) type_id: fn() -> TypeId,
    /// The bytes of one value.
    pub(crate) size: usize,
    /// A store of dense columns of the type, with the switches asked, marked row by row when
    /// asked.
    pub(crate) column: fn(Switches, bool, MemoryAccount) -> ColumnBox,
    /// A store keyed by entity.
    pub(crate) keyed: fn(u32, MemoryAccount) -> Box<dyn KeyedColumn>,
    /// A store of pairs, for a type of link.
    pub(crate) pairs: fn(u32, MemoryAccount) -> Box<dyn PairColumn>,
    /// The queue of the values of the type a deferred writer records (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md
    /// §3.8), made in its lane at its first use.
    pub(crate) queue: fn() -> Box<dyn ValueQueue>,
    /// A column outside any archetype.
    pub(crate) detached: fn() -> Box<dyn DetachedColumn>,
    /// The value of the group key, from a value of the type behind `Any`.
    pub(crate) group_of: Option<GroupOf>,
    /// The type of the group key, to check it is the type itself.
    pub(crate) group_type: Option<fn() -> TypeId>,
    /// The key of order of a payload, for an ordered link.
    pub(crate) order_of: Option<fn(&dyn Any) -> Option<u32>>,
    /// The type the key of order is read in, to check it is the type itself.
    pub(crate) order_type: Option<fn() -> TypeId>,
    /// Whether a value given has the bits of the value held, for a type `replace_recorded`:
    /// `None` when either is not a value of the type.
    pub(crate) same_value: Option<SameValue>,
    /// The value an entity receives of the companion of the type, made where it is given.
    pub(crate) companion_value: Option<CompanionValue>,
    /// The photo of the rows of a type `predicted` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75
    /// point 3): a shadow and segments made for the type, which copy its rows without the
    /// reflection; set by `predicted::<T>()`, none for any other type.
    #[cfg(feature = "rollback")]
    pub(crate) photo: Option<fn() -> Box<dyn crate::rollback::photo::PhotoColumn>>,
    /// The identity of the type `predicted::<T>()` made the photo for: the freeze refuses a
    /// declaration whose photo is of another type than its own.
    #[cfg(feature = "rollback")]
    pub(crate) photo_type: Option<fn() -> TypeId>,
    /// The graveyard of the rows of the type an entity followed by the rollback leaves the
    /// world with (`020-decoupage-en-lots.md` precision 75 point 4): made for every type, moved without the reflection.
    #[cfg(feature = "rollback")]
    pub(crate) grave: fn() -> Box<dyn crate::rollback::grave::GraveRows>,
}

/// Gives the starting value of the companion of a type (`Default`), moved, to a function that
/// takes it into a store; what that function returns.
pub(crate) type CompanionValue =
    fn(&mut dyn FnMut(BundleValue<'_>) -> Result<u32, EcsError>) -> Result<u32, EcsError>;

/// Whether the value given (moved or read through the reflection) has the bits of the value
/// held, compared field by field (`SameBits`); `None` when either is not of the type.
pub(crate) type SameValue = fn(&dyn Reflect, &BundleValue<'_>) -> Option<bool>;

/// The declaration of a type of component (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.4): its reflection, where
/// its rows live, what is marked when they change, its switch, its role, and what the network
/// and the rollback make of it. Built by the derivation, or by hand with `of` and the methods
/// that follow; the registry checks it at the freeze.
#[derive(Clone, Copy)]
pub struct ComponentDecl {
    /// The reflection of the type: stable name `module.type`, version, aliases, fields.
    pub desc: &'static TypeDesc,
    /// Dense (a column of the archetype) or keyed (outside the archetype).
    pub storage: Storage,
    /// The marks declared; the registry sets `Rows` where the role or a built option imposes
    /// it.
    pub tracking: Tracking,
    /// Whether rows carry a switch: one bit per row, flipped without moving anything.
    pub toggle: bool,
    /// Whether the switch of a row is off when the row is born, rather than on
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 7): read once, when the column is made, never at
    /// a birth. Only with `toggle`.
    pub switched_off_at_birth: bool,
    /// The role of the type to its module.
    pub role: Role,
    /// Whether the type is sent over the network.
    pub replicated: bool,
    /// Whether a client keeps a copy it advances alone, then corrects.
    pub predicted: bool,
    /// Whether the type is local to each machine (the class B of the animation: the feet, the
    /// face, the cloth): of role `runtime`, never predicted, replicated nor authored, out of
    /// the photo, written by systems `cosmetic` only and read by no system `predicted`.
    pub cosmetic: bool,
    /// Whether the type groups the rows of the archetypes that carry it, by its value.
    pub group_key: bool,
    /// The declaration of a type of link, stored as pairs; `None` for any other type.
    pub relation: Option<RelationDecl>,
    /// Whether the value of the type changes only through an application (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 27 point 11): a replacement of its value that changes its bits writes the
    /// record `Replace`, so that an observer of the structure sees it; never written in place.
    pub replace_recorded: bool,
    /// The companion of the type (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 15): an entity that
    /// receives the type without it receives it too, its starting value, in the same move of
    /// archetype. Dense, never a link, never a group key, without a companion of its own.
    pub companion: Option<&'static ComponentDecl>,
    /// Whether the fingerprints of the world read the type (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75
    /// point 21 (b)): true but for a type `derived` that is rebuilt from others and that no
    /// machine compares (`out_of_fingerprints`), such as the links of the hierarchy, whose order
    /// of siblings is not a simulated state.
    pub fingerprinted: bool,
    ops: ComponentOps,
}

impl ComponentDecl {
    /// The declaration of `T`: dense, marked as the build says (`DEFAULT_TRACKING`: per chunk
    /// by default), without switch, of role `runtime`,
    /// neither replicated nor predicted. Its detached column moves values but does not copy
    /// them (`EcsError::NotCopyable`): a type of role `authored` is declared by
    /// `of_cloneable`.
    pub const fn of<T: Reflected>() -> Self {
        Self::with_ops(
            T::TYPE_DESC,
            ops_of::<T>(detached_moved_for::<T>, value_queue_for::<T>),
        )
    }

    /// The declaration of `T`, whose detached column copies rows (`Clone`): what the
    /// derivation writes for a type of role `authored`. Its values recorded by a deferred
    /// writer copy too (a creation of many entities from one model).
    pub const fn of_cloneable<T: Reflected + Clone>() -> Self {
        Self::with_ops(
            T::TYPE_DESC,
            ops_of::<T>(detached_cloned_for::<T>, value_queue_cloned_for::<T>),
        )
    }

    /// The parts every declaration starts from.
    const fn with_ops(desc: &'static TypeDesc, ops: ComponentOps) -> Self {
        Self {
            desc,
            storage: Storage::Dense,
            tracking: DEFAULT_TRACKING,
            toggle: false,
            switched_off_at_birth: false,
            role: Role::Runtime,
            replicated: false,
            predicted: false,
            cosmetic: false,
            group_key: false,
            relation: None,
            replace_recorded: false,
            companion: None,
            fingerprinted: true,
            ops,
        }
    }

    /// With this storage.
    pub const fn with_storage(self, storage: Storage) -> Self {
        Self { storage, ..self }
    }

    /// With these marks.
    pub const fn with_tracking(self, tracking: Tracking) -> Self {
        Self { tracking, ..self }
    }

    /// With this role.
    pub const fn with_role(self, role: Role) -> Self {
        Self { role, ..self }
    }

    /// The same declaration of the same type of Rust under the description `desc`: a type
    /// renamed in a reload of the code of the game, for the tests of `world.types.reload`.
    #[cfg(test)]
    pub(crate) const fn described_as(self, desc: &'static TypeDesc) -> Self {
        Self { desc, ..self }
    }

    /// With a switch per row.
    pub const fn toggled(self) -> Self {
        Self {
            toggle: true,
            ..self
        }
    }

    /// The switch of a row off when the row is born (a switch that says a rare event: the
    /// rows switched on are the few that met it). Only after `toggled`: refused when the
    /// declaration is made, a constant.
    pub const fn switched_off_at_birth(self) -> Self {
        assert!(
            self.toggle,
            "a switch off at birth is a switch: declare the type `toggle` first"
        );
        Self {
            switched_off_at_birth: true,
            ..self
        }
    }

    /// Sent over the network.
    pub const fn replicated(self) -> Self {
        Self {
            replicated: true,
            ..self
        }
    }

    /// Predicted by a client: `T`, the type itself, is `Copy`, since the photo of a step
    /// copies its rows (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 3). Called once per type, in the
    /// constant of its declaration: it only takes the address of the functions of the photo
    /// made for `T`, so that no generic crosses the boundary between crates afterwards.
    pub const fn predicted<T: Reflected + Copy>(self) -> Self {
        #[cfg(feature = "rollback")]
        let ops = ComponentOps {
            photo: Some(crate::rollback::photo::photo_for::<T>),
            photo_type: Some(TypeId::of::<T>),
            ..self.ops
        };
        #[cfg(not(feature = "rollback"))]
        let ops = self.ops;
        Self {
            predicted: true,
            ops,
            ..self
        }
    }

    /// Out of the fingerprints of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 21 (b)): a
    /// type `derived`, neither `predicted` nor `replicated`, that is rebuilt from others and
    /// whose bits hold what is not a simulated state (the order of siblings, a node number).
    /// The freeze refuses it on any other type (`ShapeRule::FingerprintOnlyRebuilt`).
    pub const fn out_of_fingerprints(self) -> Self {
        Self {
            fingerprinted: false,
            ..self
        }
    }

    /// Local to each machine (`cosmetic`).
    pub const fn cosmetic(self) -> Self {
        Self {
            cosmetic: true,
            ..self
        }
    }

    /// A key that groups the rows of each archetype that carries it; `T` is the type itself.
    pub const fn with_group_key<T: GroupKey>(self) -> Self {
        let mut ops = self.ops;
        ops.group_of = Some(group_value_of::<T>);
        ops.group_type = Some(TypeId::of::<T>);
        Self {
            group_key: true,
            ops,
            ..self
        }
    }

    /// A value that changes only through an application, each replacement that changes its
    /// bits recorded (`StructureKind::Replace`); `T` is the type itself, compared by its
    /// `SameBits`. Another `T` compares nothing, and every replacement is then recorded.
    ///
    /// A write in place of such a type is refused when the code compiles (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 27 point 22 (c)), by a query, `get_mut` or `TrackedMut`:
    ///
    /// ```compile_fail,E0080
    /// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
    /// #[reflect(name = "demo.leash")]
    /// #[component(replace_recorded)]
    /// struct Leash(u32);
    ///
    /// fn tighten(types: &t3dd_ecs::FrozenTypes) {
    ///     let _ = t3dd_ecs::query::QueryState::<&mut Leash>::new(types);
    /// }
    /// let _ = tighten as fn(&t3dd_ecs::FrozenTypes);
    /// ```
    ///
    /// and by the raw slice of a chunk:
    ///
    /// ```compile_fail,E0080
    /// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
    /// #[reflect(name = "demo.leash")]
    /// #[component(replace_recorded)]
    /// struct Leash(u32);
    ///
    /// fn tighten(store: &t3dd_ecs::StoreRead<'_>, archetype: t3dd_ecs::ArchetypeId) {
    ///     let _ = store.block_mut::<Leash>(
    ///         archetype,
    ///         t3dd_ecs::BlockIndex(0),
    ///         t3dd_ecs::change::WorldVersion(0),
    ///     );
    /// }
    /// let _ = tighten as fn(&t3dd_ecs::StoreRead<'_>, t3dd_ecs::ArchetypeId);
    /// ```
    ///
    /// A reference written by key into a field of it by the deferred writer
    /// (`DeferredWriter::set_ref`) is applied, and records `Replace`.
    pub const fn replace_recorded<T: Reflected + SameBits>(self) -> Self {
        let mut ops = self.ops;
        ops.same_value = Some(same_value_of::<T>);
        Self {
            replace_recorded: true,
            ops,
            ..self
        }
    }

    /// The companion `U`: an entity that receives this type without `U` receives `U` too, its
    /// starting value (`Default`), in the same move (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15). Both live in the
    /// archetype; `U` is no group key and has no companion of its own: refused when the
    /// declaration is made, a constant. A type is never its own companion: its declaration
    /// would read itself, refused when the code compiles:
    ///
    /// ```compile_fail,E0391
    /// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
    /// #[reflect(name = "demo.lone")]
    /// #[component(companion = Lone)]
    /// struct Lone(u32);
    ///
    /// let _ = <Lone as t3dd_ecs::Component>::DECL;
    /// ```
    pub const fn with_companion<U: Component + Default>(self) -> Self {
        assert!(self.in_archetype(), "{}", COMPANION_IN_ARCHETYPE);
        assert!(
            U::DECL.in_archetype(),
            "a companion lives in the archetype: dense, not a link"
        );
        assert!(
            !U::DECL.group_key,
            "a companion is never a group key: the group of a row comes from a value given"
        );
        assert!(
            U::DECL.companion.is_none(),
            "a companion has no companion of its own"
        );
        let mut ops = self.ops;
        ops.companion_value = Some(companion_value_of::<U>);
        Self {
            companion: Some(U::DECL),
            ops,
            ..self
        }
    }

    /// A type of link between entities, stored as pairs.
    pub const fn with_relation(self, relation: RelationDecl) -> Self {
        Self {
            relation: Some(relation),
            ..self
        }
    }

    /// A type of link whose sources keep the order of `T::order_key`; `T` is the type itself.
    pub const fn with_ordered_relation<T: RelationOrder>(
        self,
        targets: RelationTargets,
        on_target_destroyed: OnTargetDestroyed,
    ) -> Self {
        let mut ops = self.ops;
        ops.order_of = Some(order_key_of::<T>);
        ops.order_type = Some(TypeId::of::<T>);
        Self {
            relation: Some(RelationDecl {
                targets,
                on_target_destroyed,
                ordered: true,
                setting_key: None,
            }),
            ops,
            ..self
        }
    }

    /// The key a type of link gives itself in the setting `ecs.relation.on_target_destroyed.*`
    /// (`#[component(relation(setting_key = "…"))]`); nothing for a type that is no link.
    pub const fn with_relation_setting_key(self, key: &'static str) -> Self {
        match self.relation {
            Some(relation) => Self {
                relation: Some(RelationDecl {
                    setting_key: Some(key),
                    ..relation
                }),
                ..self
            },
            None => self,
        }
    }

    /// A column of the type outside any archetype: what a scene document and a creation
    /// batch hold their values in.
    pub fn detached(&self) -> Box<dyn DetachedColumn> {
        (self.ops.detached)()
    }

    /// The bytes of one value of the type.
    pub const fn value_bytes(&self) -> usize {
        self.ops.size
    }

    /// The stable name of the type.
    pub const fn stable_name(&self) -> &'static str {
        self.desc.stable_name
    }

    /// The functions made for the type.
    pub(crate) const fn ops(&self) -> &ComponentOps {
        &self.ops
    }

    /// Whether the rows of the type are in a column of the archetype: dense, not a link,
    /// and either of a size or with a switch. A dense marker without a switch is only in the
    /// archetype.
    pub(crate) const fn has_column(&self) -> bool {
        matches!(self.storage, Storage::Dense)
            && self.relation.is_none()
            && (self.ops.size > 0 || self.toggle)
    }

    /// The switches of the rows of the type, as its store of columns is made with them.
    pub(crate) const fn switches(&self) -> Switches {
        match (self.toggle, self.switched_off_at_birth) {
            (false, _) => Switches::Without,
            (true, false) => Switches::BornOn,
            (true, true) => Switches::BornOff,
        }
    }

    /// Whether the type is in the archetype: dense and not a link.
    pub(crate) const fn in_archetype(&self) -> bool {
        matches!(self.storage, Storage::Dense) && self.relation.is_none()
    }
}

/// What refuses a companion on a type kept out of the archetypes: where the declaration is
/// made, and at the creation of a world for one written by hand.
pub(crate) const COMPANION_IN_ARCHETYPE: &str =
    "a type with a companion lives in the archetype: dense, not a link";

/// Refuses, in a constant, a write in place of the type `decl` declares when it is
/// `replace_recorded` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (c)): what a query, `get_mut`,
/// `TrackedMut` and the raw slice of a chunk assert when the code compiles, at no cost when
/// it runs.
pub(crate) const fn refuse_write_in_place(decl: &ComponentDecl) {
    assert!(
        !decl.replace_recorded,
        "the type is `replace_recorded`: it changes only through an application, never written in place; give its new value by the deferred writer (`insert`), by `World::insert_now`, or, for a parent, by `set_parent`"
    );
}

impl core::fmt::Debug for ComponentDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ComponentDecl")
            .field("type", &self.desc.stable_name)
            .field("storage", &self.storage)
            .field("tracking", &self.tracking)
            .field("toggle", &self.toggle)
            .field("switched_off_at_birth", &self.switched_off_at_birth)
            .field("role", &self.role)
            .field("replicated", &self.replicated)
            .field("predicted", &self.predicted)
            .field("cosmetic", &self.cosmetic)
            .field("group_key", &self.group_key)
            .field("relation", &self.relation)
            .field("replace_recorded", &self.replace_recorded)
            .field(
                "companion",
                &self.companion.map(|companion| companion.desc.stable_name),
            )
            .field("fingerprinted", &self.fingerprinted)
            .finish()
    }
}

/// The functions of `T`, with the detached column and the queue of values given.
const fn ops_of<T: Reflected>(
    detached: fn() -> Box<dyn DetachedColumn>,
    queue: fn() -> Box<dyn ValueQueue>,
) -> ComponentOps {
    ComponentOps {
        type_id: TypeId::of::<T>,
        size: size_of::<T>(),
        column: column_for::<T>,
        keyed: keyed_column_for::<T>,
        pairs: pair_column_for::<T>,
        queue,
        detached,
        group_of: None,
        group_type: None,
        order_of: None,
        order_type: None,
        same_value: None,
        companion_value: None,
        #[cfg(feature = "rollback")]
        photo: None,
        #[cfg(feature = "rollback")]
        photo_type: None,
        #[cfg(feature = "rollback")]
        grave: crate::rollback::grave::grave_for::<T>,
    }
}

/// The group value of a `T` behind `Any`.
fn group_value_of<T: GroupKey>(value: &dyn Any) -> Option<u128> {
    value.downcast_ref::<T>().map(GroupKey::group_value)
}

/// Gives the starting value of `U`, moved, to `take`.
fn companion_value_of<U: Default + 'static>(
    take: &mut dyn FnMut(BundleValue<'_>) -> Result<u32, EcsError>,
) -> Result<u32, EcsError> {
    let mut value = Some(U::default());
    take(BundleValue::Moved(&mut value))
}

/// Whether `given` has the bits of `held`, both values of `T`; `None` when one is not.
fn same_value_of<T: Reflected + SameBits>(
    held: &dyn Reflect,
    given: &BundleValue<'_>,
) -> Option<bool> {
    let held = value_as::<T>(held)?;
    match given {
        BundleValue::Moved(value) => (**value)
            .downcast_ref::<Option<T>>()?
            .as_ref()
            .map(|value| value.same_bits(held)),
        BundleValue::Reflected(value) => match value_as::<T>(*value) {
            Some(value) => Some(value.same_bits(held)),
            // The carrier of its kind: converted as the store will convert it.
            None => T::from_reflected(*value).map(|value| value.same_bits(held)),
        },
    }
}

/// The key of order of a `T` behind `Any`.
fn order_key_of<T: RelationOrder>(value: &dyn Any) -> Option<u32> {
    value.downcast_ref::<T>().map(RelationOrder::order_key)
}

/// A type of component: a reflected type with its declaration.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a component",
    note = "derive `Component` on it, or write its `ComponentDecl`"
)]
pub trait Component: Reflected {
    /// The declaration of the type.
    const DECL: &'static ComponentDecl;
}

/// The types of components a module declares at its step `declare`: the module, by its name,
/// and the declarations. The stable name of each type starts with the module's name.
#[derive(Clone, Copy, Debug)]
pub struct ComponentSet {
    /// The name of the module that declares the types.
    pub module: &'static str,
    /// The declarations.
    pub components: &'static [&'static ComponentDecl],
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The build setting `ecs.change.default_tracking`: a type that says nothing takes the
    /// marks of the build, `Rows` with the option `row-tracking-default`, `Chunks` without it;
    /// a type that says its marks keeps them.
    #[test]
    fn a_type_that_says_nothing_takes_the_marks_of_the_build() {
        let built = if cfg!(feature = "row-tracking-default") {
            Tracking::Rows
        } else {
            Tracking::Chunks
        };
        assert_eq!(DEFAULT_TRACKING, built);
        assert_eq!(ComponentDecl::of::<f32>().tracking, built);
        assert_eq!(ComponentDecl::of_cloneable::<f32>().tracking, built);
        for said in [Tracking::Rows, Tracking::Chunks] {
            assert_eq!(
                ComponentDecl::of::<f32>().with_tracking(said).tracking,
                said
            );
        }
    }

    /// A companion of trial, in the archetype.
    #[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "pair.glow")]
    struct Glow(u32);

    impl Component for Glow {
        const DECL: &'static ComponentDecl = &ComponentDecl::of::<Glow>();
    }

    /// A type kept by entity, outside the archetype.
    #[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "pair.note")]
    struct Note(u32);

    impl Component for Note {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of::<Note>().with_storage(Storage::Keyed);
    }

    /// A key that groups rows.
    #[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "pair.lane")]
    struct Lane(u16);

    impl GroupKey for Lane {
        fn group_value(&self) -> u128 {
            u128::from(self.0)
        }
    }

    impl Component for Lane {
        const DECL: &'static ComponentDecl = &ComponentDecl::of::<Lane>().with_group_key::<Lane>();
    }

    /// A type that has a companion of its own.
    #[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "pair.spark")]
    struct Spark(u32);

    impl Component for Spark {
        const DECL: &'static ComponentDecl = &ComponentDecl::of::<Spark>().with_companion::<Glow>();
    }

    /// A companion in the archetype is taken, its starting value given through it; what the
    /// rules of a companion refuse panics where the declaration is made (a constant: there, the
    /// build fails), each with what it breaks (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 15).
    #[test]
    fn the_rules_of_a_companion_hold_where_it_is_declared() {
        let decl = ComponentDecl::of::<f32>().with_companion::<Glow>();
        assert_eq!(
            decl.companion.map(|companion| companion.desc.stable_name),
            Some("pair.glow")
        );
        let mut given = None;
        let made = decl.ops().companion_value.map(|value| {
            value(&mut |value| {
                if let BundleValue::Moved(value) = value {
                    given = value.downcast_mut::<Option<Glow>>().and_then(Option::take);
                }
                Ok(1)
            })
        });
        assert_eq!(made, Some(Ok(1)));
        assert_eq!(given.map(|glow| glow.0), Some(0));
        // What a refusal says: a text of its own, or one written by a format.
        let refused = |make: fn() -> ComponentDecl| {
            std::panic::catch_unwind(make)
                .err()
                .map(|panic| t3dd_base::panic_text(panic.as_ref()).to_owned())
        };
        assert_eq!(
            refused(|| ComponentDecl::of::<f32>().with_companion::<Note>()).as_deref(),
            Some("a companion lives in the archetype: dense, not a link")
        );
        assert_eq!(
            refused(|| ComponentDecl::of::<f32>().with_companion::<Lane>()).as_deref(),
            Some("a companion is never a group key: the group of a row comes from a value given")
        );
        assert_eq!(
            refused(|| ComponentDecl::of::<f32>().with_companion::<Spark>()).as_deref(),
            Some("a companion has no companion of its own")
        );
        assert_eq!(
            refused(|| ComponentDecl::of::<f32>()
                .with_storage(Storage::Keyed)
                .with_companion::<Glow>())
            .as_deref(),
            Some(COMPANION_IN_ARCHETYPE)
        );
    }
}
