//! The commands `module.*` (`docs/design/core.md` §9): the state of each module of the
//! directory, the description of a module, its history, and its switches. The board of the
//! host is published with the registry of the commands (`RegistryBuilder::publish`); the reads
//! run at once on the caller's thread, without a lock; a switch is accepted at the boundary of
//! the main track and taken by node S3 at the service point that follows: `module.started` and
//! `module.stopped` say when it is done.

use std::sync::Arc;

use t3dd_base::{ModuleName, TickIndex};
use t3dd_collections::ContentHash;
use t3dd_command::{CommandError, EVENT_PAYLOAD_WORDS, InvocationId, Registry};

use crate::host::{ChangeCause, ModuleBoard, ModuleChange, RecordedState};
use crate::output::LeftOver;

pub use set::{
    AccountEntry, BLOCKED, BlockedEntry, ChangeEntry, ChangeList, ChangesArgs, DisableArgs,
    HostStatus, ModuleDescription, ModuleEntry, ModuleEventWords, ModuleList, NameArgs, SET,
    START_FAILED, STARTED, STOP_CANCELLED, STOP_LEFT_OVER, STOPPED, Switched, UNBLOCKED,
};

/// The board of the modules, published with the registry of the commands.
fn board_of(registry: &Registry) -> Result<&ModuleBoard, CommandError> {
    t3dd_command::published::<Arc<ModuleBoard>>(registry)
        .map(|board| &**board)
        .ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!("this host publishes no board of modules"),
            )
        })
}

/// The number of `invocation`, as the history keeps it: its source and its rank, packed.
fn invocation_number(invocation: InvocationId) -> u64 {
    (u64::from(invocation.source.number) << u32::BITS) | u64::from(invocation.seq)
}

/// The number of the command that caused a change, as the history keeps it; 0 for none.
fn invocation_of(cause: ChangeCause) -> u64 {
    match cause {
        ChangeCause::Command { invocation } => invocation,
        ChangeCause::HostStart | ChangeCause::Failure | ChangeCause::HostStop => 0,
    }
}

/// The first eight bytes of the hash of `text`: how a name travels in an event.
pub(crate) fn name_head(text: &str) -> u64 {
    let hash = ContentHash::of(text.as_bytes());
    let mut head = [0_u8; size_of::<u64>()];
    head.copy_from_slice(&hash.0[..size_of::<u64>()]);
    u64::from_le_bytes(head)
}

/// The place of a module, as the first word of an event carries it.
fn place_word(place: usize) -> u64 {
    u64::try_from(place).unwrap_or(u64::MAX)
}

/// Emits `topic` for the module `name` at `place`, with `more` after its place and the head of
/// its name.
fn emit(registry: &Registry, topic: &str, place: u64, name: ModuleName, more: (u64, u64)) {
    emit_words(registry, topic, &[place, name_head(name.0), more.0, more.1]);
}

/// Emits `topic` with `given` as the first words of its payload, the others 0: a lookup of
/// the topic, at a change of state only.
fn emit_words(registry: &Registry, topic: &str, given: &[u64]) {
    if let Some(topic) = registry.topic(topic) {
        let mut words = [0; EVENT_PAYLOAD_WORDS];
        for (slot, word) in words.iter_mut().zip(given) {
            *slot = *word;
        }
        registry.emit(
            topic,
            t3dd_command::MAIN_TRACK,
            TickIndex(0),
            InvocationId::NONE,
            words,
        );
    }
}

/// Fixed (format): the bit of the fifth word of `module.started` and `module.stopped` that says
/// the state did not change — a switch undone, a switch-on that ended before the module ran —,
/// above the byte of the kind of the cause.
const UNCHANGED_BIT: u64 = 1 << u8::BITS;

/// What the event of a change says beyond the history: whether the state did not change, and
/// the code of the change, when it has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ChangeSaid {
    pub(crate) unchanged: bool,
    pub(crate) code: Option<t3dd_base::ErrorCode>,
}

/// Says a change of state of the module `name` at `place`: `module.started` or
/// `module.stopped`, with the invocation that asked it, the instant, the kind of its cause
/// with the bit « unchanged », and the head of the hash of its code, 0 for none.
pub(crate) fn say_change(
    registry: &Registry,
    name: ModuleName,
    change: &ModuleChange,
    said: ChangeSaid,
) {
    let topic = match change.state {
        RecordedState::On => STARTED.name,
        RecordedState::Off => STOPPED.name,
    };
    let unchanged = if said.unchanged { UNCHANGED_BIT } else { 0 };
    let code = said.code.map_or(0, |code| name_head(code.as_str()));
    emit_words(
        registry,
        topic,
        &[
            u64::from(change.place),
            name_head(name.0),
            invocation_of(change.cause),
            change.at.0,
            change.cause.kind_number() | unchanged,
            code,
        ],
    );
}

/// Says the module at `place` waits, blocked, missing the capability the head of whose name
/// is `head`: `module.blocked`.
pub(crate) fn say_blocked(registry: &Registry, place: usize, head: u64) {
    emit_words(registry, BLOCKED.name, &[place_word(place), head]);
}

/// Says the module at `place`, blocked, was prepared again: `module.unblocked`.
pub(crate) fn say_unblocked(registry: &Registry, place: usize) {
    emit_words(registry, UNBLOCKED.name, &[place_word(place)]);
}

/// Says the switch-on of the module `name` at `place`, asked by `invocation` (0 for the
/// launch), failed with `code`: `module.start_failed`, with the head of the hash of the code.
pub(crate) fn say_start_failed(
    registry: &Registry,
    place: usize,
    name: ModuleName,
    invocation: u64,
    code: t3dd_base::ErrorCode,
) {
    emit(
        registry,
        START_FAILED.name,
        place_word(place),
        name,
        (invocation, name_head(code.as_str())),
    );
}

/// Says the switch-off of the module `name` at `place`, asked by `invocation`, was undone by a
/// switch-on before it was done: `module.stop_cancelled`.
pub(crate) fn say_stop_cancelled(
    registry: &Registry,
    place: usize,
    name: ModuleName,
    invocation: u64,
) {
    emit(
        registry,
        STOP_CANCELLED.name,
        place_word(place),
        name,
        (invocation, name_head(crate::codes::STOP_CANCELLED.as_str())),
    );
}

/// The code the head of whose hash is `head`, among the codes the registry knows: those of the
/// domain `module`, then those each command declares it answers, then those of the graphs and
/// of the participants of the scheduler, where a refusal of graphs most often comes from. A
/// walk of lists, at a command only; `None` for 0 or a code none of them holds.
fn code_named(registry: &Registry, head: u64) -> Option<&'static str> {
    if head == 0 {
        return None;
    }
    let declared = registry
        .decls()
        .flat_map(|decl| decl.errors.iter().copied());
    crate::codes::ALL
        .iter()
        .copied()
        .chain(declared)
        .chain(t3dd_tasks::graph_codes::ALL.iter().copied())
        .chain(t3dd_tasks::codes::ALL.iter().copied())
        .map(|code| code.as_str())
        .find(|code| name_head(code) == head)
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
    HostStatus {
        wanted_generation: wanted,
        generation_in_force: in_force,
        in_flight: recipe > in_force && recipe > refused,
        recipe_generation: recipe,
        refused_generation: refused,
        refused_code: code_named(registry, refused_head)
            .unwrap_or_default()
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
        drop_panicked: counts.drop_panicked.load(Acquire),
        threads_watched: counts.waiting_threads.load(Acquire),
        blocked,
    }
}

/// Says what a module left after its stop, kind by kind: `module.stop_left_over`.
pub(crate) fn say_left_over(registry: &Registry, place: usize, name: ModuleName, left: LeftOver) {
    let place = place_word(place);
    for (kind, count) in left.kinds() {
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        emit(
            registry,
            STOP_LEFT_OVER.name,
            place,
            name,
            (name_head(kind), count),
        );
    }
}

/// Fixed (format): the hexadecimal digits that write one byte of a load fingerprint.
const HEX_DIGITS_PER_BYTE: usize = 2;

#[t3dd_command::command_set]
mod set {
    use core::fmt::Write as _;

    use t3dd_base::ModuleName;
    use t3dd_command::codes::PERMISSION_DENIED;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::{HEX_DIGITS_PER_BYTE, board_of, invocation_number, invocation_of};
    use crate::codes::{ABSENT, REQUIRED, UNKNOWN};
    use crate::host::Switch;
    use crate::state::ModuleState;

    /// Fixed (format): the longest name of a module an argument gives, the longest name of the
    /// engine (`t3dd_base::NAME_MAX_BYTES`) in the width of a bound of length; the assertion
    /// makes the cast exact, at compile time.
    const NAME_ARG_MAX_BYTES: u32 = {
        assert!(t3dd_base::NAME_MAX_BYTES <= u32::MAX as usize);
        t3dd_base::NAME_MAX_BYTES as u32
    };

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
            place: u32::try_from(place).unwrap_or(u32::MAX),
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

    /// What a switch answers: the modules switched, in the order they will be, and the state of
    /// each.
    #[t3dd_command::command_result]
    #[reflect(name = "module.switched", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Switched {
        /// The modules, in the order of the switch.
        #[reflect(trusted)]
        pub modules: Vec<String>,
        /// The state of each, at its place: `starting` or `stopping`.
        #[reflect(trusted)]
        pub states: Vec<String>,
    }

    /// The names of `modules`.
    fn texts_of(modules: &[ModuleName]) -> Vec<String> {
        modules.iter().map(|name| name.0.to_owned()).collect()
    }

    /// Writes in `result` the modules a switch asked: done when there are some.
    fn answer(modules: &[ModuleName], on: bool, result: &mut Switched) -> Applied {
        result.modules = texts_of(modules);
        let state = if on {
            ModuleState::Starting
        } else {
            ModuleState::Stopping
        };
        result.states = vec![state.as_str().to_owned(); modules.len()];
        if modules.is_empty() {
            Applied::Unchanged
        } else {
            Applied::Done
        }
    }

    /// Switch a module on, with the modules it requires that are off.
    ///
    /// Accepted at the boundary of the main track: each module is prepared in the background,
    /// then installed, in the order of the start, at the service point that follows the end of
    /// its preparation; `module.started` says each. Answers the modules switched on, in order.
    /// A module whose switch needs the scope `admin` is refused for now, dry run included.
    #[command(
        name = "module.enable",
        effect = control,
        scope = global,
        errors(ABSENT, UNKNOWN, PERMISSION_DENIED),
        example(args = "{\"name\":\"scene\"}"),
    )]
    fn module_enable(
        args: &NameArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = invocation_number(ctx.site().invocation());
        let board = board_of(ctx.registry())?;
        let switch = Switch {
            on: true,
            cascade: false,
            dry_run: false,
            invocation,
        };
        Ok(answer(
            &board.request_by_command(&args.name, switch)?,
            switch.on,
            result,
        ))
    }

    /// The modules `module.enable` would switch on, in order.
    #[plan]
    fn module_enable_plan(args: &NameArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let board = board_of(ctx.registry())?;
        let switch = Switch {
            on: true,
            cascade: false,
            dry_run: true,
            invocation: 0,
        };
        let modules = board.request_by_command(&args.name, switch)?;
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

    /// Switch a module off; refused while a module switched on requires it, unless `cascade`.
    ///
    /// Accepted at the boundary of the main track: each module stops, in the reverse order of
    /// the start, at the service point that follows; what a stop leaves, the host removes and
    /// says (`module.stop_left_over`); `module.stopped` says each. Answers the modules switched
    /// off, in order. A module whose switch needs the scope `admin` is refused for now, dry run
    /// included.
    #[command(
        name = "module.disable",
        effect = control,
        scope = global,
        errors(ABSENT, UNKNOWN, REQUIRED, PERMISSION_DENIED),
        example(args = "{\"name\":\"scene\",\"cascade\":false}"),
    )]
    fn module_disable(
        args: &DisableArgs,
        result: &mut Switched,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let invocation = invocation_number(ctx.site().invocation());
        let board = board_of(ctx.registry())?;
        let switch = Switch {
            on: false,
            cascade: args.cascade,
            dry_run: false,
            invocation,
        };
        Ok(answer(
            &board.request_by_command(&args.name, switch)?,
            switch.on,
            result,
        ))
    }

    /// The modules `module.disable` would switch off, in order.
    #[plan]
    fn module_disable_plan(args: &DisableArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let board = board_of(ctx.registry())?;
        let switch = Switch {
            on: false,
            cascade: args.cascade,
            dry_run: true,
            invocation: 0,
        };
        let modules = board.request_by_command(&args.name, switch)?;
        Ok(Plan {
            summary: format!("{} modules would be switched off", modules.len()),
            changes: texts_of(&modules),
            ..Plan::default()
        })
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
        /// The drops of values the modules made that panicked as the host dropped them: each
        /// caught, the host going on, and said in the journal (`module.drop_panicked`).
        pub drop_panicked: u64,
        /// The threads of stopped modules still watched.
        pub threads_watched: u32,
        /// The modules waiting, blocked, with what they miss.
        pub blocked: Vec<BlockedEntry>,
    }

    /// The state of the host of the modules: generations, graphs in flight or refused, faults.
    ///
    /// The generations wanted and in force, whether a recipe of graphs is out, the last graphs
    /// refused with their code, the mode of authority waited, the lots that came without the
    /// host, the steps of modules past their share, the drops of values of modules that
    /// panicked, caught, the threads of stopped modules still watched, and each module blocked
    /// with the name of the capability it misses and the head of its hash, which
    /// `module.blocked` carries. Read without a lock on the frame path.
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

    /// The words of an event of the domain: the place of the module, its subject, then the
    /// words of the topic.
    #[t3dd_command::command_result]
    #[reflect(name = "module.event_words", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ModuleEventWords {
        /// The words.
        pub words: Vec<u64>,
    }

    /// A module was installed and runs.
    ///
    /// Its place, the head of the hash of its name, the number of the command that asked it
    /// (0 for the start of the host), the instant; then the kind of the cause in the low byte
    /// (0 `host_start`, 1 `command`, 2 `failure`, 3 `host_stop`), with bit 8 set when the
    /// state did not change (a switch-off undone: it was running); then 0.
    #[event_topic(name = "module.started")]
    pub type Started = ModuleEventWords;

    /// A module stopped.
    ///
    /// Its place, the head of the hash of its name, the number of the command that asked it
    /// (0 for none), the instant; then the kind of the cause in the low byte (0 `host_start`,
    /// 1 `command`, 2 `failure`, 3 `host_stop`), with bit 8 set when the state did not change
    /// (a switch-on undone or failed: it had not run); then the head of the hash of the code
    /// of the stop (`module.panicked`, `module.requirement_failed`, `module.start_cancelled`,
    /// the code of a failed switch-on), 0 for none.
    #[event_topic(name = "module.stopped")]
    pub type Stopped = ModuleEventWords;

    /// A module left something after its stop, which the host removed itself.
    ///
    /// Its place, the head of the hash of its name, the head of the hash of the kind
    /// (`resources`, `timer`, `thread_outlived_stop`) and the count.
    #[event_topic(name = "module.stop_left_over")]
    pub type StopLeftOver = ModuleEventWords;

    /// A module waits, blocked: what it needs to run is missing; the journal says why.
    ///
    /// Its place, then the head of the hash of the name of the capability it misses. The
    /// journal names the module, the capability and the reason in clear, with the command
    /// that asked the module on.
    #[event_topic(name = "module.blocked")]
    pub type Blocked = ModuleEventWords;

    /// A module that waited blocked was prepared again: it is installed as any switch-on.
    ///
    /// Its place alone.
    #[event_topic(name = "module.unblocked")]
    pub type Unblocked = ModuleEventWords;

    /// A switch-on of a module failed or was cancelled.
    ///
    /// Its preparation, its installation or its graphs failed, a module it requires failed, or
    /// a switch-off came first. Its place, the head of the hash of its name, the number of the
    /// command that asked the switch-on (0 for the launch) and the head of the hash of the code
    /// of the failure.
    #[event_topic(name = "module.start_failed")]
    pub type StartFailed = ModuleEventWords;

    /// A switch-off of a module was undone by a switch-on.
    ///
    /// The switch-on came before the switch-off was done: the module runs on. Its place, the
    /// head of the hash of its name, the number of the command that asked the switch-off and
    /// the head of the hash of the code `module.stop_cancelled`.
    #[event_topic(name = "module.stop_cancelled")]
    pub type StopCancelled = ModuleEventWords;
}
