//! C-9, the coverage of the settings (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.15, §12): every setting
//! declared has the origin of its default, bounds and a unit for a number, a description, a
//! group of levels or `group = none`, a source besides its default, a reason for a moment of
//! effect that waits, and says whether it depends on the machine; on every profile of host
//! and every synthetic machine, its default lies within its bounds and its length. Here on
//! the declarations present in this crate (the registry itself, its files, its user
//! profiles); the round trip through the terminal, MCP and UTCP and `setting.describe` come
//! with the commands.
//!
//! The rule lives in one place, the result of `setting.coverage.check`
//! (`001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 9;
//! `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
//! point 18): this test freezes a registry per profile of host and per synthetic machine, and reads
//! in that result what each setting lacks, the defaults still to measure, the `machine = none` that
//! come from a measure and the constants the declarations name; it computes none of them itself.
//!
//! Run alone, with `--ignored`: the step `settings-coverage` of `tools/check.sh` runs it at each
//! check, through `dev.settings_coverage.check`, and joins the constants it prints to the
//! listing of the code; by hand, `cargo test -p t3dd_settings --features author-files --test
//! commands_coverage -- --ignored`.

// The table of the synthetic machines is a check of the author, built with its files.
#![cfg(feature = "author-files")]

use std::collections::{BTreeMap, BTreeSet};

use t3dd_base::{HostKind, HostProfile};
use t3dd_settings::commands::{SettingsSearch, declare_sets};
use t3dd_settings::{Lookup, SettingsBuilder, SettingsRegistry, synthetic_machines};

#[test]
#[ignore = "run alone with --ignored, by the step settings-coverage: it freezes a registry per host and machine"]
fn settings_coverage() {
    // The one rule asks a description only where the texts of the reflection are built in:
    // this check is built with them, or C-9 would weaken without a word.
    assert!(
        t3dd_command::texts_present(),
        "the coverage of the settings runs with the texts of the reflection (feature `descriptions`)"
    );
    // Each lack once, with the set of its setting, and where it shows: the same lack of a
    // declaration shows on every host and every machine.
    let mut incomplete: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Every setting of every registry, by its name: those of a host in development only too.
    let mut checked = BTreeSet::new();
    let mut to_measure = BTreeSet::new();
    let mut measured_without_machine = BTreeSet::new();
    let mut named = BTreeSet::new();
    let machines = synthetic_machines();
    for profile in HostProfile::ALL {
        for machine in &machines {
            let name_of_machine = &machine.name;
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
            if let Err(error) = declare_sets(&mut builder) {
                panic!("the sets of the files are taken: {error}");
            }
            builder.add_facts(machine.facts.clone());
            // A rule out of its bounds is a row of the coverage itself, said once there, not
            // read again from the notes of the freeze.
            let registry = match builder.freeze() {
                Ok((registry, _)) => registry,
                Err(error) => panic!("{} on {name_of_machine}: {error}", profile.as_str()),
            };
            let place = format!("{} on {name_of_machine}", profile.as_str());
            let index = registry.decl_index();
            checked.extend(
                (0..index.len())
                    .filter_map(|at| u32::try_from(at).ok())
                    .map(|number| String::from(index.name(t3dd_settings::SettingKey(number)))),
            );
            let result = SettingsSearch::coverage_of(&registry);
            for row in &result.incomplete {
                incomplete
                    .entry(format!(
                        "{}{}: lacks {}",
                        row.name,
                        set_of(&registry, &row.name),
                        row.lacks.join(", ")
                    ))
                    .or_default()
                    .insert(place.clone());
            }
            to_measure.extend(result.to_measure.iter().cloned());
            measured_without_machine.extend(result.measured_without_machine.iter().cloned());
            named.extend(result.named_constants.iter().cloned());
        }
    }
    // What the report of each lot copies.
    println!(
        "settings checked: {}, each default on {} profiles of host and {} machines",
        checked.len(),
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
        joined(&named, "\n  ")
    );
    let incomplete: BTreeSet<String> = incomplete
        .into_iter()
        .map(|(lack, places)| format!("{lack} (on {})", joined(&places, ", ")))
        .collect();
    assert!(
        incomplete.is_empty(),
        "settings incomplete:\n{}",
        joined(&incomplete, "\n")
    );
}

/// ` (set <name>)`, the set that declares `setting` in `registry`, when the name is one: of a
/// setting, or of the declaration of settings per key (`name.*`).
fn set_of(registry: &SettingsRegistry, setting: &str) -> String {
    let index = registry.decl_index();
    let key = match index.lookup(setting) {
        Lookup::Found { key, .. } => Some(key),
        _ => (0..index.len())
            .filter_map(|at| u32::try_from(at).ok())
            .map(t3dd_settings::SettingKey)
            .find(|key| index.decl(*key).is_some_and(|decl| decl.name == setting)),
    };
    key.and_then(|key| index.location(key))
        .map_or_else(String::new, |(set, _)| format!(" (set {})", set.type_name))
}

/// The lines of `lines`, in order, joined by `separator`.
fn joined(lines: &BTreeSet<String>, separator: &str) -> String {
    lines
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(separator)
}
