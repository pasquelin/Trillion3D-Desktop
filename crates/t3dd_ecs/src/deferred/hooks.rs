//! The generic points of hold of the node of plan (docs/design/ecs.md §3.17.1, DEC-136),
//! empty by default and without any code of an option: the mode of authority of the world
//! (a world in `remote` refuses the structure of an entity of another machine), the sink of
//! the rows a store drops (and the index it may hold), and the check of the records. Without
//! anything plugged, the node of plan reads one boolean and two options per application.

use t3dd_reflect::Reflect;
use t3dd_settings::SettingChoice;
use t3dd_tasks::NodeRank;

use crate::entity::EntityHandle;
use crate::entity::world::{World, WorldCells};
use crate::identity::MachineId;
use crate::registry::detached::DetachedColumn;
use crate::registry::error::EcsError;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::storage::{RowTarget, SinkSlot};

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
    /// The slots of the sinks a change made at once took out of their cells while it runs
    /// (`SinkTarget`), their room kept from one change to the next.
    pub(crate) taken_sinks: Vec<(ComponentKey, SinkSlot)>,
    /// The entities whose index a sink held, with the archetype they left, in the order they
    /// left: what the graveyard of the rollback brings them back into (docs/design/ecs.md
    /// amendment 75 point 4), taken by it after each application.
    #[cfg(feature = "rollback")]
    pub(crate) deaths: Vec<(EntityHandle, ArchetypeId)>,
    /// The switches of the types of each entity of `deaths` when it left, read before its row
    /// went: what the graveyard gives back with it.
    #[cfg(feature = "rollback")]
    pub(crate) switches: Vec<(EntityHandle, ComponentKey, bool)>,
    /// Whether the graveyard of the rollback takes `deaths` and `switches` after each
    /// application: written there only then, so that a sink of a host that holds an index
    /// never makes them grow (docs/design/ecs.md amendment 82, draft).
    #[cfg(feature = "rollback")]
    pub(crate) keep_deaths: bool,
}

impl Hooks {
    /// The sinks of the world, as a change reaches them: the node of plan to ask them the fate
    /// of an index, a change made at once also to hand them its rows (docs/design/ecs.md
    /// amendment 75 point 4). Read only when `any_sink` is true.
    pub(crate) fn sinks<'h>(&'h mut self, cells: &'h WorldCells) -> SinkTarget<'h> {
        SinkTarget {
            cells,
            taken: &mut self.taken_sinks,
            #[cfg(feature = "rollback")]
            deaths: self.keep_deaths.then_some(&mut self.deaths),
            #[cfg(feature = "rollback")]
            switches: self.keep_deaths.then_some(&mut self.switches),
        }
    }
}

/// The sinks of removed rows as a change reaches them (docs/design/ecs.md amendment 75 point
/// 4): what the sinks say of the index of an entity that leaves (`fate`, the one judgement of
/// the node of plan and of the changes made at once), and, for a change made at once, where the
/// values it takes out of a row go: the column of one row of the sink of each store, the slot
/// taken out of its cell for the change (`Hooks::taken_sinks`), so that its sink then receives
/// the row (`deliver`). The slots go back to their cells when it is dropped, whatever the
/// outcome.
pub(crate) struct SinkTarget<'h> {
    cells: &'h WorldCells,
    taken: &'h mut Vec<(ComponentKey, SinkSlot)>,
    /// Where an entity whose index a sink holds is noted with the archetype it left, when the
    /// graveyard of the rollback takes them.
    #[cfg(feature = "rollback")]
    deaths: Option<&'h mut Vec<(EntityHandle, ArchetypeId)>>,
    /// Where the switches of such an entity are noted, before its row goes.
    #[cfg(feature = "rollback")]
    switches: Option<&'h mut Vec<(EntityHandle, ComponentKey, bool)>>,
}

impl SinkTarget<'_> {
    /// Notes the switch of each type of `columns` that has one, of the row `row` of `archetype`
    /// that `entity` is about to leave, read through `change` before the row goes: the
    /// graveyard gives it back with the entity. Nothing when the graveyard takes no death.
    pub(crate) fn keep_switches(
        &mut self,
        change: &mut crate::storage::Change<'_>,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        row: crate::storage::Row,
        entity: EntityHandle,
    ) -> Result<(), EcsError> {
        #[cfg(feature = "rollback")]
        if let Some(switches) = self.switches.as_deref_mut() {
            for &key in columns {
                if self.cells.types.decl(key)?.toggle {
                    let on = change.switch(key, archetype, row)?;
                    switches.push((entity, key, on));
                }
            }
        }
        #[cfg(not(feature = "rollback"))]
        let _ = (change, archetype, columns, row, entity);
        Ok(())
    }

    /// What the sinks of the stores of `columns` (the columns of `archetype`, the archetype
    /// `entity` leaves) say of its index: held when one holds it, freed otherwise; a slot taken
    /// out of its cell is asked where it is. An entity held is noted with its archetype, for
    /// the graveyard of the rollback. Asked before the row goes, so that a cell borrowed
    /// elsewhere (`Busy`) refuses the destruction before anything changes.
    pub(crate) fn fate(
        &mut self,
        archetype: ArchetypeId,
        columns: &[ComponentKey],
        entity: EntityHandle,
    ) -> Result<IndexFate, EcsError> {
        let mut fate = IndexFate::Free;
        for &key in columns {
            if let Some((_, slot)) = self.taken.iter_mut().find(|(taken, _)| *taken == key) {
                if slot.sink.on_destroy(entity) == IndexFate::Hold {
                    fate = IndexFate::Hold;
                }
                continue;
            }
            let Some(cell) = self.cells.deferred.sinks.get(key.index()) else {
                continue;
            };
            let mut slot = cell.try_borrow_mut().map_err(|_| EcsError::Busy)?;
            if let Some(slot) = slot.as_mut()
                && slot.sink.on_destroy(entity) == IndexFate::Hold
            {
                fate = IndexFate::Hold;
            }
        }
        #[cfg(feature = "rollback")]
        if fate == IndexFate::Hold
            && let Some(deaths) = self.deaths.as_deref_mut()
        {
            deaths.push((entity, archetype));
        }
        #[cfg(not(feature = "rollback"))]
        let _ = archetype;
        Ok(fate)
    }

    /// The slot of the sink of `key`, taken out of its cell at its first use; `None` for a
    /// store without a sink.
    fn slot(&mut self, key: ComponentKey) -> Option<&mut SinkSlot> {
        let at = match self.taken.iter().position(|(taken, _)| *taken == key) {
            Some(at) => at,
            None => {
                let slot = self
                    .cells
                    .deferred
                    .sinks
                    .get(key.index())?
                    .try_borrow_mut()
                    .ok()?
                    .take()?;
                self.taken.push((key, slot));
                self.taken.len() - 1
            }
        };
        self.taken.get_mut(at).map(|(_, slot)| slot)
    }

    /// Gives each sink the row of `entity` its column took, then empties the column.
    pub(crate) fn deliver(&mut self, entity: EntityHandle) {
        for (_, slot) in self.taken.iter_mut() {
            if !slot.scratch.is_empty() {
                slot.sink.take_row(entity, &mut *slot.scratch, 0);
                slot.scratch.clear();
            }
        }
    }
}

impl RowTarget for SinkTarget<'_> {
    fn column(&mut self, key: ComponentKey) -> Option<&mut dyn DetachedColumn> {
        self.slot(key).map(|slot| &mut *slot.scratch)
    }
}

impl Drop for SinkTarget<'_> {
    /// Puts each slot back in its cell; one whose cell is borrowed elsewhere (a defect of
    /// order) stays in the room of the hooks, found there by the next change, never dropped.
    fn drop(&mut self) {
        let mut at = 0;
        while let Some((key, _)) = self.taken.get(at) {
            let cell = self.cells.deferred.sinks.get(key.index());
            match cell.map(|cell| cell.try_borrow_mut()) {
                Some(Ok(mut place)) => {
                    let (_, mut slot) = self.taken.swap_remove(at);
                    slot.scratch.clear();
                    *place = Some(slot);
                }
                // No cell for the key: a slot of no store, dropped.
                None => drop(self.taken.swap_remove(at)),
                Some(Err(_)) => at += 1,
            }
        }
    }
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
        self.note_rules_waiting();
        Ok(())
    }

    /// Plugs the sink of the rows the store of `store` drops (or unplugs it, `None`): out of a
    /// step. Every row a removal or a destruction drops goes to it first, whatever the path:
    /// the deferred changes, the stores the node of plan replays at once, and the changes made
    /// at once (`destroy_now` and its cascade, `remove_now`, `remove_all_now`, the commands of
    /// the boundary that call them); a row a passage moves into another world does not
    /// (`extract`). A store of columns or a store keyed by entity takes one; a link takes none
    /// (`WrongType`): its pairs are not rows (docs/design/ecs.md amendment 75 point 4).
    pub fn set_removed_row_sink(
        &mut self,
        store: ComponentKey,
        sink: Option<Box<dyn RemovedRowSink>>,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let decl = self.cells.types.decl(store)?;
        let keyed = decl.relation.is_none() && matches!(decl.storage, crate::Storage::Keyed);
        if !self.cells.stores.has_store(store) && !keyed {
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
        self.hooks.any_sink = self.cells.deferred.any_sink();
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
