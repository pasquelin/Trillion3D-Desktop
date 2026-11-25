//! The settings, seen from the world (docs/design/ecs.md §3.10; `reglages.md` §3.9): each set
//! a system of the world reads is a resource of the world, its published copy, placed when its
//! module is installed. A version of the settings is applied at step 1c of the step, in the
//! node of the boundary: the changed fields of each copy are written, the version of the
//! copies raised to the version of that node, which wakes the systems that read them, and the
//! former texts leave in the buffer, to be freed off the frame. No resolution and no lookup by
//! name there: the buffer is ranged by the rank of the set.

use core::sync::atomic::Ordering;

use t3dd_collections::FastMap;
use t3dd_settings::{
    FieldBits, PublishedCopies, SettingSetDecl, SettingSetValue, SettingsPublisher, TrackDelta,
};

use crate::entity::world::World;
use crate::registry::error::EcsError;

/// The copies of the settings of a world, by the rank of their set in the registry, with the
/// fields the last version applied changed and the version of each copy: changing one set
/// wakes only the systems that read it (amendment 23 point 7).
#[derive(Default)]
pub(crate) struct SettingsCopies {
    sets: Vec<Option<Box<dyn SettingSetValue>>>,
    changed: Vec<FieldBits>,
    versions: Vec<u64>,
    /// The rank of each copy by the address of its declaration: a reader finds its copy
    /// without a search, made once when the copies are installed.
    ranks: FastMap<usize, usize>,
}

impl SettingsCopies {
    /// The rank of the copy of `set`, if the world reads it.
    fn rank_of(&self, set: &'static SettingSetDecl) -> Option<usize> {
        self.ranks.get(&declaration_address(set)).copied()
    }
}

/// The address of a declaration of a set: what tells two sets apart.
fn declaration_address(set: &'static SettingSetDecl) -> usize {
    core::ptr::from_ref(set).addr()
}

impl SettingsPublisher for World {
    /// Step 1c: each changed field written into its copy, without allocation; the version of
    /// the copies raised to the version of the node.
    fn apply_delta(&mut self, delta: &mut TrackDelta) {
        let Ok(mut copies) = self.cells.settings.try_borrow_mut() else {
            // Read elsewhere: never inside the node of the boundary, an exclusive node; the
            // buffer stays, unapplied, and is applied at the next step.
            return;
        };
        let SettingsCopies {
            sets,
            changed,
            versions,
            ..
        } = &mut *copies;
        for bits in changed.iter_mut() {
            bits.clear();
        }
        let mut applied = false;
        for run in 0..delta.set_count() {
            let Some(at) = delta.set_rank(run) else {
                continue;
            };
            let (Some(Some(copy)), Some(bits)) = (sets.get_mut(at), changed.get_mut(at)) else {
                continue;
            };
            match delta.apply_set(run, &mut **copy, bits) {
                Ok(()) => {
                    applied = true;
                    if let Some(version) = versions.get_mut(at) {
                        *version = self.version;
                    }
                }
                // A set refused (a value out of the bounds of this build): said, never lost
                // in silence; the fields written before the refusal are marked changed.
                Err(_) => {
                    t3dd_journal::journal!(
                        warn,
                        "ecs",
                        "world.settings_refused: a set of settings could not be applied to the world"
                    );
                }
            }
        }
        if applied {
            self.cells
                .settings_version
                .fetch_max(self.version, Ordering::AcqRel);
        }
    }
}

impl World {
    /// Places the copies of the settings the world reads, ranged by the rank of their set:
    /// when the modules of the world are installed, out of a step.
    pub fn install_settings(&mut self, copies: PublishedCopies) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let sets = copies.into_sets();
        let changed = sets
            .iter()
            .map(|set| {
                FieldBits::for_fields(set.as_ref().map_or(0, |set| set.decl().settings.len()))
            })
            .collect();
        let ranks = sets
            .iter()
            .enumerate()
            .filter_map(|(at, set)| {
                set.as_ref()
                    .map(|set| (declaration_address(set.decl()), at))
            })
            .collect();
        *self
            .cells
            .settings
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)? = SettingsCopies {
            versions: vec![self.version; sets.len()],
            sets,
            changed,
            ranks,
        };
        self.cells
            .settings_version
            .fetch_max(self.version, Ordering::AcqRel);
        Ok(())
    }

    /// The version of the copy of the settings of `set`: the version of the node that last
    /// applied a change of it; `None` when the world does not read that set.
    pub fn settings_version(
        &self,
        set: &'static SettingSetDecl,
    ) -> Result<Option<crate::change::WorldVersion>, EcsError> {
        let copies = self
            .cells
            .settings
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        Ok(copies
            .rank_of(set)
            .and_then(|at| copies.versions.get(at))
            .map(|&version| crate::change::WorldVersion(version)))
    }

    /// Calls `f` with the copy of the settings of `set` and the fields the last version
    /// applied changed; `false` when the world does not read that set.
    pub fn with_settings(
        &self,
        set: &'static SettingSetDecl,
        f: &mut dyn FnMut(&dyn SettingSetValue, &FieldBits),
    ) -> Result<bool, EcsError> {
        let copies = self
            .cells
            .settings
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let found = copies.rank_of(set).and_then(|at| {
            let copy = copies.sets.get(at)?.as_deref()?;
            Some((copy, copies.changed.get(at)?))
        });
        match found {
            Some((copy, bits)) => {
                f(copy, bits);
                Ok(true)
            }
            None => Ok(false),
        }
    }
}
