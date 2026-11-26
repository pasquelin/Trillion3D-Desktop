//! C-9, the coverage of the settings (`docs/design/reglages.md` §3.15, §12): every setting
//! declared has the origin of its default, bounds and a unit for a number, a description, a
//! group of levels or `group = none`, a source besides its default, a reason for a moment of
//! effect that waits, and says whether it depends on the machine; on every profile of host
//! and every synthetic machine, its default lies within its bounds and its length. Here on
//! the declarations present in this crate (the registry itself, its files, its user
//! profiles); the round trip through the terminal, MCP and UTCP and `setting.describe` come
//! with the commands.
//!
//! The rule lives in one place, the result of `setting.coverage.check` (amendment 17, point 9;
//! amendment 19, point 18): this test freezes a registry per profile of host and per synthetic
//! machine, and reads in that result what each setting lacks, the defaults still to measure,
//! the `machine = none` that come from a measure and the constants the declarations name; it
//! computes none of them itself.
//!
//! Run by the step `settings-coverage` of `tools/check.sh` (`dev.settings_coverage.check`),
//! alone, with `--ignored`: `cargo test -p t3dd_settings --test commands_coverage -- --ignored`.

use std::collections::BTreeSet;

use t3dd_base::{HostKind, HostProfile};
use t3dd_command::settings::SearchSettings;
use t3dd_settings::commands::{SettingsCatalog, SettingsSearch, declare_sets};
use t3dd_settings::{SettingsBuilder, codes, synthetic_machines};

#[test]
#[ignore = "run by the settings-coverage step"]
fn settings_coverage() {
    // The one rule asks a description only where the texts of the reflection are built in:
    // this check is built with them, or C-9 would weaken without a word.
    assert!(
        t3dd_command::texts_present(),
        "the coverage of the settings runs with the texts of the reflection (feature `descriptions`)"
    );
    let mut incomplete = BTreeSet::new();
    let mut checked = 0;
    let mut to_measure = BTreeSet::new();
    let mut measured_without_machine = BTreeSet::new();
    let mut unverified = BTreeSet::new();
    let machines = synthetic_machines();
    for profile in HostProfile::ALL {
        for machine in &machines {
            let name_of_machine = &machine.name;
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
            if let Err(error) = declare_sets(&mut builder) {
                panic!("the sets of the files are taken: {error}");
            }
            builder.add_facts(machine.facts.clone());
            let (registry, report) = match builder.freeze() {
                Ok(frozen) => frozen,
                Err(error) => panic!("{} on {name_of_machine}: {error}", profile.as_str()),
            };
            for note in &report.notes {
                if note.code == codes::warnings::DERIVED_OUT_OF_BOUNDS {
                    incomplete.insert(format!(
                        "{} on {name_of_machine}, {}: its rule gives a value out of its bounds",
                        note.message,
                        profile.as_str()
                    ));
                }
            }
            let catalog = SettingsCatalog::freeze(&registry);
            let search = SettingsSearch::freeze(&registry, &catalog, &SearchSettings::default());
            let result = search.coverage();
            checked = result.settings;
            for row in &result.incomplete {
                incomplete.insert(format!(
                    "{}, {} on {name_of_machine}: lacks {}",
                    row.name,
                    profile.as_str(),
                    row.lacks.join(", ")
                ));
            }
            to_measure.extend(result.to_measure.iter().cloned());
            measured_without_machine.extend(result.measured_without_machine.iter().cloned());
            unverified.extend(result.unverified_setting_constants.iter().cloned());
        }
    }
    // What the report of each lot copies.
    println!(
        "settings checked: {checked}, each default on {} profiles of host and {} machines",
        HostProfile::ALL.len(),
        machines.len()
    );
    println!("to measure:\n  {}", joined(&to_measure, "\n  "));
    println!(
        "machine = none from a measure on the machine of measure, to read again (DEC-105):\n  {}",
        joined(&measured_without_machine, "\n  ")
    );
    println!(
        "constants named by the declarations, for the join of dev.settings_coverage.check:\n  {}",
        joined(&unverified, "\n  ")
    );
    assert!(checked > 0);
    assert!(
        incomplete.is_empty(),
        "settings incomplete:\n{}",
        joined(&incomplete, "\n")
    );
}

/// The lines of `lines`, in order, joined by `separator`.
fn joined(lines: &BTreeSet<String>, separator: &str) -> String {
    lines
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator)
}
