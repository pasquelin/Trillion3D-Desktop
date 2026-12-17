//! Going back to a step (docs/design/ecs.md §3.17.2): `World::rollback_to(N)`, an exclusive node
//! (the first of a batch of resimulation, or `frame.rollback.restore`).
//!
//! What is not yet photographed is photographed first, under a label past the newest. Then, from
//! the newest label down to N + 1, each step is undone: its structure in the reverse order — a
//! birth undone (the generation moves on, so that the handle never names anything again), an
//! entity destroyed brought back from the graveyard with its handle, a component added taken
//! off, a component removed given back —; then the old values of its rows, each a write marked
//! at the version of the node that gives it back, so that the propagation, the publication and
//! the replication see what changed without a case apart; then its switches and its resources.
//! The observers are told once, at the end, so that the keeper of the hierarchy builds its table
//! again from the records (`Replace` for each row of a type `replace_recorded` given back), the
//! order of the siblings not being a simulated state (amendment 75 point 21). The shadows then
//! take what was given back. Cost: what the steps undone changed; nothing allocated under the
//! room kept.

use core::mem;

use t3dd_base::{MonotonicClock, TickIndex};

use super::grave::OPEN;
use super::photo::RestoreCx;
use super::{Death, GraveValues, RollbackReport, Toggle};
use crate::entity::EntityHandle;
use crate::entity::observer::{StructureKind, StructureRecord};
use crate::entity::world::{World, index_of};
use crate::registry::decl::BundleValue;
use crate::registry::error::{BorrowNow, EcsError};

impl World {
    /// Goes back to the end of the step `tick`: refused when the window is zero
    /// (`RollbackOff`), past a batch of a service or what left the world whole
    /// (`RollbackBeforeLoad`, with its step and its owner), or under the floor
    /// (`RollbackTooOld`, with the floor). A step at or past the newest photographed undoes only
    /// what was not photographed yet. Out of a step, or in an exclusive node.
    pub fn rollback_to(&mut self, tick: TickIndex) -> Result<RollbackReport, EcsError> {
        if !self.rollback.active {
            return Err(EcsError::RollbackOff);
        }
        let clock = MonotonicClock::start();
        let target = tick.0;
        let from = self.rollback.newest;
        if target < self.rollback.floor {
            return Err(match self.rollback.floor_reason {
                super::FloorReason::ServiceBatch { owner } => EcsError::RollbackBeforeLoad {
                    at: TickIndex(self.rollback.floor),
                    owner,
                },
                super::FloorReason::LeftWhole => EcsError::RollbackBeforeLoad {
                    at: TickIndex(self.rollback.floor),
                    owner: crate::MODULE_NAME,
                },
                _ => EcsError::RollbackTooOld {
                    floor: TickIndex(self.rollback.floor),
                },
            });
        }
        // What is not photographed yet, under a label past the newest: undone with the rest.
        let pending = from.saturating_add(1);
        if let Some(owner) = self.rollback.service_pending {
            return Err(EcsError::RollbackBeforeLoad {
                at: TickIndex(pending),
                owner,
            });
        }
        if self.rollback.left_whole_pending {
            return Err(EcsError::RollbackBeforeLoad {
                at: TickIndex(pending),
                owner: crate::MODULE_NAME,
            });
        }
        self.capture_under(pending, super::capture::Closing::BeforeGoingBack)?;
        let target = target.min(from);
        // Every entity to bring back has its values, checked before anything changes: a going
        // back is made whole, or refused whole.
        self.check_deaths(target)?;
        let mut report = RollbackReport {
            from: TickIndex(from),
            to: TickIndex(target),
            ..RollbackReport::default()
        };
        // What the going back changes is neither handed to the graveyard nor followed again.
        let any_sink = mem::replace(&mut self.hooks.any_sink, false);
        self.rollback.restoring = true;
        let mut records = mem::take(&mut self.rollback.records);
        records.clear();
        let undone = self.undo_down_to(target, &mut report, &mut records);
        // The observers told once, the keeper of the hierarchy among them; what they change
        // then is part of the going back, handed to no sink.
        if !records.is_empty() {
            self.notify(&records, crate::AppliedFrom::Immediate);
        }
        self.hooks.any_sink = any_sink;
        records.clear();
        self.rollback.records = records;
        self.rollback.restoring = false;
        undone?;
        self.rebase_photos()?;
        self.rebase_resources();
        let state = &mut self.rollback;
        state.newest = target;
        while state.captures.back().is_some_and(|label| *label > target) {
            state.captures.pop_back();
        }
        if state.captures.back() != Some(&target) {
            state.captures.push_back(target);
        }
        state.restores = state.restores.saturating_add(1);
        state.last_depth = from.saturating_sub(target);
        state.last_nanos = clock.now().0;
        state.last = report;
        self.publish_rollback();
        Ok(report)
    }

    /// Refuses a going back to `target` that could not bring back an entity destroyed after it
    /// whole (a value of a column of the archetype it left missing from the graveyard): the
    /// oldest step it can go back to is then the step of that death.
    fn check_deaths(&mut self, target: u64) -> Result<(), EcsError> {
        let mut need = NeedRoom {
            needed: mem::take(&mut self.rollback.needed),
            passed: mem::take(&mut self.rollback.passed),
            touched: mem::take(&mut self.rollback.touched),
        };
        let types = self.cells.types.len();
        need.needed.clear();
        need.needed.resize(types, 0);
        need.passed.clear();
        need.passed.resize(types, 0);
        need.touched.clear();
        let checked = self.count_needed(target, &mut need);
        self.rollback.needed = need.needed;
        self.rollback.passed = need.passed;
        self.rollback.touched = need.touched;
        checked
    }

    /// `check_deaths`, step by step from the newest, over every step with a death or a record
    /// of the structure: for each step undone, the values each graveyard must give back (one
    /// per column of each entity destroyed, one per component removed), against the values it
    /// keeps under that step. Each graveyard is read once, by its cursor in `need.passed`; only
    /// the counts raised are put back to zero.
    fn count_needed(&self, target: u64, need: &mut NeedRoom) -> Result<(), EcsError> {
        let graph = self.cells.archetypes()?;
        let state = &self.rollback;
        let mut deaths = state.deaths.iter().rev().peekable();
        let mut records = state.structure.iter().rev().peekable();
        loop {
            let label = match (deaths.peek(), records.peek()) {
                (Some(death), Some(record)) => death.label.max(record.label),
                (Some(death), None) => death.label,
                (None, Some(record)) => record.label,
                (None, None) => break,
            };
            if label <= target {
                break;
            }
            while let Some(death) = deaths.next_if(|death| death.label == label) {
                let Death { archetype, .. } = death.item;
                for &key in graph.get(archetype)?.columns() {
                    need.raise(key);
                }
            }
            while let Some(record) = records.next_if(|record| record.label == label) {
                if record.item.kind() == StructureKind::Remove
                    && let Some(key) = record.item.key()
                {
                    need.raise(key);
                }
            }
            for at in 0..need.touched.len() {
                let Some(&key) = need.touched.get(at) else {
                    continue;
                };
                let slot = key.index();
                let count = need.needed.get(slot).copied().unwrap_or(0);
                if let Some(raised) = need.needed.get_mut(slot) {
                    *raised = 0;
                }
                let Some(grave) = self.cells.grave(key) else {
                    continue;
                };
                let Some(passed) = need.passed.get_mut(slot) else {
                    continue;
                };
                let kept = grave.count_label(label, passed);
                if kept < count {
                    return Err(EcsError::RollbackTooOld {
                        floor: TickIndex(label),
                    });
                }
            }
            need.touched.clear();
        }
        Ok(())
    }

    /// Undoes every label past `target`, the newest first.
    fn undo_down_to(
        &mut self,
        target: u64,
        report: &mut RollbackReport,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        while let Some(label) = self.newest_label().filter(|label| *label > target) {
            self.undo_structure(label, report, records)?;
            report.rows = report
                .rows
                .saturating_add(self.undo_values(label, records)?);
            report.switches = report
                .switches
                .saturating_add(self.undo_switches(label, target)?);
            report.resources = report.resources.saturating_add(self.undo_resources(label)?);
            let graves = &mut self.rollback.graves;
            for at in 0..graves.keys().len() {
                let Some(&key) = graves.keys().get(at) else {
                    continue;
                };
                if let Some(mut grave) = self.cells.grave_mut(key)? {
                    grave.pop_label(label);
                    graves.account(&mut *grave);
                }
            }
            // A death of the step no record brought back (none kept by a defect): its index
            // given back, so that the label is spent and the walk goes on.
            while let Some(death) = self.rollback.deaths.back().copied() {
                if death.label != label {
                    break;
                }
                self.rollback.deaths.pop_back();
                // Not held any more only by a defect: the index then stays where it is.
                let _given = self.release_index(death.item.entity.raw().index());
            }
        }
        Ok(())
    }

    /// The newest label of anything kept.
    fn newest_label(&self) -> Option<u64> {
        let state = &self.rollback;
        let photos = self
            .cells
            .rollback
            .photos
            .iter()
            .flatten()
            .filter_map(|photo| photo.try_borrow().ok().and_then(|photo| photo.newest()))
            .max();
        [
            state.structure.back().map(|record| record.label),
            state.deaths.back().map(|death| death.label),
            state.toggles.back().map(|toggle| toggle.label),
            photos,
            self.newest_resource_label(),
        ]
        .into_iter()
        .flatten()
        .filter(|label| *label != OPEN)
        .max()
    }

    /// Undoes the structure of the step `label`, its records in the reverse order.
    fn undo_structure(
        &mut self,
        label: u64,
        report: &mut RollbackReport,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        while let Some(kept) = self.rollback.structure.back().copied() {
            if kept.label != label {
                break;
            }
            self.rollback.structure.pop_back();
            let record = kept.item;
            let entity = record.entity();
            match (record.kind(), record.key()) {
                (StructureKind::Create, _) => {
                    if self.contains(entity) {
                        self.forget_photos(entity)?;
                        self.retract_birth(entity, records)?;
                        report.births_undone = report.births_undone.saturating_add(1);
                    }
                }
                (StructureKind::Destroy, _) => {
                    if self.bring_back(entity, label, records)? {
                        report.deaths_undone = report.deaths_undone.saturating_add(1);
                    }
                }
                (StructureKind::Add, Some(key)) => {
                    if self.has(entity, key).unwrap_or(false) {
                        if let Some(Some(photo)) = self.cells.rollback.photos.get(key.index()) {
                            photo
                                .exclusive(&self.cells.rollback.bytes)?
                                .forget(index_of(entity));
                        }
                        self.withdraw_component(entity, key, records)?;
                        report.additions_undone = report.additions_undone.saturating_add(1);
                    }
                }
                (StructureKind::Remove, Some(key)) => {
                    let given = self.give_back_component(entity, key, label, records)?;
                    report.removals_undone =
                        report.removals_undone.saturating_add(u32::from(given));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The shadows forget `entity`, whose birth is undone.
    fn forget_photos(&self, entity: EntityHandle) -> Result<(), EcsError> {
        let index = index_of(entity);
        for photo in self.cells.rollback.photos.iter().flatten() {
            photo.exclusive(&self.cells.rollback.bytes)?.forget(index);
        }
        Ok(())
    }

    /// Brings `entity`, destroyed in the step `label`, back from the graveyard with its handle;
    /// whether it came back.
    fn bring_back(
        &mut self,
        entity: EntityHandle,
        label: u64,
        records: &mut Vec<StructureRecord>,
    ) -> Result<bool, EcsError> {
        let Some(at) = self
            .rollback
            .deaths
            .iter()
            .rposition(|death| death.label == label && death.item.entity == entity)
        else {
            return Ok(false);
        };
        let Some(death) = self.rollback.deaths.remove(at) else {
            return Ok(false);
        };
        // The graveyards of the columns it comes back into, taken out of their cells while it
        // comes back, then put back whatever the outcome.
        let mut slots = mem::take(&mut self.rollback.grave_slots);
        let taken = self.take_graves_of(death.item.archetype, &mut slots);
        let mut switches = mem::take(&mut self.rollback.revived_switches);
        switches.clear();
        let revived = taken.and_then(|()| {
            let mut source = GraveValues {
                slots: &mut slots,
                entity,
                label,
                switches: &mut switches,
            };
            self.revive(entity, death.item.archetype, &mut source, records)
        });
        let put = self.put_graves(&mut slots);
        self.rollback.grave_slots = slots;
        let given = revived
            .and(put)
            .and_then(|()| self.give_back_switches(entity, &switches));
        switches.clear();
        self.rollback.revived_switches = switches;
        given.map(|()| true)
    }

    /// Gives `entity`, brought back from the graveyard, the switches its rows had when it was
    /// destroyed, kept with their values and noted as they went back (`switches`): a row pushed
    /// again takes the switch of a birth. In the scope `marked`, it is followed again as its
    /// switch `Predicted` says.
    fn give_back_switches(
        &mut self,
        entity: EntityHandle,
        switches: &[(crate::registry::ComponentKey, bool)],
    ) -> Result<(), EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let mut on_predicted = false;
        // Each switch was kept for a type that has one (`RemovedRowSink::take_switch`).
        for &(key, on) in switches {
            self.cells.stores.set_switch(
                key,
                location.archetype,
                location.row,
                on,
                self.version,
            )?;
            on_predicted |= on && Some(key) == self.cells.predicted_key;
        }
        if self.rollback.scope == super::RollbackScope::Marked && on_predicted {
            let index = index_of(entity);
            self.rollback.on.insert(index);
            self.cells.rollback.followed.exclusive()?.insert(index);
        }
        Ok(())
    }

    /// Gives `entity` back the component of `key` it lost in the step `label`, from the
    /// graveyard; whether it did.
    fn give_back_component(
        &mut self,
        entity: EntityHandle,
        key: crate::registry::ComponentKey,
        label: u64,
        records: &mut Vec<StructureRecord>,
    ) -> Result<bool, EcsError> {
        if !self.contains(entity) || self.has(entity, key).unwrap_or(true) {
            return Ok(false);
        }
        let decl = self.cells.types.decl(key)?;
        if decl.in_archetype() && !decl.has_column() {
            // A marker without a column holds no value: it comes back as it is, the value
            // given never read (no store takes it).
            self.restore_component(entity, key, BundleValue::Reflected(&false), records)?;
            return Ok(true);
        }
        // The graveyard of the type, taken out of its cell while the value goes back.
        let Some(mut slot) = self.cells.take_grave(key)? else {
            return Ok(false);
        };
        let given = (|| {
            let Some(grave) = slot.sink.grave_mut() else {
                return Ok(None);
            };
            let Some(at) = grave.find(entity, label) else {
                return Ok(None);
            };
            // The switch the row had when it left, read before its value goes back.
            let switch = grave.switch_at(at);
            let mut outcome = Ok(());
            grave.give_value(at, &mut |value| {
                outcome = self.restore_component(entity, key, value, records);
                Ok(())
            })?;
            self.rollback.graves.account(grave);
            outcome.map(|()| Some(switch))
        })();
        self.cells.put_grave(key, slot)?;
        let Some(switch) = given? else {
            return Ok(false);
        };
        // Kept only for a type with a switch (`RemovedRowSink::take_switch`).
        if let Some(on) = switch {
            self.give_back_switches(entity, &[(key, on)])?;
        }
        Ok(true)
    }

    /// Gives back the old values of the rows of every photo kept under `label`; returns how
    /// many.
    fn undo_values(
        &mut self,
        label: u64,
        records: &mut Vec<StructureRecord>,
    ) -> Result<u32, EcsError> {
        let cells = &self.cells;
        let layouts = cells.stores.read_layouts()?;
        let entities = cells.entities()?;
        let mut given = 0_u32;
        for key in cells.types.keys() {
            let Some(Some(photo)) = cells.rollback.photos.get(key.index()) else {
                continue;
            };
            let decl = cells.types.decl(key)?;
            let cx = RestoreCx {
                stores: &cells.stores,
                layouts: &layouts,
                entities: &entities,
                key,
                replace_recorded: decl.replace_recorded,
                toggle: decl.toggle,
                version: self.version,
            };
            given = given.saturating_add(
                photo
                    .exclusive(&cells.rollback.bytes)?
                    .undo(&cx, label, records)?,
            );
        }
        Ok(given)
    }

    /// Sets back the switches turned in the step `label`, the newest first; returns how many.
    /// A switch turned on undone by a going back older than the step before it takes the entity
    /// off: its state before was not followed (`unmarked_before_floor`).
    fn undo_switches(&mut self, label: u64, target: u64) -> Result<u32, EcsError> {
        let mut given = 0_u32;
        while let Some(kept) = self.rollback.toggles.back().copied() {
            if kept.label != label {
                break;
            }
            self.rollback.toggles.pop_back();
            let Toggle { entity, on } = kept.item;
            let Some(key) = self.cells.predicted_key else {
                continue;
            };
            let Ok(location) = self.cells.entities()?.locate(entity) else {
                continue;
            };
            if !self.cells.archetypes()?.get(location.archetype)?.has(key) {
                continue;
            }
            self.cells.stores.set_switch(
                key,
                location.archetype,
                location.row,
                !on,
                self.version,
            )?;
            let index = index_of(entity);
            let mut followed = self.cells.rollback.followed.exclusive()?;
            if on {
                self.rollback.on.remove(index);
                followed.remove(index);
                if target < label.saturating_sub(1) {
                    self.rollback.unmarked_before_floor =
                        self.rollback.unmarked_before_floor.saturating_add(1);
                }
            } else {
                self.rollback.on.insert(index);
                followed.insert(index);
            }
            given = given.saturating_add(1);
        }
        Ok(given)
    }

    /// After a going back, each shadow takes the rows written since its last photo (the values
    /// given back, and what the observers wrote when they were told), without a segment.
    fn rebase_photos(&mut self) -> Result<(), EcsError> {
        self.photos_take_world(false)?;
        self.rollback.switches_since = self.version.checked_sub(1);
        Ok(())
    }
}

/// The room of a check of the deaths (`check_deaths`), kept from one going back to the next.
struct NeedRoom {
    /// The values each type is to give back for the step checked, by key.
    needed: Vec<u32>,
    /// The values of each graveyard walked so far, by key.
    passed: Vec<usize>,
    /// The types whose count was raised for the step checked.
    touched: Vec<crate::registry::ComponentKey>,
}

impl NeedRoom {
    /// One more value of `key` to give back for the step checked.
    fn raise(&mut self, key: crate::registry::ComponentKey) {
        if let Some(count) = self.needed.get_mut(key.index()) {
            if *count == 0 {
                self.touched.push(key);
            }
            *count = count.saturating_add(1);
        }
    }
}

impl World {
    /// Takes the graveyards of the columns of `archetype`, and of the keyed stores, out of their
    /// cells into `slots`.
    fn take_graves_of(
        &mut self,
        archetype: crate::registry::ArchetypeId,
        slots: &mut Vec<(crate::registry::ComponentKey, crate::storage::SinkSlot)>,
    ) -> Result<(), EcsError> {
        slots.clear();
        let graph = self.cells.archetypes()?;
        for &key in graph.get(archetype)?.columns() {
            if let Some(slot) = self.cells.take_grave(key)? {
                slots.push((key, slot));
            }
        }
        for &key in self.rollback.graves.keyed() {
            if let Some(slot) = self.cells.take_grave(key)? {
                slots.push((key, slot));
            }
        }
        Ok(())
    }

    /// Puts the graveyards of `slots` back in their cells, what they gave back counted.
    fn put_graves(
        &mut self,
        slots: &mut Vec<(crate::registry::ComponentKey, crate::storage::SinkSlot)>,
    ) -> Result<(), EcsError> {
        let mut put = Ok(());
        for (key, mut slot) in slots.drain(..) {
            if let Some(grave) = slot.sink.grave_mut() {
                self.rollback.graves.account(grave);
            }
            let back = self.cells.put_grave(key, slot);
            if put.is_ok() {
                put = back;
            }
        }
        put
    }
}
