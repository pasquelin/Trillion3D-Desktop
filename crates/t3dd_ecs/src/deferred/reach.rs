//! What a system says its changes of structure reach, and the check of its records against it
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 points 36, 39 (a) and 42 (e);
//! docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82 point 11). Lot L10b.
//!
//! The preparation of a graph gives each writer the declaration of its system (`touches`,
//! `destroys_with`, its classes), and an exclusive system holds its own while it runs. The node
//! of plan reads it at each application, in a world whose authority is elsewhere (`Remote`) and
//! in the scope `all` of the going back; anywhere else it reads one boolean per application. A
//! record outside the declaration is refused, counted (`authority_refused`) and said.
//!
//! What a destroyed entity carries is judged once per archetype and per writer: the verdict is
//! kept, and read again for the next entity. An archetype never changes its types, and its
//! number is never given to another.

use atomic_refcell::AtomicRefCell;

use crate::Component;
use crate::deferred::hooks::AuthorityCheck;
use crate::entity::world::{World, WorldTally};
use crate::identity::{Authority, Predicted, ReplicationGroup, StableIdentity};
use crate::registry::archetype::Archetype;
use crate::registry::decl::ComponentDecl;
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey, KeyMap};
use crate::spatial::{GlobalPlacement, HierarchyDepth, HierarchyLinks, ParentLink, Placement};
use crate::stage::{AccessList, SystemClasses};

/// Fixed (structure): the types the engine sets itself on an entity, of any system: a
/// declaration of `destroys_with` need not name them. The companions join them.
const SET_BY_THE_ENGINE: [&ComponentDecl; 4] = [
    StableIdentity::DECL,
    GlobalPlacement::DECL,
    HierarchyLinks::DECL,
    HierarchyDepth::DECL,
];

/// Fixed (structure): the types the network sets on an entity of the simulation: a system
/// `cosmetic` or `derived` never destroys an entity that carries one (`006-systemes-ressources-et-couts.md` precision 24 point
/// 39 (a)); any other need not name them.
const SET_BY_THE_NETWORK: [&ComponentDecl; 3] =
    [Authority::DECL, ReplicationGroup::DECL, Predicted::DECL];

/// Fixed (structure): the types that say where an entity is, `predicted` for every entity: a system
/// `cosmetic` or `derived` cannot name them, and an entity of its own carries them all the same (an
/// effect attached to a character). They leave with an entity that carries a type it names; alone,
/// they are those of a node of the scene, which it never destroys.
const SAYS_THE_PLACE: [&ComponentDecl; 2] = [Placement::DECL, ParentLink::DECL];

/// Whether `key` is that of one of `decls`.
fn is_among(types: &FrozenTypes, key: ComponentKey, decls: &[&ComponentDecl]) -> bool {
    decls
        .iter()
        .any(|decl| types.key_of_decl(decl) == Some(key))
}

/// What is known of the destruction of the entities of one archetype.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Verdict {
    /// Not judged yet.
    #[default]
    Unknown,
    /// Every type it carries may leave with an entity.
    Allowed,
    /// It carries a type outside `destroys_with`.
    Refused,
}

/// What a system says its changes of structure reach, in the build of a world.
pub(crate) struct Reach {
    /// The stable name of the system.
    system: &'static str,
    /// The types it creates, adds or removes; `None`: every type.
    touches: Option<Vec<ComponentKey>>,
    /// The types an entity it destroys carries; `None`: any entity; empty: it destroys none.
    destroys_with: Option<Vec<ComponentKey>>,
    classes: SystemClasses,
    /// The verdict of each archetype met, by number.
    judged: AtomicRefCell<Vec<Verdict>>,
}

impl Reach {
    /// What the system `system` of the classes `classes` says in its accesses.
    pub(crate) fn of(system: &'static str, classes: SystemClasses, accesses: &AccessList) -> Self {
        Self {
            system,
            touches: accesses.touches().map(<[_]>::to_vec),
            destroys_with: accesses.destroys_with().map(<[_]>::to_vec),
            classes,
            judged: AtomicRefCell::new(Vec::new()),
        }
    }

    /// The same at the new keys of the types of the world: a type forgotten leaves the lists,
    /// and every archetype is judged again.
    pub(crate) fn rekeyed(&self, map: &KeyMap) -> Self {
        let moved = |keys: &Option<Vec<ComponentKey>>| {
            keys.as_ref().map(|keys| {
                keys.iter()
                    .filter_map(|&key| map.component(key))
                    .collect::<Vec<_>>()
            })
        };
        Self {
            system: self.system,
            touches: moved(&self.touches),
            destroys_with: moved(&self.destroys_with),
            classes: self.classes,
            judged: AtomicRefCell::new(Vec::new()),
        }
    }

    /// The stable name of the system.
    pub(crate) fn system(&self) -> &'static str {
        self.system
    }

    /// Whether the system is `predicted`: the scope `all` follows every entity it makes.
    #[cfg(feature = "rollback")]
    pub(crate) fn predicted(&self) -> bool {
        self.classes.predicted
    }

    /// Whether the system says what it touches: it then emits its events by `EventOutbox` only.
    pub(crate) fn says_touches(&self) -> bool {
        self.touches.is_some()
    }

    /// Whether the system says what the entities it destroys carry.
    pub(crate) fn limits_destructions(&self) -> bool {
        self.destroys_with.is_some()
    }

    /// Whether the system may create, add or remove the type `key`.
    pub(crate) fn touches(&self, key: ComponentKey) -> bool {
        self.touches.as_ref().is_none_or(|keys| keys.contains(&key))
    }

    /// Whether the system may destroy the entities of `archetype`, of number `id`, by the types
    /// of the archetype: judged once, then read.
    pub(crate) fn destroys(
        &self,
        types: &FrozenTypes,
        id: ArchetypeId,
        archetype: &Archetype,
    ) -> Result<bool, EcsError> {
        let Some(allowed) = &self.destroys_with else {
            return Ok(true);
        };
        if allowed.is_empty() {
            return Ok(false);
        }
        let mut judged = self.judged.try_borrow_mut().map_err(|_| EcsError::Busy)?;
        let at = id.index();
        if judged.len() <= at {
            judged.resize(at.saturating_add(1), Verdict::Unknown);
        }
        let verdict = judged.get_mut(at).ok_or(EcsError::Full)?;
        if *verdict == Verdict::Unknown {
            let within = self.outside(types, archetype.by_name()).is_none();
            *verdict = if within {
                Verdict::Allowed
            } else {
                Verdict::Refused
            };
        }
        Ok(*verdict == Verdict::Allowed)
    }

    /// The first type of `keys`, the dense types of an entity, that an entity the system destroys
    /// may not carry.
    pub(crate) fn outside(
        &self,
        types: &FrozenTypes,
        keys: &[ComponentKey],
    ) -> Option<ComponentKey> {
        // Of its class: it carries a type the system names, all of them of its class.
        let its_own = self.only_shows()
            && self
                .destroys_with
                .as_ref()
                .is_some_and(|allowed| keys.iter().any(|key| allowed.contains(key)));
        keys.iter().copied().find(|&key| {
            !self.destroys_type(types, key) && !(its_own && is_among(types, key, &SAYS_THE_PLACE))
        })
    }

    /// Whether the system is `cosmetic` or `derived`: it never changes the simulation.
    pub(crate) fn only_shows(&self) -> bool {
        self.classes.cosmetic || self.classes.derived
    }

    /// The first type of `keys`, the dense types of an entity, that makes it a thing of the
    /// simulation: set by the network, or `predicted` and more than its place. The dense types tell it
    /// whole: those of the network are, a `predicted` type that is keyed is refused as it is declared
    /// (`ShapeRule::PredictedNotDense`), and a `predicted` link says nothing of its ends, which their
    /// own types tell. A destruction takes
    /// the link of what is under the entity destroyed: a system that only shows never takes that of
    /// such a thing.
    pub(crate) fn simulated(types: &FrozenTypes, keys: &[ComponentKey]) -> Option<ComponentKey> {
        keys.iter().copied().find(|&key| {
            is_among(types, key, &SET_BY_THE_NETWORK)
                || (types.decl(key).is_ok_and(|decl| decl.predicted)
                    && !is_among(types, key, &SET_BY_THE_ENGINE)
                    && !is_among(types, key, &SAYS_THE_PLACE))
        })
    }

    /// Whether an entity the system destroys may carry the type `key`: named by
    /// `destroys_with`, or set by the engine itself.
    pub(crate) fn destroys_type(&self, types: &FrozenTypes, key: ComponentKey) -> bool {
        let Some(allowed) = &self.destroys_with else {
            return true;
        };
        allowed.contains(&key)
            || is_among(types, key, &SET_BY_THE_ENGINE)
            || (!self.only_shows() && is_among(types, key, &SET_BY_THE_NETWORK))
            || allowed.iter().any(|&named| {
                // The companion of a type named came with it.
                types
                    .decl(named)
                    .ok()
                    .and_then(|decl| decl.companion)
                    .is_some_and(|companion| types.key_of_decl(companion) == Some(key))
            })
    }
}

/// Says a change of `system` refused because it reaches `ty`, which its declaration
/// does not name.
#[cold]
pub(crate) fn say_outside_reach(system: &'static str, ty: &'static str) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        line = crate::deferred::AUTHORITY_REFUSED_LINE,
        "a change of the system {} was refused: it reaches {}, which its touches(...) or destroys_with(...) does not name",
        system,
        ty
    );
}

impl World {
    /// Whether the records of the systems are checked against what each says it reaches: a
    /// world whose authority is elsewhere, or the scope `all` of an open window.
    pub(crate) fn checks_reach(&self) -> bool {
        let remote = matches!(self.rules.authority_check, AuthorityCheck::Remote);
        #[cfg(feature = "rollback")]
        let rewound =
            self.rollback.active && self.rollback.scope == crate::rollback::RollbackScope::All;
        #[cfg(not(feature = "rollback"))]
        let rewound = false;
        remote || rewound
    }

    /// Compares the types of a batch of the world, `sections`, with what the exclusive system
    /// that applies it says it touches (`008-multijoueur-par-defaut-et-liens-entre-entites.md` precision 82 point 11 (c)): `BatchOutsideTouches`, before
    /// any row, for the first type it does not name. One comparison per type of a section, at
    /// each call; nothing where the records are not checked, or out of a system.
    pub(crate) fn check_batch_reach<'k>(
        &self,
        sections: impl Iterator<Item = &'k [ComponentKey]>,
    ) -> Result<(), EcsError> {
        let Some(reach) = self.running.as_deref().filter(|_| self.checks_reach()) else {
            return Ok(());
        };
        let mut keys = sections.flatten().copied();
        let Some(key) = keys.find(|&key| !reach.touches(key)) else {
            return Ok(());
        };
        let ty = self.cells.types.name_of(key);
        WorldTally::add(&self.cells.tally.authority_refused, 1);
        say_outside_reach(reach.system(), ty);
        Err(EcsError::BatchOutsideTouches {
            system: reach.system(),
            ty,
        })
    }
}
