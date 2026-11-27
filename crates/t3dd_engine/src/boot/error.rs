//! Why a host does not start (docs/design/core.md amendment 25 point 2): each refusal has its
//! code of the domain `engine`, a message that says what is wrong and a hint that says what to
//! do. The program writes it on its standard error and ends with a failure: nothing is served.

use std::fmt::Write as _;

pub use t3dd_base::EngineError;
use t3dd_base::{ErrorMessage, MessageTemplate, error_code};
use t3dd_settings::SettingsError;

error_code!(
    /// An argument of the launch the facade does not read, or reads wrong.
    pub ARGUMENT_INVALID = "engine.argument_invalid"
);
error_code!(
    /// A key of settings declared by two sets.
    pub KEY_DECLARED_TWICE = "engine.key_declared_twice"
);
error_code!(
    /// A set of settings the registry refuses.
    pub DECLARATION_REFUSED = "engine.declaration_refused"
);
error_code!(
    /// The folder of the project cannot be read.
    pub PROJECT_UNREADABLE = "engine.project_unreadable"
);
error_code!(
    /// A file of settings refused at the start.
    pub FILE_REFUSED = "engine.file_refused"
);
error_code!(
    /// A fact of the machine given wrong.
    pub FACT_INVALID = "engine.fact_invalid"
);
error_code!(
    /// The registry of settings or of commands does not freeze.
    pub FREEZE_REFUSED = "engine.freeze_refused"
);
error_code!(
    /// The machine gives the process less memory than the lowest budget.
    pub MEMORY_TOO_SMALL = "engine.memory_too_small"
);
error_code!(
    /// The scheduler does not start.
    pub SCHEDULER_REFUSED = "engine.scheduler_refused"
);
error_code!(
    /// A combination of settings of two sets refused at the start.
    pub COMBINATION_REFUSED = "engine.combination_refused"
);

/// The codes the start of a host may answer, for the list of the errors of the engine.
pub const START_CODES: &[&t3dd_base::ErrorCode] = &[
    &ARGUMENT_INVALID,
    &KEY_DECLARED_TWICE,
    &DECLARATION_REFUSED,
    &PROJECT_UNREADABLE,
    &FILE_REFUSED,
    &FACT_INVALID,
    &FREEZE_REFUSED,
    &MEMORY_TOO_SMALL,
    &SCHEDULER_REFUSED,
    &COMBINATION_REFUSED,
];

/// The template of a refusal of the start: its text is made, its hint says what to do.
macro_rules! refusal {
    ($name:ident, $hint:literal) => {
        static $name: MessageTemplate =
            MessageTemplate::checked("{what}", &["what"], Some($hint), None);
    };
}

refusal!(
    ARGUMENT,
    "the host takes these arguments only: --project <folder>, --set <name>=<value>, --settings-file <path>, --fact <name>=<value>, --grant <scopes>"
);
refusal!(
    TWICE,
    "two crates declare the same setting: rename one of them"
);
refusal!(
    DECLARATION,
    "the declaration breaks a rule of the registry: correct it"
);
refusal!(PROJECT, "give a folder that exists with --project <folder>");
refusal!(
    FILE,
    "correct the file at the place said, or set setting.strict_files to false"
);
refusal!(FACT, "write a fact `name=value`, as `--fact` takes it");
refusal!(FREEZE, "correct the setting or the declaration named");
refusal!(
    MEMORY,
    "give the process more memory, or set the fact memory.allowed_bytes on a machine that has it"
);
refusal!(SCHEDULER, "correct the setting of the scheduler named");
refusal!(COMBINATION, "raise the first setting, or lower the second");

/// An error of the start, of `code`, its text made now.
fn refused(
    code: t3dd_base::ErrorCode,
    template: &'static MessageTemplate,
    text: String,
) -> EngineError {
    EngineError::new(code, ErrorMessage::built(template, text, Vec::new()))
}

/// An argument refused.
pub fn argument(text: String) -> EngineError {
    refused(ARGUMENT_INVALID, &ARGUMENT, text)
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

/// The folder of the project unreadable.
pub fn project(path: &str, why: &std::io::Error) -> EngineError {
    refused(
        PROJECT_UNREADABLE,
        &PROJECT,
        format!("the folder of the project `{path}` cannot be read: {why}"),
    )
}

/// A file of settings refused.
pub fn file(path: &str, why: &str) -> EngineError {
    refused(FILE_REFUSED, &FILE, format!("{path}: {why}"))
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

/// The memory the process may use under the lowest budget.
pub fn memory_too_small(allowed: u64, lowest: u64) -> EngineError {
    refused(
        MEMORY_TOO_SMALL,
        &MEMORY,
        format!(
            "the fact memory.allowed_bytes is {allowed} bytes, under the lowest bound of memory.budget_bytes, {lowest} bytes"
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

/// Two settings of two sets that do not hold together.
pub fn combination(first: &str, second: &str, why: &str) -> EngineError {
    refused(
        COMBINATION_REFUSED,
        &COMBINATION,
        format!("`{first}` and `{second}` do not hold together: {why}"),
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
