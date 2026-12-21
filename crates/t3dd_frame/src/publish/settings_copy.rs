//! The copy, at extraction, of the sets of settings the preparation of the render reads
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.9 and §14): the preparation runs
//! while the simulation plays the next step, so it never reads the copies of the world; at
//! each step's extraction, the sets it declares whose version advanced are copied into the
//! slot, and only those, each with the version it holds. It keeps its former copy of the
//! others.
//!
//! Nothing is read when no copy of the world changed: one atomic read of the world
//! (`World::settings_changed_at`) per step. A set copied is written field by field into the
//! slot's own copy, made once per slot and set: no allocation for a set of numbers, nor for a
//! setting per key while its keys are no more than the room the slot's copy holds (it is
//! copied whole, into its own room); but each text or list of a set that advanced is copied anew. A
//! copy that fails is counted, said, and tried again at the next step. A slot a stage that may
//! skip steps does not read gives its copies to the next slot that stage reads
//! (`SlotSettings::carry_from`): a setting is never lost because an image skipped a step.

use t3dd_ecs::World;
use t3dd_ecs::change::WorldVersion;
use t3dd_settings::{FieldIndex, SettingSetDecl, SettingSetValue};

/// The sets of settings a slot carries to the preparation of the render: one copy per set it
/// declared, and the version of the world's copy it holds when it advanced in this slot.
#[derive(Default)]
pub struct SlotSettings {
    copies: Vec<Option<Box<dyn SettingSetValue>>>,
    versions: Vec<Option<WorldVersion>>,
    /// Whether the extraction copied a set since the step before closed: the step changed what
    /// the render reads.
    copied_in_step: bool,
}

impl core::fmt::Debug for SlotSettings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SlotSettings")
            .field("sets", &self.copies.len())
            .field("versions", &self.versions)
            .field("copied_in_step", &self.copied_in_step)
            .finish()
    }
}

/// A copy of a set of settings that could not be written: the field of the set whose value
/// the copy refused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CopyRefused {
    /// The domain of the set.
    pub set: &'static str,
    /// The rank of the field among the settings of the set.
    pub field: usize,
}

impl SlotSettings {
    /// The copy of the set of rank `rank` among those the preparation declared, when it
    /// advanced in this slot, and the version of the world's copy it holds; `None` otherwise:
    /// the preparation keeps its former copy. A consumer takes it only past the version it
    /// holds: a slot taken back for a stage that may skip keeps its copies, which a stage that
    /// read a newer one already passed.
    pub fn advanced(&self, rank: usize) -> Option<(WorldVersion, &dyn SettingSetValue)> {
        let version = self.versions.get(rank).copied().flatten()?;
        Some((version, self.copies.get(rank)?.as_deref()?))
    }

    /// Whether any set advanced in this slot.
    pub fn any_advanced(&self) -> bool {
        self.versions.iter().any(Option::is_some)
    }

    /// Takes the copies of `skipped`, a slot the stage that reads this one skips, that are
    /// newer than those of this slot: the steps are in order, so this slot's own copy wins
    /// over an older one. Costs nothing when `skipped` holds no copy.
    ///
    /// # Errors
    ///
    /// `CopyRefused` when a field of a copy cannot be written: the copies before it are
    /// taken.
    pub fn carry_from(&mut self, skipped: &SlotSettings) -> Result<(), CopyRefused> {
        if !skipped.any_advanced() {
            return Ok(());
        }
        let wanted = skipped.copies.len();
        self.make_room(wanted);
        for (rank, version) in skipped.versions.iter().enumerate() {
            let (Some(version), Some(Some(copy))) = (*version, skipped.copies.get(rank)) else {
                continue;
            };
            if self.versions[rank].is_some_and(|held| held >= version) {
                continue;
            }
            copy_into(copy.as_ref(), &mut self.copies[rank])
                .inspect_err(|refused| say_refused(*refused))?;
            self.versions[rank] = Some(version);
        }
        Ok(())
    }

    /// Advances the set of rank `rank` to a copy of `set` at `version`: what the tests of the
    /// ring use to give a slot copies of the settings of the render.
    #[cfg(test)]
    pub(crate) fn advance_for_tests(
        &mut self,
        rank: usize,
        version: WorldVersion,
        set: &dyn SettingSetValue,
    ) {
        self.make_room(rank + 1);
        if let Some(into) = self.copies.get_mut(rank) {
            assert!(copy_into(set, into).is_ok(), "the copy is made");
        }
        if let Some(held) = self.versions.get_mut(rank) {
            *held = Some(version);
        }
    }

    /// A box for each set `like` has one for, none advanced: for a slot of a ring that replaces
    /// the one `like` belongs to, off the frame, so that no image after it makes one (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
    /// amendment 38 point 15 (d)).
    pub(crate) fn make_boxes_like(&mut self, like: &SlotSettings) {
        self.make_room(like.copies.len());
        for (into, copy) in self.copies.iter_mut().zip(&like.copies) {
            if into.is_none()
                && let Some(copy) = copy
            {
                *into = Some(copy.clone_set());
            }
        }
    }

    /// Room for `wanted` sets: made once per slot.
    fn make_room(&mut self, wanted: usize) {
        if self.copies.len() < wanted {
            self.copies.resize_with(wanted, || None);
            self.versions.resize(wanted, None);
        }
    }

    /// Starts again with nothing advanced, the copies kept: when a lot of steps takes a free
    /// slot.
    #[inline]
    pub fn restart(&mut self) {
        self.versions.iter_mut().for_each(|version| *version = None);
        self.copied_in_step = false;
    }

    /// Whether the extraction copied a set since the last call: read once per step, when the
    /// step closes.
    #[inline]
    pub(crate) fn take_copied_in_step(&mut self) -> bool {
        core::mem::take(&mut self.copied_in_step)
    }
}

/// What the extraction of a track remembers of the sets the preparation of the render reads:
/// the sets, in the order the preparation declared them, the version of the world's copy last
/// copied of each, the version of the copies of the world last seen whole, and the copies that
/// failed.
pub struct SettingsExtraction {
    sets: Vec<&'static SettingSetDecl>,
    copied: Vec<Option<WorldVersion>>,
    seen: Option<WorldVersion>,
    refused: u64,
}

impl SettingsExtraction {
    /// The extraction of `sets`, the sets the preparation of the render declares it reads,
    /// in their order: none copied yet. Off the frame.
    pub fn new(sets: &[&'static SettingSetDecl]) -> Self {
        Self {
            sets: sets.to_vec(),
            copied: vec![None; sets.len()],
            seen: None,
            refused: 0,
        }
    }

    /// The sets, in their order.
    pub fn sets(&self) -> &[&'static SettingSetDecl] {
        &self.sets
    }

    /// The copies that could not be written since the extraction was made: each is tried
    /// again at the next step.
    pub fn refused(&self) -> u64 {
        self.refused
    }

    /// At the extraction of a step, into `slot`: each set whose copy in `world` advanced since
    /// it was last copied, written into the slot with its version; nothing when no copy of the
    /// world changed. A set the world does not read is never copied. Gives the count copied.
    /// The first copy of a set in a slot makes its box: once per slot and set. The copies of
    /// the world count as seen only once every copy wanted is written: a copy refused, counted
    /// and said, is tried again at the next step.
    pub fn extract(&mut self, world: &World, slot: &mut SlotSettings) -> usize {
        let changed_at = world.settings_changed_at();
        if self.seen.is_some_and(|seen| changed_at <= seen) {
            return 0;
        }
        slot.make_room(self.sets.len());
        let mut copied = 0;
        let mut whole = true;
        for (rank, (set, last)) in self.sets.iter().zip(&mut self.copied).enumerate() {
            let Ok(version) = world.settings_version(set) else {
                // The copies are being written: seen at the next step.
                whole = false;
                continue;
            };
            let Some(version) = version else {
                continue;
            };
            if last.is_some_and(|last| version <= last) {
                continue;
            }
            let into = &mut slot.copies[rank];
            let mut written = Ok(());
            let read = world.with_settings(set, &mut |copy, _| written = copy_into(copy, into));
            match (read, written) {
                (Ok(true), Ok(())) => {
                    *last = Some(version);
                    slot.versions[rank] = Some(version);
                    copied += 1;
                }
                (Ok(false), _) => {}
                (Err(_), _) => whole = false,
                (Ok(true), Err(refused)) => {
                    whole = false;
                    self.refused = self.refused.saturating_add(1);
                    say_refused(refused);
                }
            }
        }
        if whole {
            self.seen = Some(changed_at);
        }
        slot.copied_in_step |= copied > 0;
        copied
    }
}

/// Says a copy refused, off the common path: the extraction tries it again at the next step.
#[cold]
#[inline(never)]
fn say_refused(refused: CopyRefused) {
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        "the copy of the set of settings {} for the render refused its field {}",
        refused.set,
        refused.field
    );
}

/// Writes every field of `copy` into `into`, made from `copy` the first time. A setting per
/// key, which reads and writes by rank do not reach, is written whole, every key, into the
/// room the slot's copy holds: no allocation while its keys are no more than that room.
fn copy_into(
    copy: &dyn SettingSetValue,
    into: &mut Option<Box<dyn SettingSetValue>>,
) -> Result<(), CopyRefused> {
    let Some(into) = into else {
        *into = Some(copy.clone_set());
        return Ok(());
    };
    let decl = copy.decl();
    for (field, setting) in decl.settings.iter().enumerate() {
        let refused = CopyRefused {
            set: decl.domain,
            field,
        };
        if setting.keys.is_some() {
            let (Some(from), Some(to)) = (copy.field(field), into.field_mut(field)) else {
                return Err(refused);
            };
            to.set_from(from).map_err(|_| refused)?;
            continue;
        }
        let index = u16::try_from(field).map_err(|_| refused)?;
        into.write(FieldIndex(index), &copy.read(FieldIndex(index)))
            .map_err(|_| refused)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{KeyedSetting, SettingValue};

    use super::*;
    use crate::settings::FrameFamilyBudgets;

    #[test]
    fn each_copy_carries_the_values_per_key() {
        let field = FrameFamilyBudgets::BUDGET_PERMILLE.field;
        let mut set = FrameFamilyBudgets {
            budget_permille: KeyedSetting::new(100),
        };
        for key in 0..3 {
            assert_eq!(
                set.write_keyed(field, key, &SettingValue::Unsigned(100)),
                Ok(())
            );
        }
        let mut into = None;
        assert_eq!(copy_into(&set, &mut into), Ok(()));
        assert_eq!(
            set.write_keyed(field, 1, &SettingValue::Unsigned(250)),
            Ok(())
        );
        assert_eq!(copy_into(&set, &mut into), Ok(()));
        let Some(into) = into else {
            panic!("the copy is made");
        };
        assert_eq!(into.read_keyed(field, 1), SettingValue::Unsigned(250));
        assert_eq!(into.read_keyed(field, 2), SettingValue::Unsigned(100));
    }
}
