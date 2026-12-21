//! The settings `project.*` of the build mark, of the proof of presence, of the creation and
//! of each program of the toolchain (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` points 13 to 15,
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): declared here, by the derivation of `t3dd_settings`, each default and each
//! bound written once, in the attributes of its field (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 8). A
//! set has one domain, and a field one segment of a name (`001-socle-du-moteur-et-reglages/186-reglages-decision-011-validation.md`, point 2):
//! each is a set of its own. The host that inscribes them takes them all ([`SETTING_SETS`]).

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingRef, SettingSetDecl, Settings};

use crate::vcs::VcsSettings;

/// Fixed (format): the longest a build mark may be, from its format to its end: far more than
/// the marks the generated list writes (a few hundred bytes for every module of the engine),
/// so that a run of mark characters in a binary that never ends is given up, not kept and read
/// again at each block. Consecutive blocks of a binary overlap by what a mark or its prefix
/// needs.
pub const BUILD_MARK_MOST_BYTES: usize = 1 << 16;

/// Fixed (format): the least block a binary is read by, two marks: consecutive blocks
/// overlap by a mark, so a block holds a whole mark besides what the last one kept. The
/// lower bound of `project.presence.read_block_bytes`, in its 32 bits, which the assertion
/// makes exact at compile time.
pub const LEAST_READ_BLOCK_BYTES: u32 = {
    let least = BUILD_MARK_MOST_BYTES * 2;
    assert!(
        least <= u32::MAX as usize,
        "two marks fit the 32 bits of the setting"
    );
    least as u32
};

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
                        (docs/specs/P1-coeur-du-moteur/216-socle-crate-projet/001-socle-crate-projet.md)",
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
                        (docs/specs/P1-coeur-du-moteur/216-socle-crate-projet/001-socle-crate-projet.md)",
              sources = "user, session", writer = author)]
    pub read_block_bytes: u32,
}

/// The setting of the creation of a project (`project.create.*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Settings, Reflect)]
#[reflect(name = "project.create_settings", version = 1, default)]
#[settings(domain = "project.create", group = none)]
pub struct CreateSettings {
    /// How many times a creation opens its lock file again when the path no longer names
    /// the file it opened (another creation of the same game ended meanwhile), or when the
    /// opening is refused (a creation that ends removes it, or another program holds it). On
    /// Windows, how many times its removal is tried again too.
    #[reflect(range(1..=64), unit = "count(tries)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: a try means that another creation of the same game ended \
                        between an opening and its check, and eight in a row are not seen in \
                        practice; or that a file is held, and eight waits of the default of \
                        project.create.lock_retry_wait_ms outlast a program that reads it for a \
                        moment (docs/specs/P1-coeur-du-moteur/216-socle-crate-projet/001-socle-crate-projet.md)",
              sources = "user, session", writer = author)]
    pub lock_reopen_tries: u32,
    /// How much longer than the one before each wait of a lock file that another program holds
    /// lasts: before it is opened again, and, on Windows, before its removal is tried again. The
    /// first wait lasts this value; 0 waits for nothing. A path that names another file is opened
    /// again at once.
    #[reflect(range(0..=1000), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "reasoning: an antivirus, an indexer, a backup or a synchronization holds \
                        a file of Windows for a moment; the tools of Go try again for 2,000 ms at \
                        most (cmd/internal/robustio), and the eight tries by default wait \
                        1,800 ms in all",
              sources = "user, session", writer = author)]
    pub lock_retry_wait_ms: u32,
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
                        (docs/specs/P1-coeur-du-moteur/216-socle-crate-projet/001-socle-crate-projet.md)",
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
                        (docs/specs/P1-coeur-du-moteur/216-socle-crate-projet/001-socle-crate-projet.md)",
              sources = "user, session", writer = author, admin)]
    pub program: String,
}

/// Every set of settings this crate declares, for the host that inscribes them.
pub static SETTING_SETS: &[&SettingSetDecl] = &[
    BuildMarkSettings::DECL,
    PresenceSettings::DECL,
    CreateSettings::DECL,
    CargoSettings::DECL,
    RustcSettings::DECL,
    VcsSettings::DECL,
];

/// The name of `setting`, read from its declaration by the rank of its field, at compile time
/// as well: what `t3dd_project` calls to cite a setting it holds by its `SettingRef`. The name to
/// write is the set's `<FIELD>_NAME` constant (`CargoSettings::PROGRAM_NAME`); this function stays
/// for its one caller until a lot of the session that holds `t3dd_project` takes the constant
/// (`001-socle-du-moteur-et-reglages/236-reglages-decision-058-le-nom-de-chaque-reglage-une-constante-une-le.md` point 1).
pub const fn setting_name(setting: SettingRef) -> &'static str {
    setting.set.settings[setting.field.index()].name
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::{HostKind, HostProfile, ModuleName};
    use t3dd_settings::test_support::{effective_value, named_write, registry_of_sets};
    use t3dd_settings::{
        EntryValue, FactSet, ReplyOutcome, SettingValue, SettingsBuilder, Source, VersionOut,
    };

    /// The module the tests inscribe the sets under.
    const MODULE: &str = "project";

    #[test]
    fn every_set_is_taken_by_a_registry() {
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        for set in SETTING_SETS {
            assert!(
                builder.add_set(ModuleName(MODULE), set).is_ok(),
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
            BuildMarkSettings::MAX_VARIANTS_NAME,
            PresenceSettings::READ_BLOCK_BYTES_NAME,
            CreateSettings::LOCK_REOPEN_TRIES_NAME,
            CargoSettings::PROGRAM_NAME,
            RustcSettings::PROGRAM_NAME,
            VcsSettings::PREPARE_NAME,
            VcsSettings::PROGRAM_NAME,
            VcsSettings::LFS_PATTERNS_NAME,
            VcsSettings::IGNORE_PATTERNS_NAME,
        ] {
            assert!(names.contains(&name), "{name}");
        }
    }

    /// A host of the editor takes the sets as the tool does: the page that reads the program
    /// of Cargo finds it there, and the session changes it.
    #[test]
    fn an_editor_host_takes_the_sets_without_the_tool() -> Result<(), String> {
        let sets: Vec<(&'static str, &'static SettingSetDecl)> =
            SETTING_SETS.iter().map(|set| (MODULE, *set)).collect();
        let mut registry = registry_of_sets(HostKind::Editor, &sets, FactSet::new(), None)
            .map_err(|error| format!("{error:?}"))?;
        let program = CargoSettings::PROGRAM_NAME;
        assert_eq!(
            effective_value(&registry, program),
            SettingValue::Text(Box::from("cargo"))
        );
        let chosen = "/opt/toolchain/bin/cargo";
        let written = registry.apply_entry(
            1,
            named_write(
                Source::Session,
                program,
                EntryValue::Value(SettingValue::Text(Box::from(chosen))),
            ),
            &mut VersionOut::new(),
        );
        assert!(
            matches!(written, ReplyOutcome::Written(Ok(_))),
            "{written:?}"
        );
        assert_eq!(
            effective_value(&registry, program),
            SettingValue::Text(Box::from(chosen))
        );
        Ok(())
    }

    /// The programs the engine runs (`project.create`, `project.vcs.*`, `project.module.*`): an
    /// agent that chose one would have the machine run a program it wrote.
    #[test]
    fn the_programs_the_engine_runs_are_marked_admin() {
        t3dd_settings::test_support::all_marked_admin(&[
            CargoSettings::PROGRAM.decl(),
            RustcSettings::PROGRAM.decl(),
            VcsSettings::PROGRAM.decl(),
        ]);
    }

    #[test]
    fn a_block_holds_two_marks_at_least() {
        // Consecutive blocks overlap by a mark: the least block holds two, read from the
        // limit of the format.
        let least = *PresenceSettings::READ_BLOCK_BYTES_RANGE.start();
        assert_eq!(least, LEAST_READ_BLOCK_BYTES);
        assert_eq!(usize::try_from(least), Ok(2 * BUILD_MARK_MOST_BYTES));
    }
}
