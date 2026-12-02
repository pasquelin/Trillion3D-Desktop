//! The settings `project.*` this crate reads (docs/design/core.md §9, amendment 24 points 13
//! to 15): declared here, by the derivation of `t3dd_settings`, each default and each bound
//! written once, in the attributes of its field (reglages.md, amendment 19, point 8). A set
//! has one domain, and a field one segment of a name (reglages.md, amendment 11, point 2):
//! the settings of the build mark, of the proof of presence, of the creation and of each
//! program of the toolchain are each a set of their own. The `t3dd` tool inscribes them all
//! ([`SETTING_SETS`]) and hands their values to this crate; code without a registry hands
//! them to [`crate::Project::new`] and [`crate::NewProject::create`], which refuse a value out
//! of the range of its declaration, naming it.

use core::ops::RangeInclusive;

use t3dd_base::{BuiltDetail, EngineError, MessageTemplate};
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingRef, SettingSetDecl, Settings};

use crate::build_mark::LEAST_READ_BLOCK_BYTES;
use crate::error::{fail, text};
use crate::vcs::VcsSettings;

/// The setting of the build marks the generated list holds (`project.build_mark.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.build_mark_settings", version = 1, default)]
#[settings(domain = "project.build_mark", group = none)]
pub struct BuildMarkSettings {
    /// The most sets of a game's features that change its graph the generated list holds a
    /// build mark for; past it, the generation is refused, naming the features in cause.
    #[reflect(range(1..=4096), unit = "count(variants)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: the marks double with each feature of the game that changes \
                        its graph; a bound that a game of six such features reaches \
                        (docs/design/core.md, amendment 14, point 3)",
              sources = "project, session", writer = author)]
    pub max_variants: u32,
}

/// The setting of the proof of presence (`project.presence.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.presence_settings", version = 1, default)]
#[settings(domain = "project.presence", group = none)]
pub struct PresenceSettings {
    /// The size of the blocks `project.module.check_presence` reads a binary by: large
    /// enough that a read costs little against the search, small enough that a binary is
    /// never held whole. At least two marks, since consecutive blocks overlap by a mark.
    #[reflect(range(LEAST_READ_BLOCK_BYTES..=67_108_864), unit = "bytes")]
    #[setting(default = 1_048_576, machine = none,
              origin = "reasoning: a read of a tool, outside any frame, that costs little \
                        against the search and never holds a binary whole \
                        (docs/design/core.md, amendment 17, point 5)",
              sources = "user, session", writer = author)]
    pub read_block_bytes: u32,
}

/// The setting of the creation of a project (`project.create.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.create_settings", version = 1, default)]
#[settings(domain = "project.create", group = none)]
pub struct CreateSettings {
    /// How many times a creation opens its lock file again when the path no longer names
    /// the file it opened, or when the opening is refused while a creation that ends removes
    /// it: each time means that another creation of the same game ended meanwhile.
    #[reflect(range(1..=64), unit = "count(tries)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: each try means another creation of the same game ended \
                        between an opening and its check; eight in a row are not seen in \
                        practice (docs/design/core.md, amendment 23, point 1)",
              sources = "user, session", writer = author)]
    pub lock_reopen_tries: u32,
}

/// The program of Cargo (`project.cargo.*`).
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.cargo_settings", version = 1, default)]
#[settings(domain = "project.cargo", group = none)]
pub struct CargoSettings {
    /// The program of Cargo, for the description of a game's packages and the tree of what
    /// a build of it links: a path, or a name found on the search path.
    #[setting(default = String::from("cargo"), machine = none,
              origin = "reasoning: the program of the system, found on the search path \
                        (docs/design/core.md, amendment 14, point 7)",
              sources = "user, session", writer = author, admin)]
    pub program: String,
}

/// The program of the compiler (`project.rustc.*`).
#[derive(Clone, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.rustc_settings", version = 1, default)]
#[settings(domain = "project.rustc", group = none)]
pub struct RustcSettings {
    /// The program of the compiler, for the facts of a target and its version: a path, or a
    /// name found on the search path.
    #[setting(default = String::from("rustc"), machine = none,
              origin = "reasoning: the program of the system, found on the search path \
                        (docs/design/core.md, amendment 14, point 7)",
              sources = "user, session", writer = author, admin)]
    pub program: String,
}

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
        )
    }
}

/// Every set of settings this crate declares, for the tool that inscribes them.
pub static SETTING_SETS: &[&SettingSetDecl] = &[
    BuildMarkSettings::DECL,
    PresenceSettings::DECL,
    CreateSettings::DECL,
    CargoSettings::DECL,
    RustcSettings::DECL,
    VcsSettings::DECL,
];

static OUT_OF_RANGE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "{setting} is {value}, out of its range {least} to {most}",
    &["setting", "value", "least", "most"],
    Some("give a value within the range"),
    None,
);

/// The name of `setting`, as its declaration gives it: the rank of a field of the set is its
/// place among the settings of the declaration. The one way this crate names a setting.
pub(crate) const fn name_of(setting: SettingRef) -> &'static str {
    setting.set.settings[setting.field.index()].name
}

/// `value` within `range`, the range of `setting`; refused otherwise with the code of a value
/// out of its bounds of the settings (docs/design/reglages.md §3.8).
fn within(value: u32, range: RangeInclusive<u32>, setting: SettingRef) -> Result<(), EngineError> {
    if range.contains(&value) {
        return Ok(());
    }
    Err(fail(
        t3dd_settings::codes::OUT_OF_RANGE,
        &OUT_OF_RANGE_TEMPLATE,
        vec![
            ("setting", text(name_of(setting))),
            ("value", BuiltDetail::Unsigned(u64::from(value))),
            ("least", BuiltDetail::Unsigned(u64::from(*range.start()))),
            ("most", BuiltDetail::Unsigned(u64::from(*range.end()))),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_mark::MAX_MARK_BYTES;
    use t3dd_base::{HostKind, HostProfile, ModuleName};
    use t3dd_settings::SettingsBuilder;

    #[test]
    fn every_set_is_taken_by_a_registry() {
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        for set in SETTING_SETS {
            assert!(
                builder.add_set(ModuleName("project"), set).is_ok(),
                "{}",
                set.domain
            );
        }
        assert!(builder.freeze().is_ok());
        let names: Vec<&str> = SETTING_SETS
            .iter()
            .flat_map(|set| set.settings.iter().map(|setting| setting.name))
            .collect();
        for name in [
            "project.build_mark.max_variants",
            "project.presence.read_block_bytes",
            "project.create.lock_reopen_tries",
            "project.cargo.program",
            "project.rustc.program",
            "project.vcs.prepare",
            "project.vcs.program",
            "project.vcs.lfs_patterns",
            "project.vcs.ignore_patterns",
        ] {
            assert!(names.contains(&name), "{name}");
        }
    }

    /// The programs the engine runs (`project.create`, `project.vcs.*`, `project.module.*`): an
    /// agent that chose one would have the machine run a program it wrote.
    #[test]
    fn the_programs_the_engine_runs_are_marked_admin() {
        for setting in [
            CargoSettings::PROGRAM,
            RustcSettings::PROGRAM,
            crate::vcs::VcsSettings::PROGRAM,
        ] {
            let decl = setting.decl();
            assert!(
                decl.is_some_and(|decl| decl.admin),
                "{:?} is marked admin",
                decl.map(|decl| decl.name)
            );
        }
    }

    #[test]
    fn a_block_holds_two_marks_at_least() {
        // Consecutive blocks overlap by a mark: the least block holds two, read from the
        // limit of the format.
        let least = *PresenceSettings::READ_BLOCK_BYTES_RANGE.start();
        assert_eq!(least, LEAST_READ_BLOCK_BYTES);
        assert_eq!(usize::try_from(least), Ok(2 * MAX_MARK_BYTES));
    }

    #[test]
    fn a_value_out_of_its_range_is_refused_with_the_range() {
        assert!(ProjectSettings::default().check().is_ok());
        // Just out of each range, read from the declarations: below the first two, above
        // the third.
        let variants = BuildMarkSettings::MAX_VARIANTS_RANGE;
        let blocks = PresenceSettings::READ_BLOCK_BYTES_RANGE;
        let tries = CreateSettings::LOCK_REOPEN_TRIES_RANGE;
        let (few_variants, small_block, many_tries) =
            (variants.start() - 1, blocks.start() - 1, tries.end() + 1);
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
