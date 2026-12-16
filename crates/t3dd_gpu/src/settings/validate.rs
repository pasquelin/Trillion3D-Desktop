//! The settings of the checks of the declared accesses (`gpu.validate.*`, `docs/design/gpu.md`
//! §3.9 and §9): whether the check kept in the shipped game judges the submissions, and the
//! share of the memory budget its records take. A realization reads them at the opening of a
//! device and gives them to its boundary (F2). Each default and each bound is written once,
//! here.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

use crate::model::error::GpuError;
use crate::settings::memory::within;

/// Setting bound (gpu.validate.access_memory_permille): `reasoning:` a thousandth, the least
/// share of the budget that still holds records on a small card.
pub(crate) const ACCESS_PERMILLE_LOWEST: u32 = 1;
/// Setting bound (gpu.validate.access_memory_permille): `reasoning:` a fifth of the budget, the
/// bound of the other tables of the device the budget shares (`gpu.table.memory_permille`).
pub(crate) const ACCESS_PERMILLE_HIGHEST: u32 = 200;

/// The settings `gpu.validate.*` a realization reads at the opening of a device.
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
}
