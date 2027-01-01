//! The settings of the memory bounded by the memory allowed to the process
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
//! point 13): what a host does of a value past it, and the defaults on every machine. Each host
//! starts on a project of its own, in a folder of the temporary folder of the system.

#[path = "common/calls.rs"]
#[expect(
    dead_code,
    reason = "the calls of the tests of the facade, shared whole: this program uses a part of it"
)]
mod calls;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses the project only"
)]
mod common;

use t3dd_base::{GIB, HostKind, HostProfile, ModuleName};
use t3dd_command::Status;
use t3dd_engine::settings::command::HistorySettings;
use t3dd_engine::settings::memory::{
    MEMORY_SETS, MemoryBudgetSettings, MemoryPressureSettings, MemorySettings,
};
use t3dd_engine::start;
use t3dd_settings::commands::commands::ProjectSetCommand;
use t3dd_settings::test_support::effective_value;
use t3dd_settings::{FactValue, SettingValue, SettingsBuilder, codes, fact_names};

use self::calls::call;
use self::common::{Project, alone, started};

/// The settings the memory allowed bounds. Both thresholds of the pressure: one alone brought
/// down would cross the other, and the check of their set would refuse the file.
const BOUNDED: [&str; 5] = [
    MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
    MemoryPressureSettings::AVAILABLE_CRITICAL_BYTES_NAME,
    MemorySettings::BUDGET_BYTES_NAME,
    MemoryBudgetSettings::CLASS_CAP_BYTES_NAME,
    HistorySettings::MAX_TOTAL_BYTES_NAME,
];

/// The memory allowed to the hosts of these tests, whatever the machine.
const ALLOWED: u64 = 8 * GIB;

/// The fact that gives [`ALLOWED`].
fn allowed() -> String {
    format!("{}={ALLOWED}", fact_names::MEMORY_ALLOWED_BYTES)
}

/// A write past the memory allowed is refused, by the command line and by a command, and names
/// the fact; a value of a file past it is brought to it, and the host starts. Faults caught: a
/// setting bounded left without its limit; a project for a larger machine that stops the start.
#[test]
fn memory_settings_past_the_allowed_memory_are_refused() {
    let _alone = alone();
    let past = ALLOWED + 1;
    let named = format!("{} is {ALLOWED} here", fact_names::MEMORY_ALLOWED_BYTES);
    let project = Project::new(None);
    for name in [
        MemoryPressureSettings::AVAILABLE_WARNING_BYTES_NAME,
        MemorySettings::BUDGET_BYTES_NAME,
    ] {
        let set = format!("{name}={past}");
        let arguments = ["--fact", &allowed(), "--set", &set];
        let said = match start(project.launching(&arguments, &[])) {
            Ok(_) => panic!("{name}: an argument past the memory allowed stops the start"),
            Err(error) => t3dd_engine::error_text(&error),
        };
        assert!(
            said.contains(codes::BEYOND_DEVICE_LIMIT.as_str()) && said.contains(&named),
            "{said}"
        );
    }
    let mut host = project.launch(&["--fact", &allowed()], &[]);
    for name in BOUNDED {
        let refused = call(
            &mut host,
            ProjectSetCommand::NAME,
            &format!(r#"{{"name":"{name}","value":"{past}"}}"#),
        );
        assert_eq!(
            refused.error_code(),
            Some(codes::BEYOND_DEVICE_LIMIT),
            "{name}: {refused:?}"
        );
    }
    let admitted = call(
        &mut host,
        ProjectSetCommand::NAME,
        &format!(
            r#"{{"name":"{}","value":"{ALLOWED}"}}"#,
            MemorySettings::BUDGET_BYTES_NAME
        ),
    );
    assert_eq!(admitted.status, Status::Done, "{admitted:?}");
    drop(host);
    // The same values read from a file, for a larger machine: brought to the memory allowed.
    let mut text = String::from("format = \"t3dd.settings.v1\"\n\n[values]\n");
    for name in BOUNDED {
        text.push_str(&format!("\"{name}\" = {past}\n"));
    }
    let project = Project::new(Some(&text));
    let host = started(start(project.launching(&["--fact", &allowed()], &[])));
    for name in BOUNDED {
        assert_eq!(
            effective_value(host.settings(), name),
            SettingValue::Unsigned(ALLOWED),
            "{name}"
        );
    }
}

/// No default of them passes the memory allowed: none is brought to it at the start. Fault
/// caught: the cap of a class given past the memory of a small machine of that class.
#[test]
fn memory_defaults_stay_within_the_allowed_memory_on_every_synthetic_machine() {
    let mut held = 0;
    for machine in t3dd_settings::synthetic_machines() {
        // A machine that does not give the fact bounds nothing, and starts no host.
        let FactValue::Unsigned(allowed) = machine.facts.get(fact_names::MEMORY_ALLOWED_BYTES)
        else {
            continue;
        };
        for profile in HostProfile::ALL {
            let mut builder = SettingsBuilder::new(&[], HostKind::Game, profile);
            for set in MEMORY_SETS.iter().copied().chain([HistorySettings::DECL]) {
                let added = builder.add_set(ModuleName("engine"), set);
                assert!(added.is_ok(), "{added:?}");
            }
            builder.add_facts(machine.facts.clone());
            let (registry, report) = match builder.freeze() {
                Ok(frozen) => frozen,
                Err(error) => panic!("{}: {error}", machine.name),
            };
            assert!(
                report
                    .notes
                    .iter()
                    .all(|note| note.code != codes::warnings::CLAMPED),
                "{}: {:?}",
                machine.name,
                report.notes
            );
            for name in BOUNDED {
                match effective_value(&registry, name) {
                    SettingValue::Unsigned(bytes) => assert!(
                        bytes <= *allowed,
                        "{}: {name} is {bytes}, {allowed} allowed",
                        machine.name
                    ),
                    SettingValue::Empty => {}
                    other => panic!("{name} is a size: {other:?}"),
                }
                held += 1;
            }
        }
    }
    assert!(held > 0, "no machine gives its memory");
}
