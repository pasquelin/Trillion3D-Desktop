//! A bound that is a fact of the machine, as the commands say it
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`,
//! point 13): the reads name the fact, a file is not written past it, the check of the machines
//! lists what it brings within.

use t3dd_base::test_support::Outcome;
use t3dd_command::Status;
use t3dd_settings::commands::commands::{DescribeCommand, GetCommand, SetCommand};
use t3dd_settings::commands::forms::{Description, GetResult};
use t3dd_settings::commands::{SettingsCatalog, settings_manual};

use crate::host::{Host, PoolSettings, Start};

const BUDGET: &str = PoolSettings::BUDGET_BYTES_NAME;

/// A host of the budget, `allowed` bytes of memory allowed.
fn pool_host(allowed: u64) -> Host {
    Host::new(Start {
        pool: Some(allowed),
        ..Start::default()
    })
}

/// What `setting.describe` says of the budget.
fn described(host: &mut Host) -> Outcome<Description> {
    let answer = host.run(DescribeCommand::NAME, &format!(r#"{{"name":"{BUDGET}"}}"#));
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    Ok(answer
        .result_as::<Description>()
        .ok_or("a description")?
        .clone())
}

/// Fault caught: a limit read without where it comes from, a fact that is missing passed over,
/// or a schema that holds the value of one machine.
#[test]
fn describe_get_and_schema_say_a_fact_limit() -> Outcome {
    let mut host = pool_host(1_000);
    let said = described(&mut host)?;
    assert_eq!(said.limit_max.as_deref(), Some("1000"));
    assert_eq!(
        said.limit_max_from.as_deref(),
        Some("fact memory.allowed_bytes")
    );
    assert_eq!((said.limit_min, said.limit_min_from), (None, None));
    assert_eq!(said.fact_limits, ["max: memory.allowed_bytes"]);
    assert!(said.fact_limits_missing.is_empty());
    let get = host.run(GetCommand::NAME, &format!(r#"{{"names":["{BUDGET}"]}}"#));
    let get = get.result_as::<GetResult>().ok_or("a state")?;
    assert_eq!(
        get.states[0].limit,
        ["max 1000 (fact memory.allowed_bytes)"]
    );
    assert!(!get.states[0].clamped);
    // A write past it says the value, the fact and what the setting admits here.
    let refused = host.run(
        SetCommand::NAME,
        &format!(r#"{{"name":"{BUDGET}","value":"1001"}}"#),
    );
    assert_eq!(
        refused.error_code(),
        Some(t3dd_settings::codes::BEYOND_DEVICE_LIMIT),
        "{refused:?}"
    );
    let error = refused.json_value(&host.commands).to_string();
    assert!(
        error.contains(
            "pool.budget_bytes: 1001 is past what this machine allows: memory.allowed_bytes is \
             1000 here; it admits 64 to 1000 (setting.fact.list)"
        ),
        "{error}"
    );
    // The schema keeps the declared bounds, and names the fact.
    let catalog = SettingsCatalog::freeze(host.lent.0.registry());
    let schema: serde_json::Value = serde_json::from_slice(&catalog.schema().full)?;
    let schema = &schema["$defs"][BUDGET];
    assert_eq!(schema["maximum"], 1_000_000_000_000_000_u64);
    assert_eq!(
        schema["x-t3dd-fact-limit"],
        serde_json::json!({"max": "memory.allowed_bytes"})
    );
    let manual = settings_manual(&catalog);
    assert!(
        manual.contains("At most the fact `memory.allowed_bytes` of the machine."),
        "the manual names the fact"
    );
    // A machine that does not give the fact: the declaration is said, and that it is missing.
    let said = described(&mut pool_host(0))?;
    assert_eq!((said.limit_max, said.limit_max_from), (None, None));
    assert_eq!(said.fact_limits, ["max: memory.allowed_bytes"]);
    assert_eq!(said.fact_limits_missing, ["memory.allowed_bytes"]);
    Ok(())
}

/// Fault caught: a way back named that this machine refuses, the value of before lost after all;
/// or, with another value beside it, that loss not warned of.
#[test]
fn a_value_past_the_limit_is_said_lost_when_it_is_replaced() {
    use t3dd_settings::commands::commands::{ClearCommand, FactSimulateCommand, ImportCommand};
    const COUNT: &str = "calls.count";
    for both in [false, true] {
        let mut host = pool_host(1_000);
        let run = |host: &mut Host, name: &str, args: String| {
            let answer = host.run(name, &args);
            assert_eq!(answer.status, Status::Done, "{answer:?}");
            answer.json_value(&host.commands)
        };
        let set = |name: &str, value: u32| format!(r#"{{"name":"{name}","value":"{value}"}}"#);
        run(&mut host, SetCommand::NAME, set(COUNT, 9));
        run(&mut host, SetCommand::NAME, set(BUDGET, 900));
        let said = run(&mut host, SetCommand::NAME, set(BUDGET, 800));
        assert_eq!(said["way_back"]["args"]["value"], "900", "{said}");
        run(
            &mut host,
            FactSimulateCommand::NAME,
            String::from(r#"{"facts":[{"name":"memory.allowed_bytes","value":"500"}]}"#),
        );
        let names = if both {
            format!(r#"{{"names":["{BUDGET}","{COUNT}"]}}"#)
        } else {
            format!(r#"{{"names":["{BUDGET}"]}}"#)
        };
        let said = run(&mut host, ClearCommand::NAME, names);
        let back = &said["way_back"];
        if both {
            assert_eq!(back["command"], ImportCommand::NAME, "{said}");
            let past = t3dd_settings::codes::BEYOND_DEVICE_LIMIT.as_str();
            assert!(said["warnings"].to_string().contains(past), "{said}");
        } else {
            assert!(back["command"].is_null(), "{said}");
            assert!(back.to_string().contains("800"), "{said}");
        }
    }
}

/// Fault caught: a file written with a value this machine refuses, refused only once read.
#[cfg(feature = "author-files")]
#[test]
fn project_set_past_a_fact_limit_writes_no_file() {
    use t3dd_settings::PROJECT_FILE;
    use t3dd_settings::commands::commands::{PlatformSetCommand, ProjectSetCommand};
    const PROJECT: &str = "format = \"t3dd.settings.v1\"\n\n[platforms]\norder = [\"small\"]\n";
    const SMALL: &str = "format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = 3\n";
    let small = crate::host::settings_file!(platform "small");
    let mut host = Host::new(Start {
        pool: Some(1_000),
        project: Some(PROJECT),
        files: &[(crate::host::settings_file!(platform "small"), SMALL)],
        ..Start::default()
    });
    for (command, args, path) in [
        (
            ProjectSetCommand::NAME,
            format!(r#"{{"name":"{BUDGET}","value":"1001"}}"#),
            PROJECT_FILE,
        ),
        (
            PlatformSetCommand::NAME,
            format!(r#"{{"platform":"small","name":"{BUDGET}","value":"1001"}}"#),
            small,
        ),
    ] {
        let path = crate::host::project_path(path);
        let held = host.file(&path);
        let refused = host.run(command, &args);
        assert_eq!(
            refused.error_code(),
            Some(t3dd_settings::codes::BEYOND_DEVICE_LIMIT),
            "{command}: {refused:?}"
        );
        assert_eq!(host.file(&path), held, "{command} wrote nothing");
        let admitted = host.run(command, &args.replace("1001", "1000"));
        assert_eq!(admitted.status, Status::Done, "{command}: {admitted:?}");
        assert_ne!(host.file(&path), held, "{command} writes what is admitted");
    }
}

/// Fault caught: a machine whose memory brings a value of the project within its limit, not
/// said by the check of the machines.
#[cfg(feature = "author-files")]
#[test]
fn machine_check_lists_values_brought_within_a_fact_limit() -> Outcome {
    use t3dd_settings::commands::commands::MachineCheckCommand;
    use t3dd_settings::commands::forms::MachineCheck;
    use t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES;
    // 32 GiB, for this project.
    const WANTED: u64 = 34_359_738_368;
    let mut host = Host::new(Start {
        pool: Some(WANTED),
        project: Some(
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"pool.budget_bytes\" = 34359738368\n",
        ),
        ..Start::default()
    });
    assert_eq!(crate::host::value(&mut host, BUDGET)?, WANTED.to_string());
    let check = host.run(MachineCheckCommand::NAME, r#"{"prefix":"pool."}"#);
    assert_eq!(check.status, Status::Done, "{check:?}");
    let check = check.result_as::<MachineCheck>().ok_or("the machines")?;
    let mut brought = 0;
    for machine in t3dd_settings::synthetic_machines() {
        let row = check
            .machines
            .iter()
            .find(|row| row.machine == machine.name)
            .ok_or("a row per machine")?;
        let allowed = match machine.facts.get(MEMORY_ALLOWED_BYTES) {
            t3dd_settings::FactValue::Unsigned(bytes) => Some(*bytes),
            _ => None,
        };
        let less = allowed.is_some_and(|allowed| allowed < WANTED);
        let expected: &[&str] = if less { &[BUDGET] } else { &[] };
        assert_eq!(row.clamped, expected, "{}", machine.name);
        brought += usize::from(less);
    }
    assert!(brought > 0 && brought < check.machines.len(), "{brought}");
    Ok(())
}
