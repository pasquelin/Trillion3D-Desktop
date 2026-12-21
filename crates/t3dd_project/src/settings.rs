//! The settings `project.*` this crate reads (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` points 13
//! to 15, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): declared in `t3dd_project_settings`, which a host that is not the tool
//! links too, and read here by their paths of this crate. The `t3dd` tool inscribes them all
//! ([`crate::SETTING_SETS`]) and hands their values to this crate; code without a registry
//! hands them to [`crate::Project::new`] and [`crate::NewProject::create`], which refuse a
//! value out of the range of its declaration, naming it.

use core::ops::RangeInclusive;

use t3dd_base::{BuiltDetail, EngineError, MessageTemplate};
use t3dd_settings::SettingRef;

pub(crate) use t3dd_project_settings::{
    BuildMarkSettings, CargoSettings, CreateSettings, PresenceSettings, RustcSettings, setting_name,
};

use crate::error::{fail, text};

/// The values of the settings of a project that bound what it does: the build marks, the
/// proof of presence, the creation. Checked against their declarations where code hands
/// them in without a registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ProjectSettings {
    /// `project.build_mark.*`.
    pub build_mark: BuildMarkSettings,
    /// `project.presence.*`.
    pub presence: PresenceSettings,
    /// `project.create.*`.
    pub create: CreateSettings,
}

impl ProjectSettings {
    /// Refuses a value out of the range of its declaration, naming the setting, its value and
    /// its range; never brings one within it.
    pub fn check(&self) -> Result<(), EngineError> {
        within(
            self.build_mark.max_variants,
            BuildMarkSettings::MAX_VARIANTS_RANGE,
            BuildMarkSettings::MAX_VARIANTS,
        )?;
        within(
            self.presence.read_block_bytes,
            PresenceSettings::READ_BLOCK_BYTES_RANGE,
            PresenceSettings::READ_BLOCK_BYTES,
        )?;
        within(
            self.create.lock_reopen_tries,
            CreateSettings::LOCK_REOPEN_TRIES_RANGE,
            CreateSettings::LOCK_REOPEN_TRIES,
        )?;
        within(
            self.create.lock_retry_wait_ms,
            CreateSettings::LOCK_RETRY_WAIT_MS_RANGE,
            CreateSettings::LOCK_RETRY_WAIT_MS,
        )
    }
}

static OUT_OF_RANGE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{setting} is {value}, out of its range {least} to {most}",
    &["setting", "value", "least", "most"],
    Some("give a value within the range"),
    None,
);

/// `value` within `range`, the range of `setting`; refused otherwise with the code of a value
/// out of its bounds of the settings (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md §3.8).
fn within(value: u32, range: RangeInclusive<u32>, setting: SettingRef) -> Result<(), EngineError> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(fail(
        t3dd_settings::codes::OUT_OF_RANGE,
        &OUT_OF_RANGE_TEMPLATE,
        vec![
            ("setting", text(setting_name(setting))),
            ("value", BuiltDetail::Unsigned(u64::from(value))),
            ("least", BuiltDetail::Unsigned(u64::from(*range.start()))),
            ("most", BuiltDetail::Unsigned(u64::from(*range.end()))),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_out_of_its_range_is_refused_with_the_range() {
        assert!(ProjectSettings::default().check().is_ok());
        // Just out of each range, read from the declarations: below the first two, above
        // the others.
        let variants = BuildMarkSettings::MAX_VARIANTS_RANGE;
        let blocks = PresenceSettings::READ_BLOCK_BYTES_RANGE;
        let tries = CreateSettings::LOCK_REOPEN_TRIES_RANGE;
        let waits = CreateSettings::LOCK_RETRY_WAIT_MS_RANGE;
        let (few_variants, small_block, many_tries, long_wait) = (
            variants.start() - 1,
            blocks.start() - 1,
            tries.end() + 1,
            waits.end() + 1,
        );
        let cases = [
            ProjectSettings {
                build_mark: BuildMarkSettings {
                    max_variants: few_variants,
                },
                ..ProjectSettings::default()
            },
            ProjectSettings {
                presence: PresenceSettings {
                    read_block_bytes: small_block,
                },
                ..ProjectSettings::default()
            },
            ProjectSettings {
                create: CreateSettings {
                    lock_reopen_tries: many_tries,
                    ..CreateSettings::default()
                },
                ..ProjectSettings::default()
            },
            ProjectSettings {
                create: CreateSettings {
                    lock_retry_wait_ms: long_wait,
                    ..CreateSettings::default()
                },
                ..ProjectSettings::default()
            },
        ];
        let said = [
            format!(
                "project.build_mark.max_variants is {few_variants}, out of its range {} to {}",
                variants.start(),
                variants.end()
            ),
            format!(
                "project.presence.read_block_bytes is {small_block}, out of its range {} to {}",
                blocks.start(),
                blocks.end()
            ),
            format!(
                "project.create.lock_reopen_tries is {many_tries}, out of its range {} to {}",
                tries.start(),
                tries.end()
            ),
            format!(
                "project.create.lock_retry_wait_ms is {long_wait}, out of its range {} to {}",
                waits.start(),
                waits.end()
            ),
        ];
        for (settings, said) in cases.iter().zip(&said) {
            let refused = settings.check().err();
            assert_eq!(
                refused.as_ref().map(|error| error.code),
                Some(t3dd_settings::codes::OUT_OF_RANGE)
            );
            assert!(
                refused.is_some_and(|error| error.to_string().contains(said)),
                "{said}"
            );
        }
    }
}
