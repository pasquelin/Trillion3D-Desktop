//! The photo of the resources `predicted` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75 point 13):
//! for each, a shadow (its value at the last photo) and, for each step whose version moved, its
//! old value, all copied by the function its declaration keeps (`ResourceDecl::predicted_with`)
//! into reserves of the same capacity taken when the window opens: a step copies without
//! allocation.

use core::any::Any;
use std::collections::VecDeque;

use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::resource::{ResourceCopy, ResourceKey};

/// A reserve: one value of the resource, of the capacity of the resource when the window opened.
type Reserve = Box<dyn Any + Send + Sync>;

/// The photo of one resource `predicted`.
pub(crate) struct ResourcePhoto {
    key: ResourceKey,
    copy: ResourceCopy,
    /// Its value at the last photo.
    shadow: Reserve,
    /// `(label, old value)` of each step whose version moved, oldest first.
    kept: VecDeque<(u64, Reserve)>,
    /// The reserves not in use.
    spare: Vec<Reserve>,
    /// The version under the last photo of the resource: a write at the version of the photo
    /// is read again by the next one, never lost; `None` reads it at the next photo.
    since: Option<u64>,
}

impl ResourcePhoto {
    /// Drops the old values of the labels at or under `floor`, their reserves kept.
    pub(crate) fn drop_through(&mut self, floor: u64) {
        while self.kept.front().is_some_and(|(label, _)| *label <= floor) {
            if let Some((_, reserve)) = self.kept.pop_front() {
                self.spare.push(reserve);
            }
        }
    }

    /// The bytes the old values kept hold, by their count: a reserve counted as one pointer,
    /// what the resource holds beside being reserved once.
    pub(crate) fn kept_bytes(&self) -> u64 {
        u64::try_from(self.kept.len().saturating_mul(size_of::<(u64, Reserve)>()))
            .unwrap_or(u64::MAX)
    }

    /// The bytes their room holds.
    pub(crate) fn room_bytes(&self) -> u64 {
        u64::try_from(
            self.kept
                .capacity()
                .saturating_add(self.spare.capacity())
                .saturating_mul(size_of::<(u64, Reserve)>()),
        )
        .unwrap_or(u64::MAX)
    }
}

impl World {
    /// The photo of each resource `predicted` the world holds, taken when the window opens:
    /// its shadow, and one reserve per step of the window, each made by the copy of its
    /// declaration.
    pub(crate) fn open_resource_photos(&mut self) -> Result<(), EcsError> {
        let mut photos = Vec::new();
        let resources = self.cells.types.resources();
        let reserves = usize::try_from(self.rollback.window)
            .unwrap_or(0)
            .saturating_add(1);
        for key in resources.keys() {
            let Some(decl) = resources.decl(key) else {
                continue;
            };
            let Some(copy) = decl.photo_copy() else {
                continue;
            };
            let mut made = Vec::with_capacity(reserves.saturating_add(1));
            let held = self
                .cells
                .with_resource_any(decl.value_type(), &mut |value| {
                    for _ in 0..=reserves {
                        if let Some(reserve) = copy(value, None) {
                            made.push(reserve);
                        }
                    }
                });
            if !held {
                continue;
            }
            let Some(shadow) = made.pop() else {
                continue;
            };
            photos.push(ResourcePhoto {
                key,
                copy,
                shadow,
                kept: VecDeque::with_capacity(reserves),
                spare: made,
                since: self.version.checked_sub(1),
            });
        }
        self.rollback.resources = photos;
        Ok(())
    }

    /// The photo of the resources of a step: each resource whose version moved since the last
    /// photo keeps its old value, from the shadow, under `label`, and the shadow takes its value
    /// now. A resource that did not move costs one read.
    pub(crate) fn capture_resources(&mut self, label: u64) -> Result<(), EcsError> {
        let resources = self.cells.types.resources();
        for photo in &mut self.rollback.resources {
            let version = self.cells.resources.version(photo.key);
            if photo.since.is_some_and(|since| version <= since) {
                continue;
            }
            let Some(decl) = resources.decl(photo.key) else {
                continue;
            };
            let mut old = match photo.spare.pop() {
                Some(reserve) => reserve,
                // Past the reserves of the window (a label added to without a step between):
                // one more, made from the shadow.
                None => (photo.copy)(&*photo.shadow, None).ok_or(EcsError::WrongType)?,
            };
            let copy = photo.copy;
            copy(&*photo.shadow, Some(&mut *old));
            let shadow = &mut photo.shadow;
            self.cells
                .with_resource_any(decl.value_type(), &mut |value| {
                    copy(value, Some(&mut **shadow));
                });
            match photo.kept.back() {
                // A step photographed again under its label keeps its oldest value.
                Some((last, _)) if *last == label => photo.spare.push(old),
                _ => photo.kept.push_back((label, old)),
            }
            photo.since = self.version.checked_sub(1);
        }
        Ok(())
    }

    /// Gives back the old value of each resource kept under `label`, the shadow taking it too;
    /// returns how many were given back. A resource given back is written at the version of the
    /// world (its key of the generator follows a seed given back).
    pub(crate) fn undo_resources(&mut self, label: u64) -> Result<u32, EcsError> {
        let resources = self.cells.types.resources();
        let mut given = 0_u32;
        let version = self.version;
        for photo in &mut self.rollback.resources {
            if photo.kept.back().is_none_or(|(last, _)| *last != label) {
                continue;
            }
            let Some((_, old)) = photo.kept.pop_back() else {
                continue;
            };
            let Some(decl) = resources.decl(photo.key) else {
                photo.spare.push(old);
                continue;
            };
            let copy = photo.copy;
            let written =
                self.cells
                    .with_resource_any_mut(decl.value_type(), version, &mut |value| {
                        copy(&*old, Some(value));
                    });
            copy(&*old, Some(&mut *photo.shadow));
            photo.spare.push(old);
            if written {
                given = given.saturating_add(1);
            }
        }
        Ok(given)
    }

    /// After a going back, each photo of a resource takes the version of its resource now, so
    /// that what was given back is not taken for a change of the next step.
    pub(crate) fn rebase_resources(&mut self) {
        let since = self.version.checked_sub(1);
        for photo in &mut self.rollback.resources {
            photo.since = since;
        }
    }

    /// The newest label of the photos of the resources, if any.
    pub(crate) fn newest_resource_label(&self) -> Option<u64> {
        self.rollback
            .resources
            .iter()
            .filter_map(|photo| photo.kept.back().map(|(label, _)| *label))
            .max()
    }
}
