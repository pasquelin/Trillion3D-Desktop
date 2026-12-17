//! The observer of the structure of the going back (docs/design/ecs.md §3.17.2, amendment 75
//! points 4 and 15): at the end of each application it keeps the records of the entities
//! followed, open until the photo of their step closes them; it notes the origin of the batch —
//! a batch of a service raises the floor to its step, a batch `World` or `Cell` does not —; it
//! takes the deaths the sinks held, and gives back at once the index of an entity it does not
//! follow; and it raises the floor when something left the world whole: an entity followed
//! destroyed whose rows the graveyard did not receive (moved into another world by `extract`),
//! a link undone by the destruction of an entity followed (links are not photographed in this
//! lot). What a going back changes is not followed again.

use core::mem;

use super::grave::OPEN;
use super::{Death, Labelled, RollbackScope};
use crate::entity::EntityHandle;
use crate::entity::observer::{
    AppliedFrom, BatchOrigin, StructureKind, StructureObserver, StructureRecord,
};
use crate::entity::world::World;

/// The observer of the structure of the going back: it holds nothing; the state is the world's.
pub(crate) struct RollbackObserver;

impl StructureObserver for RollbackObserver {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], from: &AppliedFrom) {
        world.follow_application(records, from);
    }
}

/// The index of `entity`, as a rank of a set of bits.
fn index_of(entity: EntityHandle) -> usize {
    usize::try_from(entity.raw().index()).unwrap_or(usize::MAX)
}

impl World {
    /// What the observer does with one application, and with the changes an observer makes
    /// while it is called, which `notify` gives here though no observer is told of them.
    pub(crate) fn follow_application(&mut self, records: &[StructureRecord], from: &AppliedFrom) {
        let mut deaths = mem::take(&mut self.rollback.deaths_seen);
        deaths.clear();
        deaths.append(&mut self.hooks.deaths);
        if !self.rollback.active || self.rollback.restoring {
            deaths.clear();
            self.rollback.deaths_seen = deaths;
            return;
        }
        if let AppliedFrom::Batch {
            origin: BatchOrigin::Service { owner },
            ..
        } = from
        {
            self.rollback.service_pending = Some(*owner);
        }
        let marked = self.rollback.scope == RollbackScope::Marked;
        // The deaths the sinks held: followed, kept with the archetype they left; otherwise
        // given back at once, and their values dropped from the graveyard.
        for &(entity, archetype) in &deaths {
            let index = index_of(entity);
            let followed = if marked {
                self.cells
                    .rollback
                    .followed
                    .try_borrow()
                    .is_ok_and(|followed| followed.contains(index))
            } else {
                self.predicted_archetype(archetype)
            };
            if followed {
                self.rollback.deaths.push_back(Labelled {
                    label: OPEN,
                    item: Death { entity, archetype },
                });
            } else {
                for (_, grave) in &self.rollback.graves {
                    if let Ok(mut grave) = grave.try_borrow_mut() {
                        grave.drop_open(entity);
                    }
                }
                // Held by the graveyard alone, which no longer wants it.
                let _given = self.release_index(entity.raw().index());
            }
        }
        let mut destroyed_followed = false;
        for record in records {
            let entity = record.entity();
            match record.kind() {
                StructureKind::Create => {
                    if self.followed_now(entity) {
                        self.keep_record(*record);
                    }
                }
                // A type rebuilt from others and not predicted (the links and the depth of the
                // hierarchy) is given back by its keeper, from what the going back gives back:
                // never taken off nor given again by a record.
                StructureKind::Add if self.rebuilt(record) => {}
                StructureKind::Add => {
                    if self.followed_now(entity) {
                        self.keep_record(*record);
                    }
                }
                StructureKind::Remove if self.rebuilt(record) => {}
                StructureKind::Remove => {
                    let followed = self.followed_now(entity);
                    if let Some(key) = record.key()
                        && let Some(Some(photo)) = self.cells.rollback.photos.get(key.index())
                        && let Ok(mut photo) = photo.try_borrow_mut()
                    {
                        photo.left(entity, followed);
                    }
                    if followed {
                        self.keep_record(*record);
                    } else {
                        for (key, grave) in &self.rollback.graves {
                            if Some(*key) == record.key()
                                && let Ok(mut grave) = grave.try_borrow_mut()
                            {
                                grave.drop_open(entity);
                            }
                        }
                    }
                }
                StructureKind::Destroy => {
                    // Kept by the graveyard: its death taken by this call or by a change an
                    // observer made before it was told (the keeper of the hierarchy is told
                    // first, and its own changes reach here before this record).
                    let kept = self.died_open(entity);
                    let index = index_of(entity);
                    // Followed before it left: a row in the shadow of a type `predicted` (scope
                    // `all`), or followed by its switch (scope `marked`).
                    let had_photo = self
                        .cells
                        .rollback
                        .photos
                        .iter()
                        .flatten()
                        .any(|photo| photo.try_borrow().is_ok_and(|photo| photo.holds(index)));
                    let was_followed = kept
                        || if marked {
                            self.cells
                                .rollback
                                .followed
                                .try_borrow()
                                .is_ok_and(|followed| followed.contains(index))
                        } else {
                            had_photo
                        };
                    for photo in self.cells.rollback.photos.iter().flatten() {
                        if let Ok(mut photo) = photo.try_borrow_mut() {
                            photo.left(entity, kept);
                        }
                    }
                    self.rollback.on.remove(index);
                    if let Ok(mut followed) = self.cells.rollback.followed.try_borrow_mut() {
                        followed.remove(index);
                    }
                    if kept {
                        self.keep_record(*record);
                        destroyed_followed = true;
                    } else if was_followed
                        && !self.cells.entities().is_ok_and(|e| e.is_held(entity))
                    {
                        // Its rows went elsewhere (another world): no going back can bring it
                        // back, so none goes past this step.
                        self.rollback.left_whole_pending = true;
                    }
                }
                StructureKind::Unrelate | StructureKind::LinkTarget => {
                    // A link undone by the destruction of an entity followed: links are not
                    // photographed in this lot, so the floor rises to this step.
                    if destroyed_followed || self.died_open(entity) {
                        self.rollback.left_whole_pending = true;
                    }
                }
                StructureKind::Relate | StructureKind::Replace => {}
            }
        }
        deaths.clear();
        self.rollback.deaths_seen = deaths;
    }

    /// Whether `entity` is among the deaths the graveyard keeps that no photo closed yet.
    fn died_open(&self, entity: EntityHandle) -> bool {
        self.rollback
            .deaths
            .iter()
            .rev()
            .take_while(|death| death.label == OPEN)
            .any(|death| death.item.entity == entity)
    }

    /// Whether the type the record names is rebuilt from others by its keeper and not predicted.
    fn rebuilt(&self, record: &StructureRecord) -> bool {
        record.key().is_some_and(|key| {
            self.cells.types.decl(key).is_ok_and(|decl| {
                matches!(decl.role, crate::registry::decl::Role::Derived) && !decl.predicted
            })
        })
    }

    /// Keeps a record of an entity followed, open until the photo of its step closes it.
    fn keep_record(&mut self, record: StructureRecord) {
        self.rollback.structure.push_back(Labelled {
            label: OPEN,
            item: record,
        });
    }
}
