//! The commands `module.*` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md` §9): the state of each module of the
//! directory, the description of a module, its history, and its switches. The board of the
//! host is published with the registry of the commands (`RegistryBuilder::publish`); the reads
//! run at once on the caller's thread, without a lock; a switch is a request deposited in the
//! queue of the host, which node S3 decides at the service point that follows: the event that
//! answers it says its end, and `module.get_switch_outcome` reads that answer again. The works
//! of the background the modules posted are listed and cancelled by `module.background.list` and
//! `module.background.cancel`.

use std::sync::Arc;

use t3dd_base::TickIndex;
use t3dd_base::{EngineError, ErrorCode, ModuleName, TrackId};
use t3dd_collections::{Ones, WORD_BITS, name_head};
use t3dd_command::{CommandError, EVENT_PAYLOAD_WORDS, InvocationId, Registry, SourceId};

use t3dd_tasks::SteppedJobState;

use crate::background::BackgroundTicket;
use crate::host::{
    ChangeCause, Direction, ModuleBoard, ModuleChange, RecordedState, SwitchDecision, SwitchFound,
    SwitchOutcome,
};
use crate::output::LeftOver;

/// The marker of each command `module.*`: its name (`NAME`) and its reference (`REF`).
pub use set::markers::*;
pub use set::{
    AccountEntry, BLOCKED, BackgroundCancelArgs, BackgroundCancelled, BackgroundCountEntry,
    BackgroundEntry, BackgroundList, BackgroundListArgs, BlockedEntry, ChangeEntry, ChangeList,
    ChangesArgs, DisableArgs, DueEntry, DueInPastEntry, HostStatus, ModuleDescription, ModuleEntry,
    ModuleList, NameArgs, OutcomeArgs, SET, START_FAILED, STARTED, STOP_CANCELLED, STOP_LEFT_OVER,
    STOPPED, SwitchOutcomeEntry, Switched, UNBLOCKED,
};

// The name of `module.list` that the crates below this one cite, held once by
// `t3dd_command::grammar::cited_below`: it is the name declared here.
t3dd_base::named_below! {
    set::ModuleListCommand::NAME => t3dd_command::grammar::cited_below::MODULE_LIST,
}

/// The board of the modules, published with the registry of the commands of a host that runs
/// modules; `command.unavailable` in a host that runs none: what the commands `module.*` and those
/// of the window of loading (`engine.loading.*`) read.
///
/// # Errors
///
/// `command.unavailable` when the host publishes no board.
pub fn board_of(registry: &Registry) -> Result<&ModuleBoard, CommandError> {
    t3dd_command::published::<Arc<ModuleBoard>>(registry)
        .map(|board| &**board)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this host runs no modules: a host without a frame loop, or a tool, has none";
                    hint = "start the engine with its frame loop to have them"),
            )
        })
}

/// The number of the command that caused a change, as the history keeps it; 0 for none.
fn invocation_of(cause: ChangeCause) -> u64 {
    match cause {
        ChangeCause::Command { invocation } => invocation,
        ChangeCause::HostStart | ChangeCause::Failure | ChangeCause::HostStop => 0,
    }
}

/// The place of a module, as the first word of an event carries it.
fn place_word(place: usize) -> u64 {
    u64::try_from(place).unwrap_or(u64::MAX)
}

/// What an event of the host says beyond its words: a change alone, or the end of the request of
/// a command, whose wait it may end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ends {
    /// A change of state, or a switch-on failed that no request answers: for no invocation.
    Nothing,
    /// The answer of the request of the invocation the event carries, from this source — its
    /// turn of replay included —, its outcome written in its place just before: emitted for that
    /// invocation, past the fence that lets a wait that counts itself meanwhile read the
    /// outcome, or be read here and get this event.
    Request(SourceId),
}

/// Emits `topic` with `given` as the first words of its payload, the others 0, for what `ends`
/// says of the request of `invocation`: a lookup of the topic, at a change of state or an
/// answer only.
fn emit_words(registry: &Registry, topic: &str, given: &[u64], (invocation, ends): (u64, Ends)) {
    if let Some(topic) = registry.topic(topic) {
        let mut words = [0; EVENT_PAYLOAD_WORDS];
        for (slot, word) in words.iter_mut().zip(given) {
            *slot = *word;
        }
        match ends {
            Ends::Nothing => {
                crate::emitter::emit_for_module(registry, topic, words);
            }
            Ends::Request(source) => {
                // The rank of the call is the low half of its number (`InvocationId::number`); 0
                // is no call — the launch —, which no wait reads.
                let called = if invocation == 0 {
                    InvocationId::NONE
                } else {
                    let seq = t3dd_base::low_half(invocation);
                    InvocationId { source, seq }
                };
                registry.emit_after_outcome(topic, TrackId::MAIN, TickIndex(0), called, words);
            }
        }
    }
}

/// Fixed (format): the bit of the fifth word of `module.started` and `module.stopped` that says
/// the state did not change — a switch undone, a switch-on that ended before the module ran —,
/// above the byte of the kind of the cause.
const UNCHANGED_BIT: u64 = 1 << u8::BITS;

/// What the event of a change says beyond the history: whether the state did not change, and
/// the head of the hash of the code of the change, 0 for none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ChangeSaid {
    pub(crate) unchanged: bool,
    pub(crate) code: u64,
}

/// Says a change of state of the module `name` at `place`: `module.started` or
/// `module.stopped`, with `invocation`, the instant, the kind of its cause with the bit
/// « unchanged », and the head of the hash of its code, 0 for none; for what `ends` says.
pub(crate) fn say_change(
    registry: &Registry,
    name: ModuleName,
    change: &ModuleChange,
    (invocation, ends): (u64, Ends),
    said: ChangeSaid,
) {
    let topic = match change.state {
        RecordedState::On => STARTED.name,
        RecordedState::Off => STOPPED.name,
    };
    let unchanged = if said.unchanged { UNCHANGED_BIT } else { 0 };
    emit_words(
        registry,
        topic,
        &[
            u64::from(change.place),
            name_head(name.0),
            invocation,
            change.at.0,
            change.cause.kind_number() | unchanged,
            said.code,
        ],
        (invocation, ends),
    );
}

/// The number of the command that caused `change`, 0 for none: the invocation its event
/// carries when no answer says it.
pub(crate) fn change_invocation(change: &ModuleChange) -> u64 {
    invocation_of(change.cause)
}

/// Says the module at `place` waits, blocked, missing the capability the head of whose name
/// is `head`: `module.blocked`.
pub(crate) fn say_blocked(registry: &Registry, place: usize, head: u64) {
    emit_words(
        registry,
        BLOCKED.name,
        &[place_word(place), head],
        (0, Ends::Nothing),
    );
}

/// Says the module at `place`, blocked, was prepared again: `module.unblocked`.
pub(crate) fn say_unblocked(registry: &Registry, place: usize) {
    emit_words(
        registry,
        UNBLOCKED.name,
        &[place_word(place)],
        (0, Ends::Nothing),
    );
}

/// Says the switch-on of the module `name` at `place`, asked by `invocation` (0 for the
/// launch), failed with the code of head `code`: `module.start_failed`, with the head of the
/// capability a blocked module misses, 0 for none; for what `ends` says.
pub(crate) fn say_start_failed(
    registry: &Registry,
    (place, name): (usize, ModuleName),
    (invocation, ends): (u64, Ends),
    (code, capability): (u64, u64),
) {
    emit_words(
        registry,
        START_FAILED.name,
        &[
            place_word(place),
            name_head(name.0),
            invocation,
            code,
            capability,
        ],
        (invocation, ends),
    );
}

/// Says the switch-off of the module `name` at `place`, asked by `invocation`, was refused or
/// undone by a switch-on before it was done, with the code of head `code`:
/// `module.stop_cancelled`, which answers the request of `invocation`.
pub(crate) fn say_stop_cancelled(
    registry: &Registry,
    (place, name): (usize, ModuleName),
    (invocation, ends): (u64, Ends),
    code: u64,
) {
    emit_words(
        registry,
        STOP_CANCELLED.name,
        &[place_word(place), name_head(name.0), invocation, code],
        (invocation, ends),
    );
}

/// The code the head of whose hash is `head`, among the codes the registry knows: those of the
/// domain `module`, then those each command declares it answers, then those each module present
/// declares on `board`, then those of the graphs and
/// of the participants of the scheduler, where a refusal of graphs most often comes from. A
/// walk of lists, at a command only; `None` for 0 or a code none of them holds.
fn code_named(board: &ModuleBoard, registry: &Registry, head: u64) -> Option<ErrorCode> {
    if head == 0 {
        return None;
    }
    let declared = registry
        .decls()
        .flat_map(|decl| decl.errors.iter().copied());
    // The codes each module present declares: a step of a module fails with one of its own.
    let of_modules = board
        .entries
        .iter()
        .flat_map(|entry| entry.declared.codes.iter().copied());
    crate::codes::ALL
        .iter()
        .copied()
        .chain(t3dd_command::codes::MODULE_CODES.codes.iter().copied())
        .chain(declared)
        .chain(of_modules)
        .chain(t3dd_tasks::graph_codes::ALL.iter().copied())
        .chain(t3dd_tasks::codes::ALL.iter().copied())
        .copied()
        .find(|code| name_head(code.as_str()) == head)
}

/// What `module.status` reads on `board`, the codes named from `registry`.
pub(crate) fn status_of(board: &ModuleBoard, registry: &Registry) -> HostStatus {
    use core::sync::atomic::Ordering::Acquire;
    let counts = &board.counts;
    let wanted = board.wanted_generation();
    let in_force = board.generation_in_force();
    let recipe = counts.recipe_generation.load(Acquire);
    let (refused, refused_head) = counts.refusal();
    let (authority_track, authority_lots) = counts.authority_carried();
    let blocked = board
        .entries
        .iter()
        .filter_map(|entry| {
            let by = entry.blocked_by()?;
            Some(BlockedEntry {
                module: entry.name.0.to_owned(),
                capability: by.capability.unwrap_or_default().to_owned(),
                capability_head: by.head,
            })
        })
        .collect();
    let dues = board
        .entries
        .iter()
        .filter_map(|entry| {
            let due = entry.due()?;
            Some(DueEntry {
                module: entry.name.0.to_owned(),
                at: due.0,
            })
        })
        .collect();
    let dues_in_past = board
        .entries
        .iter()
        .filter_map(|entry| {
            let count = entry.dues_in_past();
            (count > 0).then(|| DueInPastEntry {
                module: entry.name.0.to_owned(),
                count,
            })
        })
        .collect();
    let background = board
        .entries
        .iter()
        .filter_map(|entry| {
            let (in_flight, ended) = entry.background.get()?.counts();
            Some(BackgroundCountEntry {
                module: entry.name.0.to_owned(),
                background_in_flight: in_flight,
                background_ended: ended,
            })
        })
        .collect();
    HostStatus {
        wanted_generation: wanted,
        generation_in_force: in_force,
        in_flight: recipe > in_force && recipe > refused,
        recipe_generation: recipe,
        refused_generation: refused,
        refused_code: code_named(board, registry, refused_head)
            .map_or("", ErrorCode::as_str)
            .to_owned(),
        refused_code_head: refused_head,
        authority_waited: board
            .authority_waited()
            .map_or("", crate::host::authority_name)
            .to_owned(),
        authority_refused: counts.authority_refused.load(Acquire),
        authority_track,
        authority_lots,
        host_not_lent: counts.not_lent.load(Acquire),
        settings_missed: counts.missed_lots.load(Acquire),
        service_overran: counts.overran.load(Acquire),
        service_lots_late: counts.late.load(Acquire),
        drop_panicked: counts.drop_panicked.load(Acquire),
        threads_watched: counts.waiting_threads.load(Acquire),
        blocked_reasons_not_kept: board.reasons.not_kept(),
        blocked_capabilities_not_kept: board.reasons.capabilities_not_kept(),
        blocked,
        dues,
        dues_in_past,
        background,
        background_posted: counts.background_posted.load(Acquire),
        background_refused: counts.background_refused.load(Acquire),
        background_interrupted: counts.background_interrupted.load(Acquire),
        background_dropped: counts.background_dropped.load(Acquire),
        background_retried: counts.background_retried.load(Acquire),
    }
}

/// What `module.background.list` says of the works of the background of the module at `place` on
/// `board`, appended to `rows`: one row per case its living life holds — the one of `only` alone,
/// when given —, under its lock for a copy, its job read in the scheduler after.
fn background_rows(
    board: &ModuleBoard,
    place: usize,
    only: Option<BackgroundTicket>,
    rows: &mut Vec<BackgroundEntry>,
) {
    let Some((entry, shelf)) = board.shelf(place) else {
        return;
    };
    let now = board.background.clock.now();
    let tasks = board.tasks.get();
    // The works of the living life alone: a work of a life that ended, which finishes its step,
    // is no longer the module's to list nor to cancel.
    let living = entry.living();
    shelf.each_held(|case, held, cancelled| {
        if held.instance != living
            || only.is_some_and(|ticket| ticket != BackgroundTicket::new(case, held.sequence))
        {
            return;
        }
        let state = tasks.map_or(SteppedJobState::Finished, |tasks| tasks.job_state(held.job));
        let (state, permille, stage) = match state {
            SteppedJobState::Queued { permille, stage } => ("queued", permille, stage),
            SteppedJobState::Running { permille, stage } => ("running", permille, stage),
            SteppedJobState::Paused { permille, stage } => ("paused", permille, stage),
            SteppedJobState::Finished
            | SteppedJobState::Cancelled
            | SteppedJobState::Failed { .. } => ("ended", ENDED_PERMILLE, None),
        };
        rows.push(BackgroundEntry {
            module: entry.name.0.to_owned(),
            case,
            sequence: held.sequence,
            name: held.name.to_owned(),
            priority: held.traits.priority.as_str().to_owned(),
            blocking: held.traits.blocking,
            indivisible: held.traits.indivisible,
            age_ms: now.saturating_since(held.posted).0 / t3dd_base::NS_PER_MS,
            state: state.to_owned(),
            permille,
            stage: stage.unwrap_or_default().to_owned(),
            cancelled,
        });
    });
}

/// The progress of a work whose job ended: the whole, in thousandths.
const ENDED_PERMILLE: u32 = t3dd_base::PERMILLE_U32;

/// What `module.get_switch_outcome` answers for the request of `invocation` on `board`, the
/// codes named from `registry`: the places first, then the ring of the outcomes. At a command
/// only.
pub(crate) fn outcome_of(
    board: &ModuleBoard,
    registry: &Registry,
    invocation: u64,
) -> SwitchOutcomeEntry {
    let modules = board.entries.len();
    let mut named = vec![0_u64; modules.div_ceil(WORD_BITS)];
    let (module, held) = match board.find_switch(invocation, &mut named) {
        SwitchFound::NotApplied { module } => {
            return SwitchOutcomeEntry {
                status: "not_applied".to_owned(),
                module: module_named(board, module),
                ..SwitchOutcomeEntry::default()
            };
        }
        SwitchFound::Waiting { module } => {
            return SwitchOutcomeEntry {
                status: "waiting".to_owned(),
                module: module_named(board, module),
                ..SwitchOutcomeEntry::default()
            };
        }
        SwitchFound::NotFound { lost } => {
            return SwitchOutcomeEntry {
                status: "not_found".to_owned(),
                lost,
                ..SwitchOutcomeEntry::default()
            };
        }
        SwitchFound::Answered { module, held } => (module, held),
    };
    let Some(outcome) = SwitchOutcome::of_held(held) else {
        return SwitchOutcomeEntry {
            status: "not_found".to_owned(),
            ..SwitchOutcomeEntry::default()
        };
    };
    outcome_entry(board, registry, (module, outcome), &named).0
}

/// The answer of the outcome `outcome` of a request naming the module at `named_module`
/// (`u32::MAX` when unknown), the modules it names in the bits `named`; and, for a refusal or a
/// failure, its error, with its code and its message. The one builder of what a switch answers:
/// the final answer of its wait and `module.get_switch_outcome` read it alike.
fn outcome_entry(
    board: &ModuleBoard,
    registry: &Registry,
    (named_module, outcome): (u32, SwitchOutcome),
    named: &[u64],
) -> (SwitchOutcomeEntry, Option<EngineError>) {
    let head = outcome.head;
    let off = head.kind.sense() == Direction::Off;
    // One step per module named, never one per module of the board.
    let mut places: Vec<usize> = Ones::over(named)
        .take_while(|&at| at < board.entries.len())
        .collect();
    if off {
        places.reverse();
    }
    let names: Vec<String> = places
        .iter()
        .filter_map(|&at| board.entries.get(at).map(|entry| entry.name.0.to_owned()))
        .collect();
    let mut entry = SwitchOutcomeEntry {
        sense: if off { "off" } else { "on" }.to_owned(),
        module: module_named(board, named_module),
        ..SwitchOutcomeEntry::default()
    };
    match head.decision {
        SwitchDecision::Done | SwitchDecision::Unchanged => {
            entry.status = if head.decision == SwitchDecision::Done {
                "done"
            } else {
                "unchanged"
            }
            .to_owned();
            entry.states = places
                .iter()
                .filter_map(|&at| board.entries.get(at))
                .map(|module| module.state().as_str().to_owned())
                .collect();
            entry.modules = names;
        }
        SwitchDecision::Failed => {
            entry.status = "failed".to_owned();
            let found = code_named(board, registry, head.code);
            let code = found.map_or("", ErrorCode::as_str);
            entry.code = code.to_owned();
            let first = names.first().cloned().unwrap_or_default();
            let error = if code == crate::codes::REQUIRED.as_str() {
                let by: Vec<&str> = names.iter().map(String::as_str).collect();
                let refused = crate::host::required_refused(&entry.module, &by);
                entry.required_by = names;
                Some(refused)
            } else if code == crate::codes::BLOCKED.as_str() {
                entry.capability_head = head.capability;
                let capability = board.reasons.capability(head.capability);
                entry.capability_kept = capability.is_some();
                entry.capability = capability.unwrap_or_default().to_owned();
                entry.reason_kept = !head.reason_not_kept;
                entry.reason = board
                    .reasons
                    .get(head.reason)
                    .map_or_else(String::new, ToString::to_string);
                Some(crate::host::blocked_refused(
                    &first,
                    capability,
                    head.capability,
                ))
            } else if code == t3dd_command::codes::PERMISSION_DENIED.as_str() {
                entry.module.clone_from(&first);
                Some(crate::host::admin_refused(&first))
            } else if code == crate::codes::SWITCHES_BUSY.as_str() {
                entry.module.clone_from(&first);
                Some(crate::host::list_busy(&first, off))
            } else {
                None
            };
            entry.message = error.as_ref().map_or_else(String::new, ToString::to_string);
            let failure = error.unwrap_or_else(|| switch_failed(&entry, (found, head.code)));
            return (entry, Some(failure));
        }
    }
    (entry, None)
}

/// The error of a switch whose outcome is `entry`, failed with the code of head `head`, without
/// a message of its own: the module and the code named. A code none of the lists the registry
/// knows holds — a code of the step of a module that failed — is said `module.step_failed`, with
/// the head of its hash, which `module.start_failed` carries and the journal names.
fn switch_failed(
    entry: &SwitchOutcomeEntry,
    (code, head): (Option<ErrorCode>, u64),
) -> EngineError {
    match code {
        Some(code) => EngineError::new(
            code,
            t3dd_base::message!(
                "the switch {sense} of the module {module} failed: {code}",
                sense = entry.sense.as_str(),
                module = entry.module.as_str(),
                code = code.as_str()
            ),
        ),
        None => EngineError::new(
            crate::codes::STEP_FAILED,
            t3dd_base::message!(
                "the switch {sense} of the module {module} failed with a code of its own, the head of whose hash is {head}",
                sense = entry.sense.as_str(),
                module = entry.module.as_str(),
                head = head;
                hint = "the journal names the code and why"
            ),
        ),
    }
}

/// How the wait of `module.enable` and `module.disable` reads the outcome of its request and
/// builds the final answer (`EndingAnswer`): in the place of the request, which the wait holds
/// until it ends; the answer by the builder of `module.get_switch_outcome`.
pub(crate) struct SwitchAnswer;

/// The one value of `SwitchAnswer`, which the declarations of the switches name.
pub(crate) static SWITCH_ANSWER: SwitchAnswer = SwitchAnswer;

impl t3dd_command::EndingAnswer for SwitchAnswer {
    fn answered(&self, registry: &Registry, ending: &t3dd_command::Ending) -> bool {
        board_of(registry).is_ok_and(|board| board.switch_answered(ending.noted))
    }

    fn answer(
        &self,
        registry: &Registry,
        ending: &t3dd_command::Ending,
        _event: Option<&t3dd_command::EventRecord>,
        result: &mut dyn t3dd_reflect::Reflect,
    ) -> t3dd_command::HandlerResult {
        let board = board_of(registry)?;
        let mut named = vec![0_u64; board.entries.len().div_ceil(WORD_BITS)];
        // The place is held until the wait ends: the outcome is read there, whatever woke it.
        let outcome = board
            .switch_outcome(ending.noted, &mut named)
            .and_then(SwitchOutcome::of_held)
            .ok_or_else(engine_defect)?;
        let module = t3dd_base::saturated_u32_of(ending.subject);
        let (entry, failure) = outcome_entry(board, registry, (module, outcome), &named);
        if let Some(failure) = failure {
            return Err(failure.into());
        }
        let switched = t3dd_reflect::value_as_mut::<Switched>(result).ok_or_else(engine_defect)?;
        switched.invocation = ending.invocation.number();
        switched.modules = entry.modules;
        switched.states = entry.states;
        Ok(if outcome.head.decision == SwitchDecision::Unchanged {
            t3dd_command::Applied::Unchanged
        } else {
            t3dd_command::Applied::Done
        })
    }

    fn ended(&self, registry: &Registry, ending: &t3dd_command::Ending) {
        if let Ok(board) = board_of(registry) {
            board.reader_gone(ending.noted);
        }
    }
}

/// A defect of the engine: the outcome of a switch answered is not in its place.
fn engine_defect() -> CommandError {
    CommandError::new(
        t3dd_command::codes::INTERNAL,
        t3dd_base::message!(
            "a defect of the engine: the outcome of a switch answered is not in its place"
        ),
    )
}

/// The name of the module at `place` on `board`; empty for a place no module holds.
fn module_named(board: &ModuleBoard, place: u32) -> String {
    usize::try_from(place)
        .ok()
        .and_then(|at| board.entries.get(at))
        .map_or_else(String::new, |entry| entry.name.0.to_owned())
}

/// Fixed (format): the topic of what a module left after its stop, which the journal lines of
/// the host start with too: the name written once.
pub(crate) const STOP_LEFT_OVER_TOPIC: &str = "module.stop_left_over";

/// Says what a module left after its stop, kind by kind: `module.stop_left_over`.
pub(crate) fn say_left_over(registry: &Registry, place: usize, name: ModuleName, left: LeftOver) {
    let place = place_word(place);
    for (kind, count) in left.kinds() {
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        emit_words(
            registry,
            STOP_LEFT_OVER.name,
            &[place, name_head(name.0), name_head(kind), count],
            (0, Ends::Nothing),
        );
    }
}

/// The commands and topics of the domain `module`.
///
/// The words of its events: the place of the module first; each topic says the rest.
#[t3dd_command::command_set(markers)]
mod set {
    use core::fmt::Write as _;

    use t3dd_base::{HEX_DIGITS_PER_BYTE, ModuleName};
    use t3dd_command::codes::PERMISSION_DENIED;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::{SWITCH_ANSWER, background_rows, board_of, invocation_of};
    use crate::background::BackgroundTicket;
    use crate::codes::BLOCKED as MODULE_BLOCKED;
    use crate::codes::{ABSENT, HOST_STOPPED, REQUIRED, SWITCHES_BUSY, UNKNOWN};
    use crate::host::{Switch, SwitchSense};
    use crate::state::ModuleState;

    /// Fixed (format): the longest name of a module an argument gives, the longest name of the
    /// engine (`t3dd_base::NAME_MAX_BYTES`) in the width of a bound of length, narrowed exactly
    /// at compile time.
    const NAME_ARG_MAX_BYTES: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_MAX_BYTES);

    /// One module of the engine, as `module.list` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "module.entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ModuleEntry {
        /// Its name, which is also its domain of commands.
        #[reflect(trusted)]
        pub name: String,
        /// `absent`, `off`, `on`, `starting`, `stopping` or `blocked`.
        #[reflect(trusted)]
        pub state: String,
        /// The domains of commands it owns, its name first.
        #[reflect(trusted)]
        pub domains: Vec<String>,
        /// The modules it requires; empty for a module absent.
        #[reflect(trusted)]
        pub requires: Vec<String>,
        /// The facts it needs to run, as it declares them; empty for a module absent.
        #[reflect(trusted)]
        pub needs: Vec<String>,
        /// When it waits blocked, the capability it misses — empty when unknown, the table of
        /// names having refused its name —; the journal says why. Empty otherwise.
        #[reflect(trusted)]
        pub capability: String,
    }

    /// What `module.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ModuleList {
        /// The modules present, in the order of the start, then the modules of the directory
        /// this program does not hold.
        pub modules: Vec<ModuleEntry>,
    }

    /// The modules of the engine: their state, domains, requirements and needs.
    ///
    /// Every module of the directory is listed: those this program holds, in the order of their
    /// start, with their state read without a lock and, for one blocked, the capability it
    /// misses; then those it does not hold, absent.
    #[command(
        name = "module.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn module_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<ModuleList, CommandError> {
        let board = board_of(ctx.registry())?;
        let present = board.entries.iter().map(|entry| {
            // The state and the capability read once, together.
            let (byte, blocked) = entry.snapshot();
            let capability = blocked.and_then(|by| by.capability).unwrap_or_default();
            ModuleEntry {
                name: entry.name.0.to_owned(),
                state: byte.state(capability).as_str().to_owned(),
                domains: domains_of(entry.present.name.0, entry.present.extra_domains),
                requires: texts(entry.present.requires),
                needs: texts(entry.present.needs),
                capability: capability.to_owned(),
            }
        });
        let absent = board
            .directory()
            .iter()
            .filter(|known| board.place_of(known.name.0).is_none())
            .map(|known| ModuleEntry {
                name: known.name.0.to_owned(),
                state: ModuleState::Absent.as_str().to_owned(),
                domains: domains_of(known.name.0, known.extra_domains),
                ..ModuleEntry::default()
            });
        Ok(ModuleList {
            modules: present.chain(absent).collect(),
        })
    }

    /// The texts of `list`, owned.
    fn texts(list: &[&str]) -> Vec<String> {
        list.iter().map(|&text| text.to_owned()).collect()
    }

    /// The domains of the module `name`: its name, then `extra`.
    fn domains_of(name: &str, extra: &[&str]) -> Vec<String> {
        core::iter::once(name)
            .chain(extra.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    /// The arguments that name a module.
    #[t3dd_command::command_args]
    #[reflect(name = "module.name_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct NameArgs {
        /// The module.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub name: String,
    }

    /// A memory account of a module and what it counts.
    #[t3dd_command::command_result]
    #[reflect(name = "module.account", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct AccountEntry {
        /// The name of the account.
        #[reflect(trusted)]
        pub name: String,
        /// The bytes its blocks hold now.
        pub bytes: u64,
    }

    /// What `module.describe` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.description", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ModuleDescription {
        /// Its name.
        #[reflect(trusted)]
        pub name: String,
        /// Its state.
        #[reflect(trusted)]
        pub state: String,
        /// The cause of its last change of state recorded — `host_start`, `command`,
        /// `failure`, `host_stop` —, kept even once the history lost that change; empty before
        /// its first.
        #[reflect(trusted)]
        pub last_cause: String,
        /// Its place in the order of the start.
        pub place: u32,
        /// The length of the longest path of requirements up to it.
        pub rank: u32,
        /// The domains of commands it owns.
        #[reflect(trusted)]
        pub domains: Vec<String>,
        /// The modules it requires.
        #[reflect(trusted)]
        pub requires: Vec<String>,
        /// The modules present that require it.
        #[reflect(trusted)]
        pub required_by: Vec<String>,
        /// The systems it declares.
        #[reflect(trusted)]
        pub systems: Vec<String>,
        /// The commands it declares.
        #[reflect(trusted)]
        pub commands: Vec<String>,
        /// The settings it declares.
        #[reflect(trusted)]
        pub settings: Vec<String>,
        /// The journal channels it declares.
        #[reflect(trusted)]
        pub channels: Vec<String>,
        /// Its memory accounts and what they count.
        pub accounts: Vec<AccountEntry>,
        /// Whether switching it needs the scope `admin`.
        pub switch_needs_admin: bool,
        /// Whether its code may be reloaded on the workstation.
        pub reloadable: bool,
        /// Its load fingerprint: the compiler, the options, the catalogue entry, each in
        /// hexadecimal.
        #[reflect(trusted)]
        pub fingerprint: Vec<String>,
    }

    /// The description of a module: state, requirements, what it declares, its memory, its
    /// fingerprint.
    ///
    /// For a module this program holds: its state and the cause of its last change, its place
    /// and rank in the order of the start, the modules it requires and that require it, the
    /// systems, commands, settings, journal channels and memory accounts it declares with what
    /// each account counts now, whether it may be reloaded and its load fingerprint.
    #[command(
        name = "module.describe",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(ABSENT, UNKNOWN),
        example(args = "{\"name\":\"scene\"}"),
    )]
    fn module_describe(
        args: &NameArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ModuleDescription, CommandError> {
        let board = board_of(ctx.registry())?;
        let place = board.present_place(&args.name)?;
        let entry = board
            .entries
            .get(place)
            .ok_or_else(|| board.not_present(&args.name))?;
        let names = |places: &[usize]| -> Vec<String> {
            places
                .iter()
                .filter_map(|&at| board.entries.get(at).map(|other| other.name.0.to_owned()))
                .collect()
        };
        let fingerprint = entry.present.fingerprint;
        Ok(ModuleDescription {
            name: entry.name.0.to_owned(),
            state: entry.state().as_str().to_owned(),
            last_cause: entry.last_cause().to_owned(),
            place: t3dd_base::saturated_u32(place),
            rank: entry.rank,
            domains: domains_of(entry.present.name.0, entry.present.extra_domains),
            requires: names(&entry.requires),
            required_by: names(&entry.required_by),
            systems: texts(&entry.declared.systems),
            commands: texts(&entry.declared.commands),
            settings: texts(&entry.declared.settings),
            channels: texts(&entry.declared.channels),
            accounts: entry
                .declared
                .accounts
                .iter()
                .map(|account| AccountEntry {
                    name: account.name.to_owned(),
                    bytes: account.account.stats().reserved_bytes,
                })
                .collect(),
            switch_needs_admin: entry.present.switch_needs_admin,
            reloadable: entry.present.reloadable,
            fingerprint: [
                fingerprint.toolchain,
                fingerprint.build_options,
                fingerprint.api_catalog,
            ]
            .iter()
            .map(|part| {
                part.iter().fold(
                    String::with_capacity(HEX_DIGITS_PER_BYTE * part.len()),
                    |mut text, byte| {
                        let _ = write!(text, "{byte:02x}");
                        text
                    },
                )
            })
            .collect(),
        })
    }

    /// The arguments of `module.list_changes`.
    #[t3dd_command::command_args]
    #[reflect(name = "module.changes_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ChangesArgs {
        /// Only the changes of this module; every module when absent.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub name: Option<String>,
        /// The number of the last change already read; from the oldest kept when 0. A number
        /// of 64 bits, written as text.
        pub after: u64,
    }

    /// One change of state of a module.
    #[t3dd_command::command_result]
    #[reflect(name = "module.change", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ChangeEntry {
        /// Its number in the history.
        pub sequence: u64,
        /// The module.
        #[reflect(trusted)]
        pub module: String,
        /// Its new state: `on` or `off`.
        #[reflect(trusted)]
        pub state: String,
        /// Why: `host_start`, `command`, `failure`, `host_stop`.
        #[reflect(trusted)]
        pub cause: String,
        /// The number of the command that asked it, its source and rank packed; 0 for none.
        pub invocation: u64,
        /// When, on the clock of the engine, in nanoseconds.
        pub at_ns: u64,
    }

    /// What `module.list_changes` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.change_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ChangeList {
        /// The changes, oldest first.
        pub changes: Vec<ChangeEntry>,
        /// The number to read after next time.
        pub last: u64,
        /// The changes overwritten before they could be read.
        pub missed: u64,
    }

    /// The changes of state of the modules and their causes, read without a lock.
    ///
    /// Each change says the module, its new state, why (the start of the host, a command and
    /// its number, a failure, the stop of the host) and when; `after` reads only the newer
    /// ones, and `missed` counts those the history no longer holds.
    #[command(
        name = "module.list_changes",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(ABSENT, UNKNOWN),
        example(args = "{\"after\":\"0\"}"),
    )]
    fn module_list_changes(
        args: &ChangesArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ChangeList, CommandError> {
        let board = board_of(ctx.registry())?;
        let only = match &args.name {
            Some(name) => Some(board.present_place(name)?),
            None => None,
        };
        let mut changes = Vec::new();
        let read = board.history().read_after(args.after, |sequence, change| {
            let place = usize::try_from(change.place).unwrap_or(usize::MAX);
            if only.is_some_and(|only| only != place) {
                return;
            }
            changes.push(ChangeEntry {
                sequence,
                module: board
                    .entries
                    .get(place)
                    .map_or_else(String::new, |entry| entry.name.0.to_owned()),
                state: change.state.state().as_str().to_owned(),
                cause: change.cause.as_str().to_owned(),
                invocation: invocation_of(change.cause),
                at_ns: change.at.0,
            });
        });
        Ok(ChangeList {
            changes,
            last: read.last,
            missed: read.missed,
        })
    }

    /// What a switch answers: the number of the invocation, which `module.get_switch_outcome`
    /// takes; and, once the answer waits for the host, the modules switched, in the order they
    /// were, and the state of each read again — empty while the command answers at the
    /// deposit.
    #[t3dd_command::command_result]
    #[reflect(name = "module.switched", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Switched {
        /// The modules, in the order of the switch.
        #[reflect(trusted)]
        pub modules: Vec<String>,
        /// The state of each, at its place.
        #[reflect(trusted)]
        pub states: Vec<String>,
        /// The number of the invocation, its source and rank packed: what
        /// `module.get_switch_outcome` takes. A number of 64 bits, written as text.
        pub invocation: u64,
    }

    /// The names of `modules`.
    fn texts_of(modules: &[ModuleName]) -> Vec<String> {
        modules.iter().map(|name| name.0.to_owned()).collect()
    }

    /// Deposits the switch `sense` of the module `name` for the invocation of `ctx`, with the
    /// scope `admin` of its caller, and hands its receipt to the wait of the gate: the module
    /// named is the subject of the events that end it. A wait refused gives the place back at
    /// once: no place stays without its reader. `result` carries the number of the invocation
    /// from the first answer on: an answer `pending` gives it to `module.get_switch_outcome`.
    fn deposit(
        name: &str,
        sense: SwitchSense,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let called = ctx.site().invocation();
        let invocation = called.number();
        let switch = Switch {
            sense,
            admin: ctx.caller_grants().admin(),
            invocation,
        };
        let board = board_of(ctx.registry())?;
        let deposit = board.request_from(name, switch, called.source)?;
        result.invocation = invocation;
        let subject = u64::from(deposit.subject());
        let noted = deposit.hand_to_wait();
        ctx.end_on_event(subject, noted)
            .inspect_err(|_| board.reader_gone(noted))
    }

    /// The plan of the switch `sense` of the module `name`, on the state published last.
    fn plan_of(
        name: &str,
        sense: SwitchSense,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Vec<ModuleName>, CommandError> {
        let board = board_of(ctx.registry())?;
        let switch = Switch {
            sense,
            admin: ctx.caller_grants().admin(),
            invocation: 0,
        };
        Ok(board.plan(name, switch)?)
    }

    /// Switch a module on, with the modules it requires that are off.
    ///
    /// The request is deposited, and the host decides it at its next service point, with the
    /// view of every module: each module is prepared in the background, then installed, in the
    /// order of the start; `module.started` says each. The answer comes once the module named
    /// is installed — the modules switched on, in order, with the state of each read again —,
    /// or with the refusal or the failure; past the wait asked, `pending`, and
    /// `module.get_switch_outcome` gives it by the number of the invocation. A module whose
    /// switch needs the scope `admin`, or that requires one, is refused to a caller without it,
    /// dry run included.
    #[command(
        name = "module.enable",
        effect = control,
        phase = immediate,
        scope = global,
        switches_module = "name",
        ending(
            done = "module.started",
            failed = "module.start_failed",
            answer = SWITCH_ANSWER,
            after_pending = ModuleGetSwitchOutcomeCommand::NAME
        ),
        errors(ABSENT, UNKNOWN, PERMISSION_DENIED, MODULE_BLOCKED, SWITCHES_BUSY, HOST_STOPPED),
        example(args = "{\"name\":\"scene\"}"),
    )]
    fn module_enable(
        args: &NameArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        deposit(&args.name, SwitchSense::On, result, ctx)
    }

    /// The modules `module.enable` would switch on, in order, on the state published last.
    #[plan]
    fn module_enable_plan(args: &NameArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let modules = plan_of(&args.name, SwitchSense::On, ctx)?;
        Ok(Plan {
            summary: format!("{} modules would be switched on", modules.len()),
            changes: texts_of(&modules),
            starts_job: !modules.is_empty(),
            ..Plan::default()
        })
    }

    /// The arguments of `module.disable`.
    #[t3dd_command::command_args]
    #[reflect(name = "module.disable_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DisableArgs {
        /// The module.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub name: String,
        /// Switch off as well the modules switched on that require it.
        pub cascade: bool,
    }

    /// Switch a module off; refused while a module asked on requires it, unless `cascade`.
    ///
    /// The request is deposited, and the host decides it at its next service point, with the
    /// view of every module: each module stops, in the reverse order of the start; what a stop
    /// leaves, the host removes and says (`module.stop_left_over`); `module.stopped` says each.
    /// The answer comes once the module named is stopped — the modules switched off, in order,
    /// with the state of each read again —, or with the refusal, which names the modules that
    /// require it, or the switch-on that undid it; past the wait asked, `pending`, and
    /// `module.get_switch_outcome` gives it by the number of the invocation. A module whose
    /// switch needs the scope `admin`, or one of the modules it switches off with it, is refused
    /// to a caller without it, dry run included.
    #[command(
        name = "module.disable",
        effect = control,
        undone_by(command = "module.enable", while = "without `cascade`"),
        phase = immediate,
        scope = global,
        switches_module = "name",
        ending(
            done = "module.stopped",
            failed = "module.stop_cancelled",
            answer = SWITCH_ANSWER,
            after_pending = ModuleGetSwitchOutcomeCommand::NAME
        ),
        errors(ABSENT, UNKNOWN, REQUIRED, PERMISSION_DENIED, SWITCHES_BUSY, HOST_STOPPED),
        example(args = "{\"name\":\"scene\",\"cascade\":false}"),
    )]
    fn module_disable(
        args: &DisableArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let sense = SwitchSense::Off {
            cascade: args.cascade,
        };
        let done = deposit(&args.name, sense, result, ctx)?;
        if done != Applied::Unchanged {
            if args.cascade {
                ctx.site().not_undone(
                    "the modules switched off with it, each switched on again by its own call"
                        .to_owned(),
                    false,
                );
            } else {
                ctx.site().undone_by(
                    ModuleEnableCommand::NAME,
                    &NameArgs {
                        name: args.name.clone(),
                    },
                );
            }
        }
        Ok(done)
    }

    /// The modules `module.disable` would switch off, in order, on the state published last.
    #[plan]
    fn module_disable_plan(args: &DisableArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let sense = SwitchSense::Off {
            cascade: args.cascade,
        };
        let modules = plan_of(&args.name, sense, ctx)?;
        Ok(Plan {
            summary: format!("{} modules would be switched off", modules.len()),
            changes: texts_of(&modules),
            ..Plan::default()
        })
    }

    /// The arguments of `module.get_switch_outcome`.
    #[t3dd_command::command_args]
    #[reflect(name = "module.outcome_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct OutcomeArgs {
        /// The number of the invocation of the switch, as its answer gave it. A number of 64
        /// bits, written as text.
        pub invocation: u64,
    }

    /// What `module.get_switch_outcome` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.switch_outcome", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SwitchOutcomeEntry {
        /// `done`, `unchanged`, `failed`; `not_applied` for a request the host has not taken
        /// yet; `waiting` for one applied and not answered yet; `not_found` for one older than
        /// what the ring of the outcomes keeps, or unknown.
        #[reflect(trusted)]
        pub status: String,
        /// `on` or `off`, for a request answered.
        #[reflect(trusted)]
        pub sense: String,
        /// The module the request waits on, or names when it is not applied yet; for a
        /// refusal, the module that needs the scope `admin`, or whose list is full.
        #[reflect(trusted)]
        pub module: String,
        /// The modules switched, in the order they were, and the state of each read again.
        #[reflect(trusted)]
        pub modules: Vec<String>,
        /// See `modules`.
        #[reflect(trusted)]
        pub states: Vec<String>,
        /// The code of a refusal or a failure, empty otherwise; and its message.
        #[reflect(trusted)]
        pub code: String,
        /// See `code`.
        #[reflect(trusted)]
        pub message: String,
        /// The modules asked on that require the module, for `module.required`.
        #[reflect(trusted)]
        pub required_by: Vec<String>,
        /// The capability a blocked module misses, for `module.blocked`, empty when its name is
        /// not known any more; and the head of the hash of its name.
        #[reflect(trusted)]
        pub capability: String,
        /// See `capability`.
        pub capability_head: u64,
        /// Whether the name of the capability was kept, for `module.blocked`: not kept past
        /// `module.blocked_reasons_kept` distinct names, it is in the journal, and the head
        /// still says it. False in any answer other than `module.blocked`: that answer has no
        /// capability, and no name was lost.
        pub capability_kept: bool,
        /// Why it is blocked, whole; and whether the reason was kept — not kept past
        /// `module.blocked_reasons_kept` distinct reasons, it is in the journal, with the
        /// invocation.
        #[reflect(trusted)]
        pub reason: String,
        /// See `reason`. False in any answer other than `module.blocked`: that answer has no
        /// reason, and none was lost.
        pub reason_kept: bool,
        /// For `not_found`: the records the ring of the outcomes lost.
        pub lost: u64,
    }

    /// What the host decided for a switch, read by the number of its invocation.
    ///
    /// For a request of `module.enable` or `module.disable`: the answer it had — done, nothing
    /// to do, or refused with its code and message, the modules switched in order with the
    /// state of each, the modules that require it for `module.required`, the capability and
    /// the reason for `module.blocked` —; `not_applied` while the host has not taken it;
    /// `waiting` with the module while it waits; `not_found`, with the records lost, past what
    /// the ring of the outcomes keeps. Read without a lock: the places, then the ring.
    #[command(
        name = "module.get_switch_outcome",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{\"invocation\":\"4294967297\"}"),
    )]
    fn module_get_switch_outcome(
        args: &OutcomeArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SwitchOutcomeEntry, CommandError> {
        let registry = ctx.registry();
        Ok(super::outcome_of(
            board_of(registry)?,
            registry,
            args.invocation,
        ))
    }

    /// A module waiting, blocked, as `module.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "module.blocked_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BlockedEntry {
        /// The module.
        #[reflect(trusted)]
        pub module: String,
        /// The capability it misses; empty when it is unknown, the table of names having
        /// refused its name: its head and the journal still say it.
        #[reflect(trusted)]
        pub capability: String,
        /// The head of the hash of the name of the capability: the second word of
        /// `module.blocked`.
        pub capability_head: u64,
    }

    /// A module that holds a due of service, as `module.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "module.due_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DueEntry {
        /// The module.
        #[reflect(trusted)]
        pub module: String,
        /// The instant, in nanoseconds on the clock of the engine, at which it is served again
        /// without a request (`RunningModule::service_due`).
        pub at: u64,
    }

    /// A module that gave a due of service already passed at the end of its service, as
    /// `module.status` says it: each such due was served one gap later
    /// (`module.service_min_gap_us`), never at each cycle.
    #[t3dd_command::command_result]
    #[reflect(name = "module.due_in_past_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct DueInPastEntry {
        /// The module.
        #[reflect(trusted)]
        pub module: String,
        /// The dues it gave already passed, in the life of the host.
        pub count: u64,
    }

    /// What `module.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HostStatus {
        /// The generation of the set of modules wanted.
        pub wanted_generation: u64,
        /// The generation of the graphs of steps in force on the main track.
        pub generation_in_force: u64,
        /// Whether a recipe of graphs is out, built and neither in force nor refused yet.
        pub in_flight: bool,
        /// The generation of the last recipe built.
        pub recipe_generation: u64,
        /// The generation of the last graphs refused, 0 for none; the code of the refusal, empty
        /// when none of the codes the registry knows has its hash; and the head of that hash.
        pub refused_generation: u64,
        /// See `refused_generation`.
        #[reflect(trusted)]
        pub refused_code: String,
        /// See `refused_generation`.
        pub refused_code_head: u64,
        /// The mode of authority the main world waits for, `off` or `remote`, empty for none;
        /// whether its last compilation was refused (the code is the last refusal's); and the
        /// track whose graphs came back with the mode, which the facade carries again, with
        /// the lots it carried them over, 0 for none.
        #[reflect(trusted)]
        pub authority_waited: String,
        /// See `authority_waited`.
        pub authority_refused: bool,
        /// See `authority_waited`.
        pub authority_track: u32,
        /// See `authority_waited`.
        pub authority_lots: u32,
        /// The lots of the main track that came without the host, and those of them that took
        /// sets changed, told since or still to be told.
        pub host_not_lent: u64,
        /// See `host_not_lent`.
        pub settings_missed: u64,
        /// The steps of modules that lasted past the share of their lot.
        pub service_overran: u64,
        /// The lots past their own end with work of the modules left, which the next lot took: a
        /// step too long, or a lot already late when the modules got their turn.
        pub service_lots_late: u64,
        /// The drops of values the modules made that panicked as the host dropped them: each
        /// caught, the host going on, and said in the journal (`module.drop_panicked`).
        pub drop_panicked: u64,
        /// The threads of stopped modules still watched.
        pub threads_watched: u32,
        /// The reasons of a block not kept, past `module.blocked_reasons_kept` distinct reasons
        /// in the life of the process: each is in the journal, with the invocation.
        pub blocked_reasons_not_kept: u64,
        /// The blocks whose capability name was not kept, past `module.blocked_reasons_kept`
        /// distinct names in the life of the process: each name is in the journal.
        pub blocked_capabilities_not_kept: u64,
        /// The modules waiting, blocked, with what they miss.
        pub blocked: Vec<BlockedEntry>,
        /// The modules running that hold a due of service, each with its instant; empty when
        /// none holds one.
        pub dues: Vec<DueEntry>,
        /// The modules that gave a due of service already passed at the end of their service,
        /// each with how many: served one gap later each time; empty when none did.
        pub dues_in_past: Vec<DueInPastEntry>,
        /// The modules that posted a work of the background, each with its works posted and not
        /// taken back yet and its ends not taken yet; empty when none posted.
        pub background: Vec<BackgroundCountEntry>,
        /// The works of the background the modules posted since the launch, taken by the
        /// scheduler.
        pub background_posted: u64,
        /// The posts refused: past `module.background_per_module`, by the scheduler, or by a life
        /// that ended.
        pub background_refused: u64,
        /// The works whose end was handed interrupted: a step panicked, or the scheduler let them
        /// go unplayed.
        pub background_interrupted: u64,
        /// The ends of a life that ended, or let go, dropped without a word.
        pub background_dropped: u64,
        /// The ends handed at the next lot because the lock of their case was held at node S3.
        pub background_retried: u64,
    }

    /// A module that posted a work of the background, as `module.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "module.background_count_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundCountEntry {
        /// The module.
        #[reflect(trusted)]
        pub module: String,
        /// Its works posted and not taken back yet: the cases of its shelf taken.
        pub background_in_flight: u32,
        /// Its ends not taken yet.
        pub background_ended: u32,
    }

    /// The arguments of `module.background.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "module.background_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundListArgs {
        /// The module whose works are listed; every module present when absent.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub module: Option<String>,
    }

    /// A work of the background, as `module.background.list` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "module.background_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundEntry {
        /// The module that posted it.
        #[reflect(trusted)]
        pub module: String,
        /// Its ticket: its case on the shelf of the module, and its number of post.
        pub case: u32,
        /// See `case`.
        pub sequence: u32,
        /// Its name.
        #[reflect(trusted)]
        pub name: String,
        /// Its priority: `interactive`, `normal` or `background`.
        #[reflect(trusted)]
        pub priority: String,
        /// Whether it blocks in the system.
        pub blocking: bool,
        /// Whether its step does not give way.
        pub indivisible: bool,
        /// The time since its post, in milliseconds.
        pub age_ms: u64,
        /// `queued`, `running`, `paused` (for energy), or `ended` when it left the scheduler and
        /// its end waits for the next service of its module.
        #[reflect(trusted)]
        pub state: String,
        /// Its progress, in thousandths.
        pub permille: u32,
        /// The stage it published last; empty for none.
        #[reflect(trusted)]
        pub stage: String,
        /// Whether its ticket was cancelled.
        pub cancelled: bool,
    }

    /// What `module.background.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.background_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundList {
        /// The works, module after module in the order of the start, case after case.
        pub works: Vec<BackgroundEntry>,
    }

    /// The works of the background the modules posted and have not taken back yet.
    ///
    /// One row per work: its module, its ticket (case and number of post), its name, its
    /// priority, whether it blocks or does not give way, its age, its state in the scheduler with
    /// its progress and stage, or `ended` while its end waits for the next service of its module,
    /// and whether it was cancelled. Every module present, or the one named.
    #[command(
        name = "module.background.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(ABSENT, UNKNOWN),
        example(args = "{}"),
    )]
    fn module_background_list(
        args: &BackgroundListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<BackgroundList, CommandError> {
        let board = board_of(ctx.registry())?;
        let mut works = Vec::new();
        match &args.module {
            Some(name) => background_rows(board, board.present_place(name)?, None, &mut works),
            None => {
                for place in 0..board.entries.len() {
                    background_rows(board, place, None, &mut works);
                }
            }
        }
        Ok(BackgroundList { works })
    }

    /// The arguments of `module.background.cancel`: the module, and the ticket of its work.
    #[t3dd_command::command_args]
    #[reflect(name = "module.background_cancel_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundCancelArgs {
        /// The module.
        #[reflect(length(1..=NAME_ARG_MAX_BYTES))]
        pub module: String,
        /// The case of the work, as `module.background.list` gives it.
        pub case: u32,
        /// The number of post of the work, as `module.background.list` gives it.
        pub sequence: u32,
    }

    /// What `module.background.cancel` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "module.background_cancelled", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct BackgroundCancelled {
        /// Whether the work was still held: it ends cancelled, its module taking back what it
        /// holds. False once its end was handed.
        pub cancelled: bool,
    }

    /// Cancel a work of the background of a module; its module takes back what it holds.
    ///
    /// The work reads so between two steps — one never begun is let go unplayed, one paused for
    /// energy resumed to see it —, and its end comes back to its module cancelled, with what it
    /// holds: nothing is lost for good, the module decides. Answers whether the work was still
    /// held.
    #[command(
        name = "module.background.cancel",
        effect = control,
        phase = immediate,
        scope = global,
        errors(ABSENT, UNKNOWN),
        example(args = "{\"module\":\"scene\",\"case\":0,\"sequence\":1}"),
    )]
    fn module_background_cancel(
        args: &BackgroundCancelArgs,
        result: &mut BackgroundCancelled,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let board = board_of(ctx.registry())?;
        let place = board.present_place(&args.module)?;
        let ticket = BackgroundTicket::new(args.case, args.sequence);
        let living = board.entries.get(place).map_or(0, |entry| entry.living());
        result.cancelled = board.cancel_background(place, ticket, living, board.tasks.get());
        Ok(if result.cancelled {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }

    /// What `module.background.cancel` would change: the work named, if it is still held.
    #[plan]
    fn module_background_cancel_plan(
        args: &BackgroundCancelArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let board = board_of(ctx.registry())?;
        let place = board.present_place(&args.module)?;
        let mut works = Vec::new();
        let ticket = BackgroundTicket::new(args.case, args.sequence);
        background_rows(board, place, Some(ticket), &mut works);
        let named = works.first();
        Ok(Plan {
            summary: match named {
                Some(work) => format!(
                    "the work {} of {} would be cancelled",
                    work.name, work.module
                ),
                None => "no work held has this ticket: nothing would change".to_owned(),
            },
            changes: named.map(|work| work.name.clone()).into_iter().collect(),
            ..Plan::default()
        })
    }

    /// The state of the host of the modules: generations, graphs in flight or refused, faults.
    ///
    /// The generations wanted and in force, whether a recipe of graphs is out, the last graphs
    /// refused with their code, the mode of authority waited, the lots that came without the
    /// host, the steps of modules past their share, the drops of values of modules that
    /// panicked, caught, the threads of stopped modules still watched, each module blocked
    /// with the name of the capability it misses and the head of its hash, which
    /// `module.blocked` carries, and each module running that holds a due of service, with its
    /// instant. Read without a lock on the frame path.
    #[command(
        name = "module.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn module_status(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<HostStatus, CommandError> {
        let registry = ctx.registry();
        Ok(super::status_of(board_of(registry)?, registry))
    }

    /// A module was installed and runs, or a switch-on of a module running ended.
    ///
    /// Its place, the head of the hash of its name, the number of the command that asked it
    /// (0 for the start of the host), the instant; then the kind of the cause in the low byte
    /// (0 `host_start`, 1 `command`, 2 `failure`, 3 `host_stop`), with bit 8 set when the
    /// state did not change (a switch-on with nothing to do, a switch-off undone: it was
    /// running); then 0.
    #[event_topic(name = "module.started")]
    pub type Started;

    /// A module stopped, or a switch-off of a module off ended.
    ///
    /// Its place, the head of the hash of its name, the number of the command that asked it
    /// (0 for none), the instant; then the kind of the cause in the low byte (0 `host_start`,
    /// 1 `command`, 2 `failure`, 3 `host_stop`), with bit 8 set when the state did not change
    /// (a switch-off with nothing to do, a switch-on undone or failed: it had not run); then
    /// the head of the hash of the code of the stop (`module.panicked`,
    /// `module.requirement_failed`, `module.start_cancelled`, the code of a failed switch-on),
    /// 0 for none.
    #[event_topic(name = "module.stopped")]
    pub type Stopped;

    /// A module left something after its stop, which the host removed itself.
    ///
    /// Its place, the head of the hash of its name, the head of the hash of the kind
    /// (`resources`, `timer`, `thread_outlived_stop`) and the count.
    #[event_topic(name = crate::commands::STOP_LEFT_OVER_TOPIC)]
    pub type StopLeftOver;

    /// A module waits, blocked: what it needs to run is missing; the journal says why.
    ///
    /// Its place, then the head of the hash of the name of the capability it misses. The
    /// journal names the module, the capability and the reason in clear, with the command
    /// that asked the module on.
    #[event_topic(name = "module.blocked")]
    pub type Blocked;

    /// A module that waited blocked was prepared again: it is installed as any switch-on.
    ///
    /// Its place alone.
    #[event_topic(name = "module.unblocked")]
    pub type Unblocked;

    /// A switch-on of a module failed or was cancelled.
    ///
    /// Its preparation, its installation or its graphs failed, a module it requires failed, or
    /// a switch-off came first, or the host refused it. Its place, the head of the hash of its
    /// name, the number of the command that asked the switch-on (0 for the launch), the head of
    /// the hash of the code of the failure, and, for `module.blocked`, the head of the hash of
    /// the capability the module misses (0 otherwise); the reason is in the answer.
    #[event_topic(name = "module.start_failed")]
    pub type StartFailed;

    /// A switch-off of a module was undone by a switch-on, or refused by the host.
    ///
    /// A switch-on came before the switch-off was done, and the module runs on
    /// (`module.stop_cancelled`); or the host refused it (`module.required`,
    /// `command.permission_denied`, `module.switches_busy`, `module.host_stopped`). Its place,
    /// the head of the hash of its name, the number of the command that asked the switch-off and
    /// the head of the hash of its code.
    #[event_topic(name = "module.stop_cancelled")]
    pub type StopCancelled;
}

/// The public names of the commands `module.*`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 9] = [
        "module.background.cancel",
        "module.background.list",
        "module.describe",
        "module.disable",
        "module.enable",
        "module.get_switch_outcome",
        "module.list",
        "module.list_changes",
        "module.status",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
