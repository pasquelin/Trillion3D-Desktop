//! The federation of a provider outside the host (docs/design/commandes.md, amendment 87 part
//! B), on a stand-in of the transport (`Scripted`): it keeps the readings and the calls it is
//! given, answers them when the test says so, and notes the cancels and the closes; no process.

use std::sync::{Arc, Mutex, MutexGuard};
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use serde_json::{Value, json};

use super::local_source::open_local;
use super::*;
use crate::codes;
use crate::envelope::Status;
use crate::federation::{
    FEDERATION_SET, ProviderCall, ProviderCallId, ProviderDecl, ProviderOutcome, ProviderRead,
    ProviderReply, ProviderTransport,
};
use crate::federation::{ProviderDisableCommand, ProviderEnableCommand};
use crate::gate::{CallRequest, CallTicket};
use crate::ids::{InvocationId, JobId};
use crate::registry::ServiceWaker;
use crate::test_support::{
    Heard, HeldJobs, KeptAnswers, answered_now, envelope_json, local_person,
};
use crate::{CALL_BY_NAME, COMMAND_LIST, COMMAND_SEARCH, CONFIRMATION_LIST, RUN_BATCH};

// --- The stand-in of the transport ----------------------------------------------------------

/// What the stand-in of the transport keeps under its lock.
#[derive(Default)]
struct ScriptHeld {
    /// The readings of the catalogue asked, not answered yet.
    readings: Vec<ProviderReply>,
    /// The calls handed, not answered yet.
    calls: Vec<(ProviderCall, ProviderReply)>,
    /// The calls the test said left the queue of the transport.
    started: Vec<ProviderCallId>,
    /// The cancels heard, in their order.
    cancels: Vec<ProviderCallId>,
}

/// What the stand-in of the transport holds, shared with the test.
#[derive(Default)]
pub(super) struct Script {
    /// The readings, calls, starts and cancels, under one lock.
    held: Mutex<ScriptHeld>,
    /// The closes heard.
    closes: AtomicUsize,
    /// The calls handed so far.
    pub(super) handed: AtomicUsize,
    /// A cancel is noted but not answered: the test answers the call itself.
    deaf_to_cancels: AtomicBool,
    /// The providers closed at least once, counted by every script of a test that shares it.
    closed_everywhere: Arc<AtomicUsize>,
    /// How many providers were closed when this one was first waited for (`close_and_wait`).
    closed_at_wait: Mutex<Option<usize>>,
}

impl Script {
    /// What the stand-in keeps, locked.
    fn held(&self) -> MutexGuard<'_, ScriptHeld> {
        self.held.locked()
    }

    /// Answers the oldest reading asked with `outcome`: whether one was asked.
    fn answer_reading(&self, outcome: ProviderOutcome) -> bool {
        let reply = {
            let mut held = self.held();
            (!held.readings.is_empty()).then(|| held.readings.remove(0))
        };
        reply.map(|reply| reply.answer(outcome)).is_some()
    }

    /// Takes the oldest call of `command` handed and not answered.
    fn take_call(&self, command: &str) -> Option<(ProviderCall, ProviderReply)> {
        let mut held = self.held();
        let position = held
            .calls
            .iter()
            .position(|(call, _)| &*call.command == command)?;
        Some(held.calls.remove(position))
    }

    /// Takes the oldest call of `command` and answers it `done`, with an empty result.
    pub(super) fn answer_done(&self, command: &str) -> Outcome {
        let (_, reply) = self.take_call(command).ok_or("no call handed")?;
        reply.answer(ProviderOutcome::Written(written_envelope("done")));
        Ok(())
    }

    /// Says the call of `job` left the queue of the transport: a cancel then stops it in flight.
    fn start(&self, job: JobId) {
        self.held().started.push(call_id(job));
    }
}

/// The stand-in of the transport the registry holds.
struct Scripted(Arc<Script>);

impl ProviderTransport for Scripted {
    fn read_catalog(&self, _read: ProviderRead, reply: ProviderReply) {
        self.0.held().readings.push(reply);
    }

    fn call(&self, call: ProviderCall, reply: ProviderReply) {
        self.0.handed.fetch_add(1, Ordering::Relaxed);
        self.0.held().calls.push((call, reply));
    }

    fn cancel(&self, call: ProviderCallId) {
        let answered = {
            let mut held = self.0.held();
            held.cancels.push(call);
            if self.0.deaf_to_cancels.load(Ordering::Relaxed) {
                return;
            }
            let started = held.started.contains(&call);
            held.calls
                .iter()
                .position(|(handed, _)| handed.id == call)
                .map(|position| (held.calls.remove(position).1, started))
        };
        // Answered out of the lock: the reply wakes the provider.
        if let Some((reply, started)) = answered {
            reply.answer(ProviderOutcome::Cancelled { started });
        }
    }

    fn close(&self) {
        if self.0.closes.fetch_add(1, Ordering::Relaxed) == 0 {
            self.0.closed_everywhere.fetch_add(1, Ordering::SeqCst);
        }
        let answered: Vec<_> = {
            let mut held = self.0.held();
            let ScriptHeld { calls, started, .. } = &mut *held;
            calls
                .drain(..)
                .map(|(call, reply)| (reply, started.contains(&call.id)))
                .collect()
        };
        for (reply, started) in answered {
            reply.answer(ProviderOutcome::Cancelled { started });
        }
    }

    fn close_and_wait(&self) {
        self.close();
        let closed = self.0.closed_everywhere.load(Ordering::SeqCst);
        self.0.closed_at_wait.locked().get_or_insert(closed);
    }
}

// --- The aids of these tests -----------------------------------------------------------------

/// The domains of the provider of these tests.
const DEV: &[&str] = &["dev"];

/// The arguments of `command.provider.enable` and `command.provider.disable` for `dev`.
pub(super) const DEV_PROVIDER: &str = "{\"provider\":\"dev\"}";

/// A registry of the foundation, the module `demo` and the commands of the federation, of
/// `values`, its jobs held for the test.
fn federated_registry(values: &CommandSettingsValues) -> Outcome<(Registry, Arc<HeldJobs>)> {
    let registry = registry_with(values, host(true), |builder| {
        builder.add_set(&FEDERATION_SET).map(|_| ())
    })?;
    let jobs = held_jobs(&registry);
    Ok((registry, jobs))
}

/// The provider `dev` declared on `registry`, woken by `wake`: its script.
fn declare_dev_waking(registry: &Registry, wake: Box<dyn ServiceWaker>) -> Outcome<Arc<Script>> {
    let script = Arc::new(Script::default());
    registry.declare_provider(ProviderDecl {
        name: "dev",
        domains: DEV,
        transport: Box::new(Scripted(Arc::clone(&script))),
        wake,
    })?;
    Ok(script)
}

/// The provider `dev` declared on `registry`: its script and the count of its wakes.
pub(super) fn declare_dev(registry: &Registry) -> Outcome<(Arc<Script>, Arc<AtomicUsize>)> {
    let wakes = Arc::new(AtomicUsize::new(0));
    let script = declare_dev_waking(registry, Box::new(CountingWaker(Arc::clone(&wakes))))?;
    Ok((script, wakes))
}

/// An entry of a catalogue, written as the writer of the catalogues writes one: `name`, of the
/// class `effect`, its argument `steps` documented with `doc`.
fn entry(name: &str, effect: &str, doc: &str) -> Value {
    json!({
        "name": name,
        "title": name,
        "summary": format!("{name} does a thing of the tooling"),
        "effect": effect,
        "phase": "background",
        "scope": "global",
        "module": null,
        "undo": "none",
        "idempotent": false,
        "connection_state": false,
        "admin": false,
        "alloc_free": false,
        "play": "none",
        "requires": [],
        "errors": [],
        "examples": [{"args": {"steps": 1}, "result": null}],
        "since": 1,
        "input_schema": {
            "type": "object",
            "properties": {"steps": {"type": "integer", "description": doc}}
        },
        "result_schema": {"type": "object"},
        "hints": {"readOnlyHint": false}
    })
}

/// A catalogue `t3dd.catalog.v1` of `entries`.
fn catalogue(entries: &[Value]) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "format": crate::catalog::CATALOG_FORMAT,
        "api_level": crate::catalog::API_LEVEL,
        "fingerprint": "of the provider",
        "texts": "present",
        "modules": [],
        "commands": entries,
    }))
    .unwrap_or_default()
}

/// The catalogue of the tooling of these tests: `dev.check.run` (observe) and `dev.setting.save`
/// (persist).
pub(super) fn tooling() -> Vec<u8> {
    catalogue(&[
        entry("dev.check.run", "observe", "how many steps"),
        entry("dev.setting.save", "persist", "how many steps"),
    ])
}

/// An envelope `t3dd.result.v1` a provider writes: `status`, `result`, `error`.
fn written(status: &str, result: &Value, error: &Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "format": crate::envelope::RESULT_FORMAT,
        "status": status,
        "result": result,
        "error": error,
        "invocation": {"id": "provider"},
        "track": 0,
        "dry_run": false,
        "warnings": ["dev.warned"],
        "warnings_dropped": 0,
        "events_after": 0,
    }))
    .unwrap_or_default()
}

/// An envelope of `status` with an empty result, with an error when it failed.
fn written_envelope(status: &str) -> Vec<u8> {
    let error = if status == "failed" {
        json!({"code": "dev.setting_unreadable", "message": "no", "retryable": false, "details": {}})
    } else {
        Value::Null
    };
    written(status, &json!({}), &error)
}

/// The identifier the transport knows the call of `job` by.
fn call_id(job: JobId) -> ProviderCallId {
    ProviderCallId(job.raw().to_word())
}

/// The final answer to `invocation`, once out.
fn final_answer(registry: &Registry, invocation: InvocationId) -> Outcome<Box<Envelope>> {
    final_answer_among(registry, &mut KeptAnswers::default(), invocation)
}

/// The final answer to `invocation`, once out, the answers to other calls kept in `answers`.
fn final_answer_among(
    registry: &Registry,
    answers: &mut KeptAnswers,
    invocation: InvocationId,
) -> Outcome<Box<Envelope>> {
    Ok(answers
        .take_final(registry, invocation)
        .ok_or("no final answer")?)
}

/// Calls `name` with `args` as a person at a terminal (every class, `admin`): the envelope given
/// at once.
pub(super) fn call_as_person(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Outcome<Box<Envelope>> {
    Ok(answered_now(
        registry,
        &mut local_person(true),
        CallRequest::json(name, args),
    )?)
}

/// Reads the catalogue of `dev` again with `outcome` as its answer: the final envelope of
/// `command.provider.enable`.
fn enable_with(
    registry: &Registry,
    jobs: &HeldJobs,
    script: &Script,
    outcome: ProviderOutcome,
) -> Outcome<Box<Envelope>> {
    let pending = call_as_person(registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    jobs.run_once(registry);
    assert!(script.answer_reading(outcome), "no reading asked");
    serve(registry, jobs);
    final_answer(registry, pending.invocation)
}

/// Inscribes `catalogue` for `dev`: the final envelope of `command.provider.enable`.
pub(super) fn enable(
    registry: &Registry,
    jobs: &HeldJobs,
    script: &Script,
    catalogue: Vec<u8>,
) -> Outcome<Box<Envelope>> {
    enable_with(registry, jobs, script, ProviderOutcome::Written(catalogue))
}

/// The result of an envelope, as a JSON value read back from its writing.
fn result_value(registry: &Registry, envelope: &Envelope) -> Value {
    envelope_json(registry, envelope)["result"].clone()
}

/// Calls the federated command of `request` from `source`: its `pending`, and its job handed to
/// the transport.
fn call_federated(
    registry: &Registry,
    jobs: &HeldJobs,
    source: &mut CallSource,
    request: CallRequest<'_>,
) -> Outcome<Box<Envelope>> {
    let pending = answered_now(registry, source, request)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    jobs.run_once(registry);
    Ok(pending)
}

/// The job of a `pending`.
fn job_of(envelope: &Envelope) -> Outcome<JobId> {
    Ok(envelope.job.ok_or("no job")?)
}

/// Takes the answers of the provider up: the pass of service, then the steps of their jobs.
pub(super) fn serve(registry: &Registry, jobs: &HeldJobs) {
    registry.service_providers();
    jobs.run_once(registry);
}

/// The detail `key` of the error of `envelope`, as JSON.
fn detail(registry: &Registry, envelope: &Envelope, key: &str) -> Value {
    envelope_json(registry, envelope)["error"]["details"][key].clone()
}

// --- The inscription ---------------------------------------------------------------------------

#[test]
fn a_provider_s_commands_enter_after_the_freeze_in_a_new_generation() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut heard = Heard::of(&registry, &["command.catalog_changed"])?;
    let generation = registry.generation();
    let builds = registry.catalog_builds();
    assert!(registry.describe("dev.check.run").is_err());
    let answer = enable(&registry, &jobs, &script, tooling())?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    let result = result_value(&registry, &answer);
    assert_eq!(result["generation"], (generation + 1).to_string());
    assert_eq!(result["added"], 2);
    assert_eq!(registry.generation(), generation + 1);
    assert_eq!(registry.catalog_builds(), builds + 1);
    // One event, with the new fingerprint and generation.
    let events = heard.since(&registry, 4);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].1[0], registry.fingerprint().head_word());
    assert_eq!(events[0].1[1], generation + 1);
    // On every surface: the list, the search, the description, the catalogue.
    let list = crate::test_support::result_now::<crate::commands::ListResult>(
        &registry,
        COMMAND_LIST,
        "{\"domain\":\"dev\"}",
    )?;
    assert_eq!(list.commands.len(), 2, "{list:?}");
    let search = crate::test_support::result_now::<crate::commands::SearchResult>(
        &registry,
        COMMAND_SEARCH,
        "{\"query\":\"check run\"}",
    )?;
    assert!(
        search.hits.iter().any(|hit| hit.name == "dev.check.run"),
        "{search:?}"
    );
    let described: Value = serde_json::from_slice(&registry.describe("dev.check.run")?)?;
    assert_eq!(described["name"], "dev.check.run");
    let full: Value = serde_json::from_slice(&registry.catalog().full)?;
    let names: Vec<&str> = full["commands"]
        .as_array()
        .ok_or("no commands")?
        .iter()
        .filter_map(|command| command["name"].as_str())
        .collect();
    assert!(names.contains(&"dev.check.run") && names.contains(&COMMAND_LIST));
    let catalog = crate::test_support::result_now::<crate::commands::CatalogResult>(
        &registry,
        "command.get_catalog",
        "{\"format\":\"full\"}",
    )?;
    assert!(catalog.catalog.contains("dev.setting.save"));
    Ok(())
}

#[test]
fn an_unchanged_catalogue_makes_no_new_generation() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut heard = Heard::of(&registry, &["command.catalog_changed"])?;
    let generation = registry.generation();
    let builds = registry.catalog_builds();
    let fingerprint = registry.fingerprint();
    let again = enable(&registry, &jobs, &script, tooling())?;
    // The same catalogue to the byte: nothing is written again, no generation, no event.
    assert_eq!(again.status, Status::Unchanged, "{again:?}");
    assert_eq!(registry.catalog_builds(), builds);
    assert_eq!(registry.generation(), generation);
    assert!(heard.since(&registry, 4).is_empty());
    // The same catalogue with other texts (its summaries, its details, the documentation of its
    // fields): the same form without texts, so the same fingerprint, and what each name holds
    // untouched; with texts, the catalogue of today is written again in a generation of the
    // registry, with its event; without texts, nothing changes.
    let retold = |name: &str, effect: &str| {
        let mut retold = entry(name, effect, "the steps it plays");
        retold["summary"] = json!(format!("{name} plays the tooling again"));
        retold["details"] = json!("It says more.");
        retold
    };
    let read = catalogue(&[
        retold("dev.check.run", "observe"),
        retold("dev.setting.save", "persist"),
    ]);
    let answer = enable(&registry, &jobs, &script, read)?;
    assert_eq!(registry.fingerprint(), fingerprint);
    let described: Value = serde_json::from_slice(&registry.describe("dev.check.run")?)?;
    let search = crate::test_support::result_now::<crate::commands::SearchResult>(
        &registry,
        COMMAND_SEARCH,
        "{\"query\":\"plays the tooling again\"}",
    )?;
    let found = search
        .hits
        .iter()
        .any(|hit| hit.summary == "dev.check.run plays the tooling again");
    if registry.catalog().texts {
        // Written again with its new texts, in a generation of the registry
        // (`texts_changed_alone_make_a_generation_and_keep_the_approval`).
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        assert_eq!(registry.generation(), generation + 1);
        assert_eq!(heard.since(&registry, 4).len(), 1);
        assert_eq!(registry.catalog_builds(), builds + 1);
        assert_eq!(
            described["summary"],
            "dev.check.run plays the tooling again"
        );
        assert_eq!(described["details"], "It says more.");
        assert!(found, "{search:?}");
    } else {
        // A build without texts says none of them: nothing is made again, no generation.
        assert_eq!(answer.status, Status::Unchanged, "{answer:?}");
        assert_eq!(
            result_value(&registry, &answer)["generation"],
            generation.to_string()
        );
        assert_eq!(registry.generation(), generation);
        assert!(heard.since(&registry, 4).is_empty());
        assert_eq!(registry.catalog_builds(), builds);
        assert_eq!(described["summary"], Value::Null);
        assert_eq!(described["details"], Value::Null);
        assert!(!found, "{search:?}");
        // The search reads no text from the first inscription on: a word of a summary alone
        // finds no command of the provider.
        let first = crate::test_support::result_now::<crate::commands::SearchResult>(
            &registry,
            COMMAND_SEARCH,
            "{\"query\":\"tooling\"}",
        )?;
        assert!(
            first.hits.iter().all(|hit| !hit.name.starts_with("dev.")),
            "{first:?}"
        );
    }
    Ok(())
}

#[test]
fn a_name_outside_the_provider_s_domains_is_skipped() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let read = catalogue(&[
        entry(COMMAND_LIST, "observe", "a name of the host"),
        entry("cli.run", "control", "a name of the tool"),
        entry("dev.check.run", "observe", "how many steps"),
    ]);
    let answer = enable(&registry, &jobs, &script, read)?;
    let result = result_value(&registry, &answer);
    assert_eq!(result["commands"], json!(["dev.check.run"]));
    assert_eq!(result["skipped"], json!([COMMAND_LIST, "cli.run"]));
    // `command.list` stays the command of the host.
    let described: Value = serde_json::from_slice(&registry.describe(COMMAND_LIST)?)?;
    assert_eq!(described["phase"], "immediate");
    let list = call_as_person(&registry, COMMAND_LIST, "{\"domain\":\"command\"}")?;
    assert_eq!(list.status, Status::Done, "{list:?}");
    assert!(registry.describe("cli.run").is_err());
    Ok(())
}

/// A command of the tool `t3dd`, a domain of the tool the host takes.
fn tool_status(
    _args: &dyn Reflect,
    _out: &mut dyn Reflect,
    _ctx: &mut crate::context::ObserveCtx<'_>,
) -> HandlerResult {
    Ok(crate::decl::Applied::Done)
}

/// `cli.status`, declared by the host of a tool.
static CLI_STATUS: CommandDecl = CommandDecl::new(
    "cli.status",
    "Say the state of the tool.",
    <crate::commands::NoArgs as t3dd_reflect::Reflected>::TYPE_DESC,
    <crate::commands::NoResult as t3dd_reflect::Reflected>::TYPE_DESC,
    Entry::Observe(tool_status),
)
.examples(ONE);

/// The commands of the host of a tool.
static TOOL_SET: CommandSet = CommandSet {
    module: None,
    commands: &[&CLI_STATUS],
    topics: &[],
};

/// A provider of `name` and `domains` declared on `registry`: its refusal, if any.
fn declare_as(
    registry: &Registry,
    name: &'static str,
    domains: &'static [&'static str],
) -> Result<(), CommandError> {
    registry.declare_provider(ProviderDecl {
        name,
        domains,
        transport: Box::new(Scripted(Arc::new(Script::default()))),
        wake: Box::new(CountingWaker(Arc::new(AtomicUsize::new(0)))),
    })
}

#[test]
fn a_provider_domain_taken_by_the_host_is_refused() -> Outcome {
    let tool = HostFacts {
        kind: t3dd_base::HostKind::Tool,
        ..host(true)
    };
    let registry = registry_with(&settings(), tool, |builder| {
        builder.add_set(&TOOL_SET).map(|_| ())
    })?;
    let code = |refused: Result<(), CommandError>| refused.err().map(|error| error.code());
    // A domain a command of the host takes.
    assert_eq!(
        code(declare_as(&registry, "t3dd", &["cli"])),
        Some(codes::ID_CONFLICT)
    );
    declare_as(&registry, "dev", DEV)?;
    // A domain or a name another provider holds.
    assert_eq!(
        code(declare_as(&registry, "other", DEV)),
        Some(codes::ID_CONFLICT)
    );
    assert_eq!(
        code(declare_as(&registry, "dev", &["mcp"])),
        Some(codes::ID_CONFLICT)
    );
    // A domain of the foundation, a domain of a module, a name that is no segment.
    assert_eq!(
        code(declare_as(&registry, "core", &["command"])),
        Some(codes::INVALID_ARGUMENTS)
    );
    assert_eq!(
        code(declare_as(&registry, "game", &["demo"])),
        Some(codes::INVALID_ARGUMENTS)
    );
    assert_eq!(
        code(declare_as(&registry, "Not A Name", &["utcp"])),
        Some(codes::INVALID_ARGUMENTS)
    );
    Ok(())
}

// --- The calls ---------------------------------------------------------------------------------

#[test]
fn a_federated_call_is_a_job_whatever_its_class() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let result = json!({"text": "ok", "steps": [1, 2], "ratio": 0.1});
    for (name, args) in [
        ("dev.check.run", "{\"steps\":2}"),
        ("dev.setting.save", "{\"steps\":3}"),
    ] {
        let mut source = local_person(true);
        let pending = call_federated(&registry, &jobs, &mut source, CallRequest::json(name, args))?;
        let job = job_of(&pending)?;
        assert_eq!(registry.job_report(job).state, "running");
        assert_eq!(registry.job_report(job).command, name);
        let (call, reply) = script.take_call(name).ok_or("no call handed")?;
        assert_eq!(&*call.args, args);
        assert!(!call.dry_run);
        reply.answer(ProviderOutcome::Written(written(
            "done",
            &result,
            &Value::Null,
        )));
        serve(&registry, &jobs);
        let answer = final_answer(&registry, pending.invocation)?;
        assert_eq!(answer.status, Status::Done, "{answer:?}");
        let json = envelope_json(&registry, &answer);
        // The bytes of the result are those the provider wrote.
        assert_eq!(json["result"].to_string(), result.to_string());
        assert_eq!(json["warnings"], json!(["dev.warned"]));
        assert_eq!(registry.job_report(job).state, "finished");
    }
    // A dry run is a job too, and the provider answers it.
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.setting.save", "{}").dry_run(),
    )?;
    let (call, reply) = script
        .take_call("dev.setting.save")
        .ok_or("no dry run handed")?;
    assert!(call.dry_run);
    reply.answer(ProviderOutcome::Written(written(
        "done",
        &json!({"summary": "would write"}),
        &Value::Null,
    )));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert!(answer.dry_run, "{answer:?}");
    assert_eq!(answer.status, Status::Done);
    Ok(())
}

#[test]
fn the_answer_goes_to_the_caller_s_source() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let (mut first, _) = open_local(&registry)?;
    let (mut second, _) = open_local(&registry)?;
    let mut linked = linked_agent(3);
    let request = || CallRequest::json("dev.check.run", "{}");
    let calls = [
        first.call(&registry, request()).ready().ok_or("waits")?,
        second.call(&registry, request()).ready().ok_or("waits")?,
        answered_now(&registry, &mut linked, request())?,
    ];
    jobs.run_once(&registry);
    for _ in 0..calls.len() {
        script.answer_done("dev.check.run")?;
    }
    serve(&registry, &jobs);
    let first_answers: Vec<_> = core::iter::from_fn(|| first.next_answer(&registry)).collect();
    let second_answers: Vec<_> = core::iter::from_fn(|| second.next_answer(&registry)).collect();
    assert_eq!(first_answers.len(), 1, "{first_answers:?}");
    assert_eq!(second_answers.len(), 1, "{second_answers:?}");
    assert_eq!(first_answers[0].invocation, calls[0].invocation);
    assert_eq!(second_answers[0].invocation, calls[1].invocation);
    let mut answers = KeptAnswers::default();
    let out = answers.take_all(&registry);
    assert_eq!(out.len(), 1, "{out:?}");
    assert_eq!(out[0].invocation, calls[2].invocation);
    first.close(&registry)?;
    second.close(&registry)?;
    Ok(())
}

#[test]
fn the_tool_s_event_lines_move_job_progress() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut heard = Heard::of(&registry, &["job.progress"])?;
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let job = job_of(&pending)?.raw().to_word();
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    let mut said = |lines: &[&str]| {
        for line in lines {
            reply.event(line);
        }
        registry.service_providers();
        heard
            .since(&registry, 8)
            .into_iter()
            .map(|(_, words)| (words[0], words[1], words[2]))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        said(&["dev.check.step_done step=1 steps=4 passed=1 milliseconds=9"]),
        [(job, 250, 1)]
    );
    assert_eq!(
        said(&["dev.check.step_done step=2 steps=4 passed=1 milliseconds=9"]),
        [(job, 500, 2)]
    );
    // The last pair seen wins.
    assert_eq!(
        said(&["dev.build_time.trial_done trial=1 trials=5 microseconds=7"]),
        [(job, 200, 3)]
    );
    // A line without a pair, a number nil: the stage moves, the ratio stays.
    assert_eq!(said(&["dev.bench.waiting project=x"]), [(job, 200, 4)]);
    assert_eq!(
        said(&["dev.check.step_done step=3 steps=0"]),
        [(job, 200, 5)]
    );
    // Three lines between two passes: one event, at the ratio of the last.
    assert_eq!(
        said(&[
            "dev.check.step_done step=1 steps=8",
            "dev.check.step_done step=2 steps=8",
            "dev.check.step_done step=4 steps=8",
        ]),
        [(job, 500, 8)]
    );
    // No line: no event.
    assert!(said(&[]).is_empty());
    reply.answer(ProviderOutcome::Written(written_envelope("done")));
    serve(&registry, &jobs);
    assert_eq!(
        registry.job_report(job_of(&pending)?).progress_permille,
        1000
    );
    Ok(())
}

// --- The cancels ---------------------------------------------------------------------------------

#[test]
fn a_queued_call_cancelled_is_skipped() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.setting.save", "{}"),
    )?;
    let job = job_of(&pending)?;
    assert!(registry.cancel_job(job)?);
    // The stand-in saw the cancel before it launched the call, and answered it skipped.
    let held = script.held();
    assert_eq!(held.cancels, [call_id(job)]);
    assert!(held.calls.is_empty());
    drop(held);
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    assert_eq!(detail(&registry, &answer, "written"), "none");
    assert_eq!(registry.job_report(job).state, "cancelled");
    // Cancelled before its job handed it: never handed at all.
    let handed = script.handed.load(Ordering::Relaxed);
    let pending = answered_now(
        &registry,
        &mut source,
        CallRequest::json("dev.setting.save", "{}"),
    )?;
    assert!(registry.cancel_job(job_of(&pending)?)?);
    jobs.run_once(&registry);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    assert_eq!(detail(&registry, &answer, "written"), "none");
    assert_eq!(script.handed.load(Ordering::Relaxed), handed);
    Ok(())
}

#[test]
fn an_in_flight_persist_cancelled_says_written_unknown() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let read = catalogue(&[
        entry("dev.setting.save", "persist", "how many steps"),
        entry("dev.setting.reload", "control", "how many steps"),
    ]);
    enable(&registry, &jobs, &script, read)?;
    for (name, written) in [
        ("dev.setting.save", json!("unknown")),
        ("dev.setting.reload", Value::Null),
    ] {
        let mut source = local_person(true);
        let pending = call_federated(&registry, &jobs, &mut source, CallRequest::json(name, "{}"))?;
        let job = job_of(&pending)?;
        script.start(job);
        assert!(registry.cancel_job(job)?);
        serve(&registry, &jobs);
        let answer = final_answer(&registry, pending.invocation)?;
        assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
        assert_eq!(detail(&registry, &answer, "written"), written, "{name}");
    }
    Ok(())
}

#[test]
fn a_cancel_that_meets_an_end_stays_cancelled() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    script.deaf_to_cancels.store(true, Ordering::Relaxed);
    for (status, written) in [
        ("done", "all"),
        ("unchanged", "none"),
        ("failed", "unknown"),
    ] {
        let mut source = local_person(true);
        let pending = call_federated(
            &registry,
            &jobs,
            &mut source,
            CallRequest::json("dev.setting.save", "{}"),
        )?;
        let job = job_of(&pending)?;
        assert!(registry.cancel_job(job)?, "stopped: the job is not over");
        let (_, reply) = script
            .take_call("dev.setting.save")
            .ok_or("no call handed")?;
        reply.answer(ProviderOutcome::Written(written_envelope(status)));
        serve(&registry, &jobs);
        let answer = final_answer(&registry, pending.invocation)?;
        assert_eq!(answer.status, Status::Failed, "{answer:?}");
        assert_eq!(answer.error_code(), Some(codes::CANCELLED));
        assert_eq!(detail(&registry, &answer, "written"), written, "{status}");
        assert_eq!(registry.job_report(job).state, "cancelled");
    }
    Ok(())
}

// --- The answers that are no output ------------------------------------------------------------

#[test]
fn each_outcome_reaches_the_caller_with_its_code() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let outcomes = [
        (ProviderOutcome::Busy, codes::BUSY),
        (
            ProviderOutcome::TimedOut {
                waited_ms: 1_500,
                setting: "editor.dev_tools.call_wait_ms",
            },
            codes::PROVIDER_TIMED_OUT,
        ),
        (
            ProviderOutcome::Failed {
                error_tail: "error[E0425]: cannot find value".to_owned(),
                exit: "exit code 101".to_owned(),
            },
            codes::PROVIDER_FAILED,
        ),
        (
            ProviderOutcome::TooLarge { bytes: 1 << 30 },
            codes::LIMIT_EXCEEDED,
        ),
    ];
    for (outcome, code) in outcomes {
        let mut source = local_person(true);
        let pending = call_federated(
            &registry,
            &jobs,
            &mut source,
            CallRequest::json("dev.check.run", "{}"),
        )?;
        let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
        reply.answer(outcome);
        serve(&registry, &jobs);
        let answer = final_answer(&registry, pending.invocation)?;
        assert_eq!(answer.error_code(), Some(code), "{answer:?}");
        let json = envelope_json(&registry, &answer);
        assert_eq!(json["error"]["details"]["provider"], "dev");
        if code == codes::BUSY {
            assert_eq!(json["error"]["retryable"], true);
            assert!(json["error"]["details"]["retry_after_ms"].is_u64());
        } else if code == codes::PROVIDER_TIMED_OUT {
            assert_eq!(json["error"]["retryable"], false);
            assert_eq!(
                json["error"]["details"]["setting"],
                "editor.dev_tools.call_wait_ms"
            );
        } else if code == codes::PROVIDER_FAILED {
            assert_eq!(json["error"]["retryable"], false);
            assert_eq!(
                json["error"]["details"]["error_tail"],
                "error[E0425]: cannot find value"
            );
            assert_eq!(json["error"]["details"]["exit"], "exit code 101");
        } else {
            assert_eq!(
                json["error"]["details"]["setting"],
                "command.provider.read_bytes_max"
            );
        }
    }
    // The end of an error output is marked not to trust, in the schema of every envelope.
    let schema = crate::schema::envelope_schema(json!({}));
    assert_eq!(
        schema["properties"]["error"]["anyOf"][0]["properties"]["details"]["properties"]["error_tail"]
            [crate::schema::UNTRUSTED_MARK],
        true
    );
    Ok(())
}

#[test]
fn a_reply_dropped_unanswered_ends_the_call_failed() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let job = job_of(&pending)?;
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    drop(reply);
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(
        answer.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{answer:?}"
    );
    assert_eq!(registry.job_report(job).state, "failed");
    assert_eq!(jobs.held(), 0);
    Ok(())
}

#[test]
fn a_reply_wakes_the_service_once_and_nothing_polls() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, wakes) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let before = wakes.load(Ordering::SeqCst);
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    // Handed and parked: no wake, no step, however many passes.
    for _ in 0..3 {
        assert_eq!(registry.service_providers(), 0);
        assert_eq!(jobs.held(), 0);
    }
    assert_eq!(wakes.load(Ordering::SeqCst), before);
    assert!(!registry.global_work());
    script.answer_done("dev.check.run")?;
    assert_eq!(wakes.load(Ordering::SeqCst), before + 1);
    assert_eq!(jobs.held(), 0);
    assert!(
        registry.global_work(),
        "the answer asks for a pass of node S2"
    );
    assert_eq!(registry.service_providers(), 1);
    assert_eq!(jobs.held(), 1);
    jobs.run_once(&registry);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.status, Status::Done);
    Ok(())
}

#[test]
fn the_mailbox_never_overflows() -> Outcome {
    let mut values = settings();
    values.job_max_running = 4;
    values.job_finished_kept = 0;
    let (registry, jobs) = federated_registry(&values)?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut heard = Heard::of(&registry, &["job.progress"])?;
    let mut source = local_person(true);
    let mut pending = Vec::new();
    for _ in 0..4 {
        pending.push(answered_now(
            &registry,
            &mut source,
            CallRequest::json("dev.check.run", "{}"),
        )?);
    }
    assert!(
        pending.iter().all(|envelope| envelope.job.is_some()),
        "{pending:?}"
    );
    jobs.run_once(&registry);
    // Every place taken, each with lines and its answer, all before one pass.
    for _ in 0..4 {
        let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
        for step in 1..=3 {
            reply.event(&format!("dev.check.step_done step={step} steps=3"));
        }
        reply.answer(ProviderOutcome::Written(written_envelope("done")));
    }
    assert_eq!(registry.service_providers(), 4);
    assert_eq!(heard.since(&registry, 8).len(), 4);
    jobs.run_once(&registry);
    let mut answers = KeptAnswers::default();
    for envelope in &pending {
        let answer = final_answer_among(&registry, &mut answers, envelope.invocation)?;
        assert_eq!(answer.status, Status::Done, "{answer:?}");
    }
    Ok(())
}

#[test]
fn disable_withdraws_in_a_new_generation_and_stops_its_calls() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut source = local_person(true);
    let first = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let second = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.setting.save", "{}"),
    )?;
    script.start(job_of(&first)?);
    let generation = registry.generation();
    let answer = call_as_person(&registry, ProviderDisableCommand::NAME, DEV_PROVIDER)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    let result = result_value(&registry, &answer);
    assert_eq!(result["withdrawn"], 2);
    assert_eq!(result["calls_stopped"], 2);
    assert_eq!(registry.generation(), generation + 1);
    assert_eq!(script.closes.load(Ordering::Relaxed), 1);
    assert!(registry.describe("dev.check.run").is_err());
    let unknown = call_as_person(&registry, "dev.check.run", "{}")?;
    assert_eq!(
        unknown.error_code(),
        Some(codes::UNKNOWN_COMMAND),
        "{unknown:?}"
    );
    serve(&registry, &jobs);
    let mut answers = KeptAnswers::default();
    for pending in [first, second] {
        let answer = final_answer_among(&registry, &mut answers, pending.invocation)?;
        assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    }
    // Withdrawn already: nothing more.
    let again = call_as_person(&registry, ProviderDisableCommand::NAME, DEV_PROVIDER)?;
    assert_eq!(again.status, Status::Unchanged, "{again:?}");
    Ok(())
}

// --- The approval of a person -----------------------------------------------------------------

/// `source` sees the catalogue as it stands: its first call.
fn sees_the_catalogue(registry: &Registry, source: &mut CallSource) -> Outcome {
    let seen = answered_now(registry, source, CallRequest::json(COMMAND_LIST, "{}"))?;
    assert_eq!(seen.status, Status::Done, "{seen:?}");
    Ok(())
}

#[test]
fn a_connection_that_saw_an_older_generation_asks_a_person_first() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut agent = linked_agent(7);
    sees_the_catalogue(&registry, &mut agent)?;
    enable(&registry, &jobs, &script, tooling())?;
    let asked = answered_now(
        &registry,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert_eq!(
        asked.error_code(),
        Some(codes::NEEDS_CONFIRMATION),
        "{asked:?}"
    );
    assert_eq!(script.handed.load(Ordering::Relaxed), 0);
    registry.approve(token_of(&registry, &asked)?)?;
    let answered = registry.service_waits(&mut agent);
    assert!(
        answered
            .iter()
            .any(|envelope| envelope.status == Status::Pending),
        "{answered:?}"
    );
    jobs.run_once(&registry);
    assert_eq!(script.handed.load(Ordering::Relaxed), 1);
    // Approved for this connection: asked no more.
    let again = call_federated(
        &registry,
        &jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert!(again.job.is_some());
    Ok(())
}

#[test]
fn a_name_back_with_the_same_entry_keeps_its_rank_and_its_generation() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut agent = linked_agent(8);
    sees_the_catalogue(&registry, &mut agent)?;
    let first = call_federated(
        &registry,
        &jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let id = first.command;
    call_as_person(&registry, ProviderDisableCommand::NAME, DEV_PROVIDER)?;
    enable(&registry, &jobs, &script, tooling())?;
    // Back with the same entry: its rank, its generation, no approval asked.
    let back = call_federated(
        &registry,
        &jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert!(back.job.is_some(), "{back:?}");
    assert_eq!(back.command, id);
    // Back with a schema changed: a person approves it again.
    let mut changed = entry("dev.check.run", "observe", "how many steps");
    changed["input_schema"]["properties"]["steps"]["type"] = json!("number");
    enable(&registry, &jobs, &script, catalogue(&[changed]))?;
    let asked = answered_now(
        &registry,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert_eq!(
        asked.error_code(),
        Some(codes::NEEDS_CONFIRMATION),
        "{asked:?}"
    );
    assert_eq!(asked.command, id);
    Ok(())
}

#[test]
fn a_replaced_registry_takes_its_providers_again() -> Outcome {
    let (old, old_jobs) = federated_registry(&settings())?;
    let (old_script, _) = declare_dev(&old)?;
    enable(&old, &old_jobs, &old_script, tooling())?;
    let mut agent = linked_agent(9);
    sees_the_catalogue(&old, &mut agent)?;
    let in_flight = call_federated(
        &old,
        &old_jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let new = registry_with(&settings(), host(true), |builder| {
        builder.after(&old);
        builder.add_set(&FEDERATION_SET).map(|_| ())
    })?;
    let new_jobs = held_jobs(&new);
    // Not declared again: no command of it in the new catalogue.
    let unknown = call_as_person(&new, "dev.check.run", "{}")?;
    assert_eq!(
        unknown.error_code(),
        Some(codes::UNKNOWN_COMMAND),
        "{unknown:?}"
    );
    let (new_script, _) = declare_dev(&new)?;
    enable(&new, &new_jobs, &new_script, tooling())?;
    // The same entry: the connection that saw the old registry is not asked again.
    let call = call_federated(
        &new,
        &new_jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert!(call.job.is_some(), "{call:?}");
    assert_eq!(new_script.handed.load(Ordering::Relaxed), 1);
    // The call in flight on the old registry ends there, by its transport, to its source.
    old_script.answer_done("dev.check.run")?;
    serve(&old, &old_jobs);
    let answer = final_answer(&old, in_flight.invocation)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(
        old.command_name(answer.command.ok_or("no command")?),
        Some("dev.check.run")
    );
    Ok(())
}

#[test]
fn typed_arguments_to_a_federated_command_are_refused() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut source = local_person(true);
    let value = answered_now(
        &registry,
        &mut source,
        CallRequest::value(
            "dev.check.run",
            Box::new(crate::commands::NoArgs::default()),
        ),
    )?;
    assert_eq!(
        value.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{value:?}"
    );
    let lent = crate::commands::NoArgs::default();
    let lent = answered_now(
        &registry,
        &mut source,
        CallRequest::lent("dev.check.run", &lent),
    )?;
    assert_eq!(
        lent.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{lent:?}"
    );
    jobs.run_once(&registry);
    assert_eq!(script.handed.load(Ordering::Relaxed), 0);
    Ok(())
}

// --- The readings that fail ---------------------------------------------------------------------

/// The entry of `dev` in `command.provider.list`.
fn listed(registry: &Registry) -> Outcome<Value> {
    let list = call_as_person(registry, crate::commands::PROVIDER_LIST, "{}")?;
    Ok(result_value(registry, &list)["providers"][0].clone())
}

#[test]
fn a_failed_reread_keeps_the_commands_inscribed() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let generation = registry.generation();
    let failed = enable_with(
        &registry,
        &jobs,
        &script,
        ProviderOutcome::Failed {
            error_tail: "could not compile".to_owned(),
            exit: "exit code 101".to_owned(),
        },
    )?;
    assert_eq!(
        failed.error_code(),
        Some(codes::PROVIDER_FAILED),
        "{failed:?}"
    );
    assert_eq!(registry.generation(), generation);
    assert!(registry.describe("dev.check.run").is_ok());
    let entry = listed(&registry)?;
    assert_eq!(entry["state"], "on");
    assert_eq!(entry["last_error"], "command.provider_failed");
    Ok(())
}

#[test]
fn a_second_enable_while_reading_is_refused_with_its_job() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let reading = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    let job = job_of(&reading)?;
    jobs.run_once(&registry);
    let second = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    assert_eq!(
        second.error_code(),
        Some(codes::INVALID_STATE),
        "{second:?}"
    );
    assert_eq!(detail(&registry, &second, "job"), job.to_string());
    assert_eq!(
        envelope_json(&registry, &second)["error"]["hint_command"],
        crate::JOB_WAIT
    );
    assert!(script.answer_reading(ProviderOutcome::Written(tooling())));
    serve(&registry, &jobs);
    let done = final_answer(&registry, reading.invocation)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    Ok(())
}

#[test]
fn a_catalogue_past_its_bounds_inscribes_nothing() -> Outcome {
    for (bytes, names, setting) in [
        (64, 1_024, "command.provider.read_bytes_max"),
        (16 << 20, 1, "command.provider.commands_max"),
    ] {
        let mut values = settings();
        values.provider_read_bytes_max = bytes;
        values.provider_commands_max = names;
        let registry = registry_past_bounds(&values, host(true), |builder| {
            builder.add_set(&FEDERATION_SET).map(|_| ())
        })?;
        let jobs = held_jobs(&registry);
        let (script, _) = declare_dev(&registry)?;
        let generation = registry.generation();
        let refused = enable(&registry, &jobs, &script, tooling())?;
        assert_eq!(
            refused.error_code(),
            Some(codes::LIMIT_EXCEEDED),
            "{refused:?}"
        );
        assert_eq!(detail(&registry, &refused, "setting"), setting);
        assert_eq!(registry.generation(), generation);
        assert!(registry.describe("dev.check.run").is_err());
        assert!(registry.describe("dev.setting.save").is_err());
    }
    Ok(())
}

#[test]
fn provider_list_says_state_generation_and_last_error() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let entry = listed(&registry)?;
    assert_eq!(entry["name"], "dev");
    assert_eq!(entry["domains"], json!(["dev"]));
    assert_eq!(entry["state"], "off");
    let reading = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    jobs.run_once(&registry);
    assert_eq!(listed(&registry)?["state"], "reading");
    assert!(script.answer_reading(ProviderOutcome::Failed {
        error_tail: "no tool".to_owned(),
        exit: "exit code 1".to_owned(),
    }));
    serve(&registry, &jobs);
    final_answer(&registry, reading.invocation)?;
    let entry = listed(&registry)?;
    assert_eq!(entry["state"], "failed");
    assert_eq!(entry["last_error"], "command.provider_failed");
    assert!(
        entry["last_error_message"]
            .as_str()
            .is_some_and(|message| !message.is_empty())
    );
    enable(&registry, &jobs, &script, tooling())?;
    let entry = listed(&registry)?;
    assert_eq!(entry["state"], "on");
    assert_eq!(entry["commands"], 2);
    assert_eq!(entry["generation"], registry.generation().to_string());
    assert_eq!(entry["last_error"], "");
    Ok(())
}

#[test]
fn a_relayed_code_is_read_by_its_text() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut source = local_person(true);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{\"steps\":-1}"),
    )?;
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    let error = json!({
        "code": "command.invalid_arguments",
        "message": "steps: -1 is out of its range",
        "field": "steps",
        "retryable": false,
        "details": {}
    });
    reply.answer(ProviderOutcome::Written(written(
        "failed",
        &Value::Null,
        &error,
    )));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.status, Status::Failed);
    // A relayed failure is known by its status; its code, of the host or not, by its text; its
    // message too.
    assert_eq!(answer.error_code(), None);
    assert_eq!(answer.error_code_text(), Some("command.invalid_arguments"));
    assert_eq!(
        answer.error_text().as_deref(),
        Some("steps: -1 is out of its range")
    );
    assert_eq!(envelope_json(&registry, &answer)["error"], error);
    assert_eq!(
        registry.job_report(job_of(&pending)?).error,
        "command.invalid_arguments"
    );
    // A code of the domain of the provider is read by its text alone; a result by its fields.
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    reply.answer(ProviderOutcome::Written(written_envelope("failed")));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), None);
    assert_eq!(answer.error_code_text(), Some("dev.setting_unreadable"));
    let pending = call_federated(
        &registry,
        &jobs,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    reply.answer(ProviderOutcome::Written(written(
        "done",
        &json!({"path": "settings.toml", "count": 2}),
        &Value::Null,
    )));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.result_text("path"), Some("settings.toml"));
    assert_eq!(answer.result_text("count"), None);
    Ok(())
}

#[test]
fn a_host_call_allocates_nothing_more_with_the_federation_on() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    source.reserve_envelopes(&registry);
    let mut answers = KeptAnswers::default();
    let reads = registry
        .federation
        .get()
        .map(|federation| federation.today_reads.load(Ordering::Relaxed));
    let mut args = ValueArgs::default();
    for round in 0..200 {
        args.value = i64::from(round);
        let counted = allocations_of!(|| {
            let ticket = registry.call(&mut source, CallRequest::lent("demo.set", &args));
            let CallTicket::Queued(invocation) = ticket else {
                return;
            };
            track.step(&registry);
            if let Some(envelope) = answers.take(&registry, invocation) {
                source.give_back(envelope);
            }
        });
        if round >= 8 {
            assert_eq!(counted, 0, "round {round}");
        }
    }
    assert_eq!(track.world.value, 199);
    // The catalogue of today was never read for a command of the host.
    assert_eq!(
        registry
            .federation
            .get()
            .map(|federation| federation.today_reads.load(Ordering::Relaxed)),
        reads
    );
    Ok(())
}

/// The wake of a provider of a host the facade carries: through a weak reference to the
/// registry, the wake of its service (docs/design/editeur.md, amendment 20 point 9).
struct ThroughTheRegistry(std::sync::Weak<Registry>);

impl ServiceWaker for ThroughTheRegistry {
    fn wake(&self) {
        if let Some(registry) = self.0.upgrade() {
            registry.wake_service();
        }
    }
}

#[test]
fn a_provider_woken_through_the_registry_is_served_by_the_next_pass() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let registry = Arc::new(registry);
    let service = count_service_wakes(&registry);
    let script = declare_dev_waking(
        &registry,
        Box::new(ThroughTheRegistry(Arc::downgrade(&registry))),
    )?;
    let mut lot = crate::test_support::TestServiceLot::open(&registry)?;
    let mut lent = crate::test_support::ResourceList::new(Vec::new());
    let pending = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    jobs.run_once(&registry);
    lot.run(&registry, &mut lent);
    let woken = service.load(Ordering::SeqCst);
    assert!(script.answer_reading(ProviderOutcome::Written(tooling())));
    assert_eq!(service.load(Ordering::SeqCst), woken + 1);
    assert!(registry.global_work());
    // The next pass of node S2 takes the job up.
    lot.run(&registry, &mut lent);
    assert_eq!(jobs.held(), 1);
    jobs.run_once(&registry);
    let done = final_answer(&registry, pending.invocation)?;
    assert_eq!(done.status, Status::Done, "{done:?}");
    assert!(registry.describe("dev.check.run").is_ok());
    Ok(())
}

#[test]
fn a_federated_command_is_never_a_step_of_a_batch() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let refused = call_as_person(
        &registry,
        RUN_BATCH,
        "{\"steps\":[{\"name\":\"dev.check.run\",\"args\":{}}],\"atomic\":false}",
    )?;
    assert_eq!(
        refused.error_code(),
        Some(codes::INVALID_ARGUMENTS),
        "{refused:?}"
    );
    assert!(
        refused
            .to_json(&registry)
            .contains("cannot be a step of a batch"),
        "{refused:?}"
    );
    assert_eq!(script.handed.load(Ordering::Relaxed), 0);
    Ok(())
}

// --- What the first round of the full review asked ----------------------------------------------

#[test]
fn a_cancelled_reading_gives_its_case_back() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let pending = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    let job = job_of(&pending)?;
    jobs.run_once(&registry);
    assert_eq!(registry.provider_case(job), (true, false));
    // The cancel reaches the reading in flight.
    assert!(registry.cancel_job(job)?);
    assert!(
        script.held().cancels.contains(&call_id(job)),
        "the transport heard the cancel"
    );
    // The catalogue comes all the same: the job ends cancelled, nothing inscribed, and the case
    // of its place keeps neither the job nor the catalogue.
    assert!(script.answer_reading(ProviderOutcome::Written(tooling())));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    assert!(registry.describe("dev.check.run").is_err());
    assert_eq!(registry.provider_case(job), (false, false));
    Ok(())
}

#[test]
fn a_cancel_before_the_reading_is_asked_never_lets_it_leave() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let pending = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    let job = job_of(&pending)?;
    // The cancel written while the job runs its first step, before its case waits (the cancel
    // finds no reading to hand to the transport then): its first step sees it under the lock of
    // the hand over, and the reading never leaves; the next step ends the job cancelled.
    let hooked = registry
        .federation
        .get()
        .ok_or("no federation")?
        .before_reading
        .set(Box::new(|registry: &Registry, job| {
            let _stopped = registry.cancel_job(job);
        }));
    assert!(hooked.is_ok());
    jobs.run_once(&registry);
    assert!(script.held().readings.is_empty(), "the reading left");
    jobs.run_once(&registry);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    assert_eq!(registry.provider_case(job), (false, false));
    Ok(())
}

#[test]
fn disable_stops_a_call_admitted_before_it_leaves_and_a_reading_in_flight() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    // A reading in flight, which the disable cancels.
    let reading = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    jobs.run_once(&registry);
    // Admitted at the gate, its job not run yet: never seen in a case.
    let mut source = local_person(true);
    let admitted = answered_now(
        &registry,
        &mut source,
        CallRequest::json("dev.setting.save", "{}"),
    )?;
    let handed = script.handed.load(Ordering::Relaxed);
    call_as_person(&registry, ProviderDisableCommand::NAME, DEV_PROVIDER)?;
    // The call admitted never reaches the transport closed: it ends cancelled, nothing written.
    jobs.run_once(&registry);
    assert_eq!(script.handed.load(Ordering::Relaxed), handed);
    let answer = final_answer(&registry, admitted.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    assert_eq!(detail(&registry, &answer, "written"), "none");
    // The reading cancelled by the disable ends at its answer.
    assert!(script.answer_reading(ProviderOutcome::Written(tooling())));
    serve(&registry, &jobs);
    let cancelled = final_answer(&registry, reading.invocation)?;
    assert_eq!(
        cancelled.error_code(),
        Some(codes::CANCELLED),
        "{cancelled:?}"
    );
    // A reading answered, its catalogue taken, then a disable before its inscription: the
    // reading is no longer in a case for the disable to cancel, and only the epoch it began in
    // keeps it from inscribing.
    let reading = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    jobs.run_once(&registry);
    let hooked = registry
        .federation
        .get()
        .ok_or("no federation")?
        .before_inscription
        .set(Box::new(|registry: &Registry| {
            let disabled = answered_now(
                registry,
                &mut local_person(true),
                CallRequest::json(ProviderDisableCommand::NAME, DEV_PROVIDER),
            );
            assert!(disabled.is_ok(), "{disabled:?}");
        }));
    assert!(hooked.is_ok());
    assert!(script.answer_reading(ProviderOutcome::Written(tooling())));
    serve(&registry, &jobs);
    let refused = final_answer(&registry, reading.invocation)?;
    assert_eq!(refused.error_code(), Some(codes::CANCELLED), "{refused:?}");
    assert!(registry.describe("dev.check.run").is_err());
    Ok(())
}

#[test]
fn an_entry_without_a_name_is_skipped_and_counted() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut nameless = entry("dev.check.run", "observe", "how many steps");
    if let Some(map) = nameless.as_object_mut() {
        map.remove("name");
    }
    let read = catalogue(&[
        nameless,
        entry("dev.setting.save", "persist", "how many steps"),
        entry("dev.setting.save", "persist", "met again"),
        entry("dev.setting.read", "unknown_class", "how many steps"),
    ]);
    let answer = enable(&registry, &jobs, &script, read)?;
    let result = result_value(&registry, &answer);
    assert_eq!(result["commands"], json!(["dev.setting.save"]));
    assert_eq!(
        result["skipped"],
        json!(["", "dev.setting.save", "dev.setting.read"])
    );
    Ok(())
}

#[test]
fn a_federated_entry_is_of_no_module_on_any_surface() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut moduled = entry("dev.check.run", "observe", "how many steps");
    moduled["module"] = json!("tooling");
    let mut unmoduled = entry("dev.setting.save", "persist", "how many steps");
    if let Some(map) = unmoduled.as_object_mut() {
        map.remove("module");
    }
    enable(&registry, &jobs, &script, catalogue(&[moduled, unmoduled]))?;
    // An entry written without a module has one, `null`, as any command of a provider.
    let described: Value = serde_json::from_slice(&registry.describe("dev.setting.save")?)?;
    assert_eq!(described.get("module"), Some(&Value::Null));
    let index: Value = serde_json::from_slice(&registry.catalog().index)?;
    let listed = index["commands"]
        .as_array()
        .ok_or("no commands")?
        .iter()
        .find(|command| command["name"] == "dev.check.run")
        .ok_or("not in the index")?;
    assert_eq!(listed["module"], Value::Null);
    let described: Value = serde_json::from_slice(&registry.describe("dev.check.run")?)?;
    assert_eq!(described["module"], Value::Null);
    let full: Value = serde_json::from_slice(&registry.catalog().full)?;
    let whole = full["commands"]
        .as_array()
        .ok_or("no commands")?
        .iter()
        .find(|command| command["name"] == "dev.check.run")
        .ok_or("not in the catalogue")?;
    assert_eq!(whole["module"], Value::Null);
    // The frozen part is written as the frozen catalogue writes it: the same commands first.
    let frozen: Value = serde_json::from_slice(&registry.catalog.index)?;
    let host = frozen["commands"].as_array().ok_or("no commands")?;
    assert_eq!(
        index["commands"].as_array().ok_or("no commands")?[..host.len()],
        host[..]
    );
    Ok(())
}

#[test]
fn a_provider_enabled_meanwhile_never_makes_a_point_of_the_host_stale() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut source = interface();
    let started = answered_now(&registry, &mut source, CallRequest::json("demo.run", "{}"))?;
    let job = job_of(&started)?;
    jobs.run_once(&registry);
    assert!(registry.cancel_job(job)?);
    jobs.run_once(&registry);
    let checkpoints = registry.checkpoints(&mut crate::persist::StorageCalls::immediate(
        registry.storage(),
    ))?;
    assert_eq!(checkpoints.len(), 1);
    // A generation more, another fingerprint of today: the point keeps the frozen one.
    enable(&registry, &jobs, &script, tooling())?;
    assert_ne!(registry.fingerprint(), registry.catalog.fingerprint);
    let resumed = answered_now(
        &registry,
        &mut source,
        CallRequest::json(
            "job.resume",
            &format!("{{\"id\":\"{}\"}}", checkpoints[0].path.relative),
        ),
    )?;
    assert_eq!(resumed.status, Status::Pending, "{resumed:?}");
    while jobs.run_once(&registry) > 0 {}
    let ends = drain(&registry);
    assert!(
        ends.iter()
            .all(|envelope| envelope.error_code() != Some(codes::CHECKPOINT_STALE)),
        "{ends:?}"
    );
    Ok(())
}

#[test]
fn a_person_asked_to_confirm_sees_the_name_of_the_federated_command() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    let mut agent = linked_agent(11);
    sees_the_catalogue(&registry, &mut agent)?;
    enable(&registry, &jobs, &script, tooling())?;
    let asked = answered_now(
        &registry,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert_eq!(
        asked.error_code(),
        Some(codes::NEEDS_CONFIRMATION),
        "{asked:?}"
    );
    let list = call_as_person(&registry, CONFIRMATION_LIST, "{}")?;
    assert_eq!(
        result_value(&registry, &list)["confirmations"][0]["command"],
        "dev.check.run"
    );
    Ok(())
}

#[test]
fn a_federated_call_takes_its_envelope_from_the_reserve_and_chases_none_of_the_host() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut track = Track::open(&registry, TrackId::MAIN)?;
    let mut source = interface();
    source.reserve_envelopes(&registry);
    let mut answers = KeptAnswers::default();
    let mut args = ValueArgs::default();
    for round in 0..64 {
        // A federated call, its envelopes given back.
        let pending = answered_now(
            &registry,
            &mut source,
            CallRequest::json("dev.check.run", "{}"),
        )?;
        let invocation = pending.invocation;
        source.give_back(pending);
        jobs.run_once(&registry);
        script.answer_done("dev.check.run")?;
        serve(&registry, &jobs);
        let end = answers.take_final(&registry, invocation).ok_or("no end")?;
        source.give_back(end);
        // Then a call of the host, which allocates nothing once warm.
        args.value = i64::from(round);
        let counted = allocations_of!(|| {
            let ticket = registry.call(&mut source, CallRequest::lent("demo.set", &args));
            let CallTicket::Queued(invocation) = ticket else {
                return;
            };
            track.step(&registry);
            if let Some(envelope) = answers.take(&registry, invocation) {
                source.give_back(envelope);
            }
        });
        if round >= 8 {
            assert_eq!(counted, 0, "round {round}");
        }
    }
    Ok(())
}

#[test]
fn command_call_reaches_a_federated_command() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let pending = call_as_person(
        &registry,
        CALL_BY_NAME,
        "{\"name\":\"dev.check.run\",\"args\":{\"steps\":2}}",
    )?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    jobs.run_once(&registry);
    let (call, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    assert_eq!(&*call.args, "{\"steps\":2}");
    reply.answer(ProviderOutcome::Written(written_envelope("done")));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    Ok(())
}

// --- What the second round of the full review asked ---------------------------------------------

#[test]
fn a_refused_catalogue_interns_none_of_its_names() -> Outcome {
    let mut values = settings();
    values.provider_commands_max = 1;
    let registry = registry_past_bounds(&values, host(true), |builder| {
        builder.add_set(&FEDERATION_SET).map(|_| ())
    })?;
    let jobs = held_jobs(&registry);
    let (script, _) = declare_dev(&registry)?;
    let names = [
        "dev.never_interned_one.check",
        "dev.never_interned_two.check",
    ];
    let read = catalogue(&names.map(|name| entry(name, "observe", "how many steps")));
    let refused = enable(&registry, &jobs, &script, read)?;
    assert_eq!(
        refused.error_code(),
        Some(codes::LIMIT_EXCEEDED),
        "{refused:?}"
    );
    // Every new name counted: two, past the one place left.
    let said = refused.error_text().unwrap_or_default();
    assert!(
        said.contains("holds 2 new names, past the 1 places left"),
        "{said}"
    );
    for name in names {
        assert!(
            t3dd_collections::find_name(name).is_none(),
            "{name} entered the table of names of the process"
        );
    }
    Ok(())
}

#[test]
fn the_gate_never_admits_a_command_being_withdrawn_with_the_new_epoch() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    // The disable comes between the read of the epoch and the read of the catalogue of today.
    let hooked = registry
        .federation
        .get()
        .ok_or("no federation")?
        .at_the_gate
        .set(Box::new(|registry: &Registry| {
            let disabled = answered_now(
                registry,
                &mut local_person(true),
                CallRequest::json(ProviderDisableCommand::NAME, DEV_PROVIDER),
            );
            assert!(disabled.is_ok(), "{disabled:?}");
        }));
    assert!(hooked.is_ok());
    let answer = call_as_person(&registry, "dev.check.run", "{}")?;
    assert_eq!(
        answer.error_code(),
        Some(codes::UNKNOWN_COMMAND),
        "{answer:?}"
    );
    jobs.run_once(&registry);
    assert_eq!(script.handed.load(Ordering::Relaxed), 0);
    Ok(())
}

/// Fixed (test): how long the hook of a hand over waits for a disable run on another thread,
/// which the lock of the hand over holds back; past it, the hand over goes on.
const DISABLE_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

#[test]
fn a_disable_during_a_hand_over_never_leaves_a_call_after_the_close() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let registry = Arc::new(registry);
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let thread: Arc<Mutex<Option<std::thread::JoinHandle<()>>>> = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&thread);
    let weak = Arc::downgrade(&registry);
    // A disable on another thread, between the read of the epoch and `transport.call`.
    let hooked = registry
        .federation
        .get()
        .ok_or("no federation")?
        .before_the_transport
        .set(Box::new(move |_registry: &Registry| {
            let done = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&done);
            let weak = weak.clone();
            let handle = std::thread::spawn(move || {
                if let Some(registry) = weak.upgrade() {
                    let disabled = answered_now(
                        &registry,
                        &mut local_person(true),
                        CallRequest::json(ProviderDisableCommand::NAME, DEV_PROVIDER),
                    );
                    assert!(disabled.is_ok(), "{disabled:?}");
                }
                flag.store(true, Ordering::SeqCst);
            });
            let since = std::time::Instant::now();
            while !done.load(Ordering::SeqCst) && since.elapsed() < DISABLE_WAIT {
                std::thread::yield_now();
            }
            *kept.locked() = Some(handle);
        }));
    assert!(hooked.is_ok());
    let mut source = local_person(true);
    let pending = answered_now(
        &registry,
        &mut source,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    jobs.run_once(&registry);
    let handle = thread.locked().take().ok_or("the hook never ran")?;
    handle.join().map_err(|_| "the disable panicked")?;
    // The call left before the disable, which cancelled it: nothing is left in the transport.
    assert!(
        script.held().calls.is_empty(),
        "a call reached the transport after its close"
    );
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    assert_eq!(answer.error_code(), Some(codes::CANCELLED), "{answer:?}");
    Ok(())
}

#[test]
fn a_relayed_needs_confirmation_leaves_no_key_in_flight() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    let mut agent = linked_agent(12);
    agent.keep_request_keys(8, u64::MAX);
    let pending = call_federated(
        &registry,
        &jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}").key("federated-key"),
    )?;
    agent.remember(&pending, 0);
    let (_, reply) = script.take_call("dev.check.run").ok_or("no call handed")?;
    let error = json!({
        "code": "command.needs_confirmation",
        "message": "a person of the provider must confirm",
        "retryable": false,
        "details": {}
    });
    reply.answer(ProviderOutcome::Written(written(
        "failed",
        &Value::Null,
        &error,
    )));
    serve(&registry, &jobs);
    let answer = final_answer(&registry, pending.invocation)?;
    // Not a code of the engine for this host: the key keeps the end of the call.
    assert_eq!(answer.error_code(), None);
    assert_eq!(answer.error_code_text(), Some("command.needs_confirmation"));
    agent.remember(&answer, 0);
    let again = answered_now(
        &registry,
        &mut agent,
        CallRequest::json("dev.check.run", "{}").key("federated-key"),
    )?;
    assert_eq!(again.status, Status::Failed, "{again:?}");
    assert_eq!(again.error_code_text(), Some("command.needs_confirmation"));
    assert_eq!(script.handed.load(Ordering::Relaxed), 1);
    Ok(())
}

// --- What the conformity asked --------------------------------------------------------------

#[test]
fn texts_changed_alone_make_a_generation_and_keep_the_approval() -> Outcome {
    let (mut registry, jobs) = federated_registry(&settings())?;
    // A build whose catalogue holds texts, whatever the options of the reflection of this test.
    registry.catalog.texts = true;
    let (script, _) = declare_dev(&registry)?;
    enable(&registry, &jobs, &script, tooling())?;
    // A connection that saw the generation of the inscription: approved since.
    let mut agent = linked_agent(13);
    sees_the_catalogue(&registry, &mut agent)?;
    let mut heard = Heard::of(&registry, &["command.catalog_changed"])?;
    let generation = registry.generation();
    let fingerprint = registry.fingerprint();
    let mut retold = entry("dev.check.run", "observe", "how many steps");
    retold["summary"] = json!("dev.check.run plays the tooling again");
    let read = catalogue(&[
        retold,
        entry("dev.setting.save", "persist", "how many steps"),
    ]);
    let answer = enable(&registry, &jobs, &script, read)?;
    // Not unchanged: done, a generation of the registry and its event, as for any change.
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    assert_eq!(
        result_value(&registry, &answer)["generation"],
        (generation + 1).to_string()
    );
    let events = heard.since(&registry, 4);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].1[1], generation + 1);
    // The same form: the same fingerprint, and each name keeps its generation, so the approval.
    assert_eq!(registry.fingerprint(), fingerprint);
    let call = call_federated(
        &registry,
        &jobs,
        &mut agent,
        CallRequest::json("dev.check.run", "{}"),
    )?;
    assert!(call.job.is_some(), "{call:?}");
    // A surface that keeps its pages by generation reads them again on the event: the catalogue
    // of this generation says the new texts.
    let catalog = crate::test_support::result_now::<crate::commands::CatalogResult>(
        &registry,
        "command.get_catalog",
        "{\"format\":\"full\"}",
    )?;
    assert!(
        catalog
            .catalog
            .contains("dev.check.run plays the tooling again"),
        "{}",
        catalog.catalog
    );
    Ok(())
}

/// A provider closed by the program that stops refuses a reading of its catalogue before its
/// transport: `command.provider.enable` ends `command.invalid_state`, and no reading leaves
/// (`commandes.md` amendment 105 point 3). Fault posed: the reading handed though the provider is
/// closed → a reading asked of the transport, the job waiting for it.
#[test]
fn a_closed_provider_refuses_a_reading_before_its_transport() -> Outcome {
    let (registry, jobs) = federated_registry(&settings())?;
    let (script, _wakes) = declare_dev(&registry)?;
    registry.close_providers();
    let pending = call_as_person(&registry, ProviderEnableCommand::NAME, DEV_PROVIDER)?;
    assert_eq!(pending.status, Status::Pending, "{pending:?}");
    jobs.run_once(&registry);
    assert!(script.held().readings.is_empty(), "a reading left");
    serve(&registry, &jobs);
    let refused = final_answer(&registry, pending.invocation)?;
    assert_eq!(
        refused.error.as_ref().map(|error| error.code()),
        Some(codes::INVALID_STATE),
        "{refused:?}"
    );
    assert!(
        script.held().readings.is_empty(),
        "the transport started again"
    );
    Ok(())
}

/// The program that stops tells every provider to close before it waits for the first: each wait
/// begins with both closed (`commandes.md` amendment 105 point 3). Fault posed: each provider closed
/// then waited for in turn → the first waited for while the second is not closed yet.
#[test]
fn every_provider_is_closed_before_the_first_is_waited_for() -> Outcome {
    let (registry, _jobs) = federated_registry(&settings())?;
    let closed_everywhere = Arc::new(AtomicUsize::new(0));
    let scripts: Vec<Arc<Script>> = [("dev", DEV), ("t3dd", &["cli"][..])]
        .into_iter()
        .map(|(name, domains)| {
            let script = Arc::new(Script {
                closed_everywhere: Arc::clone(&closed_everywhere),
                ..Script::default()
            });
            registry
                .declare_provider(ProviderDecl {
                    name,
                    domains,
                    transport: Box::new(Scripted(Arc::clone(&script))),
                    wake: Box::new(CountingWaker(Arc::new(AtomicUsize::new(0)))),
                })
                .map(|()| script)
        })
        .collect::<Result<_, _>>()?;
    registry.close_providers();
    for script in &scripts {
        assert_eq!(*script.closed_at_wait.locked(), Some(scripts.len()));
    }
    Ok(())
}
