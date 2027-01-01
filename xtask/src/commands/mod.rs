//! The commands of the tooling, in the domain `dev`, declared with the macro of the command
//! registry (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.14, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.8, §15.12), and the
//! entry points of the process that serve them:
//!
//! - `cargo xtask catalog` writes the catalogue (`t3dd.catalog.v1`) on standard output;
//! - `cargo xtask call <name> --args '<json>'` runs one command and writes its envelope
//!   (`t3dd.result.v1`) on standard output, the events of the call as lines on standard
//!   error; with `--result-text <field>`, it writes the text of that field of the result
//!   instead of the envelope, for a script that passes it on to another command; with
//!   `--dry-run`, it answers as a dry run in a host does: the plan, nothing done;
//! - `cargo xtask help` writes the commands and how to call them.
//!
//! The tool is a provider of commands outside any host: the tool `t3dd` federates it, and runs
//! its commands as child processes. Its exit status is the one of the terminal (§3.12.1): 0
//! done or unchanged, 1 failed, 2 not understood (an unknown command, arguments refused), 3
//! refused (the reason in `details.reason` of the error).
//!
//! Every command runs in the call, on the thread of the process: a command of the tool never
//! waits for a boundary. A `persist` command always runs as a job of the registry
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.4.1); the tool has no scheduler, so the job comes back to the
//! call that started it, which runs it to its end before it answers.

mod bare_graph;
mod bench;
mod build_settings;
pub(crate) mod build_time;
mod changed_crates;
pub(crate) mod check;
mod conformity;
mod crate_graph;
mod events;
mod features;
#[cfg(test)]
mod flattened_tests;
mod hardcoded;
mod math;
mod notification_bundle;
mod settings;
mod settings_coverage;
mod shipped_build;
mod skeleton;
mod test_shaders;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::env;
use std::io::Write;
use std::ops::Deref;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};

use serde_json::Value;
use t3dd_base::{BuiltDetail, HostKind, HostProfile, MessageTemplate, SessionSeed};
use t3dd_command::grammar::{
    ARG_OPTION, ARGS_OPTION, CALL_ENTRY, CATALOG_ENTRY, DRY_RUN_OPTION, TOOL_ALIAS,
};
use t3dd_command::persist::{PendingNames, StorageLock};
use t3dd_command::{
    AuthorKind, BackgroundRunner, CallOrigin, CallRequest, CallSource, CallTicket, Capabilities,
    CommandError, CommandSet, CommandSettingsValues, Envelope, Grants, HostFacts, InvocationId,
    JobPoll, JobTask, NativeFiles, RegistrationError, Registry, RegistryBuilder, ShippedOutput,
    SpawnRefused, Status, StorageBackend, StorageError, StorageOp, StoragePath, StorageResult,
    StorageRoot, StorageStart, StorageTicket, StorageWake, codes,
};

use crate::error::{Answer, Error};
use crate::process::{RepositoryRoot, Surroundings};
use crate::words::action;
use t3dd_base::exit_status;

/// The entry point that writes the help.
pub const HELP_ENTRY: &str = "help";

/// The option of `call` that writes the text of a field of the result instead of the
/// envelope.
pub const RESULT_TEXT_OPTION: &str = "--result-text";

/// The options that ask for the help, in the place of an entry point.
const HELP_OPTIONS: &[&str] = &["--help", "-h"];

/// The sets of commands of the tool, each the list of one module of this folder.
pub static SETS: &[&CommandSet] = &[
    &bare_graph::commands::SET,
    &bench::commands::SET,
    &build_settings::commands::SET,
    &build_time::commands::SET,
    &changed_crates::commands::SET,
    &check::commands::SET,
    &conformity::commands::SET,
    &crate_graph::commands::SET,
    &features::commands::SET,
    &hardcoded::commands::SET,
    &math::commands::SET,
    &notification_bundle::commands::SET,
    &settings::commands::SET,
    &settings_coverage::commands::SET,
    &shipped_build::commands::SET,
    &skeleton::commands::SET,
    &test_shaders::commands::SET,
    &events::topics::SET,
];

/// Fixed (structure): the seed of the identities a command creates: the tool creates none.
const SESSION_SEED: u64 = 0;

/// Fixed (structure): the steps per second of a track: the tool has no frame and no track, and
/// the registry asks for a rate only to advise a delay when a queue of a track is full, which
/// the tool has not.
const STEPS_PER_SECOND: u32 = 1;

/// Fixed (structure): the fingerprint of the project a checkpoint belongs to: the tool writes
/// no checkpoint (its jobs end in the call, and its storage has no root of checkpoints), so it
/// resumes none.
const PROJECT_FINGERPRINT: u64 = 0;

/// Fixed (structure): the reserve of the kept copies of the tooling, under the folder of data of
/// the person: apart from the reserve of the engine, whose settings `persist.*` the tool does not
/// declare (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `044-reglages-de-l-outillage-liste-lecture-et-ecriture.md`, points 5 and 10).
const TOOLING_RESERVE: &str =
    t3dd_base::joined_text!(t3dd_user_folders::ENGINE_USER_FOLDER, "/tooling-backup");

/// Fixed (structure): the memory allowed to the process, from which the registry bounds its
/// history of undo: the tool keeps no document, hence no history; the registry takes its lower
/// bound.
const MEMORY_ALLOWED_BYTES: u64 = 0;

/// Fixed (structure): the number of the one source of calls of the process.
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

thread_local! {
    /// The surroundings the tool that runs a call on this thread gives it ([`Tool::seated`]).
    static SURROUNDINGS: std::cell::RefCell<Option<Surroundings>> =
        const { std::cell::RefCell::new(None) };
}

/// The surroundings of the call that runs on this thread: those its tool gives, or those of the
/// process when no tool gives any.
pub fn surroundings() -> Surroundings {
    SURROUNDINGS
        .with(|seated| seated.borrow().clone())
        .unwrap_or_else(Surroundings::of_the_process)
}

/// Gives back, when it is dropped, the surroundings a call found on its thread: those a call
/// before it gave, even when the call panics.
struct Unseat(Option<Surroundings>);

impl Drop for Unseat {
    fn drop(&mut self) {
        let before = self.0.take();
        SURROUNDINGS.with(|seated| seated.replace(before));
    }
}

/// The native storage of the engine for the tool, its roots made at the first operation of a
/// command: the repository (the root `project`) is read then, never by a start that runs no
/// command of the repository (the catalogue, the help); the reserve of the tooling is the root
/// `backup`. A root the surroundings do not give refuses its paths.
struct ToolFiles {
    /// The root of the repository, read at the first operation.
    repository: RepositoryRoot,
    /// The reserve of the tooling, under the folder of data.
    reserve: Option<PathBuf>,
    /// The storage with its roots, made at the first operation.
    native: OnceLock<NativeFiles>,
    /// The storage without a root: what answers the registry when it looks at the root of the
    /// checkpoints (at its freeze, their lock and those left), which the tool never keeps.
    unplaced: NativeFiles,
}

impl ToolFiles {
    /// The storage with its roots, made once: a root of the repository that cannot be read is
    /// none, its paths refused; the commands say why before they reach the storage.
    fn native(&self) -> &NativeFiles {
        self.native.get_or_init(|| {
            let roots = self
                .repository
                .read()
                .ok()
                .flatten()
                .map(|repository| (StorageRoot::Project, repository))
                .into_iter()
                .chain(
                    self.reserve
                        .clone()
                        .map(|reserve| (StorageRoot::Backup, reserve)),
                )
                .collect();
            NativeFiles::new(roots)
        })
    }

    /// The storage that answers for `root`: the one without a root for the checkpoints, which
    /// the tool never keeps (the repository is not read for them); the one with its roots else.
    fn files_of(&self, root: StorageRoot) -> &NativeFiles {
        if root == StorageRoot::Checkpoint {
            &self.unplaced
        } else {
            self.native()
        }
    }
}

/// The root `op` works in: that of its path, of the first of its two paths, or the one it names.
fn root_of(op: &StorageOp<'_>) -> StorageRoot {
    match op {
        StorageOp::Read(path)
        | StorageOp::Exists(path)
        | StorageOp::Remove(path)
        | StorageOp::Facts(path)
        | StorageOp::List(path)
        | StorageOp::ListFolders(path)
        | StorageOp::RemoveFolder(path)
        | StorageOp::SyncFolder(path)
        | StorageOp::ReadAtMost { path, .. }
        | StorageOp::Write { path, .. }
        | StorageOp::Rename { from: path, .. }
        | StorageOp::LinkOrCopy { from: path, .. }
        | StorageOp::SameFile { one: path, .. } => path.root,
        StorageOp::RootExists(root) => *root,
    }
}

impl StorageBackend for ToolFiles {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        self.files_of(root_of(&op)).begin(op, wake)
    }

    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.native.get().and_then(|native| native.take(ticket))
    }

    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        if let Some(native) = self.native.get() {
            native.woken(out);
        }
    }

    fn answers_at_once(&self) -> bool {
        // The same kind of storage, with or without its roots.
        self.unplaced.answers_at_once()
    }

    fn holds_root(&self, root: StorageRoot) -> bool {
        self.files_of(root).holds_root(root)
    }

    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.files_of(path.root).try_lock(path)
    }

    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        self.files_of(path.root).write_locked(path, bytes, sync)
    }

    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        self.files_of(path.root).create_locked(path, attempts)
    }

    fn pending_names(&self) -> Option<&PendingNames> {
        self.native().pending_names()
    }

    fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
        self.files_of(path.root).link_out_of_project(path)
    }
}

/// The registry of the tool.
pub struct Tool {
    /// The registry: the commands of [`SETS`].
    pub registry: Registry,
    /// The jobs the registry started, which the call runs.
    jobs: Receiver<JobTask>,
    /// What its commands read of the machine: the process's, unless a test replaces them.
    pub surroundings: Surroundings,
}

impl Tool {
    /// The registry of the tool, on the surroundings of the process.
    pub fn new() -> Result<Self, RegistrationError> {
        Self::with_surroundings(Surroundings::of_the_process())
    }

    /// The registry of the tool on `surroundings`: those of the process, or those a test gives.
    /// Its storage is the native one of the engine, with two roots: `project`, the repository,
    /// and `backup`, the reserve of the tooling under the folder of data; a root the
    /// surroundings do not give refuses its paths. Of the settings `persist.*`, the tool poses
    /// the folder of its reserve and keeps the defaults of the engine for the others; it writes
    /// no checkpoint (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `044-reglages-de-l-outillage-liste-lecture-et-ecriture.md`, points 5 and 10).
    pub fn with_surroundings(surroundings: Surroundings) -> Result<Self, RegistrationError> {
        let reserve = surroundings
            .data_folder
            .as_ref()
            .map(|folder| folder.join(TOOLING_RESERVE));
        let mut settings = CommandSettingsValues::with_rules(None, MEMORY_ALLOWED_BYTES);
        settings.persist_backup_dir.clone_from(&reserve);
        let files = ToolFiles {
            repository: surroundings.repository.clone(),
            reserve,
            native: OnceLock::new(),
            unplaced: NativeFiles::new(Vec::new()),
        };
        let mut builder = RegistryBuilder::new(&[], &settings, HOST);
        for set in SETS {
            builder.add_set(set)?;
        }
        builder.with_storage(Box::new(files));
        let registry = builder.freeze()?;
        let (sender, jobs) = mpsc::channel();
        // A registry just frozen has no runner yet: this one is always installed.
        registry.set_runner(Box::new(CallRunner(sender)));
        Ok(Self {
            registry,
            jobs,
            surroundings,
        })
    }

    /// Runs `run` with the surroundings of this tool given to the calls it makes on this thread,
    /// a call and its dry run alike; those given before come back after.
    pub fn seated<T>(&self, run: impl FnOnce() -> T) -> T {
        let _unseat =
            Unseat(SURROUNDINGS.with(|seated| seated.replace(Some(self.surroundings.clone()))));
        run()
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

    /// Runs the command `name` with the arguments `args`, as JSON, or its dry run when
    /// `dry_run` is set (the plan, as a host answers it): its envelope, once the command ended,
    /// its events rendered on `events` as they come; `events` is given back. A call the
    /// registry would answer later is a defect of the tool, said as such.
    pub fn call(
        &self,
        name: &str,
        args: &str,
        dry_run: bool,
        events: Box<dyn Write>,
    ) -> (Result<Box<Envelope>, String>, Box<dyn Write>) {
        let mut source = call_source();
        let following = events::follow(&self.registry, source.id(), events);
        let request = CallRequest::json(name, args);
        let request = if dry_run { request.dry_run() } else { request };
        let answer = answered(dry_run, || {
            self.seated(|| {
                match self.registry.call(&mut source, request) {
                    CallTicket::Ready(envelope) if envelope.status != Status::Pending => {
                        Some(envelope)
                    }
                    // A `persist` command: its job runs here, to its end.
                    CallTicket::Ready(envelope) if envelope.job.is_some() => {
                        self.run_jobs(&envelope)
                    }
                    // No command of the tool waits for a boundary.
                    _ => None,
                }
            })
        });
        let events = match following {
            Ok(()) => events::stop(&self.registry),
            Err(unfollowed) => unfollowed,
        };
        (
            answer.ok_or_else(|| format!("{name} did not end in the call: a defect of the tool")),
            events,
        )
    }
}

/// What `call` answers; when it panics, a defect of the tool, the envelope of a failure all the
/// same, `command.internal` with the text of the panic: a client reads an envelope for every
/// call. The process ends after the call it was started for, so nothing uses again what the
/// panic left half done.
fn answered(dry_run: bool, call: impl FnOnce() -> Option<Box<Envelope>>) -> Option<Box<Envelope>> {
    panic::catch_unwind(AssertUnwindSafe(call)).unwrap_or_else(|payload| {
        let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
        envelope.error = Some(built(
            codes::INTERNAL,
            format!(
                "the command stopped on a defect of the tool: {}",
                t3dd_base::panic_text(payload.as_ref())
            ),
        ));
        envelope.dry_run = dry_run;
        Some(Box::new(envelope))
    })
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

/// The exit status of an envelope (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md §3.12.1). A call of the tool runs to
/// its end before it answers: an answer still pending is a failure here, where the terminal reads
/// it as a job accepted.
pub fn envelope_status(envelope: &Envelope) -> u8 {
    match envelope.status {
        Status::Done | Status::Unchanged => exit_status::DONE,
        Status::Pending => exit_status::FAILED,
        Status::Failed => envelope.error_code().map_or(exit_status::FAILED, |code| {
            codes::failure_exit_status(code.as_str())
        }),
    }
}

/// The template of the errors whose text the tool builds.
pub static BUILT: MessageTemplate = MessageTemplate::checked("{what}", &["what"], None, None);

/// The template of a refusal: its reason in the details.
static REFUSED: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("what refuses is said in the message; the reason names it"),
    None,
);

/// The name of the detail that carries the reason of a refusal.
const REASON_DETAIL: &str = "reason";

/// A refusal of `code` whose text the tool built, `reason` in the details.
pub fn refusal(code: t3dd_base::ErrorCode, what: String, reason: &str) -> CommandError {
    CommandError::built(
        code,
        &REFUSED,
        what,
        vec![(REASON_DETAIL, BuiltDetail::Text(reason.to_owned()))],
    )
}

/// An error of `code` whose text the tool built.
fn built(code: t3dd_base::ErrorCode, text: String) -> CommandError {
    CommandError::built(code, &BUILT, text, Vec::new())
}

/// The error a command answers for an error of the tool, `failed` its code when the tool ran
/// and failed (a code of the domain `dev`).
pub fn command_error(error: &Error, failed: t3dd_base::ErrorCode) -> CommandError {
    match error.answer() {
        Answer::Invalid => built(codes::INVALID_ARGUMENTS, error.to_string()),
        Answer::Refused { reason } => refusal(codes::UNAVAILABLE, error.to_string(), reason),
        Answer::Failed => built(failed, error.to_string()),
    }
}

/// The directory the tool was started from, where a command looks for the workspace. What fails
/// here comes before the work of the command: it answers `internal`, never the code that says
/// its work failed.
fn start_directory() -> Result<PathBuf, CommandError> {
    env::current_dir()
        .map_err(Error::io(action::READ, "the current directory"))
        .map_err(|error| command_error(&error, codes::INTERNAL))
}

/// The root of the repository that holds `start`; `internal` when there is none, as for
/// [`start_directory`].
fn repository_root(start: &Path) -> Result<PathBuf, CommandError> {
    crate::process::repository_root(start).map_err(|error| command_error(&error, codes::INTERNAL))
}

/// The root of the repository that holds the directory the tool was started from.
fn start_root() -> Result<PathBuf, CommandError> {
    repository_root(&start_directory()?)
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
        /// Its arguments.
        args: CallArguments,
        /// The field of the result written instead of the envelope.
        result_text: Option<String>,
        /// Whether the call is a dry run: the plan, nothing done.
        dry_run: bool,
    },
}

/// The arguments of a call, as the command line gives them.
#[derive(Debug, PartialEq, Eq)]
enum CallArguments {
    /// One JSON object (`--args`); empty when none is given.
    Json(String),
    /// Values, each with the name of its argument (`--arg <name> <value>`, repeated for a
    /// list): the tool forms the JSON from the schema of the arguments, for a script that
    /// passes values and never writes JSON.
    Values(Vec<(String, String)>),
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
            let mut values = Vec::new();
            let mut result_text = None;
            let mut dry_run = false;
            let mut words = rest.iter();
            while let Some(word) = words.next() {
                let slot = match word.as_str() {
                    ARGS_OPTION => &mut args,
                    RESULT_TEXT_OPTION => &mut result_text,
                    DRY_RUN_OPTION => {
                        if dry_run {
                            return Err(format!("`{DRY_RUN_OPTION}` is given twice"));
                        }
                        dry_run = true;
                        continue;
                    }
                    ARG_OPTION => {
                        let (Some(argument), Some(value)) = (words.next(), words.next()) else {
                            return Err(format!("`{ARG_OPTION}` needs a name and a value"));
                        };
                        values.push((argument.clone(), value.clone()));
                        continue;
                    }
                    other => {
                        return Err(format!(
                            "`{other}` is not an option of `{CALL_ENTRY}`: it takes \
                             {ARGS_OPTION} '<json>' or {ARG_OPTION} <name> <value>, and \
                             {DRY_RUN_OPTION} or {RESULT_TEXT_OPTION} <field>. {}",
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
            let args = match (args, values.is_empty()) {
                (Some(_), false) => {
                    return Err(format!(
                        "`{ARGS_OPTION}` and `{ARG_OPTION}` give the arguments two ways: choose \
                         one"
                    ));
                }
                (Some(json), true) => CallArguments::Json(json),
                (None, true) => CallArguments::Json(String::new()),
                (None, false) => CallArguments::Values(values),
            };
            // A dry run answers a plan, never the result of the command: no field to write.
            if dry_run && result_text.is_some() {
                return Err(format!(
                    "`{DRY_RUN_OPTION}` and `{RESULT_TEXT_OPTION}` cannot go together: a dry run \
                     answers a plan, not the result of the command"
                ));
            }
            Ok(Entry::Call {
                name: name.clone(),
                args,
                result_text,
                dry_run,
            })
        }
        [first, ..] => Err(format!(
            "`{first}` is not understood: the entry points are {CATALOG_ENTRY}, \
             {CALL_ENTRY} <name> and {HELP_ENTRY}. {}",
            see_help()
        )),
    }
}

/// Fixed (structure): the bytes of the longest answer written on one line. `gh run view --log` reads
/// a log of GitHub by lines of 64 KiB at most: past a longer one, it drops the rest of the step without
/// a word, and a check that went on looked as if it never ended (request 146).
const LONGEST_LINE: usize = 32 * 1024;

/// The JSON text `answer`, on one line as it is, or indented over several when it is too long for the
/// logs of GitHub ([`LONGEST_LINE`]).
fn in_short_lines(answer: String) -> String {
    if answer.len() <= LONGEST_LINE {
        return answer;
    }
    match serde_json::from_str(&answer) {
        Ok(value) => crate::document::pretty(&value).trim_end().to_owned(),
        Err(_) => answer,
    }
}

/// Says on `errors` that the call does not end well, `error: <message>`: the one form of every
/// such line. Nothing more can be done if the error stream itself is closed.
pub(crate) fn say_error(errors: &mut dyn Write, message: impl std::fmt::Display) {
    let _written = writeln!(errors, "error: {message}").is_ok();
}

/// Runs the process with `arguments`, its name left out: what it writes goes to `out` and
/// `errors`, the events of a call among it; gives its exit status. A command that does not
/// end well says so on `errors` too, `error: <message>`, wherever its envelope goes.
pub fn run(arguments: &[String], out: &mut dyn Write, mut errors: Box<dyn Write>) -> u8 {
    let entry = match entry(arguments) {
        Ok(entry) => entry,
        Err(message) => {
            say_error(&mut *errors, message);
            return exit_status::USAGE;
        }
    };
    let tool = match Tool::new() {
        Ok(tool) => tool,
        Err(error) => {
            say_error(
                &mut *errors,
                format_args!("the commands of the tool: {error}"),
            );
            return exit_status::FAILED;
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
            dry_run,
        } => {
            // A field the result cannot hold is refused before the command runs: a misspelt
            // field never runs a command for nothing.
            // The description of the command, read once, when its schemas are needed.
            let described = (result_text.is_some() || matches!(args, CallArguments::Values(_)))
                .then(|| described_command(&tool.registry, &name))
                .flatten();
            if let Some(field) = &result_text
                && !holds_text_field(described.as_ref(), field)
            {
                say_error(
                    &mut *errors,
                    format_args!("the result of {name} has no text field `{field}`"),
                );
                return exit_status::USAGE;
            }
            let args = match args {
                CallArguments::Json(json) => json,
                CallArguments::Values(values) => {
                    match json_of_values(described.as_ref(), &values) {
                        Ok(json) => json,
                        Err(message) => {
                            say_error(&mut *errors, message);
                            return exit_status::USAGE;
                        }
                    }
                }
            };
            let (answer, events) = tool.call(&name, &args, dry_run, errors);
            errors = events;
            let envelope = match answer {
                Ok(envelope) => envelope,
                Err(message) => {
                    say_error(&mut *errors, message);
                    return exit_status::FAILED;
                }
            };
            let status = envelope_status(&envelope);
            // The error and the field are read in the envelope held here: never a text written
            // then read again, nothing built for them.
            if status != exit_status::DONE {
                let message = envelope.error_text();
                let message = message
                    .as_deref()
                    .unwrap_or("it did not end well; its envelope says how");
                say_error(&mut *errors, format_args!("{name}: {message}"));
            }
            match result_text {
                // The text alone, for a script that passes it on.
                Some(field) if status == exit_status::DONE => match envelope.result_text(&field) {
                    Some(text) => writeln!(out, "{text}").map(|()| status),
                    None => {
                        say_error(
                            &mut *errors,
                            format_args!("the result of {name} has no text in `{field}`"),
                        );
                        Ok(exit_status::FAILED)
                    }
                },
                // The script reads text, never an envelope: a failed one goes where a person
                // reads it.
                Some(_) => writeln!(
                    errors,
                    "{}",
                    in_short_lines(envelope.to_json(&tool.registry))
                )
                .map(|()| status),
                None => writeln!(out, "{}", in_short_lines(envelope.to_json(&tool.registry)))
                    .map(|()| status),
            }
        }
    };
    written.unwrap_or_else(|error| {
        say_error(
            &mut *errors,
            format_args!("cannot write the answer: {error}"),
        );
        exit_status::FAILED
    })
}

/// Whether the result of a command declares a text field `field`, optional or not, as its
/// description in the catalogue (`described`, [`described_command`]) says: a field of the kind
/// text, the one [`Envelope::result_text`] reads (a name or an identifier written as a string
/// is not one). A command the registry does not know (`None`) is left to the call, which
/// answers it.
fn holds_text_field(described: Option<&Value>, field: &str) -> bool {
    let Some(described) = described else {
        return true;
    };
    let schema = value_schema(&described["result_schema"]["properties"][field]);
    schema[t3dd_command::VALUE_KIND_MARK].as_str() == Some(t3dd_reflect::ValueKind::Text.label())
}

/// The description of the command `name` in the catalogue, read as JSON; `None` when the
/// registry does not know it (the call answers that). A description that does not read holds
/// no schema: no field, no argument typed.
fn described_command(registry: &Registry, name: &str) -> Option<Value> {
    registry
        .describe(name)
        .ok()
        .map(|described| read_description(described).unwrap_or(Value::Null))
}

/// A description of the catalogue, its bytes read as JSON: whether the registry lends the
/// bytes or a view that holds them, the same line reads them.
fn read_description(described: impl Deref<Target = [u8]>) -> serde_json::Result<Value> {
    serde_json::from_slice(&described)
}

/// The arguments of a command formed as JSON from `values`, each value read as the schema of
/// its argument in its description (`described`, [`described_command`]) says: a whole number,
/// a flag (`true` or `false`), a text, or, for a list, one item per value given, in their
/// order. A command the registry does not know, or an argument it does not take, is left to the
/// gate, which refuses it.
fn json_of_values(
    described: Option<&Value>,
    values: &[(String, String)],
) -> Result<String, String> {
    let properties = described.map_or(
        &Value::Null,
        |described| &described["input_schema"]["properties"],
    );
    let mut object = serde_json::Map::new();
    for (argument, text) in values {
        let schema = value_schema(&properties[argument.as_str()]);
        if schema["type"].as_str() == Some(LIST_TYPE) {
            let item = value_of(value_schema(&schema["items"]), argument, text)?;
            // An argument has one schema: its key only ever holds the list made here.
            if let Value::Array(items) = object
                .entry(argument.clone())
                .or_insert_with(|| Value::Array(Vec::new()))
            {
                items.push(item);
            }
        } else if object
            .insert(argument.clone(), value_of(schema, argument, text)?)
            .is_some()
        {
            return Err(format!("`{argument}` is given twice"));
        }
    }
    Ok(Value::Object(object).to_string())
}

/// The schema of a value, the absent case of an optional one left aside.
fn value_schema(schema: &Value) -> &Value {
    schema["anyOf"]
        .as_array()
        .and_then(|cases| {
            cases
                .iter()
                .find(|case| case["type"].as_str() != Some(NULL_TYPE))
        })
        .unwrap_or(schema)
}

/// The value `text` of `argument`, as `schema` types it; a text when it types none.
fn value_of(schema: &Value, argument: &str, text: &str) -> Result<Value, String> {
    let not = |kind: &str| format!("`{argument}` takes {kind}: `{text}` is not one");
    match schema["type"].as_str() {
        Some(INTEGER_TYPE) => text
            .parse::<i64>()
            .map(Value::from)
            .map_err(|_| not("a whole number")),
        Some(BOOLEAN_TYPE) => text
            .parse::<bool>()
            .map(Value::Bool)
            .map_err(|_| not("`true` or `false`")),
        _ => Ok(Value::from(text)),
    }
}

/// The type of a list in the schemas of the catalogue.
const LIST_TYPE: &str = "array";

/// The type of a whole number in the schemas of the catalogue.
const INTEGER_TYPE: &str = "integer";

/// The type of a flag in the schemas of the catalogue.
const BOOLEAN_TYPE: &str = "boolean";

/// The type of the absent case of an optional value in the schemas of the catalogue.
const NULL_TYPE: &str = "null";

/// The help: the entry points, the commands with their class and summary, the statuses.
fn help(registry: &Registry) -> String {
    let mut text = format!(
        "Workspace tooling: the commands of the domain `dev`. Every command runs without\n\
         interaction.\n\
         \n\
         Usage:\n\
         \x20 cargo {TOOL_ALIAS} {CATALOG_ENTRY}\n\
         \x20     the catalogue of the commands (t3dd.catalog.v1), their arguments and results\n\
         \x20 cargo {TOOL_ALIAS} {CALL_ENTRY} <name> [{ARGS_OPTION} '<json>' | {ARG_OPTION} <argument> <value>...] [{DRY_RUN_OPTION}] [{RESULT_TEXT_OPTION} <field>]\n\
         \x20     runs a command: its envelope (t3dd.result.v1) on standard output, its events\n\
         \x20     as lines on standard error; its arguments as one JSON object, or value by value\n\
         \x20     ({ARG_OPTION} repeated for each item of a list), formed by the tool; with\n\
         \x20     {DRY_RUN_OPTION}, what the call would do, its plan, nothing done (the class of\n\
         \x20     each command in the catalogue says which have one); with {RESULT_TEXT_OPTION},\n\
         \x20     the text of one field of its result instead of the envelope (not with {DRY_RUN_OPTION})\n\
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
         Exit status: {} done or unchanged, {} failed, {} not understood (an \
         unknown command,\n\
         arguments refused), {} refused (the reason in `details.reason` of the error).\n",
        exit_status::DONE,
        exit_status::FAILED,
        exit_status::USAGE,
        exit_status::REFUSED,
    ));
    text
}
