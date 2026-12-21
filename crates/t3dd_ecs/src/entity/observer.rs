//! The point of extension "structure observer" (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md §14): functions
//! registered with the world and called, in the order of registration, at the end of each
//! application of changes of structure, with the records of that application and where it
//! comes from. The table of the hierarchy is kept by one; the rollback keeps one entry per
//! batch by another. Without any, the call walks an empty list and nothing changes.

use t3dd_base::ModuleName;
use t3dd_collections::ContentHash;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::identity::CellKey;
use crate::registry::{ComponentKey, KeyMap};

/// What a change of structure did.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum StructureKind {
    /// An entity was created.
    Create,
    /// An entity was destroyed.
    Destroy,
    /// A component was added.
    Add,
    /// A component was removed.
    Remove,
    /// A link was made: this record names the source and the type; the next one the target.
    Relate,
    /// A link was undone: this record names the source and the type; the next one the target.
    Unrelate,
    /// The target of the link of the record just before.
    LinkTarget,
    /// The value of a type declared `replace_recorded` was replaced by one of other bits: the
    /// record names the entity and the type (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 11). A
    /// replacement that keeps the bits writes none.
    Replace,
}

/// One change of structure, 16 bytes: the entity, the type added or removed (none for a
/// creation or a destruction), what was done, and the rank of the node that applied it. Its
/// version is the base of the step plus `node`, never stored.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StructureRecord {
    entity: EntityHandle,
    /// The key, or `NO_KEY`: a key never reaches it (65 535 types at most, keys below).
    key: u16,
    kind: StructureKind,
    node: u32,
}

/// The key of a record that names no type.
const NO_KEY: u16 = u16::MAX;

impl StructureRecord {
    /// A record.
    pub(crate) fn new(
        entity: EntityHandle,
        key: Option<ComponentKey>,
        kind: StructureKind,
        node: u32,
    ) -> Self {
        Self {
            entity,
            key: key.map_or(NO_KEY, ComponentKey::raw),
            kind,
            node,
        }
    }

    /// The same record, applied by the node of rank `node` in the graph of its step.
    pub(crate) const fn at_node(self, node: u32) -> Self {
        Self { node, ..self }
    }

    /// The same record at the new key of its type (`World::rekey`); a record of a type the new
    /// keys forget names no type, never the type another takes its key.
    pub(crate) fn rekeyed(self, map: &KeyMap) -> Self {
        match self.key() {
            Some(key) => Self {
                key: map.component(key).map_or(NO_KEY, ComponentKey::raw),
                ..self
            },
            None => self,
        }
    }

    /// The entity changed.
    pub const fn entity(&self) -> EntityHandle {
        self.entity
    }

    /// The type added, removed or replaced, or the type of the link; `None` for a creation or
    /// a destruction.
    pub const fn key(&self) -> Option<ComponentKey> {
        if self.key == NO_KEY {
            None
        } else {
            Some(ComponentKey(self.key))
        }
    }

    /// What was done.
    pub const fn kind(&self) -> StructureKind {
        self.kind
    }

    /// The rank of the node that applied the change in the graph of its step; zero for a
    /// change made at once out of a step.
    pub const fn node(&self) -> u32 {
        self.node
    }
}

/// Where an application of changes of structure comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BatchOrigin {
    /// A batch of the game, filled in the step from the world: cut by counts, rewound and
    /// replayed.
    World,
    /// A batch of a service whose state lives outside the world (the scene): cut by the
    /// clock, never rewound past it.
    Service {
        /// The module, as the directory knows it.
        owner: ModuleName,
    },
    /// The content of authority of a cell of the world: a pure function of the fingerprint of
    /// the cell and of its delta, cut by counts and replayed, never raising the floor.
    Cell {
        /// The cell.
        cell: CellKey,
        /// The fingerprint of the baked content of the cell and of its saved delta.
        version: ContentHash,
    },
}

/// Where an application of changes of structure comes from, as the observers receive it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppliedFrom {
    /// A point of application of a step.
    StepPoint,
    /// A creation batch: its origin and the range of the births it covers.
    Batch {
        /// Where the batch comes from.
        origin: BatchOrigin,
        /// The first and the last index of the births, in the order of application.
        births: (u32, u32),
    },
    /// A change made at once in an exclusive node or a tool (`create_now`, `insert_now`,
    /// `destroy_now`, `relate_now`…).
    Immediate,
}

/// An observer of the changes of structure of a world: called at the end of each application,
/// with its records and its origin, in the order of registration. It may change the world:
/// what it changes is not observed again.
pub trait StructureObserver: Send + Sync {
    /// The changes of one application.
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], from: &AppliedFrom);

    /// Whether the observer asks for the entities that changed place in each application
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 12): read once, when it is registered. No by
    /// default: a world where no observer asks writes no entry, whatever moves.
    fn asks_moves(&self) -> bool {
        false
    }

    /// The entities that changed place in the application just observed, to an observer that
    /// asks (`asks_moves`), after every observer received its records: moved to another
    /// archetype or another group, or into the row an entity left; the moves the observers
    /// made while they were called included. The list is not made unique: an entity may come
    /// more than once, and one destroyed later in the same application comes too (it is no
    /// longer live); the reader reads the place each holds now in the world and skips one that
    /// is not live (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md amendment 27 point 22 (g)). Called after a change that
    /// moved entities without a record too (a change of group alone), never with an empty
    /// list.
    fn moved(&mut self, _world: &World, _entities: &[EntityHandle]) {}

    /// The types of the world were given new keys (`World::rekey`): an observer that keeps a
    /// key from one call to the next reads its new one in `map`, once the world holds them all.
    /// Nothing by default: an observer that reads its keys in the types of the world at each
    /// call has nothing to do.
    fn rekeyed(&mut self, _map: &KeyMap) {}
}
