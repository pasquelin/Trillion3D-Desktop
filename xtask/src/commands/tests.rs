//! The commands of the tool through its entry points: the catalogue, the call, the help, the
//! statuses; and the parity of every command across them.

use std::cell::RefCell;
use std::io;
use std::rc::Rc;

use serde_json::Value;
use t3dd_command::{Status, codes};

use super::*;
use crate::build_time::series::{SeriesOptions, replay_arguments as series_replay};
use crate::build_time::{CargoColor, Measure, Options, replay_arguments};
use crate::error::{Error, Result};
use crate::settings::{MachineWaitArgs, MachineWatchArgs};
#[cfg(unix)]
use crate::words::action;

/// An error stream of a test: what is written stays readable by the test once the process
/// handed the stream on.
#[derive(Clone, Default)]
struct Captured(Rc<RefCell<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The answer of the process to `arguments`: its status, what it wrote out, what it wrote on
/// its error stream, the events of a call among it.
fn process(arguments: &[&str]) -> (u8, String, String) {
    let arguments: Vec<String> = arguments.iter().map(|word| (*word).to_owned()).collect();
    let mut out = Vec::new();
    let errors = Captured::default();
    let status = run(&arguments, &mut out, Box::new(errors.clone()));
    let written = String::from_utf8_lossy(&errors.0.borrow()).into_owned();
    (status, String::from_utf8_lossy(&out).into_owned(), written)
}

/// The envelope of a call of `name` with `args` on `tool`, events dropped.
fn call(tool: &Tool, name: &str, args: &str) -> Result<Box<Envelope>> {
    tool.call(name, args, false, Box::new(io::sink()))
        .0
        .map_err(|message| Error::Failed { message })
}

/// The envelope of a dry run of `name` with `args` on `tool`: the plan, nothing run.
fn dry_run(tool: &Tool, name: &str, args: &str) -> Result<Box<Envelope>> {
    tool.seated(|| {
        tool.registry
            .call(&mut call_source(), CallRequest::json(name, args).dry_run())
            .ready()
    })
    .ok_or_else(|| Error::Failed {
        message: "a dry run answers at once".to_owned(),
    })
}

/// The summary of the plan `planned`, a dry run on `tool`: a failure when the dry run did not
/// pass or holds no summary, never an empty text.
fn planned_summary(tool: &Tool, planned: &Envelope) -> Result<String> {
    let answer = json(&planned.to_json(&tool.registry))?;
    if envelope_status(planned) != exit_status::DONE {
        return Err(Error::Failed {
            message: format!("the dry run did not pass: {answer}"),
        });
    }
    answer["result"]["summary"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::Failed {
            message: format!("the dry run holds no summary: {answer}"),
        })
}

/// A text of a test, read as JSON.
fn json(text: &str) -> Result<Value> {
    crate::document::Shape::of("an answer of the tool").parse(text)
}

/// The settings of the tooling for the values `session` gives, in a repository without a
/// project file: their declared defaults beneath.
fn resolved(session: &crate::settings::Session) -> Result<crate::settings::Resolved> {
    let bare = crate::test_support::TemporaryDirectory::create("commands-settings");
    crate::settings::resolve(bare.path(), session).map_err(|error| Error::Failed {
        message: format!("{error:?}"),
    })
}

/// The series `args` ask for, their settings resolved in a repository without a project file.
fn series_of(args: &build_time::SeriesArgs) -> Result<SeriesOptions> {
    args.series(&resolved(&args.session()?)?)
}

/// The tool, or the error of the test.
fn tool() -> Result<Tool> {
    // No variable of the machine where the test runs is read: a `T3DD_BENCH_*` variable
    // exported there makes no call or dry run of the tests refuse. Neither the folder of data of
    // the person nor the repository the tests run in is the storage of the tool: a command that
    // writes through it is refused, never written there.
    Tool::with_surroundings(crate::process::Surroundings {
        is_set: |_| false,
        cargo: crate::process::cargo_program(),
        machine_lock: bench_runner::machine_lock(),
        repository: crate::process::RepositoryRoot::given(None),
        data_folder: None,
    })
    .map_err(|error| Error::Failed {
        message: error.to_string(),
    })
}

/// Fault posed: the storage of the tool says every root has its place → without a folder of data,
/// a write reads the records of a reserve that does not exist, and fails.
#[test]
fn a_tool_without_a_folder_of_data_holds_no_reserve() -> Result<()> {
    let tool = tool()?;
    assert!(!tool.registry.storage().holds_root(StorageRoot::Backup));
    Ok(())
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
/// `command-parity` step (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.8, request D2).
#[test]
#[ignore = "run by the command-parity step"]
fn parity_dev_commands_reach_every_surface_of_the_tool() -> Result<()> {
    let tool = tool()?;
    let (status, catalog, _) = process(&[CATALOG_ENTRY]);
    assert_eq!(status, exit_status::DONE);
    let catalog = json(&catalog)?;
    let (status, help_text, _) = process(&[HELP_ENTRY]);
    assert_eq!(status, exit_status::DONE);
    let faults = parity_faults(&tool.registry, &catalog, &help_text);
    assert!(faults.is_empty(), "{faults:#?}");
    for decl in tool.registry.decls() {
        let (status, out, _) = process(&[
            CALL_ENTRY,
            decl.name,
            ARGS_OPTION,
            r#"{"no_such_argument": 1}"#,
        ]);
        assert_eq!(status, exit_status::USAGE, "{}: {out}", decl.name);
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
    for name in [
        "dev.build_time.run_series",
        "dev.crate_skeleton.create",
        "dev.crate_map.generate",
    ] {
        let effect = tool
            .registry
            .decls()
            .find(|decl| decl.name == name)
            .map(t3dd_command::CommandDecl::effect);
        assert_eq!(effect, Some(t3dd_command::Effect::Persist), "{name}");
    }
    // A crate that exists: nothing made, from the job.
    let envelope = call(
        &tool,
        "dev.crate_skeleton.create",
        r#"{"crate": "t3dd_base"}"#,
    )?;
    assert_eq!(envelope.status, Status::Unchanged, "{envelope:?}");
    assert!(envelope.job.is_some());
    assert_eq!(envelope_status(&envelope), exit_status::DONE);
    // Refused in the job: its final envelope says why.
    let envelope = call(
        &tool,
        "dev.crate_skeleton.create",
        r#"{"crate": "t3dd_absent"}"#,
    )?;
    assert_eq!(envelope.status, Status::Failed);
    assert_eq!(envelope_status(&envelope), exit_status::USAGE);
    // The tool answers each call once: no envelope left behind.
    assert!(tool.registry.take_outbound().is_none());
    Ok(())
}

#[test]
fn the_catalogue_holds_every_command_of_the_domain_dev() -> Result<()> {
    let tool = tool()?;
    let (status, out, errors) = process(&[CATALOG_ENTRY]);
    assert_eq!(status, exit_status::DONE, "{errors}");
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
        "dev.bare_graph.check",
        "dev.bench.check",
        "dev.bench.run",
        "dev.build_time.measure",
        "dev.build_time.run_series",
        "dev.check.run",
        "dev.conformity.check",
        "dev.crate_graph.check",
        "dev.crate_map.generate",
        "dev.crate_skeleton.create",
        "dev.features.list",
        "dev.hardcoded.check",
        "dev.ignored_test.run",
        "dev.math_api.check",
        "dev.math_usage.measure",
        "dev.notification_bundle.clear",
        "dev.notification_bundle.create",
        "dev.settings_coverage.check",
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
        "dev.bench.started",
        "dev.bench.ended",
        "dev.check.step_done",
        "dev.settings_coverage.step_done",
    ] {
        assert!(tool.registry.topic(topic).is_some(), "{topic}");
    }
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
    assert_eq!(status, exit_status::USAGE);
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
    assert_eq!(status, exit_status::USAGE, "{out}");
    // A path copied from a published command, the label of the home directory left in: 2.
    let (status, out, _) = process(&[
        CALL_ENTRY,
        "dev.build_time.measure",
        ARGS_OPTION,
        r#"{"mode": "cold", "build_dir": "<home>/b"}"#,
    ]);
    assert_eq!(status, exit_status::USAGE, "{out}");
    assert!(out.contains("<home>"), "{out}");
    // An unknown command: 2.
    let (status, out, _) = process(&[CALL_ENTRY, "dev.nothing.run"]);
    assert_eq!(status, exit_status::USAGE);
    assert_eq!(
        json(&out)?["error"]["code"],
        codes::UNKNOWN_COMMAND.as_str()
    );
    // A selection not given: 2.
    let (status, _, _) = process(&[CALL_ENTRY, "dev.target.check"]);
    assert_eq!(status, exit_status::USAGE);
    // A command that runs: its envelope, done.
    let (status, out, errors) = process(&[CALL_ENTRY, "dev.math_api.check"]);
    assert_eq!(status, exit_status::DONE, "{out}{errors}");
    let envelope = json(&out)?;
    assert_eq!(envelope["format"], t3dd_command::RESULT_FORMAT);
    assert_eq!(envelope["status"], "done");
    assert!(
        envelope["result"]["files"]
            .as_u64()
            .is_some_and(|files| files > 0)
    );
    // A dry run answers the plan of a command that changes something, and runs nothing.
    let planned = dry_run(&tool()?, "dev.build_time.measure", r#"{"mode": "cold"}"#)?;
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
    assert_eq!(status, exit_status::DONE, "{errors}");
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
    assert_eq!(status, exit_status::USAGE, "{errors}");
    // A field the result does not hold is refused before the command runs: had it run, the
    // step would have been said.
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.check.run",
        ARGS_OPTION,
        r#"{"steps": ["fmt"]}"#,
        RESULT_TEXT_OPTION,
        "stepz",
    ]);
    assert_eq!(status, exit_status::USAGE, "{errors}");
    assert!(out.is_empty(), "{out}");
    assert!(errors.contains("no text field `stepz`"), "{errors}");
    assert!(!errors.contains("dev.check.step_done"), "{errors}");
    // A command that fails with a field asked: nothing on the output the script reads, the
    // envelope and the reason where a person reads them.
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARGS_OPTION,
        r#"{"platform": "plan9"}"#,
        RESULT_TEXT_OPTION,
        "argument",
    ]);
    assert_eq!(status, exit_status::USAGE, "{errors}");
    assert!(out.is_empty(), "{out}");
    assert!(
        errors.contains("error: dev.features.list: unknown platform `plan9`"),
        "{errors}"
    );
    assert!(errors.contains(t3dd_command::RESULT_FORMAT), "{errors}");
    Ok(())
}

/// An envelope of the tool as JSON, its invocation left out: the one member that differs
/// between two calls of two registries.
fn without_invocation(text: &str) -> Result<Value> {
    let mut envelope = json(text)?;
    if let Some(members) = envelope.as_object_mut() {
        members.remove("invocation");
    }
    Ok(envelope)
}

/// `--dry-run` answers as a dry run in a host: the same envelope as the registry of the tool
/// answers to a dry-run request, its invocation aside: the plan, never the run. That the run
/// writes nothing is the dry run of the registry, proved by its own tests: every crate of the
/// table exists in the repository, so no call here could write one.
#[test]
fn the_dry_run_option_answers_as_a_dry_run_request() -> Result<()> {
    // A `persist` command: run, it would answer `unchanged` (the crate exists), without a plan;
    // its dry run answers its plan, `done`.
    let name = "dev.crate_skeleton.create";
    let args = r#"{"crate": "t3dd_base"}"#;
    let (status, out, errors) = process(&[CALL_ENTRY, name, ARGS_OPTION, args, DRY_RUN_OPTION]);
    assert_eq!(status, exit_status::DONE, "{out}{errors}");
    let tool = tool()?;
    let planned = dry_run(&tool, name, args)?;
    assert!(planned.dry_run);
    assert_eq!(
        without_invocation(&out)?,
        without_invocation(&planned.to_json(&tool.registry))?
    );
    let answer = json(&out)?;
    assert_eq!(answer["dry_run"], true, "{answer}");
    assert_eq!(answer["status"], "done", "{answer}");
    assert!(
        answer["result"]["summary"]
            .as_str()
            .is_some_and(|summary| summary.contains("t3dd_base")),
        "{answer}"
    );
    Ok(())
}

/// A dry run answers a plan, never the result of the command: asked with the text of a field,
/// it is refused, before any call.
#[test]
fn dry_run_and_result_text_together_are_refused() {
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARGS_OPTION,
        r#"{"platform": "linux"}"#,
        DRY_RUN_OPTION,
        RESULT_TEXT_OPTION,
        "argument",
    ]);
    assert_eq!(status, exit_status::USAGE, "{errors}");
    assert!(out.is_empty(), "{out}");
    assert!(errors.starts_with("error: "), "{errors}");
    assert!(errors.contains("a dry run answers a plan"), "{errors}");
}

/// `--dry-run` is a flag given once at most.
#[test]
fn dry_run_given_twice_is_refused() {
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.math_api.check",
        DRY_RUN_OPTION,
        DRY_RUN_OPTION,
    ]);
    assert_eq!(status, exit_status::USAGE, "{errors}");
    assert!(out.is_empty(), "{out}");
    assert!(
        errors.contains(&format!("`{DRY_RUN_OPTION}` is given twice")),
        "{errors}"
    );
}

/// Each topic of the tool that counts its progress carries its rank, counted from 1, with its
/// number, under a pair of `PROGRESS_PAIRS`: the federation reads its ratio from them. A pair
/// is a field and the field of the same name in the plural; one the table does not hold fails,
/// and so does a pair of the table no topic carries. A topic that says a piece of work ended
/// (its name ends with `_done`) counts: it carries a pair of the table, unless it is written
/// among the exceptions below.
#[test]
fn every_counted_event_of_the_tool_names_a_progress_pair() {
    use t3dd_command::grammar::PROGRESS_PAIRS;
    // Fixed (structure): the end of the name of a topic that says a piece of work ended.
    const DONE_ENDING: &str = "_done";
    // The topics ending so that do not count, each with its reason: none today.
    const UNCOUNTED: &[&str] = &[];
    let mut carried = Vec::new();
    for topic in events::topics::SET.topics {
        let names: Vec<&str> = topic
            .payload
            .fields
            .iter()
            .map(|field| field.name)
            .collect();
        let pairs_carried = carried.len();
        for rank in &names {
            let number = format!("{rank}s");
            if !names.contains(&number.as_str()) {
                continue;
            }
            let pair = PROGRESS_PAIRS
                .iter()
                .find(|(known, count)| known == rank && *count == number);
            assert!(
                pair.is_some(),
                "{}: `{rank}` counts under a pair the federation does not read",
                topic.name
            );
            carried.extend(pair);
        }
        if topic.name.ends_with(DONE_ENDING) && !UNCOUNTED.contains(&topic.name) {
            assert!(
                carried.len() > pairs_carried,
                "{}: says a piece of work ended and carries no pair of the federation",
                topic.name
            );
        }
    }
    for pair in PROGRESS_PAIRS {
        assert!(
            carried.contains(&pair),
            "{pair:?}: no topic of the tool carries it"
        );
    }
}

/// The check before the call takes the fields the envelope reads as text, and those only: a
/// text, optional or not; never a name, an identifier or a number, which the call would then
/// fail to read after running for nothing.
#[test]
fn only_a_field_the_envelope_reads_as_text_is_taken_before_the_call() {
    let described = serde_json::json!({"result_schema": {"properties": {
        "said": {"type": "string", "x-t3dd-kind": "text"},
        "maybe": {"anyOf": [{"type": "string", "x-t3dd-kind": "text"}, {"type": "null"}]},
        "who": {"type": "string", "x-t3dd-kind": "name"},
        "id": {"type": "string", "pattern": "^[0-9a-f]{16}-[0-9a-f]{16}$"},
        "count": {"type": "integer"},
    }}});
    for field in ["said", "maybe"] {
        assert!(holds_text_field(Some(&described), field), "{field}");
    }
    for field in ["who", "id", "count", "absent"] {
        assert!(!holds_text_field(Some(&described), field), "{field}");
    }
    // A command the registry does not know is left to the call.
    assert!(holds_text_field(None, "who"));
}

/// A command that fails says why on the error stream too, its envelope on the output.
#[test]
fn a_failed_command_says_why_on_the_error_stream() -> Result<()> {
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARGS_OPTION,
        r#"{"platform": "plan9"}"#,
    ]);
    assert_eq!(status, exit_status::USAGE);
    assert_eq!(json(&out)?["status"], "failed");
    assert!(
        errors.starts_with("error: dev.features.list: unknown platform"),
        "{errors}"
    );
    Ok(())
}

/// What follows the events of a call (`events::follow`, `announce`, `stop`, which `Tool::call`
/// uses) writes each event as one line on the stream it is given, and gives that stream back
/// when it stops. No command announces an event without real work (a build, the checks, the
/// projects of `bench/`), so the call itself is not run here.
#[test]
fn the_events_of_a_call_go_to_the_given_error_stream() -> Result<()> {
    let tool = tool()?;
    let errors = Captured::default();
    let source = call_source();
    assert!(events::follow(&tool.registry, source.id(), Box::new(errors.clone())).is_ok());
    events::announce(
        &tool.registry,
        t3dd_command::InvocationId::NONE,
        &events::topics::STEP_DONE,
        [1, 2, 1, 40],
    );
    let mut back = events::stop(&tool.registry);
    let _written = writeln!(back, "after").is_ok();
    let written = String::from_utf8_lossy(&errors.0.borrow()).into_owned();
    assert_eq!(
        written,
        "dev.check.step_done step=1 steps=2 passed=1 milliseconds=40\nafter\n"
    );
    Ok(())
}

/// The conformity check answers through the registry: the sections it was asked, the files it
/// read, its verdict and a status that says it, whatever the state of the repository; a section
/// no check has is refused with status 2.
#[test]
fn the_conformity_check_answers_its_report() -> Result<()> {
    let tool = tool()?;
    let envelope = call(
        &tool,
        "dev.conformity.check",
        r#"{"sections": ["structure", "5"], "threads": 1}"#,
    )?;
    let answer = json(&envelope.to_json(&tool.registry))?;
    assert_eq!(
        answer["result"]["sections"],
        serde_json::json!(["structure", "gate"])
    );
    // The threads that read the files, as the program says them.
    assert_eq!(answer["result"]["threads"], 1, "{answer}");
    // Whether the repository conforms is the step `conformity`'s business, not this test's: a
    // design not validated while its crate has code fails there. Here, the answer is well formed
    // and its status says its verdict.
    let passed = answer["result"]["passed"].as_bool();
    assert!(passed.is_some(), "{answer}");
    assert_eq!(
        envelope_status(&envelope) == exit_status::DONE,
        passed == Some(true),
        "{envelope:?}"
    );
    assert!(
        answer["result"]["files"]
            .as_u64()
            .is_some_and(|files| files > 0)
    );
    let refused = call(
        &tool,
        "dev.conformity.check",
        r#"{"sections": ["licences"]}"#,
    )?;
    assert_eq!(envelope_status(&refused), exit_status::USAGE);
    Ok(())
}

/// The check of the hard-coded values answers through the registry, as the step `hardcoded`
/// calls it: done on a sample that holds nothing refused; failed with status 1, each literal in
/// the result, on a sample that holds some; a path that names nothing, or a value its setting
/// refuses, refused with status 2. The same answers by the call and by its dry run.
#[test]
fn the_hardcoded_check_answers_its_report() -> Result<()> {
    let tool = tool()?;
    let admitted = call(
        &tool,
        "dev.hardcoded.check",
        r#"{"paths": ["xtask/tests/hardcoded/admitted.rs"]}"#,
    )?;
    let answer = json(&admitted.to_json(&tool.registry))?;
    assert_eq!(envelope_status(&admitted), exit_status::DONE, "{answer}");
    assert_eq!(answer["result"]["passed"], true);
    assert_eq!(answer["result"]["files"], 1);
    let refused = call(
        &tool,
        "dev.hardcoded.check",
        r#"{"paths": ["xtask/tests/hardcoded/refused.rs"]}"#,
    )?;
    let answer = json(&refused.to_json(&tool.registry))?;
    assert_eq!(envelope_status(&refused), exit_status::FAILED, "{answer}");
    assert_eq!(
        answer["error"]["code"],
        crate::commands::hardcoded::commands::LITERALS_REFUSED.as_str()
    );
    let first = &answer["result"]["refused"][0];
    assert_eq!(first["file"], "xtask/tests/hardcoded/refused.rs");
    assert_eq!(first["reason"], "literal-in-expression");
    assert!(first["line"].as_u64().is_some_and(|line| line > 1));
    // The list given replaces the default: 2 admitted, 0 no longer.
    let given = call(
        &tool,
        "dev.hardcoded.check",
        r#"{"paths": ["xtask/tests/hardcoded/refused.rs"], "allowed_literals": [2]}"#,
    )?;
    let given = json(&given.to_json(&tool.registry))?;
    let literals: Vec<&str> = given["result"]["refused"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| entry["literal"].as_str())
        .collect();
    assert!(literals.contains(&"0") && !literals.contains(&"2"));
    for args in [
        r#"{"paths": ["crates/*/absent"]}"#,
        r#"{"allowed_literals": [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]}"#,
    ] {
        let refused = call(&tool, "dev.hardcoded.check", args)?;
        assert_eq!(envelope_status(&refused), exit_status::USAGE, "{args}");
        let planned = dry_run(&tool, "dev.hardcoded.check", args)?;
        assert_eq!(envelope_status(&planned), exit_status::USAGE, "{args}");
    }
    // The dry run names the folders left out only when there are some.
    let summary = |args: &str| -> Result<String> {
        let planned = dry_run(&tool, "dev.hardcoded.check", args)?;
        planned_summary(&tool, &planned)
    };
    let none = summary(r#"{"paths": ["bench/*/src"], "excluded_paths": []}"#)?;
    assert!(!none.contains("but under"), "{none}");
    let some = summary(r#"{"paths": ["bench/*/src"], "excluded_paths": ["bench/prep-ecs"]}"#)?;
    assert!(some.contains(", but under bench/prep-ecs,"), "{some}");
    Ok(())
}

/// The graph of the settings without options holds neither `toml_edit` nor `toml_parser`, as
/// the step `settings-no-default` checks; a package it holds, named refused, fails the call
/// with status 1; a call without a package is refused with status 2.
#[test]
fn the_bare_graph_refuses_what_it_holds() -> Result<()> {
    let tool = tool()?;
    let clean = call(
        &tool,
        "dev.bare_graph.check",
        r#"{"package": "t3dd_settings", "refused": ["toml_edit", "toml_parser"]}"#,
    )?;
    let answer = json(&clean.to_json(&tool.registry))?;
    assert_eq!(envelope_status(&clean), exit_status::DONE, "{answer}");
    assert!(
        answer["result"]["packages"]
            .as_u64()
            .is_some_and(|count| count > 1)
    );
    let held = call(
        &tool,
        "dev.bare_graph.check",
        r#"{"package": "t3dd_settings", "refused": ["t3dd_base"]}"#,
    )?;
    let answer = json(&held.to_json(&tool.registry))?;
    assert_eq!(envelope_status(&held), exit_status::FAILED, "{answer}");
    assert_eq!(answer["result"]["found"][0], "t3dd_base");
    let unnamed = call(&tool, "dev.bare_graph.check", r#"{"refused": ["x"]}"#)?;
    assert_eq!(envelope_status(&unnamed), exit_status::USAGE);
    let empty = call(
        &tool,
        "dev.bare_graph.check",
        r#"{"package": "t3dd_settings", "refused": [""]}"#,
    )?;
    assert_eq!(envelope_status(&empty), exit_status::USAGE);
    // The dry run refuses what the call refuses, and plans the rest.
    for (args, status) in [
        (r#"{"refused": ["x"]}"#, exit_status::USAGE),
        (
            r#"{"package": "t3dd_settings", "refused": [""]}"#,
            exit_status::USAGE,
        ),
        (
            r#"{"package": "t3dd_settings", "refused": ["toml_edit"]}"#,
            0,
        ),
    ] {
        let planned = dry_run(&tool, "dev.bare_graph.check", args)?;
        assert_eq!(envelope_status(&planned), status, "{args}");
    }
    Ok(())
}

/// The dry run of `dev.check.run` refuses the words the call refuses, by the same function.
#[test]
fn the_dry_run_refuses_what_the_call_refuses() -> Result<()> {
    let tool = tool()?;
    for word in ["help", "--help"] {
        let planned = dry_run(
            &tool,
            "dev.check.run",
            &format!(r#"{{"steps": ["{word}"]}}"#),
        )?;
        assert_eq!(envelope_status(&planned), exit_status::USAGE, "{word}");
    }
    // The shell is read as the call reads it, the `PATH` left aside: an empty value, or the
    // launcher of the Linux subsystem of Windows named, is refused.
    for shell in ["", "C:/Windows/System32/bash.exe"] {
        let planned = dry_run(
            &tool,
            "dev.check.run",
            &format!(r#"{{"shell": "{shell}"}}"#),
        )?;
        assert_eq!(envelope_status(&planned), exit_status::USAGE, "{shell}");
    }
    // Without a step named, the plan reads the default steps of the script, as the call does
    // (`planned_steps`), and names them.
    let planned = dry_run(&tool, "dev.check.run", "{}")?;
    assert_eq!(envelope_status(&planned), exit_status::DONE);
    let summary = planned_summary(&tool, &planned)?;
    assert!(
        summary.contains("fmt") && summary.contains("command-parity"),
        "{summary}"
    );
    Ok(())
}

/// The dry run of each command refuses what its call refuses, by the same function: a target
/// check without its selection, the features of an unknown platform, a crate the table does
/// not hold, an ignored test whose package or path is not named, a folder that is not a
/// project of `bench/`; and plans what its call accepts.
#[test]
fn every_dry_run_refuses_what_its_call_refuses() -> Result<()> {
    let tool = tool()?;
    for (name, args) in [
        ("dev.target.check", "{}"),
        ("dev.features.list", r#"{"platform": "plan9"}"#),
        ("dev.crate_skeleton.create", r#"{"crate": "t3dd_absent"}"#),
        ("dev.ignored_test.run", "{}"),
        ("dev.ignored_test.run", r#"{"package": "xtask"}"#),
        ("dev.conformity.check", r#"{"sections": ["licences"]}"#),
        // A project is named from the folder the tool runs in: `xtask/` for the tests.
        ("dev.bench.check", r#"{"projects": ["../bench/nope"]}"#),
        // A library the benches share, a folder of no bench, a load limit that is no number.
        ("dev.bench.run", r#"{"bench": "shared"}"#),
        ("dev.bench.run", r#"{"bench": "temps-de-build"}"#),
        (
            "dev.bench.run",
            r#"{"bench": "prep-pistes", "load_limit_percent": "lots"}"#,
        ),
    ] {
        let planned = dry_run(&tool, name, args)?;
        assert_eq!(
            envelope_status(&planned),
            exit_status::USAGE,
            "{name} {args}"
        );
        assert_eq!(
            planned.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{name} {args}"
        );
    }
    for (name, args) in [
        ("dev.target.check", r#"{"selection": "web"}"#),
        ("dev.features.list", r#"{"platform": "linux"}"#),
        ("dev.crate_skeleton.create", r#"{"crate": "t3dd_base"}"#),
        (
            "dev.ignored_test.run",
            r#"{"package": "xtask", "test": "commands::tests::a"}"#,
        ),
        (
            "dev.bench.check",
            r#"{"projects": ["../bench/prep-maths"]}"#,
        ),
        (
            "dev.bench.run",
            r#"{"bench": "prep-pistes", "trial": true}"#,
        ),
    ] {
        let planned = dry_run(&tool, name, args)?;
        assert_eq!(
            envelope_status(&planned),
            exit_status::DONE,
            "{name} {args}"
        );
    }
    Ok(())
}

/// Values given one by one (`--arg <name> <value>`) are formed into the arguments of the
/// command by the tool, as the schema of each says: a script passes values and never writes
/// JSON.
#[test]
fn values_given_one_by_one_are_formed_by_the_tool() -> Result<()> {
    let (status, out, errors) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARG_OPTION,
        "platform",
        "linux",
        RESULT_TEXT_OPTION,
        "argument",
    ]);
    assert_eq!(status, exit_status::DONE, "{errors}");
    assert!(out.starts_with("--features="), "{out}");
    let tool = tool()?;
    let values = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    let described = described_command(&tool.registry, "dev.build_time.measure");
    let formed = json_of_values(
        described.as_ref(),
        &values(&[
            ("mode", "cold"),
            ("trials", "2"),
            ("keep_build_dir", "true"),
            ("build_dir", "/tmp/b \"q\" \\w"),
            ("cargo_args", "--package"),
            ("cargo_args", "leaf"),
        ]),
    )
    .map_err(|message| Error::Failed { message })?;
    assert_eq!(
        json(&formed)?,
        serde_json::json!({
            "mode": "cold",
            "trials": 2,
            "keep_build_dir": true,
            "build_dir": "/tmp/b \"q\" \\w",
            "cargo_args": ["--package", "leaf"],
        })
    );
    // What the schema refuses is said before the call; an argument the command does not take
    // goes to the gate, which refuses it.
    for refused in [
        values(&[("trials", "two")]),
        values(&[("keep_build_dir", "yes")]),
        values(&[("mode", "cold"), ("mode", "warm")]),
    ] {
        assert!(
            json_of_values(described.as_ref(), &refused).is_err(),
            "{refused:?}"
        );
    }
    let (status, out, _) = process(&[
        CALL_ENTRY,
        "dev.features.list",
        ARG_OPTION,
        "no_such_argument",
        "1",
    ]);
    assert_eq!(status, exit_status::USAGE);
    assert_eq!(
        json(&out)?["error"]["code"],
        codes::INVALID_ARGUMENTS.as_str()
    );
    // The two ways at once are refused, as a name without its value.
    for line in [
        &[
            CALL_ENTRY,
            "dev.features.list",
            ARGS_OPTION,
            "{}",
            ARG_OPTION,
            "platform",
            "linux",
        ][..],
        &[CALL_ENTRY, "dev.features.list", ARG_OPTION, "platform"],
    ] {
        let (status, _, errors) = process(line);
        assert_eq!(status, exit_status::USAGE, "{line:?}");
        assert!(errors.starts_with("error: "), "{errors}");
    }
    Ok(())
}

/// A word the script takes for an option or its help is not a step: refused, nothing run.
#[test]
fn a_word_that_is_not_a_step_is_refused() -> Result<()> {
    for word in ["--help", "help", "--cargo-deny-install"] {
        let (status, out, errors) = process(&[
            CALL_ENTRY,
            "dev.check.run",
            ARGS_OPTION,
            &format!(r#"{{"steps": ["{word}"]}}"#),
        ]);
        assert_eq!(status, exit_status::USAGE, "{word}: {errors}");
        assert_eq!(
            json(&out)?["error"]["code"],
            codes::INVALID_ARGUMENTS.as_str()
        );
        assert!(!errors.contains("step_done"), "{word}: {errors}");
    }
    Ok(())
}

/// What fails before a command works (no repository where the tool runs) answers `internal`,
/// never the code that says its work failed.
#[test]
fn what_fails_before_the_work_is_internal() -> Result<()> {
    let outside = crate::test_support::TemporaryDirectory::create("no-repository");
    match repository_root(outside.path()) {
        Err(error) => assert_eq!(error.code(), codes::INTERNAL),
        Ok(root) => panic!("a temporary folder in a repository: {}", root.display()),
    }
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
        assert_eq!(status, exit_status::USAGE, "{line:?}");
        assert!(out.is_empty(), "{line:?}: {out}");
        assert!(errors.starts_with("error: "), "{line:?}: {errors}");
    }
    for help_word in ["help", "--help", "-h"] {
        let (status, out, _) = process(&[help_word]);
        assert_eq!(status, exit_status::DONE);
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
    assert_eq!(locked.exit_status(), exit_status::REFUSED);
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
        trials: std::num::NonZeroUsize::MIN,
        // The measure reads the leaf: the replay spells out the crate it planned.
        modified_crate: None,
        allow_dependents: true,
        cargo_color: CargoColor::Always,
        trial_timeout: std::num::NonZeroU64::new(30),
        cargo_arguments: vec!["--package".to_owned(), "leaf".to_owned()],
        ..crate::settings::BuildTimeSettings::default().measure_options(Measure::Incremental)?
    };
    let arguments = replay_arguments(&options, Some("leaf"), "target/b", None);
    assert_eq!(arguments["mode"], "incremental");
    assert_eq!(arguments["modified_crate"], "leaf");
    assert_eq!(arguments["allow_dependents"], true);
    assert_eq!(arguments["build_dir"], "target/b");
    assert_eq!(arguments["cargo_args"][1], "leaf");
    let mut expected = options;
    expected.build_directory = Some(std::path::PathBuf::from("target/b"));
    expected.modified_crate = Some("leaf".to_owned());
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
    // The plan of the dry run says every option the gate read: those of the measure replayed.
    let plan = tool()?;
    let planned = dry_run(&plan, "dev.build_time.measure", &words[5])?;
    assert_eq!(planned.status, Status::Done);
    let planned = json(&planned.to_json(&plan.registry))?;
    assert_eq!(
        planned["result"]["summary"],
        build_time::measure_summary(&expected)
    );
    Ok(())
}

/// The options keep the crate the arguments name, and leave the leaf to the measure when they
/// name none: it reads the graph of the workspace it measures, once.
#[test]
fn an_incremental_measure_naming_no_crate_leaves_the_leaf_to_the_measure() -> Result<()> {
    let settings = crate::settings::BuildTimeSettings::default();
    let measure = |mode, modified_crate| build_time::MeasureArgs {
        mode: Some(mode),
        modified_crate,
        ..build_time::MeasureArgs::default()
    };
    let unnamed = measure(build_time::MeasureMode::Incremental, None).options(&settings)?;
    assert_eq!(unnamed.modified_crate, None);
    let named = measure(
        build_time::MeasureMode::Incremental,
        Some("t3dd_base".to_owned()),
    )
    .options(&settings)?;
    assert_eq!(named.modified_crate.as_deref(), Some("t3dd_base"));
    Ok(())
}

/// The arguments of the measured build that undo what the measure sets, or silence the log it reads,
/// are refused from the arguments alone.
#[test]
fn an_argument_that_undoes_the_measure_is_refused() {
    let settings = crate::settings::BuildTimeSettings::default();
    let given = |arguments: &[&str]| {
        build_time::MeasureArgs {
            mode: Some(build_time::MeasureMode::Cold),
            cargo_args: arguments.iter().map(|&word| word.to_owned()).collect(),
            ..build_time::MeasureArgs::default()
        }
        .options(&settings)
    };
    for undoing in [
        &["--target-dir", "elsewhere"][..],
        &["--target-dir=elsewhere"],
        &["--color=never"],
        &["-vq"],
    ] {
        assert!(
            matches!(given(undoing), Err(Error::Usage(_))),
            "{undoing:?}"
        );
    }
    assert!(given(&["--package", "leaf"]).is_ok());
}

/// An incremental measure given arguments for its build and no crate is refused (2) from its
/// arguments alone: by the dry run of the measure and of the series as by the call, before
/// anything is read or held; a crate named, or no argument, plans.
#[test]
fn a_build_given_arguments_names_its_crate_even_in_a_dry_run() -> Result<()> {
    let tool = tool()?;
    for (name, args) in [
        (
            "dev.build_time.measure",
            r#"{"mode": "incremental", "cargo_args": ["--package", "p0-profilage"]}"#,
        ),
        (
            "dev.build_time.run_series",
            r#"{"name": "s", "mode": "incremental", "cargo_args": ["--package", "p0-profilage"]}"#,
        ),
    ] {
        let planned = dry_run(&tool, name, args)?;
        assert_eq!(
            envelope_status(&planned),
            exit_status::USAGE,
            "{name} {args}"
        );
    }
    for args in [
        r#"{"mode": "incremental", "modified_crate": "p0-profilage", "cargo_args": ["--package", "p0-profilage"]}"#,
        r#"{"mode": "incremental"}"#,
    ] {
        let planned = dry_run(&tool, "dev.build_time.measure", args)?;
        assert_eq!(planned.status, Status::Done, "{args}");
    }
    Ok(())
}

/// What a published command still holds of the home directory is refused in every argument the
/// replay may hide it in, before anything runs.
#[test]
fn the_label_of_the_home_directory_is_refused_in_every_argument() {
    let incremental = || build_time::MeasureArgs {
        mode: Some(build_time::MeasureMode::Incremental),
        ..build_time::MeasureArgs::default()
    };
    for args in [
        build_time::MeasureArgs {
            profile: "<home>".to_owned(),
            ..incremental()
        },
        build_time::MeasureArgs {
            modified_crate: Some("<home>".to_owned()),
            ..incremental()
        },
        build_time::MeasureArgs {
            cargo_args: vec!["--config".to_owned(), "<home>/x.toml".to_owned()],
            ..incremental()
        },
        build_time::MeasureArgs {
            build_dir: Some("<home>/b".to_owned()),
            ..incremental()
        },
    ] {
        assert!(
            matches!(
                args.options(&crate::settings::BuildTimeSettings::default()),
                Err(Error::Usage(message)) if message.contains("<home>")
            ),
            "{args:?}"
        );
    }
}

/// The arguments of a cold measure.
fn cold() -> build_time::MeasureArgs {
    build_time::MeasureArgs {
        mode: Some(build_time::MeasureMode::Cold),
        ..build_time::MeasureArgs::default()
    }
}

/// The arguments of the wait for a quiet machine that give the load limit `text`.
fn load_limit(text: &str) -> MachineWaitArgs {
    MachineWaitArgs {
        load_limit_percent: Some(text.to_owned()),
        ..MachineWaitArgs::default()
    }
}

/// The replay of a series spells out its name, its folder, whether it is a trial, and every
/// setting of the machine side it read: the load limit as the rule `auto` when it took its
/// default, derived on the machine that runs it (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.12, §15.19).
#[test]
fn the_replay_of_a_series_spells_out_its_machine_side() -> Result<()> {
    let args = build_time::SeriesArgs {
        name: "moteur-cold".to_owned(),
        measure: cold(),
        trial: true,
        wait: MachineWaitArgs {
            poll_seconds: Some(3),
            ..MachineWaitArgs::default()
        },
        watch: MachineWatchArgs {
            allow_compilers: Some(true),
            ..MachineWatchArgs::default()
        },
        ..build_time::SeriesArgs::default()
    };
    let asked: SeriesOptions = series_of(&args)?;
    let machine = asked.machine_settings()?.written();
    let replay = series_replay(&asked, None, &machine, "target/b", Some("bench/x"), None);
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
            measure: cold(),
            ..build_time::SeriesArgs::default()
        },
        build_time::SeriesArgs {
            name: "s".to_owned(),
            ..build_time::SeriesArgs::default()
        },
    ] {
        assert!(matches!(series_of(&refused), Err(Error::Usage(_))));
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

/// The surroundings of a test, its Cargo `cargo` in `tools` ([`crate::test_support::surroundings`]).
fn test_surroundings(
    tools: &crate::test_support::TemporaryDirectory,
    is_set: bench_runner::VariableTest,
) -> crate::process::Surroundings {
    crate::test_support::surroundings(tools, &tools.path().join("cargo"), is_set)
}

/// A variable of the machine side set in the environment the tool gives is refused, by the
/// argument that replaces it, by the call and by its dry run, before anything runs (the lock of
/// the machine is not even looked at): for a bench run, every variable; for a series, those it
/// reads.
#[test]
fn a_variable_of_the_machine_side_set_is_refused_by_the_call_and_its_dry_run() -> Result<()> {
    let tools = crate::test_support::TemporaryDirectory::create("commands-variables");
    let mut tool = tool()?;
    tool.surroundings = test_surroundings(&tools, |name| name == bench_runner::COOLDOWN.variable);
    // Refused as arguments not understood, the argument `key` named.
    let refused_for = |envelope: &Envelope, key: &str| {
        assert_eq!(
            envelope.error_code(),
            Some(codes::INVALID_ARGUMENTS),
            "{envelope:?}"
        );
        assert!(
            format!("{envelope:?}").contains(&format!("give the argument {key}")),
            "{envelope:?}"
        );
    };
    let run = r#"{"bench": "prep-pistes", "trial": true}"#;
    refused_for(&*call(&tool, "dev.bench.run", run)?, "cooldown_seconds");
    refused_for(&*dry_run(&tool, "dev.bench.run", run)?, "cooldown_seconds");
    assert!(
        !tool.surroundings.machine_lock.exists(),
        "nothing ran, not even the look at the lock"
    );
    // The pause after the builds, which a series does not make, is left alone there; the
    // interval between two looks at the load is refused.
    let series = r#"{"name": "s", "mode": "cold", "trial": true}"#;
    assert_eq!(
        envelope_status(&*dry_run(&tool, "dev.build_time.run_series", series)?),
        exit_status::DONE
    );
    tool.surroundings.is_set = |name| name == bench_runner::POLL.variable;
    refused_for(
        &*call(&tool, "dev.build_time.run_series", series)?,
        "poll_seconds",
    );
    refused_for(
        &*dry_run(&tool, "dev.build_time.run_series", series)?,
        "poll_seconds",
    );
    assert!(!tool.surroundings.machine_lock.exists(), "nothing ran");
    Ok(())
}

/// With no variable of the machine side set, a bench run reaches the Cargo of the surroundings,
/// the test's, with the variables of the bench's own the call gives; its start and its end are
/// events, the end with the status of the bench; its result names the file the last line of the
/// bench names.
#[cfg(unix)]
#[test]
fn a_bench_run_reaches_the_cargo_of_its_surroundings() -> Result<()> {
    let tools = crate::test_support::TemporaryDirectory::create("commands-surroundings");
    let record = tools.path().join("received.txt");
    crate::test_support::executable_script(
        &tools,
        "cargo",
        &format!(
            "printf '%s\\n' \"$*\" \"$T3DD_GPU_PLAN_HEAD\" > '{}'\necho 'prep-pistes: {}bench/resultats/brut/x.json' >&2\n",
            record.display(),
            bench_runner::RESULT_HEAD
        ),
    )?;
    let mut tool = tool()?;
    tool.surroundings = test_surroundings(&tools, |_| false);
    let events = Captured::default();
    let (ran, _) = tool.call(
        "dev.bench.run",
        r#"{"bench": "prep-pistes", "trial": true, "variables": ["T3DD_GPU_PLAN_HEAD=abc"]}"#,
        false,
        Box::new(events.clone()),
    );
    let ran = ran.map_err(|message| Error::Failed { message })?;
    assert_eq!(envelope_status(&ran), exit_status::DONE, "{ran:?}");
    let received = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(received.contains("bench/prep-pistes"), "{received}");
    assert!(received.lines().any(|line| line == "abc"), "{received}");
    let said = String::from_utf8_lossy(&events.0.borrow()).into_owned();
    assert!(said.contains("dev.bench.started trial=1"), "{said}");
    assert!(said.contains("dev.bench.ended status=0"), "{said}");
    let answer = json(&ran.to_json(&tool.registry))?;
    assert_eq!(
        answer["result"]["result"], "bench/resultats/brut/x.json",
        "{answer}"
    );
    // A variable of the machine side among those of the bench is refused, by the argument of
    // its setting, and nothing runs.
    std::fs::remove_file(&record).map_err(Error::io(action::REMOVE, &record))?;
    let refused = call(
        &tool,
        "dev.bench.run",
        r#"{"bench": "prep-pistes", "variables": ["T3DD_BENCH_POLL_SECONDS=1"]}"#,
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert!(
        format!("{refused:?}").contains("poll_seconds"),
        "{refused:?}"
    );
    assert!(!record.exists(), "nothing ran");
    Ok(())
}

/// The arguments of a bench run are every setting of the machine side, by its key, each of them
/// a value of the session: the call goes over the project file.
#[test]
fn the_arguments_of_a_bench_run_are_every_setting_of_the_machine_side() -> Result<()> {
    let tool = tool()?;
    let decl = tool
        .registry
        .find("dev.bench.run")
        .and_then(|id| tool.registry.decl(id))
        .ok_or_else(|| Error::Failed {
            message: "dev.bench.run is declared".to_owned(),
        })?;
    let fields: Vec<&str> = decl.args.fields.iter().map(|field| field.name).collect();
    for setting in bench_runner::SETTINGS {
        assert!(fields.contains(&setting.key), "{}", setting.key);
    }
    let planned = dry_run(
        &tool,
        "dev.bench.run",
        r#"{"bench": "prep-pistes", "cooldown_seconds": 7, "clock_step_changes": 1234}"#,
    )?;
    let summary = planned_summary(&tool, &planned)?;
    for given in [
        "T3DD_BENCH_COOLDOWN_SECONDS=7 ",
        "T3DD_BENCH_CLOCK_STEP_CHANGES=1234 ",
    ] {
        assert!(summary.contains(given), "{given}: {summary}");
    }
    Ok(())
}

/// The settings of the machine side of a series are the session of the settings `dev.bench.*`:
/// absent from the call, each takes the value of the project, or its declared default, which is
/// the default of the machine side (`bench_runner`), written once there. A series given no
/// setting reads the same settings as the machine side alone; `auto` asks for the rule.
#[test]
fn the_machine_settings_of_a_series_carry_their_defaults() -> Result<()> {
    let args = build_time::SeriesArgs {
        name: "s".to_owned(),
        measure: cold(),
        ..build_time::SeriesArgs::default()
    };
    let asked = series_of(&args)?;
    let from_arguments = asked.machine_settings()?.written();
    let alone = bench_runner::MachineSettings::read(&|_| Ok(None))?.written();
    assert_eq!(from_arguments, alone);
    let value_of = |options: &SeriesOptions, setting: &bench_runner::SettingName| {
        options
            .machine
            .iter()
            .find(|(variable, _)| *variable == setting.variable)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        value_of(&asked, &bench_runner::LOAD_LIMIT).as_deref(),
        Some(bench_runner::DERIVED)
    );
    // A number given, then `auto` given: the number, then the rule.
    let given = series_of(&build_time::SeriesArgs {
        wait: load_limit("250"),
        ..args.clone()
    })?;
    assert_eq!(
        value_of(&given, &bench_runner::LOAD_LIMIT).as_deref(),
        Some("250")
    );
    let rule = series_of(&build_time::SeriesArgs {
        wait: load_limit(bench_runner::DERIVED),
        ..args.clone()
    })?;
    assert_eq!(
        value_of(&rule, &bench_runner::LOAD_LIMIT).as_deref(),
        Some(bench_runner::DERIVED)
    );
    // Neither a number nor `auto`, or a value out of the bounds of its setting: refused.
    assert!(matches!(
        build_time::SeriesArgs {
            wait: load_limit("lots"),
            ..args.clone()
        }
        .session(),
        Err(Error::Usage(_))
    ));
    assert!(
        series_of(&build_time::SeriesArgs {
            watch: MachineWatchArgs {
                thermal_pressure_limit: Some(9),
                ..MachineWatchArgs::default()
            },
            ..args.clone()
        })
        .is_err()
    );
    // In the schema of the arguments, each may be absent: the project or the default gives it.
    let tool = tool()?;
    let described = tool
        .registry
        .describe("dev.build_time.run_series")
        .map_err(|error| Error::Failed {
            message: format!("{error:?}"),
        })?;
    let described = read_description(described).map_err(|error| Error::Failed {
        message: error.to_string(),
    })?;
    for setting in crate::build_time::series::series_machine_settings() {
        let schema = &described["input_schema"]["properties"][setting.key];
        assert!(schema["anyOf"].is_array(), "{}: {schema}", setting.key);
    }
    Ok(())
}

/// The pairs of `table` whose right word no command holds, as `left → right`: searched one by
/// one in the real index, the commands of the engine and those of the tool, the table itself
/// left out so that a right word is never met through another pair.
fn synonyms_without_command(table: &str) -> Result<Vec<String>> {
    let failed = |message: String| Error::Failed { message };
    let mut settings = CommandSettingsValues::with_rules(None, MEMORY_ALLOWED_BYTES);
    settings.search.synonyms = Vec::new();
    let mut builder = RegistryBuilder::new(&[], &settings, HOST);
    builder
        .add_set(&t3dd_command::CORE_SET)
        .map_err(|error| failed(error.to_string()))?;
    for set in SETS {
        builder
            .add_set(set)
            .map_err(|error| failed(error.to_string()))?;
    }
    let registry = builder
        .freeze()
        .map_err(|error| failed(error.to_string()))?;
    let pairs = t3dd_command::parse_synonyms(table)
        .map_err(|error| failed(format!("the table does not read: {error:?}")))?;
    let mut source = call_source();
    let mut silent = Vec::new();
    for (from, to) in pairs {
        let args = serde_json::json!({ "query": to }).to_string();
        let envelope = registry
            .call(&mut source, CallRequest::json("command.search", &args))
            .ready()
            .ok_or_else(|| failed("a search answers at once".to_owned()))?;
        let answer = json(&envelope.to_json(&registry))?;
        let hits = answer["result"]["hits"]
            .as_array()
            .ok_or_else(|| failed(format!("a search without hits: {answer}")))?;
        if hits.is_empty() {
            silent.push(format!("{from} → {to}"));
        }
    }
    Ok(silent)
}

#[test]
fn every_right_word_of_the_shipped_synonyms_is_in_the_catalogue() -> Result<()> {
    assert_eq!(
        synonyms_without_command(t3dd_command::SHIPPED_SYNONYMS)?,
        Vec::<String>::new()
    );
    // A pair whose right word no command holds is said.
    assert_eq!(
        synonyms_without_command("revert\tundo\nrevert\tnowhereword\n")?,
        ["revert → nowhereword"]
    );
    Ok(())
}

/// The table of the commands of the manual names every command of the tool once, and no other:
/// a command added, removed or renamed without the manual fails.
#[test]
fn the_manual_names_every_command_of_the_tool() -> Result<()> {
    let tool = tool()?;
    // The domains of the commands: a row of another name is a program, not a command.
    let domain = |name: &str| name.split_once('.').map(|(domain, _)| domain.to_owned());
    let domains: std::collections::BTreeSet<String> = tool
        .registry
        .decls()
        .filter_map(|decl| domain(decl.name))
        .collect();
    let rows = crate::test_support::manual_table("| Command | What it is for |")?;
    let named: Vec<&str> = rows
        .iter()
        .filter_map(|row| row.first())
        .map(|name| name.trim_matches('`'))
        .filter(|name| domain(name).is_some_and(|domain| domains.contains(&domain)))
        .collect();
    let once: std::collections::BTreeSet<&str> = named.iter().copied().collect();
    assert_eq!(once.len(), named.len(), "a command named twice: {named:?}");
    let ours: std::collections::BTreeSet<&str> =
        tool.registry.decls().map(|decl| decl.name).collect();
    assert_eq!(once, ours);
    Ok(())
}

/// A command that panics is answered by an envelope of failure, `command.internal` with the text
/// of the panic, for a call and for a dry run; what a command answers is left as it is.
#[test]
fn a_command_that_panics_answers_an_envelope() {
    for dry in [false, true] {
        let envelope = answered(dry, || panic!("the witness of a defect"));
        let Some(envelope) = envelope else {
            panic!("no envelope");
        };
        assert_eq!(envelope.status, Status::Failed);
        assert_eq!(envelope.error_code(), Some(codes::INTERNAL));
        assert_eq!(envelope.dry_run, dry);
        assert!(
            envelope
                .error_text()
                .is_some_and(|text| text.contains("the witness of a defect"))
        );
        assert_eq!(envelope_status(&envelope), exit_status::FAILED);
    }
    assert!(answered(false, || None).is_none());
}
