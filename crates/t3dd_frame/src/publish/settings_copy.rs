//! The copy, at extraction, of the sets of settings the preparation of the render reads
//! (`docs/design/frame.md` §3.9, `reglages.md` §3.9 and §14): the preparation runs while the
//! simulation plays the next step, so it never reads the copies of the world; at each step's
//! extraction, the sets it declares whose version advanced are copied into the slot, and only
//! those. It keeps its former copy of the others.
//!
//! Nothing is read when no copy of the world changed: one atomic read of the world
//! (`World::settings_changed_at`) per step. A set copied is written field by field into the
//! slot's own copy, made once per slot and set: no allocation but for a text that changed.

use t3dd_ecs::World;
use t3dd_ecs::change::WorldVersion;
use t3dd_settings::{FieldIndex, SettingSetDecl, SettingSetValue};

/// The sets of settings a slot carries to the preparation of the render: one copy per set it
/// declared, and whether the copy advanced in this slot.
#[derive(Default)]
pub struct SlotSettings {
    copies: Vec<Option<Box<dyn SettingSetValue>>>,
    advanced: Vec<bool>,
}

impl core::fmt::Debug for SlotSettings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SlotSettings")
            .field("sets", &self.copies.len())
            .field("advanced", &self.advanced)
            .finish()
    }
}

impl SlotSettings {
    /// The copy of the set of rank `rank` among those the preparation declared, when it
    /// advanced in this slot; `None` otherwise: the preparation keeps its former copy.
    pub fn advanced(&self, rank: usize) -> Option<&dyn SettingSetValue> {
        if self.advanced.get(rank).copied().unwrap_or(false) {
            self.copies.get(rank)?.as_deref()
        } else {
            None
        }
    }

    /// Whether any set advanced in this slot.
    pub fn any_advanced(&self) -> bool {
        self.advanced.iter().any(|advanced| *advanced)
    }

    /// Starts again with nothing advanced, the copies kept: when a lot of steps takes a free
    /// slot.
    #[inline]
    pub fn restart(&mut self) {
        self.advanced
            .iter_mut()
            .for_each(|advanced| *advanced = false);
    }
}

/// What the extraction of a track remembers of the sets the preparation of the render reads:
/// the sets, in the order the preparation declared them, the version of the world's copy last
/// copied of each, and the version of the copies of the world last seen.
pub struct SettingsExtraction {
    sets: Vec<&'static SettingSetDecl>,
    copied: Vec<Option<WorldVersion>>,
    seen: Option<WorldVersion>,
}

impl SettingsExtraction {
    /// The extraction of `sets`, the sets the preparation of the render declares it reads,
    /// in their order: none copied yet. Off the frame.
    pub fn new(sets: &[&'static SettingSetDecl]) -> Self {
        Self {
            sets: sets.to_vec(),
            copied: vec![None; sets.len()],
            seen: None,
        }
    }

    /// The sets, in their order.
    pub fn sets(&self) -> &[&'static SettingSetDecl] {
        &self.sets
    }

    /// At the extraction of a step, into `slot`: each set whose copy in `world` advanced since
    /// it was last copied, written into the slot and marked advanced; nothing when no copy of
    /// the world changed. A set the world does not read is never copied. Gives the count
    /// copied. The first copy of a set in a slot makes its box: once per slot and set.
    pub fn extract(&mut self, world: &World, slot: &mut SlotSettings) -> usize {
        let changed_at = world.settings_changed_at();
        if self.seen.is_some_and(|seen| changed_at <= seen) {
            return 0;
        }
        self.seen = Some(changed_at);
        let wanted = self.sets.len();
        if slot.copies.len() < wanted {
            slot.copies.resize_with(wanted, || None);
            slot.advanced.resize(wanted, false);
        }
        let mut copied = 0;
        for (rank, (set, last)) in self.sets.iter().zip(&mut self.copied).enumerate() {
            let Ok(Some(version)) = world.settings_version(set) else {
                continue;
            };
            if last.is_some_and(|last| version <= last) {
                continue;
            }
            let into = &mut slot.copies[rank];
            let written = world.with_settings(set, &mut |copy, _| copy_into(copy, into));
            if written.unwrap_or(false) {
                *last = Some(version);
                slot.advanced[rank] = true;
                copied += 1;
            }
        }
        copied
    }
}

/// Writes every field of `copy` into `into`, made from `copy` the first time.
fn copy_into(copy: &dyn SettingSetValue, into: &mut Option<Box<dyn SettingSetValue>>) {
    match into {
        Some(into) => {
            for field in 0..copy.decl().settings.len() {
                let field = FieldIndex(u16::try_from(field).unwrap_or(u16::MAX));
                // Both are copies of one set: a field always has the kind of the other's.
                let _ = into.write(field, &copy.read(field));
            }
        }
        None => *into = Some(copy.clone_set()),
    }
}
