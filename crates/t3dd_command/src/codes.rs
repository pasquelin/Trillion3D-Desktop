//! The stable codes this crate owns: the general codes of the domain `command`, and those
//! of the domains `history`, `persist`, `backup`, `play`, `script`, `job` and `gesture`
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.3, §9.1). A closed list: `ALL` holds it. A code never
//! changes meaning; a retired code is never reused. Warnings (`history.nothing_to_undo`,
//! `play.duplicate`, `persist.write_interrupted`, `history.trimmed`) are codes too, in the
//! same list.

use t3dd_base::ErrorCode;

t3dd_base::error_codes! {
    /// No module owns the domain of the name.
    pub UNKNOWN_COMMAND = "command.unknown_command";
    /// The domain belongs to a module this project does not take.
    pub MODULE_ABSENT = "command.module_absent";
    /// The module is taken but switched off.
    pub MODULE_OFF = "command.module_off";
    /// The arguments could not be read or are out of their bounds.
    pub INVALID_ARGUMENTS = "command.invalid_arguments";
    /// A dynamic condition is not met; the reason says what to do first.
    pub UNAVAILABLE = "command.unavailable";
    /// A capability of the host is missing (no window, no GPU).
    pub UNSUPPORTED_IN_MODE = "command.unsupported_in_mode";
    /// The class of effect is not granted to this session.
    pub PERMISSION_DENIED = "command.permission_denied";
    /// A person must confirm; the error carries a token of confirmation.
    pub NEEDS_CONFIRMATION = "command.needs_confirmation";
    /// A reference names nothing.
    pub NOT_FOUND = "command.not_found";
    /// A session handle is stale.
    pub STALE_REFERENCE = "command.stale_reference";
    /// An identifier asked for is already taken.
    pub ID_CONFLICT = "command.id_conflict";
    /// The state changed elsewhere (a document modified since).
    pub CONFLICT = "command.conflict";
    /// The state does not allow it (a job already finished).
    pub INVALID_STATE = "command.invalid_state";
    /// A queue or a table is full; retry after the advised delay.
    pub BUSY = "command.busy";
    /// A bounded wait ran out; the work goes on.
    pub TIMEOUT = "command.timeout";
    /// A cancellation was taken into account.
    pub CANCELLED = "command.cancelled";
    /// A size, a count or a budget is exceeded.
    pub LIMIT_EXCEEDED = "command.limit_exceeded";
    /// An error of input or output.
    pub IO_FAILED = "command.io_failed";
    /// A file of the project written or removed through a link whose target, once resolved, lies out of
    /// the folder of the project: refused before any effect, the link and its target said.
    pub LINK_OUTSIDE_PROJECT = "command.link_outside_project";
    /// A path setting is not text (UTF-8): refused when the setting is written.
    pub PATH_NOT_TEXT = "command.path_not_text";
    /// No person confirmed the call within `confirmation.ttl_ms`.
    pub CONFIRMATION_EXPIRED = "command.confirmation_expired";
    /// The call was applied, and its answer is too long, in three cases: too long to be sent,
    /// past the bound of a message of its host (`link.max_message_bytes`), where it is not
    /// written; too long to be kept under its key of request, past `command.request_keys_bytes`,
    /// where a call again by that key reads this refusal and never applies again; or, on the side
    /// of a client of the link, a message received past the bound its host announced, where the
    /// call may have been applied. Not worth retrying: its result is read again in smaller parts,
    /// under the bound the refusal says.
    pub ANSWER_TOO_LARGE = "command.answer_too_large";
    /// Warning: a resume record cannot be read; its temporaries are kept.
    pub RECORD_UNREADABLE = "persist.record_unreadable";
    /// Internal: a handler stopped on an operation of storage that answers later; its job
    /// runs it again then. Never in an envelope.
    pub STORAGE_WAITING = "command.storage_waiting";
    /// Internal: a handler reached files on a thread of a frame; the call goes on as a job.
    /// Never in an envelope.
    pub FILES_IN_JOB = "command.files_in_job";
    /// The preparation of a prepared command answered `pending` alone: a preparation answers
    /// for good (`done`, `unchanged`) or starts a job, never leaves its call without an answer.
    pub PREPARED_ANSWER_INVALID = "command.prepared_answer_invalid";
    /// Internal: a handler noted that its end is an event (`ControlCtx::end_on_event`) for a
    /// command that declares no `ending`, or where the gate does not wait for it.
    pub ENDING_UNDECLARED = "command.ending_undeclared";
    /// A command of global scope sent by a system.
    pub NOT_SENDABLE_FROM_SYSTEM = "command.not_sendable_from_system";
    /// A defect of the engine.
    pub INTERNAL = "command.internal";
    /// A command other than a game action from a remote origin.
    pub NOT_FROM_REMOTE = "command.not_from_remote";
    /// A subdomain ceded to a module, taken by another one.
    pub SUBDOMAIN_CEDED = "command.subdomain_ceded";
    /// A reserved domain taken by another module than its owner.
    pub DOMAIN_RESERVED = "command.domain_reserved";
    /// A domain already owned by another module or by the foundation.
    pub DOMAIN_TAKEN = "command.domain_taken";
    /// A reference of the interface to a command that is gone.
    pub REF_DANGLING = "command.ref_dangling";
    /// The host of a shared session refused the command of a peer.
    pub REFUSED_BY_HOST = "command.refused_by_host";
    /// A date on a time base nobody registered.
    pub NO_TIME_BASE = "command.no_time_base";
    /// A date in samples at another rate than its clock's.
    pub SAMPLE_RATE_MISMATCH = "command.sample_rate_mismatch";
    /// A time code whose given format is not its source's.
    pub TIMECODE_FORMAT_MISMATCH = "command.timecode_format_mismatch";
    /// A game action taking a path as argument, refused at registration.
    pub PATH_IN_PLAY_INPUT = "command.path_in_play_input";
    /// A name that breaks the grammar of the commands.
    pub NAME_INVALID = "command.name_invalid";
    /// A name whose verb is not in the closed list.
    pub VERB_UNKNOWN = "command.verb_unknown";
    /// The same name declared twice.
    pub NAME_DUPLICATE = "command.name_duplicate";
    /// A declaration that breaks a rule of the registry (no plan, a summary too long, an
    /// argument without a starting value).
    pub DECLARATION_INVALID = "command.declaration_invalid";
    /// A slow command at the boundary (a warning).
    pub SLOW_AT_BOUNDARY = "command.slow_at_boundary";
    /// Undoing a step that is not the last one, or by author: blocked until the reading of
    /// the patents (T-NON-55).
    pub SELECTIVE_UNDO_BLOCKED = "history.selective_undo_blocked";
    /// Reserved to the selective path, lifted in P8.
    pub STEP_CONFLICT = "history.step_conflict";
    /// Nothing to undo (the warning of an `unchanged`).
    pub NOTHING_TO_UNDO = "history.nothing_to_undo";
    /// Warning: nothing to redo; the call answers `unchanged`.
    pub NOTHING_TO_REDO = "history.nothing_to_redo";
    /// Warning: no step to set aside; the call answers `unchanged`.
    pub NOTHING_TO_CLEAR = "history.nothing_to_clear";
    /// The step does not exist any more.
    pub UNKNOWN_STEP = "history.unknown_step";
    /// Nothing kept to restore.
    pub NOTHING_TO_RESTORE = "history.nothing_to_restore";
    /// A step of tiles could not put every tile back.
    pub STEP_FAILED = "history.step_failed";
    /// The oldest steps left under the bound (a warning).
    pub TRIMMED = "history.trimmed";
    /// An interrupted write was resumed (a warning).
    pub WRITE_INTERRUPTED = "persist.write_interrupted";
    /// An interrupted write can neither complete nor roll back.
    pub WRITE_TORN = "persist.write_torn";
    /// No folder of data of the user.
    pub NO_DATA_DIR = "persist.no_data_dir";
    /// No kept copy of that number.
    pub UNKNOWN_COPY = "backup.unknown_copy";
    /// The quota of the player for this step is spent.
    pub RATE_LIMITED = "play.rate_limited";
    /// The step aimed at is further than allowed.
    pub TOO_EARLY = "play.too_early";
    /// The step aimed at is past, and `command.play.late_policy` refuses a late action.
    pub TOO_LATE = "play.too_late";
    /// The player holds as many buttons as `command.play.held_per_player` allows: a press more.
    pub TOO_MANY_HELD = "play.too_many_held";
    /// The table of dated actions is full.
    pub TOO_MANY_PENDING = "play.too_many_pending";
    /// An action already applied (the warning of an `unchanged`).
    pub DUPLICATE = "play.duplicate";
    /// The player is unknown or removed.
    pub UNKNOWN_PLAYER = "play.unknown_player";
    /// More living sources for a player than the table holds.
    pub TOO_MANY_SOURCES = "play.too_many_sources";
    /// The table of players is full.
    pub TOO_MANY_PLAYERS = "play.too_many_players";
    /// The paired queue is full: the action is applied nowhere.
    pub PAIR_QUEUE_FULL = "play.pair_queue_full";
    /// A command that is not a game action, offered to the paired queue.
    pub NOT_AN_INPUT = "play.not_an_input";
    /// A fingerprint of a script differs at its checkpoint.
    pub CHECKPOINT_MISMATCH = "script.checkpoint_mismatch";
    /// A line of a script that cannot be read.
    pub SCRIPT_LINE_INVALID = "script.line_invalid";
    /// A checkpoint of a job whose fingerprints do not match any more.
    pub CHECKPOINT_STALE = "job.checkpoint_stale";
    /// The call of a provider outside the host passed its deadline: the tree of its processes is
    /// stopped; the setting of the deadline is named (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
    pub PROVIDER_TIMED_OUT = "command.provider_timed_out";
    /// A provider outside the host gave no output that reads (its program missing or not built,
    /// an output that is no envelope nor catalogue), or a thread of its transport fell: the end of
    /// its error output, bounded, comes with it, not to trust.
    pub PROVIDER_FAILED = "command.provider_failed";
}

t3dd_base::error_codes! {
    list LINK_CODES;
    /// Fixed (format): the code of a call whose link to the host broke
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.3), written here, where the envelope of that refusal is
    /// made (outside `ALL` and `LIST`). Any host may give it, the module `link` present or not:
    /// the table of the codes of every host holds it, under the one owner `link`; the module
    /// `link` does not declare it again.
    pub LINK_INTERRUPTED = "link.interrupted";
}

/// Fixed (format): the one owner of [`LINK_CODES`] in the table of the codes of every host, the
/// module `link`, which this crate does not see: the module takes this constant as its name
/// (`t3dd_link::MODULE_NAME`), so that the name is written once.
pub const LINK_CODES_OWNER: t3dd_base::ModuleName = t3dd_base::ModuleName("link");

/// Fixed (format): the channel of the journal of the commands, which this crate and the transport
/// of a provider write and the facade lists with its owner: a channel of the journal, written
/// once here beside the other names this crate gives the hosts.
pub const CHANNEL: &str = "command";

t3dd_base::error_codes! {
    list MODULE_CODES;
    /// A module present misses what it needs to run — a fact, a device: it waits, blocked,
    /// until it can be prepared again; the error says what it misses. Written here, where the
    /// gate refuses a command of a module blocked (outside `ALL` and `LIST`); the domain
    /// `module` names it (`t3dd_module::codes::BLOCKED`).
    pub MODULE_BLOCKED = "module.blocked";
    /// A module asked on starts — it is prepared, then installed —: its state is not in the
    /// world yet. Called again once `module.started` said it, the command goes. Written here,
    /// where the gate refuses a command of a module that starts (outside `ALL` and `LIST`).
    pub MODULE_STARTING = "module.starting";
}

/// The general codes (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.3): any command may answer them, besides
/// the codes its declaration lists (`CommandDecl::errors`).
pub static GENERAL: &[&ErrorCode] = &[
    &UNKNOWN_COMMAND,
    &MODULE_ABSENT,
    &MODULE_OFF,
    &MODULE_BLOCKED,
    &MODULE_STARTING,
    &INVALID_ARGUMENTS,
    &UNAVAILABLE,
    &UNSUPPORTED_IN_MODE,
    &PERMISSION_DENIED,
    &NEEDS_CONFIRMATION,
    &NOT_FOUND,
    &STALE_REFERENCE,
    &ID_CONFLICT,
    &CONFLICT,
    &INVALID_STATE,
    &BUSY,
    &TIMEOUT,
    &CANCELLED,
    &LIMIT_EXCEEDED,
    &IO_FAILED,
    &LINK_OUTSIDE_PROJECT,
    &PROVIDER_TIMED_OUT,
    &PROVIDER_FAILED,
    &NOT_SENDABLE_FROM_SYSTEM,
    &INTERNAL,
];

/// The codes of a call refused, which end a program with the status of a refusal.
const REFUSED_CODES: &[ErrorCode] = &[
    PERMISSION_DENIED,
    NEEDS_CONFIRMATION,
    // The same call, once it waited for a person who did not come.
    CONFIRMATION_EXPIRED,
    UNAVAILABLE,
    UNSUPPORTED_IN_MODE,
    MODULE_OFF,
    MODULE_ABSENT,
];

/// The exit status (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.1) of a program that ends on a failure of
/// `code`: a command line not understood (an unknown command, arguments refused), a call refused,
/// or else a failure. The one rule of the terminal and of the tooling; the terminal adds the
/// status of the link, for its own codes.
pub fn failure_exit_status(code: &str) -> u8 {
    if code == UNKNOWN_COMMAND.as_str() || code == INVALID_ARGUMENTS.as_str() {
        t3dd_base::exit_status::USAGE
    } else if REFUSED_CODES.iter().any(|refused| refused.as_str() == code) {
        t3dd_base::exit_status::REFUSED
    } else {
        t3dd_base::exit_status::FAILED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_well_formed() {
        for (rank, code) in ALL.iter().enumerate() {
            assert!(t3dd_base::is_valid_error_code(code.as_str()));
            assert!(
                ALL[rank + 1..]
                    .iter()
                    .all(|other| other.as_str() != code.as_str()),
                "{code} twice"
            );
        }
    }
}
