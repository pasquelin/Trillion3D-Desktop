//! The settings of the checks of the declared accesses (`gpu.validate.*`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
//! §3.9 and §9; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` and `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): whether the check kept in the shipped game judges the
//! submissions and the share of the memory budget its records take, whether the strict verifier
//! replays them in development and what it reserves, how many accesses a pass declares, and
//! whether the validation of the API is asked. A device reads them at its opening, and
//! `gpu.validate.tracking` at each change too. Each default and each bound is written once, here.

use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::{SettingSetValue, Settings};

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::settings::memory::within;

/// Setting bound (gpu.validate.access_memory_permille): `reasoning:` a thousandth, the least
/// share of the budget that still holds records on a small card.
pub(crate) const ACCESS_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.validate.access_memory_permille): `reasoning:` a fifth of the budget, the
/// bound of the other tables of the device the budget shares (`gpu.table.memory_permille`).
pub(crate) const ACCESS_PERMILLE_HIGHEST: u32 = 200;
/// Setting bound (gpu.validate.max_subresources): `reasoning:` a thousand cases, a scene of tests.
pub(crate) const MAX_SUBRESOURCES_LOWEST: u32 = 1_024;
/// Setting bound (gpu.validate.max_subresources): `reasoning:` 64 Mi cases, 512 MiB of cases of 8
/// bytes, past which no host of development reserves.
pub(crate) const MAX_SUBRESOURCES_HIGHEST: u32 = 67_108_864;
/// Setting bound (gpu.validate.declared_per_pass): `reasoning:` one access, a pass that writes
/// its one target.
pub(crate) const DECLARED_PER_PASS_LOWEST: u32 = 1;
/// Setting bound (gpu.validate.declared_per_pass): `reasoning:` a thousand accesses, past which a
/// pass is a graph of its own.
pub(crate) const DECLARED_PER_PASS_HIGHEST: u32 = 1_024;
/// Setting bound (gpu.validate.background_passes): `reasoning:` one pass, a submission of one tape.
pub(crate) const BACKGROUND_PASSES_LOWEST: u32 = 1;
/// Setting bound (gpu.validate.background_passes): `reasoning:` 64 Ki passes, more than an image
/// holds, past which a background submission is to be cut.
pub(crate) const BACKGROUND_PASSES_HIGHEST: u32 = 65_536;
/// Setting bound (gpu.validate.error_ring): `reasoning:` sixteen faults, a few distinct ones.
pub(crate) const ERROR_RING_LOWEST: u32 = 16;
/// Setting bound (gpu.validate.error_ring): `reasoning:` 64 Ki faults, a long session of faults
/// all distinct.
pub(crate) const ERROR_RING_HIGHEST: u32 = 65_536;

/// The settings `gpu.validate.*` a device reads at its opening.
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "gpu.validate_settings", version = 1, default)]
#[settings(domain = "gpu.validate", group = none)]
pub struct GpuValidateSettings {
    /// Whether every submission is judged against the cuts it carries, the shipped game
    /// included: a forgotten or wrong cut between two declared accesses of one resource refuses
    /// the submission before any native call (`gpu.cut_missing`). Turned off, the missing cut is
    /// no longer seen, the table of the records is not reserved, and the opening says it in the
    /// journal (`gpu.validate.declared_accesses_off`): an exception the project chooses, never a
    /// default.
    #[setting(default = true, machine = none,
              origin = "reasoning: holds the rule of the project for every barrier between declared accesses (DEC-241, question 8 (b)); turning it off is an exception the project chooses, said at the opening, never a default",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table of the records is reserved at the opening of the device, before any resource"))]
    pub declared_accesses: bool,

    /// The share of the memory budget the records of the declared accesses take, in thousandths:
    /// their capacity is the budget × this share ÷ the bytes a record holds, at most the
    /// resources the device may hold. Full, a creation is refused by its name
    /// (`gpu.access_records_full`).
    #[reflect(range(ACCESS_PERMILLE_LOWEST..=ACCESS_PERMILLE_HIGHEST), unit = "count(permille)")]
    #[setting(default = 10, machine = none,
              origin = "reasoning: as the table of binding (gpu.table.memory_permille), the records take no more than 1 % of the budget; to_measure: bench/gpu-soumission",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the table of the records is reserved at the opening of the device and never grows"))]
    pub access_memory_permille: u32,

    /// Whether the strict verifier replays every submission, in the real order of the queues,
    /// against the most demanding model: the layouts of each subresource, the true logical
    /// queues, the aliases, a resource read before it is written or declared once retired.
    /// Turned on, it reserves its state at the next service point of the module, off the frame,
    /// and judges from there, an object made before unknown to it; turned off, it stops judging
    /// at once and gives its state back at the next service point.
    #[setting(default = by_host(development = true, shipped = false), machine = none,
              origin = "reasoning: the detection is never turned off in development, the recording in parallel included",
              sources = "project, platform, user, session", writer = author)]
    pub tracking: bool,

    /// The cases of subresources the verifier reserves, 8 bytes each (a layout and a link); past them, a texture is
    /// followed whole and counted (`coarse` of `gpu.validate.status`), never refused.
    #[reflect(range(MAX_SUBRESOURCES_LOWEST..=MAX_SUBRESOURCES_HIGHEST), unit = "count(cases)")]
    #[setting(default = 262_144, machine = none,
              origin = "reasoning: 2 MiB reserved in a host of development; a scene of 20 000 textures of 8 subresources and 50 000 buffers takes 210 000; to_measure: bench/rendu-1m-instances, the count coarse",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the cases are reserved at the opening of the device and never grow"))]
    pub max_subresources: u32,

    /// The accesses a pass declares, which sizes the declared entry of each list of batches
    /// (`gpu.tape.tapes_per_image` × this, and two cuts per access, one as its pass enters and one
    /// as it leaves, plus one per pass), a place the passes of the list share: not a bound on one
    /// pass. Full, the image is refused by its name (`gpu.table_full`).
    /// While `gpu.validate.declared_accesses` is on, the same place sizes the room in which each
    /// realization tests the declaration of a pass: only a pass that declares more live buffers
    /// and textures than the whole place is recorded, then skipped at its encoding, each command
    /// counted `gpu.table_full` naming this setting.
    #[reflect(range(DECLARED_PER_PASS_LOWEST..=DECLARED_PER_PASS_HIGHEST), unit = "count(accesses)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: a pass of an image declares its targets and a few inputs, four to eight for a pass of geometry; to_measure: P3",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the entries of the lists are reserved at the opening of the device and never grow"))]
    pub declared_per_pass: u32,

    /// The passes a background submission declares at most, which sizes the declared entry of
    /// each case of ticket (this, `gpu.validate.declared_per_pass` accesses per pass, and two
    /// cuts per access plus one per pass); past them, the submission is refused by its name
    /// (`gpu.table_full`), nothing deposited.
    #[reflect(range(BACKGROUND_PASSES_LOWEST..=BACKGROUND_PASSES_HIGHEST), unit = "count(passes)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: a background submission (a loading, a build of an acceleration structure, a computation outside the image) holds a few tens of tapes; about 47 KiB per case of ticket at the defaults; to_measure: bench/gpu-soumission, the refusals gpu.table_full of the background",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the entries of the cases of ticket are reserved at the opening of the device and never grow"))]
    pub background_passes: u32,

    /// The faults of the verifier kept, told apart by their fingerprint; past them, the oldest
    /// is replaced.
    #[reflect(range(ERROR_RING_LOWEST..=ERROR_RING_HIGHEST), unit = "count(faults)")]
    #[setting(default = 256, machine = none,
              origin = "reasoning: the faults are told apart by their fingerprint, a few tens of distinct ones serve a session",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the ring is reserved at the opening of the device"))]
    pub error_ring: u32,

    /// Whether the validation of the graphics API is asked: its layers under Vulkan and
    /// Direct3D 12, read at the opening; under Metal, the variables of the process set at its
    /// launch, which a device reads and says (`gpu.validate.status`).
    #[setting(default = false, machine = none,
              origin = "reasoning: the layers of validation of the APIs cost the processor and the card; the integration sets it",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the layers are chosen at the opening of the device; under Metal, at the launch of the process"))]
    pub api: bool,
}

impl GpuValidateSettings {
    /// The share of the budget the records take, checked against its range: what the
    /// realization gives its boundary at the opening.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub fn access_memory_permille(&self) -> Result<u16, GpuError> {
        let permille = within(
            Self::ACCESS_MEMORY_PERMILLE,
            Self::ACCESS_MEMORY_PERMILLE_RANGE,
            self.access_memory_permille,
        )?;
        // At most 200 once inside: it fits sixteen bits.
        Ok(u16::try_from(permille).unwrap_or(u16::MAX))
    }

    /// The cases of the verifier, checked against their range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn max_subresources(&self) -> Result<u32, GpuError> {
        within(
            Self::MAX_SUBRESOURCES,
            Self::MAX_SUBRESOURCES_RANGE,
            self.max_subresources,
        )
    }

    /// The accesses per pass of a declared entry, checked against their range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn declared_per_pass(&self) -> Result<u32, GpuError> {
        within(
            Self::DECLARED_PER_PASS,
            Self::DECLARED_PER_PASS_RANGE,
            self.declared_per_pass,
        )
    }

    /// The passes of the entry of a case of ticket, checked against their range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn background_passes(&self) -> Result<u32, GpuError> {
        within(
            Self::BACKGROUND_PASSES,
            Self::BACKGROUND_PASSES_RANGE,
            self.background_passes,
        )
    }

    /// The places of the ring of the faults, checked against their range.
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` outside its range.
    pub(crate) fn error_ring(&self) -> Result<u32, GpuError> {
        within(Self::ERROR_RING, Self::ERROR_RING_RANGE, self.error_ring)
    }

    /// Whether anything reads a declared entry: the check of the boundary or the verifier.
    pub(crate) const fn declares(&self) -> bool {
        self.declared_accesses || self.tracking
    }
}

/// Carries a change of `gpu.validate.tracking` to the open `device`: at the service point of
/// the module, once per change; the verifier takes it at its next service point
/// (`Verifier::serve`). The other settings of `gpu.validate` take effect at the reloading of
/// the module.
pub(crate) fn carry_validate_setting(device: &GpuDevice, values: &dyn SettingSetValue) {
    if let Some(validate) = value_as::<GpuValidateSettings>(values) {
        device.verify.want_tracking(validate.tracking);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_of_the_records_is_checked_against_its_range() {
        let settings = GpuValidateSettings::default();
        assert!(settings.declared_accesses);
        assert_eq!(settings.access_memory_permille(), Ok(10));
        let past = GpuValidateSettings {
            access_memory_permille: ACCESS_PERMILLE_HIGHEST + 1,
            ..GpuValidateSettings::default()
        };
        assert!(matches!(
            past.access_memory_permille(),
            Err(GpuError::SettingOutOfRange { key, .. })
                if key == GpuValidateSettings::ACCESS_MEMORY_PERMILLE_NAME
        ));
    }

    #[test]
    fn the_sizes_of_the_verifier_are_checked_against_their_ranges() {
        let settings = GpuValidateSettings::default();
        assert_eq!(settings.max_subresources(), Ok(262_144));
        assert_eq!(settings.declared_per_pass(), Ok(8));
        assert_eq!(settings.error_ring(), Ok(256));
        assert_eq!(settings.background_passes(), Ok(64));
        let past = GpuValidateSettings {
            declared_per_pass: 0,
            background_passes: 0,
            error_ring: ERROR_RING_HIGHEST + 1,
            max_subresources: 1,
            ..GpuValidateSettings::default()
        };
        assert!(past.declared_per_pass().is_err());
        assert!(past.error_ring().is_err());
        assert!(past.background_passes().is_err());
        assert!(past.max_subresources().is_err());
    }
}
