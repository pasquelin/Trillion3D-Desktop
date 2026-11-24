//! The commands of the tool through its entry points: the catalogue, the call, the help, the
//! statuses; and the parity of every command across them.

use std::io;

use serde_json::Value;
use t3dd_command::{Status, codes};

use super::*;
use crate::build_time::series::{SeriesOptions, replay_arguments as series_replay};
use crate::build_time::{CargoColor, DEFAULT_PROFILE, Measure, Options, Seed, replay_arguments};
use crate::error::{Error, Result};

/// The answer of the process to `arguments`: its status, what it wrote out, what it wrote on
/// its error stream.
fn process(arguments: &[&str]) -> (u8, String, String) {
    let arguments: Vec<String> = arguments.iter().map(|word| (*word).to_owned()).collect();
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    let status = run(&arguments, &mut out, &mut errors);
    (
        status,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&errors).into_owned(),
    )
}

/// A text of a test, read as JSON.
fn json(text: &str) -> Result<Value> {
    crate::document::Shape::of("an answer of the tool").parse(text)
}

/// The tool, or the error of the test.
fn tool() -> Result<Tool> {
    Tool::new().map_err(|error| Error::Failed {
        message: error.to_string(),
    })
}

/// The schema of the catalogue (`t3dd.catalog.v1`), kept by the command registry.
const CATALOG_SCHEMA: &str =
    include_str!("../../../crates/t3dd_command/schema/catalog-v1.schema.json");

/// The faults of parity of the tool: its catalogue follows the schema of the catalogue; each
/// command of its registry is in it with the schemas of its arguments and of its result, its
/// examples are valid against the first, it is in the help, and a call with an argument it
/// does not take is refused with status 2.
fn parity_faults(registry: &Registry, catalog: &Value, help_text: &str) -> Vec<String> {
    let mut faults = Vec::new();
    let schema = serde_json::from_str::<Value>(CATALOG_SCHEMA)
        .map_err(|error| error.to_string())
        .and_then(|schema| jsonschema::validator_for(&schema).map_err(|error| error.to_string()));
    match schema {
        Ok(validator) => faults.extend(validator.iter_errors(catalog).map(|error| {
            format!(
                "the catalogue breaks its schema at {}: {error}",
                error.instance_path()
            )
        })),
        Err(error) => faults.push(format!("the schema of the catalogue: {error}")),
    }
    let described = catalog
        .get("commands")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if catalog.get("format").and_then(Value::as_str) != Some(t3dd_command::CATALOG_FORMAT) {
        faults.push("the catalogue does not say its format".to_owned());
    }
    for decl in registry.decls() {
        let Some(entry) = described
            .iter()
            .find(|entry| entry.get("name").and_then(Value::as_str) == Some(decl.name))
        else {
            faults.push(format!("{}: not in the catalogue", decl.name));
            continue;
        };
        let (Some(input), Some(_)) = (entry.get("input_schema"), entry.get("result_schema")) else {
            faults.push(format!("{}: a schema is missing", decl.name));
            continue;
        };
        match jsonschema::validator_for(input) {
            Ok(validator) => {
                for example in decl.examples {
                    let valid = serde_json::from_str::<Value>(example.args)
                        .is_ok_and(|args| validator.is_valid(&args));
                    if !valid {
                        faults.push(format!(
                            "{}: the example {} breaks its schema",
                            decl.name, example.args
                        ));
                    }
                }
            }
            Err(error) => faults.push(format!("{}: its schema: {error}", decl.name)),
        }
        if !help_text.contains(decl.name) {
            faults.push(format!("{}: not in the help", decl.name));
        }
    }
    faults
}

/// Every command of the tool reaches every surface of the tool: its catalogue, its help, its
/// gate; and the check of parity refuses a catalogue that lacks one. Run by the
/// `command-parity` step (docs/design/workspace.md §15.8, request D2).
#[test]
#[ignore = "run by the command-parity step"]
fn parity_dev_commands_reach_every_surface_of_the_tool() -> Result<()> {
    let tool = tool()?;
    let (status, catalog, _) = process(&[CATALOG_ENTRY]);
    assert_eq!(status, 0);
    let catalog = json(&catalog)?;
    let (status, help_text, _) = process(&[HELP_ENTRY]);
    assert_eq!(status, 0);
    let faults = parity_faults(&tool.registry, &catalog, &help_text);
    assert!(faults.is_empty(), "{faults:#?}");
    for decl in tool.registry.decls() {
        let (status, out, _) = process(&[
            CALL_ENTRY,
            decl.name,
            ARGS_OPTION,
            r#"{"no_such_argument": 1}"#,
        ]);
        assert_eq!(status, EXIT_USAGE, "{}: {out}", decl.name);
        let envelope = json(&out)?;
        assert_eq!(
            envelope["error"]["code"],
            codes::INVALID_ARGUMENTS.as_str(),
            "{}",
            decl.name
        );
    }
    // A catalogue that lost a command is refused.
    let mut lacking = catalog.clone();
    if let Some(commands) = lacking.get_mut("commands").and_then(Value::as_array_mut) {
        commands.pop();
    }
    assert_eq!(parity_faults(&tool.registry, &lacking, &help_text).len(), 1);
    // A catalogue that breaks its schema is refused.
    let mut broken = catalog;
    broken["commands"][0]["effect"] = Value::from("write");
    assert_eq!(parity_faults(&tool.registry, &broken, &help_text).len(), 1);
    Ok(())
}

/// A `persist` command runs as a job of the registry, which the call runs to its end on the
/// thread of the process: its envelope is the final one, never `pending`.
#[test]
fn a_persist_command_runs_as_a_job_to_its_end() -> Result<()> {
    let tool = tool()?;
    for name in ["dev.build_time.run_series", "dev.crate_skeleton.create"] {
        let effect = tool
            .registry
            .decls()
            .find(|decl| decl.name == name)
            .map(t3dd_command::CommandDecl::effect);
        assert_eq!(effect, Some(t3dd_command::Effect::Persist), "{name}");
    }
    // A crate that exists: nothing made, from the job.
    let envelope = tool
        .call(
            "dev.crate_skeleton.create",
            r#"{"crate": "t3dd_base"}"#,
            Box::new(io::sink()),
        )
        .map_err(|message| Error::Failed { message })?;
    assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    assert!(envelope.job.is_some());
    assert_eq!(exit_status(&envelope), 0);
    // Refused in the job: its final envelope says why.
    let envelope = tool
        .call(
            "dev.crate_skeleton.create",
            r#"{"crate": "t3dd_absent"}"#,
            Box::new(io::sink()),
        )
        .map_err(|message| Error::Failed { message })?;
    assert_eq!(envelope.status, Status::Failed);
    assert_eq!(exit_status(&envelope), EXIT_USAGE);
    // The tool answers each call once: no envelope left behind.
    assert!(tool.registry.take_outbound().is_none());
    Ok(())
}

#[test]
fn the_catalogue_holds_every_command_of_the_domain_dev() -> Result<()> {
    let tool = tool()?;
    let (status, out, errors) = process(&[CATALOG_ENTRY]);
    assert_eq!(status, 0, "{errors}");
    let catalog = json(&out)?;
    assert_eq!(catalog["format"], t3dd_command::CATALOG_FORMAT);
    assert_eq!(catalog["api_level"], t3dd_command::API_LEVEL);
    let names: Vec<&str> = catalog["commands"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| entry["name"].as_str())
        .collect();
    let declared: Vec<&str> = tool.registry.decls().map(|decl| decl.name).collect();
    assert_eq!(names, declared);
    // The commands of the design, and the one that runs an ignored test alone.
    for name in [
        "dev.bench.check",
        "dev.build_time.measure",
        "dev.build_time.run_series",
        "dev.check.run",
        "dev.crate_graph.check",
        "dev.crate_skeleton.create",
        "dev.features.list",
        "dev.ignored_test.run",
        "dev.math_api.check",
        "dev.math_usage.measure",
        "dev.target.check",
    ] {
        assert!(names.contains(&name), "{name}");
    }
    assert!(names.iter().all(|name| name.starts_with("dev.")));
    // The topics of the progress are declared.
    for topic in [
        "dev.build_time.trial_done",
        "dev.bench.waiting",
        "dev.bench.project_done",
        "dev.check.step_done",
    ] {
        assert!(tool.registry.topic(topic).is_some(), "{topic}");
    }
    Ok(())
}

#[test]
fn the_check_of_parity_passes_on_the_tool() -> Result<()> {
    let tool = tool()?;
    let catalog: Value =
        serde_json::from_slice(&tool.registry.catalog().full).map_err(|error| Error::Failed {
            message: error.to_string(),
        })?;
    let faults = parity_faults(&tool.registry, &catalog, &help(&tool.registry));
    assert!(faults.is_empty(), "{faults:#?}");
    Ok(())
}

#[test]
fn a_call_answers_its_envelope_and_its_status() -> Result<()> {
    // Arguments refused: 2, `invalid_arguments`, nothing run.
    let (status, out, _) = process(&[
        CALL_ENTRY,
        "dev.build_time.measure",
        ARGS_OPTION,
        r#"{"mode": "warm"}"#,
    ]);
    assert_eq!(status, EXIT_USAGE);
    assert_eq!(
        json(&out)?["error"]["code"],
        codes::INVALID_ARGUMENTS.as_str()
    );
    // What the arguments ask and cannot be: 2 too.
    let (status, out, _) = process(&[
        CALL_ENTRY,
        "dev.build_time.measure",
        ARGS_OPTION,
        r#"{"mode": "cold", "modified_crate": "leaf"}"#,
    ]);
    assert_eq!(status, EXIT_USAGE, "{out}");
    // A path copied from a published command, the label of the home directory left in: 2.
    let (status, out, _) = process(&[
        CALL_ENTRY,
        "dev.build_time.measure",
        ARGS_OPTION,
        r#"{"mode": "cold", "build_dir": "<home>/b"}"#,
    ]);
    assert_eq!(status, EXIT_USAGE, "{out}");
    assert!(out.contains("<home>"), "{out}");
    // An unknown command: 2.
    let (status, out, _) = process(&[CALL_ENTRY, "dev.nothing.run"]);
    assert_eq!(status, EXIT_USAGE);
    assert_eq!(
        json(&out)?["error"]["code"],
        codes::UNKNOWN_COMMAND.as_str()
    );
    // A selection not given: 2.
    let (status, _, _) = process(&[CALL_ENTRY, "dev.target.check"]);
    assert_eq!(status, EXIT_USAGE);
    // A command that runs: its envelope, done.
    let (status, out, errors) = process(&[CALL_ENTRY, "dev.math_api.check"]);
    assert_eq!(status, 0, "{out}{errors}");
    let envelope = json(&out)?;
    assert_eq!(envelope["format"], t3dd_command::RESULT_FORMAT);
    assert_eq!(envelope["status"], "done");
    assert!(
        envelope["result"]["files"]
            .as_u64()
            .is_some_and(|files| files > 0)
    );
    // A dry run answers the plan of a command that changes something, and runs nothing.
    let plan = tool()?;
    let mut source = CallSource::new(
        SOURCE_NUMBER,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    );
    let planned = plan
        .registry
        .call(
            &mut source,
            CallRequest::json("dev.build_time.measure", r#"{"mode": "cold"}"#).dry_run(),
        )
        .ready()
        .ok_or_else(|| Error::Failed {
            message: "a dry run answers at once".to_owned(),
        })?;
    assert_eq!(planned.status, Status::Done);
    Ok(())
}

#[test]
fn the_text_of_a_field_is_written_alone() -> Result<()> {
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARGS_OPTION,
        r#"{"platform": "linux"}"#,
        RESULT_TEXT_OPTION,
        "argument",
    ]);
    assert_eq!(status, 0, "{errors}");
    assert!(
        out.starts_with("--features=") && out.ends_with('\n'),
        "{out}"
    );
    let (status, _, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        RESULT_TEXT_OPTION,
        "nothing",
    ]);
    assert_eq!(status, EXIT_USAGE, "{errors}");
    Ok(())
}

#[test]
fn the_entry_points_refuse_what_they_do_not_understand() {
    for line in [
        &[][..],
        &["build-time", "cold"],
        &["crate-graph"],
        &["target-check", "web"],
        &["catalog", "extra"],
        &["call"],
        &["call", "dev.math_api.check", "--args"],
        &["call", "dev.math_api.check", "--args", "{}", "--args", "{}"],
        &["call", "dev.math_api.check", "--json"],
    ] {
        let (status, out, errors) = process(line);
        assert_eq!(status, EXIT_USAGE, "{line:?}");
        assert!(out.is_empty(), "{line:?}: {out}");
        assert!(errors.starts_with("error: "), "{line:?}: {errors}");
    }
    for help_word in ["help", "--help", "-h"] {
        let (status, out, _) = process(&[help_word]);
        assert_eq!(status, 0);
        assert!(out.contains("dev.crate_graph.check"), "{out}");
        assert!(out.contains("Exit status"), "{out}");
    }
}

/// The statuses of an error: 2 for what the arguments ask and cannot be, 3 with its reason
/// for a refusal, 1 for a failure.
#[test]
fn an_error_of_the_tool_is_answered_with_its_status_and_its_reason() {
    let code = |error: &Error| command_error(error, codes::INTERNAL).code();
    assert_eq!(
        code(&Error::Usage("no".to_owned())),
        codes::INVALID_ARGUMENTS
    );
    let missing = Error::TargetMissing {
        target: crate::features::WEB_TARGET.to_owned(),
    };
    let refused = command_error(&missing, codes::INTERNAL);
    assert_eq!(refused.code(), codes::UNAVAILABLE);
    assert!(
        format!("{:?}", refused.0).contains(crate::error::TARGET_MISSING),
        "{refused:?}"
    );
    let locked = Error::Refused {
        message: "the machine is held (machine_locked)".to_owned(),
    };
    assert_eq!(
        locked.answer(),
        crate::error::Answer::Refused {
            reason: "machine_locked"
        }
    );
    assert_eq!(locked.exit_status(), EXIT_REFUSED);
    assert_eq!(
        code(&Error::Failed {
            message: "no".to_owned()
        }),
        codes::INTERNAL
    );
}

/// The command that replays a measure, every argument spelled out, is accepted by the gate as
/// it is: its arguments are those the measure was given.
#[test]
fn the_replay_of_a_measure_is_a_call_the_tool_accepts() -> Result<()> {
    let options = Options {
        measure: Measure::Incremental,
        trials: std::num::NonZeroUsize::MIN,
        profile: DEFAULT_PROFILE.to_owned(),
        modified_crate: "leaf".to_owned(),
        allow_dependents: true,
        build_directory: None,
        keep_build_directory: false,
        cargo_color: CargoColor::Never,
        trial_timeout: None,
        seed: Seed::None,
        cargo_arguments: vec!["--package".to_owned(), "leaf".to_owned()],
    };
    let arguments = replay_arguments(&options, "target/b", None);
    assert_eq!(arguments["mode"], "incremental");
    assert_eq!(arguments["modified_crate"], "leaf");
    assert_eq!(arguments["allow_dependents"], true);
    assert_eq!(arguments["build_dir"], "target/b");
    assert_eq!(arguments["cargo_args"][1], "leaf");
    let replayed: build_time::MeasureArgs = measure_args(&arguments);
    let mut expected = options;
    expected.build_directory = Some(std::path::PathBuf::from("target/b"));
    assert_eq!(replayed.options()?, expected);
    // The line quotes the arguments as one word, and the gate reads them.
    let line = replay_line("dev.build_time.measure", &arguments);
    let words = crate::process::shell_words(&line);
    assert_eq!(
        words.get(..5).map(<[String]>::to_vec),
        Some(
            [
                "cargo",
                TOOL_ALIAS,
                CALL_ENTRY,
                "dev.build_time.measure",
                ARGS_OPTION
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
    let plan = tool()?;
    let mut source = CallSource::new(
        SOURCE_NUMBER,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    );
    let read = plan
        .registry
        .call(
            &mut source,
            CallRequest::json("dev.build_time.measure", &words[5]).dry_run(),
        )
        .ready()
        .map(|envelope| envelope.status);
    assert_eq!(read, Some(Status::Done));
    Ok(())
}

/// The arguments of a measure read from their JSON, as the gate reads them: every field of
/// `MeasureArgs`, by its name.
fn measure_args(value: &Value) -> build_time::MeasureArgs {
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let number = |key: &str| {
        value[key]
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .unwrap_or(0)
    };
    let mode = match value["mode"].as_str() {
        Some("cold") => Some(build_time::MeasureMode::Cold),
        Some("incremental") => Some(build_time::MeasureMode::Incremental),
        Some("no_change") => Some(build_time::MeasureMode::NoChange),
        Some("fresh_tree") => Some(build_time::MeasureMode::FreshTree),
        _ => None,
    };
    build_time::MeasureArgs {
        mode,
        trials: number("trials"),
        profile: text("profile").unwrap_or_default(),
        modified_crate: text("modified_crate"),
        allow_dependents: value["allow_dependents"].as_bool().unwrap_or(false),
        build_dir: text("build_dir"),
        keep_build_dir: value["keep_build_dir"].as_bool().unwrap_or(false),
        cargo_color: build_time::ColorChoice::default(),
        trial_timeout_seconds: number("trial_timeout_seconds"),
        seed: text("seed"),
        cargo_args: value["cargo_args"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    }
}

/// The replay of a series spells out its name, its folder, whether it is a trial, and every
/// setting of the machine side it read: the load limit as the rule `auto` when it took its
/// default, derived on the machine that runs it (docs/design/workspace.md §15.12, §15.19).
#[test]
fn the_replay_of_a_series_spells_out_its_machine_side() -> Result<()> {
    let args = build_time::SeriesArgs {
        name: "moteur-cold".to_owned(),
        mode: Some(build_time::MeasureMode::Cold),
        trial: true,
        poll_seconds: Some(3),
        allow_compilers: Some(true),
        ..build_time::SeriesArgs::default()
    };
    let asked: SeriesOptions = args.series()?;
    let machine = asked.machine_settings()?.written();
    let replay = series_replay(&asked, &machine, "target/b", Some("bench/x"), None);
    assert_eq!(replay["name"], "moteur-cold");
    assert_eq!(replay["results_dir"], "bench/x");
    assert_eq!(replay["trial"], true);
    assert_eq!(replay["poll_seconds"], 3);
    assert_eq!(replay["allow_compilers"], true);
    assert_eq!(replay["load_limit_percent"], bench_runner::DERIVED);
    assert_eq!(replay["wait_limit_seconds"], 600);
    assert!(replay["compilers"].is_array());
    assert!(replay.get("cooldown_seconds").is_none());
    // A name with a separator, and a measure not named, are refused.
    for refused in [
        build_time::SeriesArgs {
            name: "a/b".to_owned(),
            mode: Some(build_time::MeasureMode::Cold),
            ..build_time::SeriesArgs::default()
        },
        build_time::SeriesArgs {
            name: "s".to_owned(),
            ..build_time::SeriesArgs::default()
        },
    ] {
        assert!(matches!(refused.series(), Err(Error::Usage(_))));
    }
    Ok(())
}

/// The arguments of the machine side of a series are its settings, by their keys.
#[test]
fn the_arguments_of_a_series_are_the_settings_of_the_machine_side() -> Result<()> {
    let tool = tool()?;
    let decl = tool
        .registry
        .find("dev.build_time.run_series")
        .and_then(|id| tool.registry.decl(id))
        .ok_or_else(|| Error::Failed {
            message: "dev.build_time.run_series is declared".to_owned(),
        })?;
    let fields: Vec<&str> = decl.args.fields.iter().map(|field| field.name).collect();
    for setting in crate::build_time::series::series_machine_settings() {
        assert!(fields.contains(&setting.key), "{}", setting.key);
    }
    assert!(!fields.contains(&bench_runner::COOLDOWN.key));
    Ok(())
}
