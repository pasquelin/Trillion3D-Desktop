//! The observer of the structure of the going back (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75
//! points 4 and 15): at the end of each application it keeps the records of the entities
//! followed, open until the photo of their step closes them; it notes the origin of the batch —
//! a batch of a service raises the floor to its step, a batch `World` or `Cell` does not —; it
//! takes the deaths the sinks held, and gives back at once the index of an entity it does not
//! follow; and it raises the floor when something left the world whole: an entity followed
//! destroyed whose rows the graveyard did not receive (moved into another world by `extract`),
//! a link not predicted whose type destroys its source with its target made on an entity
//! followed. The links themselves are kept by their stores of pairs (`links`). What a going back
//! changes is not followed again.

use core::mem;

use super::grave::OPEN;
use super::{Death, Labelled, RollbackScope};
use crate::entity::EntityHandle;
use crate::entity::observer::{
    AppliedFrom, BatchOrigin, StructureKind, StructureObserver, StructureRecord,
};
use crate::entity::world::{World, index_of};
use crate::registry::{ArchetypeId, ComponentKey};

/// The observer of the structure of the going back: it holds nothing; the state is the world's.
pub(crate) struct RollbackObserver;

impl StructureObserver for RollbackObserver {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], from: &AppliedFrom) {
        world.follow_application(records, from);
    }
}

impl World {
    /// What the observer does with one application, and with the changes an observer makes
    /// while it is called, which `notify` gives here though no observer is told of them.
    pub(crate) fn follow_application(&mut self, records: &[StructureRecord], from: &AppliedFrom) {
        let mut deaths = mem::take(&mut self.rollback.deaths_seen);
        deaths.clear();
        deaths.append(&mut self.hooks.deaths);
        if self.rollback.active && !self.rollback.restoring {
            self.follow_records(records, from, &deaths);
        }
        deaths.clear();
        self.rollback.deaths_seen = deaths;
    }

    /// The graveyard of `key` took values in the change: judged at its end.
    fn judge_later(&mut self, key: ComponentKey) {
        let state = &mut self.rollback;
        if state.graves.has(key) && !state.judging.contains(key.index()) {
            state.judging.insert(key.index());
            state.to_judge.push(key);
        }
    }

    /// Notes `index` in `set` (`drop_here` or `drop_rebuilt`), to clear after the judgement.
    fn note_drop(&mut self, index: usize, rebuilt: bool) {
        let state = &mut self.rollback;
        let set = if rebuilt {
            &mut state.drop_rebuilt
        } else {
            &mut state.drop_here
        };
        if !set.contains(index) {
            set.insert(index);
            state.dropped.push(index);
        }
    }

    /// Judges, at the end of a change (`notify`, once its observers and what they changed are
    /// over), the values the graveyards that took some in it took (`GraveRows::judge`): those
    /// of the entities it does not follow leave, and those of a type rebuilt by its keeper that
    /// an entity lost. Nothing when no graveyard took a value; a graveyard borrowed elsewhere
    /// is passed over, judged with the next change.
    pub(crate) fn judge_graves(&mut self) {
        if self.rollback.to_judge.is_empty() {
            return;
        }
        let state = &mut self.rollback;
        let (here, rebuilt) = (&state.drop_here, &state.drop_rebuilt);
        for &key in &state.to_judge {
            let Ok(Some(mut grave)) = self.cells.grave_mut(key) else {
                continue;
            };
            let derived = self.cells.types.decl(key).is_ok_and(|decl| {
                matches!(decl.role, crate::registry::decl::Role::Derived) && !decl.predicted
            });
            if derived {
                grave.judge(&|index| here.contains(index) || rebuilt.contains(index));
            } else {
                grave.judge(&|index| here.contains(index));
            }
            state.graves.account(&mut *grave);
            state.judging.remove(key.index());
        }
        // A graveyard passed over stays to judge.
        let judging = &state.judging;
        state.to_judge.retain(|key| judging.contains(key.index()));
        for &index in &state.dropped {
            state.drop_here.remove(index);
            state.drop_rebuilt.remove(index);
        }
        state.dropped.clear();
    }

    /// Notes the entities an exclusive system `predicted` makes at once, or by a batch, while it
    /// runs: the scope `all` follows them whatever their types (`008-multijoueur-par-defaut-et-liens-entre-entites.md` precision 82 point 11 (b)). The
    /// births of the deferred changes are noted by the node of plan, which knows their writer.
    pub(crate) fn note_births(&mut self, records: &[StructureRecord], from: &AppliedFrom) {
        if !self.hooks.born.keeps()
            || *from == AppliedFrom::StepPoint
            || !self.running.as_ref().is_some_and(|reach| reach.predicted())
        {
            return;
        }
        for record in records {
            if record.kind() == StructureKind::Create {
                self.hooks.born.note(record.entity());
            }
        }
    }

    /// `follow_application`, the deaths of the application taken.
    fn follow_records(
        &mut self,
        records: &[StructureRecord],
        from: &AppliedFrom,
        deaths: &[(EntityHandle, ArchetypeId)],
    ) {
        if let AppliedFrom::Batch {
            origin: BatchOrigin::Service { owner },
            ..
        } = from
        {
            self.rollback.service_pending = Some(*owner);
        }
        self.note_cell(from);
        let marked = self.rollback.scope == RollbackScope::Marked;
        // The deaths the sinks held: followed, kept with the archetype they left (their values
        // and switches are in the graveyard); otherwise given back at once, and their values
        // dropped from the graveyard.
        for &(entity, archetype) in deaths {
            // Each graveyard of its columns took a value, and a keyed store may have.
            if let Ok(graph) = self.cells.archetypes()
                && let Ok(left) = graph.get(archetype)
            {
                let columns = left.columns();
                for &key in columns {
                    let state = &mut self.rollback;
                    if state.graves.has(key) && !state.judging.contains(key.index()) {
                        state.judging.insert(key.index());
                        state.to_judge.push(key);
                    }
                }
            }
            for at in 0..self.rollback.graves.keyed().len() {
                if let Some(&key) = self.rollback.graves.keyed().get(at) {
                    self.judge_later(key);
                }
            }
            let followed = if marked {
                self.marked_followed(index_of(entity))
            } else {
                self.predicted_archetype(archetype) || self.hooks.born.has(entity)
            };
            if followed {
                self.rollback.dead_open.insert(index_of(entity));
                self.rollback.deaths.push_back(Labelled {
                    label: OPEN,
                    item: Death { entity, archetype },
                });
            } else {
                // Its values leave the graveyard at the judgement of the change.
                self.note_drop(index_of(entity), false);
                // Held by the graveyard alone, which no longer wants it.
                let _given = self.release_index(entity.raw().index());
            }
        }
        // Which entities the application follows, judged before any record is kept: one
        // followed now, one that died followed in the application (its records before its
        // death are of an entity followed), one that lost a type `predicted` (the archetype it
        // left carried it).
        // Empty between two calls: each call clears only the bits it set.
        let mut here = mem::take(&mut self.rollback.followed_here);
        for record in records {
            let entity = record.entity();
            let index = index_of(entity);
            let lost_predicted = !marked
                && record.kind() == StructureKind::Remove
                && record
                    .key()
                    .is_some_and(|key| self.rollback.predicted_keys.contains(key.index()));
            if lost_predicted
                || self.rollback.dead_open.contains(index)
                || self.followed_now(entity)
            {
                here.insert(index);
            }
        }
        // The kind of the link the records `LinkTarget` that follow belong to.
        let mut link = None;
        for record in records {
            let entity = record.entity();
            let index = index_of(entity);
            let followed = here.contains(index);
            match record.kind() {
                StructureKind::Create => {
                    if followed {
                        self.keep_record(*record);
                    }
                }
                // A type rebuilt from others and not predicted (the links and the depth of the
                // hierarchy) is given back by its keeper, from what the going back gives back:
                // never taken off nor given again by a record.
                // Its value, taken by the graveyard, is never given back: it leaves.
                StructureKind::Remove if self.rebuilt(record) => {
                    if let Some(key) = record.key() {
                        self.judge_later(key);
                    }
                    self.note_drop(index, true);
                }
                StructureKind::Add if self.rebuilt(record) => {}
                StructureKind::Add => {
                    if followed {
                        self.keep_record(*record);
                    }
                }
                StructureKind::Remove => {
                    if let Some(key) = record.key() {
                        self.judge_later(key);
                    }
                    if let Some(key) = record.key()
                        && let Some(Some(photo)) = self.cells.rollback.photos.get(key.index())
                        && let Some(mut photo) = photo.try_mut(&self.cells.rollback.bytes)
                    {
                        photo.left(entity, followed);
                    }
                    if followed {
                        self.keep_record(*record);
                    } else {
                        // Not followed in this application: every value it left with in it
                        // leaves the graveyard at the judgement.
                        self.note_drop(index, false);
                    }
                }
                StructureKind::Destroy => {
                    // Kept by the graveyard: its death taken by this call or by a change an
                    // observer made before it was told (the keeper of the hierarchy is told
                    // first, and its own changes reach here before this record).
                    let kept = self.rollback.dead_open.contains(index);
                    // Followed before it left: a row in the shadow of a type `predicted` (scope
                    // `all`), or followed by its switch (scope `marked`).
                    let was_followed = kept
                        || if marked {
                            self.marked_followed(index)
                        } else {
                            self.hooks.born.has(entity)
                                || self.cells.rollback.photos.iter().flatten().any(|photo| {
                                    photo.try_borrow().is_ok_and(|photo| photo.holds(index))
                                })
                        };
                    for photo in self.cells.rollback.photos.iter().flatten() {
                        if let Some(mut photo) = photo.try_mut(&self.cells.rollback.bytes) {
                            photo.left(entity, kept);
                        }
                    }
                    self.rollback.on.remove(index);
                    if let Ok(mut followed) = self.cells.rollback.followed.try_borrow_mut() {
                        followed.remove(index);
                    }
                    if kept {
                        self.keep_record(*record);
                    } else if was_followed
                        && !self.cells.entities().is_ok_and(|e| e.is_held(entity))
                    {
                        // Its rows went elsewhere (another world): no going back can bring it
                        // back, so none goes past this step.
                        self.rollback.left_whole_pending = true;
                    }
                }
                // The stores of pairs keep the links (`links`); a link of a type not predicted that
                // destroys its source with its target is passed by no going back once made on an
                // entity followed: undoing the birth of the target takes the target alone, never
                // its sources.
                kind @ (StructureKind::Relate
                | StructureKind::Unrelate
                | StructureKind::LinkTarget) => {
                    if kind != StructureKind::LinkTarget {
                        link = Some(kind);
                    }
                    if followed {
                        self.note_followed_end(index);
                    }
                    if self.link_left_whole(record, link, followed) {
                        self.rollback.left_whole_pending = true;
                    }
                }
                StructureKind::Replace => {}
            }
        }
        for record in records {
            here.remove(index_of(record.entity()));
        }
        self.rollback.followed_here = here;
    }

    /// Whether the end of a link (`link`) is one no going back passes: an end `followed` of a
    /// link made, whose type destroys its source with its target and is not predicted.
    fn link_left_whole(
        &self,
        record: &StructureRecord,
        link: Option<StructureKind>,
        followed: bool,
    ) -> bool {
        followed
            && link == Some(StructureKind::Relate)
            && record.key().is_some_and(|key| {
                self.cells.relation_rules.of(key)
                    == crate::registry::decl::OnTargetDestroyed::DestroySource
                    && self.cells.types.decl(key).is_ok_and(|decl| !decl.predicted)
            })
    }

    /// Whether the type the record names is rebuilt from others by its keeper and not predicted.
    fn rebuilt(&self, record: &StructureRecord) -> bool {
        record.key().is_some_and(|key| {
            self.cells.types.decl(key).is_ok_and(|decl| {
                matches!(decl.role, crate::registry::decl::Role::Derived) && !decl.predicted
            })
        })
    }

    /// Keeps a record of an entity followed, open until the photo of its step closes it. What a going
    /// back tells of each change it undoes has its place from here on: it allocates nothing, however
    /// far it goes.
    fn keep_record(&mut self, record: StructureRecord) {
        let state = &mut self.rollback;
        state.structure.push_back(Labelled {
            label: OPEN,
            item: record,
        });
        let places = state.structure.capacity();
        if state.records.capacity() < places {
            state.records.reserve_exact(places);
        }
    }
}
