//! Why a host does not start: each refusal has its code of the domain `engine`, a message that says
//! what is wrong and a hint that says what to do. The program writes it on its standard error and
//! ends with a failure: nothing is served. One code of the list is a warning, not a refusal:
//! `engine.hash_seed_late`, said in the journal and the start goes on.

use std::fmt::Write as _;

pub use t3dd_base::EngineError;
use t3dd_base::{BuiltDetail, MessageTemplate, error_codes};
use t3dd_journal::JournalError;
use t3dd_settings::SettingsError;
use t3dd_settings::commands::FileSettings;
use t3dd_settings::fact_names;

use crate::settings::memory::MemorySettings;

error_codes! {
    /// An argument of the launch the facade does not read, or reads wrong.
    pub ARGUMENT_INVALID = "engine.argument_invalid";
    /// A key of settings declared by two sets.
    pub KEY_DECLARED_TWICE = "engine.key_declared_twice";
    /// A set of settings the registry refuses.
    pub DECLARATION_REFUSED = "engine.declaration_refused";
    /// The folder of the project cannot be read.
    pub PROJECT_UNREADABLE = "engine.project_unreadable";
    /// A file of settings refused at the start.
    pub FILE_REFUSED = "engine.file_refused";
    /// A fact of the machine given wrong.
    pub FACT_INVALID = "engine.fact_invalid";
    /// The registry of settings or of commands does not freeze.
    pub FREEZE_REFUSED = "engine.freeze_refused";
    /// A part of the host refuses to start once the registries froze: the main track, the
    /// watcher of the pressure, the global commands.
    pub PART_REFUSED = "engine.part_refused";
    /// The machine gives the process less memory than the lowest budget.
    pub MEMORY_TOO_SMALL = "engine.memory_too_small";
    /// The scheduler does not start.
    pub SCHEDULER_REFUSED = "engine.scheduler_refused";
    /// Another host runs in the process: one at a time. Nothing of the process was touched.
    pub HOST_ALREADY_RUNNING = "engine.host_already_running";
    /// A warning, not a refusal: seeded tables were made before the start put the seed of the
    /// tables, each with a seed of its own. Said once per process, by the host that put it.
    pub HASH_SEED_LATE = "engine.hash_seed_late";
    /// The thread of the conductor, made when a loop of the system takes the main thread, ended
    /// on a panic: the loop was asked to leave, and the host stopped as the panic unwound.
    pub CONDUCTOR_PANICKED = "engine.conductor_panicked";
    /// The main track of the host is held already: by its conductor, by the facade, or by the
    /// opener given before (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68 point 11).
    pub MAIN_TRACK_HELD = "engine.main_track_held";
    /// The program holds the main track and has not opened it with its waker yet, or has closed
    /// it since (the message says which): no server starts then (amendment 68 point 6 (i)).
    pub MAIN_TRACK_NOT_OPEN = "engine.main_track_not_open";
}

/// The template of a refusal of the start: its text is made, its hint says what to do.
macro_rules! refusal {
    ($name:ident, $hint:expr) => {
        static $name: MessageTemplate =
            MessageTemplate::checked("{what}", &["what"], Some($hint), None);
    };
}

refusal!(
    ARGUMENT,
    "give the host only the arguments the refusal lists"
);
refusal!(
    TWICE,
    "two crates declare the same setting: rename one of them"
);
refusal!(
    DECLARATION,
    "the declaration breaks a rule of the registry: correct it"
);
refusal!(
    PROJECT,
    "give a folder that exists and that you may read with --project <folder>"
);
refusal!(
    FILE,
    t3dd_base::joined_text!(
        "correct the file at the place said, or set ",
        FileSettings::STRICT_FILES_NAME,
        " to false"
    )
);
refusal!(
    NEWER_FILE_STRICT,
    t3dd_base::joined_text!(
        "start the version that wrote the file, or a later one, or set ",
        FileSettings::STRICT_FILES_NAME,
        " to false: the file is sound, leave it as it is"
    )
);
refusal!(
    PROJECT_FILE,
    "correct the file at the place said, or let it be read when none is said, then open the project \
     again: nothing writes it meanwhile"
);
refusal!(
    NEWER_FILE,
    "open the project with the version of the editor that wrote the file, or a later one: the file \
     is sound, leave it as it is"
);
refusal!(FACT, "write a fact `name=value`, as `--fact` takes it");
refusal!(FREEZE, "correct the setting or the declaration named");
refusal!(PART, "correct the setting the refusal names");
refusal!(
    MEMORY,
    t3dd_base::joined_text!(
        "give the process more memory, or set the fact ",
        fact_names::MEMORY_ALLOWED_BYTES,
        " on a machine that has it"
    )
);
refusal!(SCHEDULER, "correct the setting of the scheduler named");
refusal!(
    HELD,
    "in a host with a conductor, take MainTrackHolder::Beside; without one, MainTrackHolder::Program; and take the opener once"
);
refusal!(
    NOT_OPEN,
    "open the track of the program and set its waker (ProgramTrackOpener::open) before starting a server"
);
refusal!(
    CLOSED,
    "start every server while the track of the program is open, before the program closes it"
);
refusal!(
    RUNNING,
    "stop the host that runs before starting another in the same process"
);

/// An error of the start, of `code`, its text made now.
fn refused(
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
    text: String,
) -> EngineError {
    EngineError::built(code, template, text, Vec::new())
}

/// An argument refused for `why`, the arguments the host takes, `taken`, listed.
pub fn argument(why: &str, taken: &str) -> EngineError {
    refused(
        ARGUMENT_INVALID,
        &ARGUMENT,
        format!("{why}; the host takes these arguments only: {taken}"),
    )
}

/// A key declared by two sets, both named.
pub fn key_twice(name: &str, first: &str, second: &str) -> EngineError {
    refused(
        KEY_DECLARED_TWICE,
        &TWICE,
        format!("`{name}` is declared by `{first}` and by `{second}`"),
    )
}

/// A set the registry refuses.
pub fn declaration(set: &str, refusal: &SettingsError) -> EngineError {
    refused(
        DECLARATION_REFUSED,
        &DECLARATION,
        format!("the set `{set}` is refused: {refusal}"),
    )
}

/// The keys of the set of keys `keys` refused by the declarations they are made of (two types of
/// link that give one key, a key that is no name): a declaration to correct, as a set refused.
pub fn declared_keys(keys: &str, refusal: &dyn core::fmt::Display) -> EngineError {
    refused(
        DECLARATION_REFUSED,
        &DECLARATION,
        format!("the keys `{keys}` are refused: {refusal}"),
    )
}

/// The folder of the project unreadable, for `why`: its path and why as details, as a file refused.
pub fn project(path: &str, why: &str) -> EngineError {
    EngineError::built(
        PROJECT_UNREADABLE,
        &PROJECT,
        format!("the folder of the project `{path}` cannot be read: {why}"),
        vec![
            (FILE_DETAIL, BuiltDetail::Text(path.to_owned())),
            (FAULT_DETAIL, BuiltDetail::Text(why.to_owned())),
        ],
    )
}

/// The name of the detail of a file refused: its path, `root:relative`; the whole path of a folder
/// of a project that cannot be read.
pub const FILE_DETAIL: &str = "file";
/// The name of the detail of a file refused: the line of the fault, from 1; absent for a file that
/// could not be read at all.
pub const LINE_DETAIL: &str = "line";
/// The name of the detail of a file refused: the column of the fault, beside its line.
pub const COLUMN_DETAIL: &str = "column";
/// The name of the detail of a file refused: the fault alone.
pub const FAULT_DETAIL: &str = "fault";

/// The name of the detail of a file refused that a newer engine wrote; absent for any other.
pub const NEWER_DETAIL: &str = "newer";

/// A file of settings refused by a strict start.
pub(super) fn file(refused: &super::Refused) -> EngineError {
    let template = if refused.newer {
        &NEWER_FILE_STRICT
    } else {
        &FILE
    };
    file_refused(template, refused)
}

/// A file of settings of the project refused whole, which the editor does not open without.
pub(super) fn project_file(refused: &super::Refused) -> EngineError {
    let template = if refused.newer {
        &NEWER_FILE
    } else {
        &PROJECT_FILE
    };
    file_refused(template, refused)
}

/// The file `refused`, with the hint of `template`: its path, its place and its fault as details.
fn file_refused(template: &'static MessageTemplate, refused: &super::Refused) -> EngineError {
    let mut details = vec![
        (FILE_DETAIL, BuiltDetail::Text(refused.path.clone())),
        (FAULT_DETAIL, BuiltDetail::Text(refused.fault.clone())),
    ];
    if let Some(at) = refused.at {
        details.push((LINE_DETAIL, BuiltDetail::Unsigned(at.line.into())));
        details.push((COLUMN_DETAIL, BuiltDetail::Unsigned(at.column.into())));
    }
    if refused.newer {
        details.push((NEWER_DETAIL, BuiltDetail::Bool(true)));
    }
    let text = format!("{}: {}", refused.path, refused.why);
    EngineError::built(FILE_REFUSED, template, text, details)
}

/// A fact given wrong.
pub fn fact(text: String) -> EngineError {
    refused(FACT_INVALID, &FACT, text)
}

/// A registry that does not freeze.
pub fn freeze(what: &str, why: &dyn core::fmt::Display) -> EngineError {
    refused(
        FREEZE_REFUSED,
        &FREEZE,
        format!("the registry of {what} does not freeze: {why}"),
    )
}

/// A part of the host that refuses to start, the registries frozen.
pub fn part(what: &str, why: &dyn core::fmt::Display) -> EngineError {
    refused(
        PART_REFUSED,
        &PART,
        format!("{what} of the host does not start: {why}"),
    )
}

/// The memory the process may use under the lowest budget.
pub fn memory_too_small(allowed: u64, lowest: u64) -> EngineError {
    refused(
        MEMORY_TOO_SMALL,
        &MEMORY,
        format!(
            "the fact {fact} is {allowed} bytes, under the lowest bound of {budget}, {lowest} bytes",
            fact = fact_names::MEMORY_ALLOWED_BYTES,
            budget = MemorySettings::BUDGET_BYTES_NAME,
        ),
    )
}

/// The scheduler refused.
pub fn scheduler(why: &dyn core::fmt::Display) -> EngineError {
    refused(
        SCHEDULER_REFUSED,
        &SCHEDULER,
        format!("the scheduler does not start: {why}"),
    )
}

/// Another host runs in the process: the journal refused the hold of its waker, `hold`
/// naming the host that holds it.
pub fn host_already_running(hold: &JournalError) -> EngineError {
    let text = match hold {
        JournalError::IdleWakerAlreadySet { holder } => {
            format!("a host runs already in this process ({holder}): one host runs at a time")
        }
        other => format!("the waker of the journal is not held: {other}"),
    };
    refused(HOST_ALREADY_RUNNING, &RUNNING, text)
}

/// The main track held already: by the conductor of the host, by its facade, or by the opener
/// given before.
pub fn main_track_held() -> EngineError {
    refused(
        MAIN_TRACK_HELD,
        &HELD,
        String::from(
            "the track asked for the program is held already: by the conductor of the host, by its facade, or by the opener given before",
        ),
    )
}

/// The main track held by the program, not open with its waker yet.
pub fn main_track_not_open() -> EngineError {
    refused(
        MAIN_TRACK_NOT_OPEN,
        &NOT_OPEN,
        String::from("the program holds a track and has not opened it with its waker yet"),
    )
}

/// The main track held by the program, closed since it was opened: the code of a track not open,
/// its own message and hint.
pub fn main_track_closed() -> EngineError {
    refused(
        MAIN_TRACK_NOT_OPEN,
        &CLOSED,
        String::from("the program holds a track and has closed it: no server starts now"),
    )
}

/// The text a program writes on its standard error: the code, the message, the hint.
pub fn said(error: &EngineError) -> String {
    let mut text = format!("error[{}]: ", error.code);
    // A text that cannot be written is said without its message.
    let _written = error.message.write_text(&t3dd_base::NoNames, &mut text);
    text.push_str("\nhint: ");
    let _hinted = error.message.write_hint(&t3dd_base::NoNames, &mut text);
    let _ended = writeln!(text);
    text
}
