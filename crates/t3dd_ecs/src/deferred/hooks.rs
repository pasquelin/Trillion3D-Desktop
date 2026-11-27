//! The generic points of hold of the node of plan (docs/design/ecs.md §3.17.1, DEC-136),
//! empty by default and without any code of an option: the mode of authority of the world
//! (a world in `remote` refuses the structure of an entity of another machine), the sink of
//! the rows a store drops (and the index it may hold), and the check of the records. Without
//! anything plugged, the node of plan reads one boolean and two options per application.

use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;
use t3dd_tasks::NodeRank;

use crate::entity::EntityHandle;
use crate::entity::world::World;
use crate::identity::MachineId;
use crate::registry::ComponentKey;
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::storage::SinkSlot;

/// The mode of authority of a world (`ecs.authority.check`, per world).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "ecs.authority_check", version = 1, default)]
pub enum AuthorityCheck {
    /// The world is the authority (a solo game, a server, the mirror track): nothing refused.
    #[default]
    Off,
    /// The authority is on another machine: the structure and the deferred writes that aim
    /// at an entity of another machine, not `Predicted`, are refused, counted and said.
    Remote,
}

/// A system that writes deferred changes, by its rank in the graph of its step: the first
/// term of the key of order of its records (docs/design/ecs.md §3.8).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SystemId(pub NodeRank);

/// What a deferred record does, as the check of the records reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecordKind {
    /// An entity created.
    Create,
    /// Entities created from one model.
    CreateMany,
    /// An entity destroyed.
    Destroy,
    /// A component added or replaced.
    Add,
    /// A component removed.
    Remove,
    /// A reference to a pending entity written in a field.
    SetRef,
    /// A link made.
    Relate,
    /// A link undone.
    Unrelate,
    /// Every entity of a filter destroyed.
    DestroyMatching,
    /// A component given to every entity of a filter.
    AddMatching,
    /// A component removed from every entity of a filter.
    RemoveMatching,
    /// An entity moved to another group of its archetype.
    Regroup,
}

/// A deferred record, as the check of the records reads it: what it does, the entity it aims
/// at (none for a creation or a filter), and the type it names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DeferredRecord {
    /// What it does.
    pub kind: RecordKind,
    /// The entity it aims at, when it aims at one that exists.
    pub entity: Option<EntityHandle>,
    /// The type it names.
    pub key: Option<ComponentKey>,
}

/// What the check of the records decides of one record.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecordVerdict {
    /// Applied.
    Keep,
    /// Dropped and counted.
    Refuse,
}

/// The check of the records at the node of plan (`World::set_record_check`): read once per
/// application. Each lane is one system and one participant, so the origin of a record is the
/// system of its lane, without a field more.
pub trait RecordCheck: Send + Sync {
    /// Whether the record `record` of the system `system` is applied.
    fn check(&mut self, system: SystemId, record: &DeferredRecord) -> RecordVerdict;
}

/// What becomes of the index of a destroyed entity.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IndexFate {
    /// It goes to the free list.
    Free,
    /// It is held until the sink gives it back (`World::release_index`).
    Hold,
}

/// The sink of the rows a store drops (`World::set_removed_row_sink`): a row that a removal or
/// a destruction would drop is handed to it first. The graveyard of the rollback is one.
pub trait RemovedRowSink: Send + Sync {
    /// The row of `entity` that leaves: the row `at` of `row`, a detached column of the type
    /// of the store, emptied after the call.
    fn take_row(&mut self, entity: EntityHandle, row: &mut dyn DetachedColumn, at: u32);
    /// The entity `entity`, which had a row in the store, is destroyed: whether its index goes
    /// to the free list or is held.
    fn on_destroy(&mut self, entity: EntityHandle) -> IndexFate;
}

/// What the world keeps of its hooks, read by the node of plan; the mode of authority is a
/// rule of the world (`EcsRules::authority_check`).
#[derive(Default)]
pub(crate) struct Hooks {
    /// The machine of the world.
    pub(crate) machine: MachineId,
    /// The check of the records, if one is plugged.
    pub(crate) record_check: Option<Box<dyn RecordCheck>>,
    /// Whether any store has a sink of removed rows.
    pub(crate) any_sink: bool,
}

impl World {
    /// The machine of the world: the owner of the entities it has the authority of.
    pub fn local_machine(&self) -> MachineId {
        self.hooks.machine
    }

    /// Sets the machine of the world (a session gives it). Out of a step.
    pub fn set_local_machine(&mut self, machine: MachineId) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.hooks.machine = machine;
        Ok(())
    }

    /// The mode of authority of the world.
    pub fn authority_check(&self) -> AuthorityCheck {
        self.rules.authority_check
    }

    /// The mode of authority received through the rules that waits for the graph bound to be
    /// let go; `None` when none waits (docs/design/ecs.md amendment 25 point 34 (c)). One
    /// comparison, without the state of the world: what a host reads at each batch, to release
    /// the graph, set the mode (`set_authority_check`) and prepare the world again.
    /// `world.status` gives the same, through this.
    pub fn authority_check_waiting(&self) -> Option<AuthorityCheck> {
        (self.given.authority_check != self.rules.authority_check)
            .then_some(self.given.authority_check)
    }

    /// Sets the mode of authority of the world at once: refused (`AuthorityWhileBound`, under
    /// `ecs.binding_open`) while a graph is bound to it, built for the mode it binds with;
    /// release the graph first, then prepare the world for one built again
    /// (docs/design/ecs.md amendment 24 point 42 (c)). `World::apply_rules` keeps a mode
    /// given while a graph is bound waiting instead. The last call wins (amendment 25 point 34
    /// (c)): set here, with no graph bound, the mode replaces one received through the rules
    /// that waited, and nothing waits any more (`world.status`, `authority_check_waiting`).
    /// The registry stays the source of the mode: one set here against it holds until the next
    /// change of a set `ecs.*`, which brings back the registry's.
    pub fn set_authority_check(&mut self, mode: AuthorityCheck) -> Result<(), EcsError> {
        if self.graph_bound() {
            return Err(EcsError::AuthorityWhileBound);
        }
        self.rules.authority_check = mode;
        self.given.authority_check = mode;
        Ok(())
    }

    /// Plugs the sink of the rows the store of `store` drops (or unplugs it, `None`): out of a
    /// step. The deferred changes hand it their rows; a change made at once (`destroy_now`, a
    /// command of the boundary, `extract`) does not. The stores the node of plan replays at
    /// once (the stable identities, the authority, the switch of the predicted entities)
    /// take none: `WrongType`.
    pub fn set_removed_row_sink(
        &mut self,
        store: ComponentKey,
        sink: Option<Box<dyn RemovedRowSink>>,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let decl = self.cells.types.decl(store)?;
        let types = &self.cells.types;
        let replayed_at_once = Some(store) == self.cells.stable_key
            || Some(store) == types.key_of::<crate::identity::Authority>()
            || Some(store) == types.key_of::<crate::identity::Predicted>();
        if !self.cells.stores.has_store(store) || replayed_at_once {
            return Err(EcsError::WrongType);
        }
        let slot = self
            .cells
            .deferred
            .sinks
            .get(store.index())
            .ok_or(EcsError::UnknownType)?;
        *slot.try_borrow_mut().map_err(|_| EcsError::Busy)? = sink.map(|sink| SinkSlot {
            sink,
            scratch: decl.detached(),
        });
        // A sink unplugged gives the fast paths back when it was the last one.
        self.hooks.any_sink = self
            .cells
            .deferred
            .sinks
            .iter()
            .any(|slot| slot.try_borrow().map_or(true, |slot| slot.is_some()));
        Ok(())
    }

    /// Gives back the index `index` a sink held: its generation moves on and it goes to the
    /// free list. `Stale` when it is not held.
    pub fn release_index(&mut self, index: u32) -> Result<(), EcsError> {
        self.cells.entities_mut()?.release_held(index)
    }

    /// Plugs (or unplugs, with `None`) the check of the records at the node of plan, read
    /// once per application.
    pub fn set_record_check(&mut self, check: Option<Box<dyn RecordCheck>>) {
        self.hooks.record_check = check;
    }
}
