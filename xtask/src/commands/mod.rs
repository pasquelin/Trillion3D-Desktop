//! The commands of the tooling, in the domain `dev`, declared with the macro of the command
//! registry (docs/design/commandes.md §3.14, docs/design/workspace.md §15.8, §15.12), and the
//! entry points of the process that serve them:
//!
//! - `cargo xtask catalog` writes the catalogue (`t3dd.catalog.v1`) on standard output;
//! - `cargo xtask call <name> --args '<json>'` runs one command and writes its envelope
//!   (`t3dd.result.v1`) on standard output, the events of the call as lines on standard
//!   error; with `--result-text <field>`, it writes the text of that field of the result
//!   instead of the envelope, for a script that passes it on to another command;
//! - `cargo xtask help` writes the commands and how to call them.
//!
//! The tool is a provider of commands outside any host: the tool `t3dd` federates it, and runs
//! its commands as child processes. Its exit status is the one of the terminal (§3.12.1): 0
//! done or unchanged, 1 failed, 2 not understood (an unknown command, arguments refused), 3
//! refused (the reason in `details.reason` of the error).
//!
//! Every command runs in the call, on the thread of the process: a command of the tool never
//! waits for a boundary. A `persist` command always runs as a job of the registry
//! (docs/design/commandes.md §3.4.1); the tool has no scheduler, so the job comes back to the
//! call that started it, which runs it to its end before it answers.

mod bench;
mod build_time;
mod check;
mod crate_graph;
mod events;
mod features;
mod math;
mod skeleton;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use serde_json::Value;
use t3dd_base::{BuiltDetail, HostKind, HostProfile, MessageTemplate, SessionSeed};
use t3dd_command::{
    AuthorKind, BackgroundRunner, CallOrigin, CallRequest, CallSource, CallTicket, Capabilities,
    CommandError, CommandSet, CommandSettingsValues, Envelope, Grants, HostFacts, JobPoll, JobTask,
    RegistrationError, Registry, RegistryBuilder, ShippedOutput, SpawnRefused, Status, codes,
};

use crate::error::{Answer, EXIT_FAILURE, EXIT_REFUSED, EXIT_USAGE, Error};

/// What follows `cargo` to call the tool: the alias the Cargo configuration of the workspace
/// declares.
pub const TOOL_ALIAS: &str = "xtask";

/// The entry point that writes the catalogue.
pub const CATALOG_ENTRY: &str = "catalog";

/// The entry point that runs one command.
pub const CALL_ENTRY: &str = "call";

/// The entry point that writes the help.
pub const HELP_ENTRY: &str = "help";

/// The option of `call` that carries the arguments, as JSON.
pub const ARGS_OPTION: &str = "--args";

/// The option of `call` that writes the text of a field of the result instead of the
/// envelope.
pub const RESULT_TEXT_OPTION: &str = "--result-text";

/// The options that ask for the help, in the place of an entry point.
const HELP_OPTIONS: [&str; 2] = ["--help", "-h"];

/// The sets of commands of the tool, each the list of one module of this folder.
pub static SETS: [&CommandSet; 8] = [
    &bench::commands::SET,
    &build_time::commands::SET,
    &check::commands::SET,
    &crate_graph::commands::SET,
    &features::commands::SET,
    &math::commands::SET,
    &skeleton::commands::SET,
    &events::topics::SET,
];

/// The seed of the identities a command creates: the tool creates none.
const SESSION_SEED: u64 = 0;

/// The steps per second of a track: the tool has no frame and no track, and the registry asks
/// for a rate only to advise a delay when a queue of a track is full, which the tool has not.
const STEPS_PER_SECOND: u32 = 1;

/// The fingerprint of the project a checkpoint belongs to: the tool writes no checkpoint (its
/// storage is in memory), so it resumes none.
const PROJECT_FINGERPRINT: u64 = 0;

/// The memory allowed to the process, from which the registry bounds its history of undo: the
/// tool keeps no document, hence no history; the registry takes its lower bound.
const MEMORY_ALLOWED_BYTES: u64 = 0;

/// The number of the one source of calls of the process.
const SOURCE_NUMBER: u32 = 1;

/// The facts of the tool as the host of its registry.
const HOST: HostFacts = HostFacts {
    kind: HostKind::Tool,
    profile: HostProfile::Development,
    output: ShippedOutput::Development,
    capabilities: Capabilities::NONE,
    caller_may_wait: true,
    session_seed: SessionSeed(SESSION_SEED),
    steps_per_second: STEPS_PER_SECOND,
    project_fingerprint: PROJECT_FINGERPRINT,
};

/// The runner of the jobs of the registry: it hands each job back to the call that started
/// it, through a channel, instead of a scheduler.
struct CallRunner(Sender<JobTask>);

impl BackgroundRunner for CallRunner {
    fn spawn(&self, job: JobTask) -> Result<(), Box<SpawnRefused>> {
        self.0.send(job).map_err(|returned| {
            Box::new(SpawnRefused {
                task: returned.0,
                error: CommandError::new(
                    codes::UNAVAILABLE,
                    t3dd_base::message!("the tool no longer runs jobs"; hint = "run the command again"),
                ),
            })
        })
    }
}

/// The registry of the tool.
pub struct Tool {
    /// The registry: the commands of [`SETS`].
    pub registry: Registry,
    /// The jobs the registry started, which the call runs.
    jobs: Receiver<JobTask>,
}

impl Tool {
    /// The registry of the tool.
    pub fn new() -> Result<Self, RegistrationError> {
        let settings = CommandSettingsValues::with_rules(None, MEMORY_ALLOWED_BYTES);
        let mut builder = RegistryBuilder::new(&[], &settings, HOST);
        for set in SETS {
            builder.add_set(set)?;
        }
        let registry = builder.freeze()?;
        let (sender, jobs) = mpsc::channel();
        // A registry just frozen has no runner yet: this one is always installed.
        registry.set_runner(Box::new(CallRunner(sender)));
        Ok(Self { registry, jobs })
    }

    /// Runs the jobs the registry started to their end, on this thread, then gives the final
    /// envelope of the call `pending` started.
    fn run_jobs(&self, pending: &Envelope) -> Option<Box<Envelope>> {
        let mut queue: VecDeque<JobTask> = VecDeque::new();
        loop {
            queue.extend(self.jobs.try_iter());
            let Some(task) = queue.pop_front() else {
                break;
            };
            if let JobPoll::Continue(task) = self.registry.step_job(task) {
                queue.push_back(task);
            }
        }
        // A job that ended delivered its envelope; the pending one is answered already.
        std::iter::from_fn(|| self.registry.take_outbound()).find(|envelope| {
            envelope.invocation == pending.invocation && envelope.status != Status::Pending
        })
    }

    /// Runs the command `name` with the arguments `args`, as JSON: its envelope, once the
    /// command ended, its events rendered on `events` as they come. A call the registry would
    /// answer later is a defect of the tool, said as such.
    pub fn call(
        &self,
        name: &str,
        args: &str,
        events: Box<dyn Write>,
    ) -> Result<Box<Envelope>, String> {
        let mut source = call_source();
        let following = events::follow(&self.registry, source.id(), events);
        let ticket = self
            .registry
            .call(&mut source, CallRequest::json(name, args));
        let answer = match ticket {
            CallTicket::Ready(envelope) if envelope.status != Status::Pending => Some(envelope),
            // A `persist` command: its job runs here, to its end.
            CallTicket::Ready(envelope) if envelope.job.is_some() => self.run_jobs(&envelope),
            // No command of the tool waits for a boundary.
            _ => None,
        };
        if following {
            events::stop(&self.registry);
        }
        answer.ok_or_else(|| format!("{name} did not end in the call: a defect of the tool"))
    }
}

/// The one source of calls of the process: local, every grant, a person.
fn call_source() -> CallSource {
    CallSource::new(
        SOURCE_NUMBER,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    )
}

/// The exit status of an envelope (docs/design/commandes.md §3.12.1).
pub fn exit_status(envelope: &Envelope) -> u8 {
    match envelope.status {
        Status::Done | Status::Unchanged => 0,
        Status::Pending => EXIT_FAILURE,
        Status::Failed => match envelope.error_code() {
            Some(code) if code == codes::INVALID_ARGUMENTS || code == codes::UNKNOWN_COMMAND => {
                EXIT_USAGE
            }
            Some(code)
                if [
                    codes::PERMISSION_DENIED,
                    codes::NEEDS_CONFIRMATION,
                    codes::UNAVAILABLE,
                    codes::UNSUPPORTED_IN_MODE,
                    codes::MODULE_OFF,
                    codes::MODULE_ABSENT,
                ]
                .contains(&code) =>
            {
                EXIT_REFUSED
            }
            _ => EXIT_FAILURE,
        },
    }
}

/// The template of the errors whose text the tool builds.
static BUILT: MessageTemplate = MessageTemplate::checked("{what}", &["what"], None, None);

/// The template of a refusal: its reason in the details.
static REFUSED: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("what refuses is said in the message; the reason names it"),
    None,
);

/// The name of the detail that carries the reason of a refusal.
const REASON_DETAIL: &str = "reason";

/// An error of `code` whose text the tool built.
fn built(code: t3dd_base::ErrorCode, text: String) -> CommandError {
    CommandError::built(code, &BUILT, text, Vec::new())
}

/// The error a command answers for an error of the tool, `failed` its code when the tool ran
/// and failed (a code of the domain `dev`).
pub fn command_error(error: &Error, failed: t3dd_base::ErrorCode) -> CommandError {
    match error.answer() {
        Answer::Invalid => built(codes::INVALID_ARGUMENTS, error.to_string()),
        Answer::Refused { reason } => CommandError::built(
            codes::UNAVAILABLE,
            &REFUSED,
            error.to_string(),
            vec![(REASON_DETAIL, BuiltDetail::Text(reason.to_owned()))],
        ),
        Answer::Failed => built(failed, error.to_string()),
    }
}

/// The directory the tool was started from, where a command looks for the workspace.
fn start_directory() -> Result<PathBuf, Error> {
    env::current_dir().map_err(Error::io("read", "the current directory"))
}

/// The line that runs the command `name` with the arguments `args` again, from the root of the
/// workspace: `cargo xtask call <name> --args '<json>'`, quoted for a shell.
pub fn replay_line(name: &str, args: &Value) -> String {
    crate::process::replay_line(&[
        TOOL_ALIAS.to_owned(),
        CALL_ENTRY.to_owned(),
        name.to_owned(),
        ARGS_OPTION.to_owned(),
        args.to_string(),
    ])
}

/// What the process is asked to do.
#[derive(Debug, PartialEq, Eq)]
enum Entry {
    /// Write the catalogue.
    Catalog,
    /// Write the help.
    Help,
    /// Run a command.
    Call {
        /// Its name.
        name: String,
        /// Its arguments, as JSON.
        args: String,
        /// The field of the result written instead of the envelope.
        result_text: Option<String>,
    },
}

/// Reads the arguments of the process, its name left out.
fn entry(arguments: &[String]) -> Result<Entry, String> {
    let see_help = || format!("Run `cargo {TOOL_ALIAS} {HELP_ENTRY}`");
    match arguments {
        [] => Err(format!("no entry point given. {}", see_help())),
        [only] if only == CATALOG_ENTRY => Ok(Entry::Catalog),
        [only] if only == HELP_ENTRY || HELP_OPTIONS.contains(&only.as_str()) => Ok(Entry::Help),
        [first, name, rest @ ..] if first == CALL_ENTRY => {
            let mut args = None;
            let mut result_text = None;
            let mut words = rest.iter();
            while let Some(word) = words.next() {
                let slot = match word.as_str() {
                    ARGS_OPTION => &mut args,
                    RESULT_TEXT_OPTION => &mut result_text,
                    other => {
                        return Err(format!(
                            "`{other}` is not an option of `{CALL_ENTRY}`: it takes \
                             {ARGS_OPTION} '<json>' and {RESULT_TEXT_OPTION} <field>. {}",
                            see_help()
                        ));
                    }
                };
                let value = words
                    .next()
                    .ok_or_else(|| format!("`{word}` needs a value"))?;
                if slot.replace(value.clone()).is_some() {
                    return Err(format!("`{word}` is given twice"));
                }
            }
            Ok(Entry::Call {
                name: name.clone(),
                args: args.unwrap_or_default(),
                result_text,
            })
        }
        [first, ..] => Err(format!(
            "`{first}` is not understood: the entry points are {CATALOG_ENTRY}, \
             {CALL_ENTRY} <name> and {HELP_ENTRY}. {}",
            see_help()
        )),
    }
}

/// Runs the process with `arguments`, its name left out: what it writes goes to `out` and
/// `errors`; gives its exit status.
pub fn run(arguments: &[String], out: &mut dyn Write, errors: &mut dyn Write) -> u8 {
    let entry = match entry(arguments) {
        Ok(entry) => entry,
        Err(message) => {
            // Nothing more can be done if the error stream itself is closed.
            let _written = writeln!(errors, "error: {message}").is_ok();
            return EXIT_USAGE;
        }
    };
    let tool = match Tool::new() {
        Ok(tool) => tool,
        Err(error) => {
            let _written = writeln!(errors, "error: the commands of the tool: {error}").is_ok();
            return EXIT_FAILURE;
        }
    };
    let written = match entry {
        Entry::Catalog => out
            .write_all(&tool.registry.catalog().full)
            .and_then(|()| writeln!(out))
            .map(|()| 0),
        Entry::Help => out.write_all(help(&tool.registry).as_bytes()).map(|()| 0),
        Entry::Call {
            name,
            args,
            result_text,
        } => {
            let envelope = match tool.call(&name, &args, Box::new(std::io::stderr())) {
                Ok(envelope) => envelope,
                Err(message) => {
                    let _written = writeln!(errors, "error: {message}").is_ok();
                    return EXIT_FAILURE;
                }
            };
            let status = exit_status(&envelope);
            let text = result_text
                .as_deref()
                .filter(|_| status == 0)
                .map(|field| result_field(&envelope, &tool.registry, field));
            match text {
                Some(Some(text)) => writeln!(out, "{text}").map(|()| status),
                Some(None) => {
                    let _written = writeln!(
                        errors,
                        "error: the result of {name} has no text field `{}`",
                        result_text.unwrap_or_default()
                    )
                    .is_ok();
                    Ok(EXIT_USAGE)
                }
                None => writeln!(out, "{}", envelope.to_json(&tool.registry)).map(|()| status),
            }
        }
    };
    written.unwrap_or_else(|error| {
        let _written = writeln!(errors, "error: cannot write the answer: {error}").is_ok();
        EXIT_FAILURE
    })
}

/// The text of the field `field` of the result of `envelope`; `None` when it has none.
fn result_field(envelope: &Envelope, registry: &Registry, field: &str) -> Option<String> {
    let written: Value = serde_json::from_str(&envelope.to_json(registry)).ok()?;
    written
        .get("result")?
        .get(field)?
        .as_str()
        .map(str::to_owned)
}

/// The help: the entry points, the commands with their class and summary, the statuses.
fn help(registry: &Registry) -> String {
    let mut text = format!(
        "Workspace tooling: the commands of the domain `dev`. Every command runs without\n\
         interaction.\n\
         \n\
         Usage:\n\
         \x20 cargo {TOOL_ALIAS} {CATALOG_ENTRY}\n\
         \x20     the catalogue of the commands (t3dd.catalog.v1), their arguments and results\n\
         \x20 cargo {TOOL_ALIAS} {CALL_ENTRY} <name> [{ARGS_OPTION} '<json>'] [{RESULT_TEXT_OPTION} <field>]\n\
         \x20     runs a command: its envelope (t3dd.result.v1) on standard output, its events\n\
         \x20     as lines on standard error; with {RESULT_TEXT_OPTION}, the text of one field of\n\
         \x20     its result instead of the envelope\n\
         \x20 cargo {TOOL_ALIAS} {HELP_ENTRY}\n\
         \n\
         Commands:\n"
    );
    for decl in registry.decls() {
        text.push_str(&format!(
            "  {:<32} {:<8} {}\n",
            decl.name,
            decl.effect().as_str(),
            decl.summary
        ));
    }
    text.push_str(&format!(
        "\nEach command's arguments are in the catalogue: `cargo {TOOL_ALIAS} {CATALOG_ENTRY}`.\n\
         \n\
         Exit status: 0 done or unchanged, {EXIT_FAILURE} failed, {EXIT_USAGE} not understood (an \
         unknown command,\n\
         arguments refused), {EXIT_REFUSED} refused (the reason in `details.reason` of the error).\n"
    ));
    text
}
