//! What the going back keeps of the links between entities (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.18, `020-decoupage-en-lots.md` precision 75
//! point 16): while the window is open, each store of pairs notes the pairs it makes, undoes,
//! gives another payload or leaves dangling, each with the place it had in the two rings of its
//! ends, so that undoing them from the newest gives back the same links in the same order.
//!
//! A change is *open* until the photo of its step closes it under the label of the step. It is
//! judged at the end of the change of the world it belongs to (`World::judge_links`): for a type
//! `predicted`, it stays when one of its ends is followed; for any other type it stays only when
//! it undid a pair of an entity followed that died, since that entity comes back whole. The
//! payload is moved, never copied; the room is kept from one step to the next.

use core::any::Any;
use std::collections::VecDeque;

use super::RollbackReport;
use super::grave::OPEN;
use crate::entity::EntityHandle;
use crate::entity::observer::{StructureKind, StructureRecord};
use crate::entity::world::{World, index_of, link_records};
use crate::registry::decl::{OnTargetDestroyed, RelationTargets};
use crate::registry::error::{BorrowNow, EcsError};

/// The place of a pair in a ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// The last of the ring.
    End,
    /// Before the pair whose other end is this one; the count tells apart the pairs of a source
    /// kept with a dangling target.
    Before(EntityHandle, u32),
}

/// One change of a pair.
#[derive(Debug)]
pub(crate) enum LinkOp<T> {
    /// The pair was made.
    Made,
    /// The pair was undone: its payload, and its places.
    Undone {
        payload: T,
        of_source: Place,
        of_target: Place,
    },
    /// The payload was replaced: the old one, and its place when its order changed.
    Replaced {
        payload: T,
        of_target: Option<Place>,
    },
    /// The target was destroyed and the pair kept without it: which of the pairs of its source
    /// without a target it is, and its place.
    LeftDangling { before: u32, of_target: Place },
}

/// A change kept; `op` is none once it is judged of no use.
struct Kept<T> {
    label: u64,
    source: EntityHandle,
    target: EntityHandle,
    op: Option<LinkOp<T>>,
}

/// The changes of one store of pairs.
pub(crate) struct Links<T> {
    /// Whether the store notes its changes.
    pub(crate) open: bool,
    /// The changes, oldest first.
    kept: VecDeque<Kept<T>>,
    /// The changes before this place are judged.
    judged: usize,
}

impl<T> Default for Links<T> {
    fn default() -> Self {
        Self {
            open: false,
            kept: VecDeque::new(),
            judged: 0,
        }
    }
}

impl<T> Links<T> {
    /// Notes a change, open.
    pub(crate) fn push(&mut self, source: EntityHandle, target: EntityHandle, op: LinkOp<T>) {
        self.kept.push_back(Kept {
            label: OPEN,
            source,
            target,
            op: Some(op),
        });
    }

    /// Takes the newest change kept under `label`.
    pub(crate) fn pop(&mut self, label: u64) -> Option<(EntityHandle, EntityHandle, LinkOp<T>)> {
        while let Some(kept) = self.kept.pop_back_if(|kept| kept.label == label) {
            self.judged = self.judged.min(self.kept.len());
            if let Some(op) = kept.op {
                return Some((kept.source, kept.target, op));
            }
        }
        None
    }
}

/// The changes of a store of pairs, without the type of its payload.
pub(crate) trait LinkJournal {
    /// Notes the changes from now on, or no more; what is noted stays.
    fn note(&mut self, open: bool);
    /// Whether a change is not judged yet.
    fn to_judge(&self) -> bool;
    /// Judges the changes since the last judgement: one `keep` refuses, given its ends and
    /// whether it undid a pair, goes. With `paired`, a pair undone and the pair its source made
    /// right after, which replaced it, stay or go together.
    fn judge(&mut self, paired: bool, keep: &dyn Fn(EntityHandle, EntityHandle, bool) -> bool);
    /// Closes the open changes under `label`, those judged of no use gone.
    fn settle(&mut self, label: u64);
    /// The newest label, if any.
    fn newest(&self) -> Option<u64>;
    /// Drops the changes of the labels at or under `floor`.
    fn drop_through(&mut self, floor: u64);
    /// Drops everything, the room kept.
    fn clear(&mut self);
    /// The bytes the changes hold, by their count, and by their room.
    fn sizes(&self) -> (u64, u64);
}

impl<T: Any> LinkJournal for Links<T> {
    fn note(&mut self, open: bool) {
        self.open = open;
    }

    fn to_judge(&self) -> bool {
        self.judged < self.kept.len()
    }

    fn judge(&mut self, paired: bool, keep: &dyn Fn(EntityHandle, EntityHandle, bool) -> bool) {
        let mut at = self.judged;
        while let Some(kept) = self.kept.get(at) {
            let asked = |kept: &Kept<T>| {
                let undid = matches!(
                    kept.op,
                    Some(LinkOp::Undone { .. } | LinkOp::LeftDangling { .. })
                );
                keep(kept.source, kept.target, undid)
            };
            let replacing = self.kept.get(at + 1).filter(|next| {
                paired
                    && matches!(kept.op, Some(LinkOp::Undone { .. }))
                    && matches!(next.op, Some(LinkOp::Made))
                    && next.source == kept.source
            });
            let stays = asked(kept) || replacing.is_some_and(asked);
            let next = at + 1 + usize::from(replacing.is_some());
            if !stays {
                for kept in self.kept.range_mut(at..next) {
                    kept.op = None;
                }
            }
            at = next;
        }
        self.judged = self.kept.len();
    }

    fn settle(&mut self, label: u64) {
        let open = self
            .kept
            .iter()
            .rev()
            .take_while(|kept| kept.label == OPEN)
            .count();
        let start = self.kept.len() - open;
        let mut to = start;
        for from in start..self.kept.len() {
            if self.kept.get(from).is_some_and(|kept| kept.op.is_some()) {
                self.kept.swap(to, from);
                if let Some(kept) = self.kept.get_mut(to) {
                    kept.label = label;
                }
                to += 1;
            }
        }
        self.kept.truncate(to);
        self.judged = to;
    }

    fn newest(&self) -> Option<u64> {
        self.kept.back().map(|kept| kept.label)
    }

    fn drop_through(&mut self, floor: u64) {
        while self
            .kept
            .pop_front_if(|kept| kept.label != OPEN && kept.label <= floor)
            .is_some()
        {
            self.judged = self.judged.saturating_sub(1);
        }
    }

    fn clear(&mut self) {
        self.kept.clear();
        self.judged = 0;
    }

    fn sizes(&self) -> (u64, u64) {
        let bytes = |count: usize| {
            u64::try_from(count.saturating_mul(size_of::<Kept<T>>())).unwrap_or(u64::MAX)
        };
        (bytes(self.kept.len()), bytes(self.kept.capacity()))
    }
}

/// What undoing the links of a step reads of the world and of the type.
pub(crate) struct LinkUndo<'a> {
    /// Whether an entity is in the world.
    pub(crate) live: &'a dyn Fn(EntityHandle) -> bool,
    /// How many targets a source has.
    pub(crate) targets: RelationTargets,
    /// Whether an entity gone is one whose birth this step undid: its pairs went with it.
    pub(crate) never_born: &'a dyn Fn(EntityHandle) -> bool,
    /// Whether a pair stays, without its target, when its target is destroyed.
    pub(crate) dangles: bool,
    /// The key of order of a payload, for an ordered link.
    pub(crate) order_of: Option<fn(&dyn Any) -> Option<u32>>,
}

impl World {
    /// Every store of pairs notes its changes from now on: the window opens.
    pub(crate) fn open_links(&mut self) -> Result<(), EcsError> {
        let types = self.cells.types.clone();
        let mut keys = core::mem::take(&mut self.rollback.link_keys);
        keys.clear();
        for key in types.keys() {
            if types.decl(key)?.relation.is_some() {
                keys.push(key);
            }
        }
        self.rollback.link_keys = keys;
        self.note_links(true)
    }

    /// The stores of pairs note no change more, and forget those they noted: the window closes.
    pub(crate) fn close_links(&mut self) -> Result<(), EcsError> {
        self.note_links(false)?;
        for &key in &self.rollback.link_keys {
            self.cells.pairs(key)?.exclusive()?.journal_mut().clear();
        }
        self.rollback.link_keys.clear();
        Ok(())
    }

    /// Whether the stores of pairs note their changes: not while a going back makes them.
    pub(crate) fn note_links(&self, open: bool) -> Result<(), EcsError> {
        for &key in &self.rollback.link_keys {
            self.cells.pairs(key)?.exclusive()?.journal_mut().note(open);
        }
        Ok(())
    }

    /// Notes `index`, an end of a link that a change made or undid, as followed in that change:
    /// it may no longer be when the change is over. In a going back, an entity whose birth the
    /// step undone takes away.
    pub(crate) fn note_followed_end(&mut self, index: usize) {
        let state = &mut self.rollback;
        if !state.link_ends.contains(index) {
            state.link_ends.insert(index);
            state.link_ends_noted.push(index);
        }
    }

    /// Judges the changes of links noted since the last judgement: at the end of each change of
    /// the world, and before the photo of a step closes them (a payload replaced tells no
    /// observer). A store borrowed elsewhere is judged with the next change.
    pub(crate) fn judge_links(&mut self) {
        for &key in &self.rollback.link_keys {
            let Ok(mut pairs) = self
                .cells
                .pairs(key)
                .and_then(|cell| cell.try_borrow_mut().map_err(|_| EcsError::Busy))
            else {
                continue;
            };
            let journal = pairs.journal_mut();
            if !journal.to_judge() {
                continue;
            }
            let predicted = self.cells.types.decl(key).is_ok_and(|decl| decl.predicted);
            let died = |end: EntityHandle| self.rollback.dead_open.contains(index_of(end));
            let followed = |end: EntityHandle| {
                died(end)
                    || self.rollback.link_ends.contains(index_of(end))
                    || self.followed_now(end)
            };
            journal.judge(predicted, &|source, target, undid| {
                if predicted {
                    followed(source) || followed(target)
                } else {
                    undid && (died(source) || died(target))
                }
            });
        }
        self.forget_link_ends();
    }

    /// Closes under `label` the changes of links of the step.
    pub(crate) fn settle_links(&mut self, label: u64) -> Result<(), EcsError> {
        self.judge_links();
        for &key in &self.rollback.link_keys {
            self.cells
                .pairs(key)?
                .exclusive()?
                .journal_mut()
                .settle(label);
        }
        Ok(())
    }

    /// Drops the changes of links of the labels at or under `floor`.
    pub(crate) fn drop_links_through(&self, floor: u64) -> Result<(), EcsError> {
        for &key in &self.rollback.link_keys {
            self.cells
                .pairs(key)?
                .exclusive()?
                .journal_mut()
                .drop_through(floor);
        }
        Ok(())
    }

    /// The newest label of the changes of links, if any.
    pub(crate) fn newest_link_label(&self) -> Option<u64> {
        self.rollback
            .link_keys
            .iter()
            .filter_map(|key| {
                self.cells
                    .pairs(*key)
                    .ok()?
                    .shared()
                    .ok()?
                    .journal()
                    .newest()
            })
            .filter(|label| *label != OPEN)
            .max()
    }

    /// The bytes the changes of links hold, by their count, and by their room.
    pub(crate) fn link_bytes(&self) -> (u64, u64) {
        self.rollback
            .link_keys
            .iter()
            .filter_map(|key| {
                Some(
                    self.cells
                        .pairs(*key)
                        .ok()?
                        .shared()
                        .ok()?
                        .journal()
                        .sizes(),
                )
            })
            .fold((0, 0), |(kept, room), (more, wider)| {
                (kept.saturating_add(more), room.saturating_add(wider))
            })
    }

    /// Undoes the links of the step `label`, once its structure is undone: every entity it
    /// brings back is there, every one it takes away is gone with its links.
    pub(crate) fn undo_links(
        &mut self,
        label: u64,
        report: &mut RollbackReport,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let cells = &self.cells;
        let entities = cells.entities()?;
        let live = |end: EntityHandle| entities.locate(end).is_ok();
        let never_born = |end: EntityHandle| self.rollback.link_ends.contains(index_of(end));
        for &key in &self.rollback.link_keys {
            let decl = cells.types.decl(key)?;
            let Some(relation) = decl.relation else {
                continue;
            };
            let cx = LinkUndo {
                live: &live,
                targets: relation.targets,
                dangles: cells.relation_rules.of(key) == OnTargetDestroyed::KeepDangling,
                never_born: &never_born,
                order_of: decl.ops().order_of,
            };
            let undone = cells.pairs(key)?.exclusive()?.undo_links(
                label,
                &cx,
                &mut |source, target, made| {
                    let kind = if made {
                        StructureKind::Relate
                    } else {
                        StructureKind::Unrelate
                    };
                    records.extend(link_records(source, target, key, kind));
                },
            );
            if undone > 0 {
                cells.stores.raise_type_version(key, self.version);
                report.links = report.links.saturating_add(undone);
            }
        }
        drop(entities);
        self.forget_link_ends();
        Ok(())
    }

    /// Forgets the ends noted (`note_followed_end`), one by one.
    fn forget_link_ends(&mut self) {
        let state = &mut self.rollback;
        for &index in &state.link_ends_noted {
            state.link_ends.remove(index);
        }
        state.link_ends_noted.clear();
    }
}
