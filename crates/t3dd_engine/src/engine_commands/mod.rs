//! The commands of the foundation (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md` §9): those
//! that read nothing of the conductor, inscribed in every host — a host without a track serves
//! them too —: `journal.*`, `memory.*`, `error.list`, `name.*`, `engine.info`, `engine.stop` and
//! `profiling.status`. What they read of the host is published with the registry at the start:
//! the facts of the machine ([`FoundationFacts`]), the table of the codes
//! ([`codes::CodeTable`]) and the request of the stop ([`StopAsk`]).

pub(crate) mod codes;
mod forms;
mod loading;
pub(crate) mod memory;
pub(crate) mod tracks;

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::{InstalledAllocator, MachineMemoryFacts};
use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{CommandError, InvocationId, Registry};
use t3dd_frame::conductor::ConductorStop;

use crate::service_only::LoopWaker;
use crate::settings::foundation::RoleChoice;

pub use set::markers;
pub(crate) use set::{LOADING_DONE, LOADING_OPENED, SET as FOUNDATION_SET};

// The names of the commands of the foundation that crates below it cite, held once by
// `t3dd_command::grammar::cited_below`: each is the name declared here.
t3dd_base::named_below! {
    set::JournalReadCommand::NAME => t3dd_command::grammar::cited_below::JOURNAL_READ,
    set::NameStatusCommand::NAME => t3dd_command::grammar::cited_below::NAME_STATUS,
    set::MemoryStatusCommand::NAME => t3dd_command::grammar::cited_below::MEMORY_STATUS,
    set::EngineLoadingStatusCommand::NAME => t3dd_command::grammar::cited_below::ENGINE_LOADING_STATUS,
}

/// The declaration of `engine.stop`: the command the registry gives a place of its own on its
/// way to node S2 (`RegistryBuilder::stop_command`).
pub(crate) const STOP_COMMAND: &t3dd_command::CommandDecl =
    <set::EngineStopCommand as t3dd_command::TypedCommand>::DECL;

/// What the commands of the foundation read of the host, fixed at its start.
pub(crate) struct FoundationFacts {
    /// The facts of the memory of the machine, each with how it was known.
    pub(crate) machine: MachineMemoryFacts,
    /// The global allocator the program installs, as `memory.allocator` shows it; none when
    /// that choice has no build on this target (mimalloc in WebAssembly, `mimalloc_v2` without
    /// its option).
    pub(crate) allocator: Option<InstalledAllocator>,
    /// The class of the device (`device.class`).
    pub(crate) device_class: String,
    /// The resolution of the clock (`clock.resolution_ns`).
    pub(crate) clock_resolution_ns: u64,
    /// The role the program plays (`engine.role`), resolved at the start.
    pub(crate) role: RoleChoice,
    /// The threads past which a copy of memory saturates (`memory.copy_saturation_threads`),
    /// 0 until the launch gives it or the host measures it: written by the measure of the host,
    /// read by `engine.info`.
    pub(crate) copy_saturation_threads: Arc<AtomicU64>,
}

impl FoundationFacts {
    /// The threads past which a copy of memory saturates, once given or measured.
    fn copy_saturation(&self) -> Option<u64> {
        Some(self.copy_saturation_threads.load(Ordering::Relaxed)).filter(|&threads| threads > 0)
    }
}

/// The options of the multiplayer a crate of the foundation declares, each with whether this
/// program is built with it (DEC-136).
const MULTIPLAYER_OPTIONS: &[(&str, bool)] = &[
    ("paired-tracks", t3dd_frame::PAIRED_TRACKS_BUILT),
    ("rollback", t3dd_ecs::ROLLBACK_BUILT),
    ("replication", t3dd_ecs::REPLICATION_BUILT),
];

/// What a program is made as (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/009-core-le-multijoueur-par-defaut-compo.md §3.12): a server for the role `server`; a game
/// in network for a role played with others, or a build with an option of the multiplayer; a
/// solo game otherwise.
fn composition(role: RoleChoice) -> &'static str {
    match role {
        RoleChoice::Server => "server",
        RoleChoice::Solo if !MULTIPLAYER_OPTIONS.iter().any(|(_, built)| *built) => "solo",
        _ => "network",
    }
}

/// The name of `role`, as its setting writes it.
fn role_name(role: RoleChoice) -> &'static str {
    use t3dd_reflect::Reflect as _;
    role.variant_rank()
        .and_then(|rank| role.type_desc().variants.get(rank))
        .map_or("", |variant| variant.name)
}

/// Fixed (format): the bit of the word of `StopAsk` raised while a stop is asked.
const ASKED: u8 = 1;
/// Fixed (format): the bit raised with `ASKED` when a panic asked the stop; it wins over an
/// asked one.
const ON_PANIC: u8 = 1 << 1;
/// Fixed (format): the bit raised once a panic asked the stop: `engine.stopped_on_panic` is told
/// once per run.
const PANIC_SAID: u8 = 1 << 2;

/// The request of the stop of a host, by `engine.stop`, on a panic or on a stop signal of the
/// system, with its cause: a host without a track takes it after the lot that served the call, or
/// once its loop is woken (a signal comes between two lots); a host with a conductor is told
/// through its conductor.
///
/// The request, its cause and whether a panic was told live in one word, so that each is asked,
/// and taken, in one step: a request that comes while a run ends belongs wholly to that run, or
/// wholly to the next, never half to each.
#[derive(Default)]
pub(crate) struct StopAsk {
    /// `ASKED`, `ON_PANIC`, `PANIC_SAID`.
    state: AtomicU8,
    /// How many runs of the conductor ended.
    #[cfg(any(unix, windows))]
    runs_ended: AtomicU64,
    conductor: OnceLock<ConductorStop>,
    /// The waker of the loop of a host without a track, which takes the request at its next lot.
    service_loop: OnceLock<Arc<LoopWaker>>,
    /// For the tests: what runs inside `end_of_run`, once the request of the run is taken.
    #[cfg(test)]
    during_end: OnceLock<fn(&StopAsk)>,
}

/// The cause the word `state` of a request carries: a panic once one asked it.
fn cause_of(state: u8) -> crate::ExitCause {
    if state & ON_PANIC == 0 {
        crate::ExitCause::Asked
    } else {
        crate::ExitCause::StoppedOnPanic
    }
}

impl StopAsk {
    /// Asks the stop for `cause`; false when it was asked already. A stop on a panic wins over
    /// an asked one: the cause stays the panic.
    pub(crate) fn ask(&self, cause: crate::ExitCause) -> bool {
        let bits = if cause == crate::ExitCause::StoppedOnPanic {
            ASKED | ON_PANIC
        } else {
            ASKED
        };
        self.raise(bits) & ASKED == 0
    }

    /// Whether a stop asked waits to be taken.
    #[cfg(any(unix, windows))]
    pub(crate) fn waits(&self) -> bool {
        self.state.load(Ordering::SeqCst) & ASKED != 0
    }

    /// How many runs of the conductor ended.
    #[cfg(any(unix, windows))]
    pub(crate) fn runs_ended(&self) -> u64 {
        self.runs_ended.load(Ordering::SeqCst)
    }

    /// Raises `bits` in one step, then tells the conductor, or wakes the loop of a host without
    /// a track; the word before. The request written, then the conductor read, a full fence
    /// between: with the fence of `follow_conductor` between its conductor given and its request
    /// read, either this read finds the conductor, or that read finds the request; a stop asked
    /// while the conductor is given is never lost to both. The loop of a host without a track
    /// looks at the request at its first run: a stop asked before its waker is given is taken
    /// there.
    fn raise(&self, bits: u8) -> u8 {
        let before = self.state.fetch_or(bits, Ordering::SeqCst);
        std::sync::atomic::fence(Ordering::SeqCst);
        if let Some(conductor) = self.conductor.get() {
            conductor.request();
        }
        if let Some(waker) = self.service_loop.get() {
            waker.wake();
        }
        before
    }

    /// Gives the waker of the loop of a host without a track: a stop asked from another thread
    /// than the loop's — a stop signal of the system — wakes it, and its next lot takes the
    /// request.
    pub(crate) fn follow_service_loop(&self, waker: Arc<LoopWaker>) {
        let _given = self.service_loop.set(waker);
    }

    /// Asks the stop on a panic; whether it is the first panic that asks it.
    fn ask_on_panic(&self) -> bool {
        self.raise(ASKED | ON_PANIC | PANIC_SAID) & PANIC_SAID == 0
    }

    /// The last run ended on a panic it told: a panic read by the stop that follows asks the
    /// stop on it, its cause already the panic, without telling it again.
    pub(crate) fn panic_said_by_the_run(&self) {
        let _before = self.state.fetch_or(PANIC_SAID, Ordering::SeqCst);
    }

    /// Takes the request: its cause, once after each stop asked.
    pub(crate) fn take(&self) -> Option<crate::ExitCause> {
        let before = self.state.fetch_and(!(ASKED | ON_PANIC), Ordering::AcqRel);
        (before & ASKED != 0).then(|| cause_of(before))
    }

    /// The end of a run of the conductor: the cause of its stop and whether a panic was told in
    /// it, and the request forgotten, its cause and the panic told with it, all in one step, so
    /// that the next run ends on its own stop and tells a panic of its own; a request that comes
    /// after the step stays whole for the next run.
    pub(crate) fn end_of_run(&self) -> (crate::ExitCause, bool) {
        // Before the request is taken: one that comes after it finds this run counted.
        #[cfg(any(unix, windows))]
        self.runs_ended.fetch_add(1, Ordering::SeqCst);
        let ended = self.state.swap(0, Ordering::SeqCst);
        #[cfg(test)]
        if let Some(during) = self.during_end.get() {
            during(self);
        }
        (cause_of(ended), ended & PANIC_SAID != 0)
    }

    /// Gives the request of the stop of the conductor: a stop asked from now on, or asked before,
    /// stops its loop.
    pub(crate) fn follow_conductor(&self, stop: ConductorStop) {
        let given = self.conductor.set(stop).is_ok();
        // The fence that answers the one of `ask`.
        std::sync::atomic::fence(Ordering::SeqCst);
        if given
            && self.state.load(Ordering::SeqCst) & ASKED != 0
            && let Some(conductor) = self.conductor.get()
        {
            conductor.request();
        }
    }
}

/// Where a panic that stops the engine came from (`engine.stopped_on_panic`, its first word).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanicSource {
    /// A node of the template of the step, or an exclusive node of the lot of service.
    TemplateNode,
    /// A system, under `task.panic.on_system = stop`.
    System,
    /// The frontier of a worker, under `task.panic.on_system = stop` (`task.worker_panicked`).
    Worker,
}

/// Fixed (format): the first word of `engine.stopped_on_panic` for a node of the template.
pub(crate) const FROM_A_TEMPLATE_NODE: u64 = 0;
/// Fixed (format): the first word of `engine.stopped_on_panic` for a system.
pub(crate) const FROM_A_SYSTEM: u64 = 1;
/// Fixed (format): the first word of `engine.stopped_on_panic` for a worker.
pub(crate) const FROM_A_WORKER: u64 = 2;

/// Fixed (format): the words a source gives `engine.stopped_on_panic` after the first: what
/// panicked, its place, the origin of the panic and the head of its message.
pub(crate) const PANIC_WORDS: usize = 4;

impl PanicSource {
    /// Its word in the event, and the name the journal gives it.
    const fn word_and_name(self) -> (u64, &'static str) {
        match self {
            Self::TemplateNode => (FROM_A_TEMPLATE_NODE, "template_node"),
            Self::System => (FROM_A_SYSTEM, "system"),
            Self::Worker => (FROM_A_WORKER, "worker"),
        }
    }
}

/// Fixed (format): the origin of a panic in the event, of the application.
pub(crate) const PANIC_OF_THE_APPLICATION: u64 = 0;
/// Fixed (format): the origin of a panic in the event, of the engine.
pub(crate) const PANIC_OF_THE_ENGINE: u64 = 1;

/// Fixed (test): the most events of `engine.stopped_on_panic` a test reads.
#[cfg(test)]
pub(crate) const PANICS_READ_AT_MOST: usize = 8;

/// Waits, bounded, until `done`, looking again after a short pause; past `within`, the test
/// fails, `what` naming what never came.
#[cfg(test)]
pub(crate) fn wait_until(mut done: impl FnMut() -> bool, what: &str, within: std::time::Duration) {
    assert!(
        t3dd_base::test_support::until_within(
            within,
            t3dd_base::test_support::TEST_PAUSE,
            &mut done
        ),
        "{what} within {within:?}"
    );
}

/// A worker of `scheduler` panics on a task of a frame (`a_worker_panics_in`).
#[cfg(test)]
pub(crate) fn a_worker_panics(scheduler: &t3dd_tasks::Scheduler, within: std::time::Duration) {
    a_worker_panics_in(t3dd_tasks::Band::Frame, scheduler, within);
}

/// A worker of `scheduler` panics, a task of `band` posted that panics; returns once the panic is
/// counted as one that stops the engine. Past `within`, the test fails.
#[cfg(test)]
pub(crate) fn a_worker_panics_in(
    band: t3dd_tasks::Band,
    scheduler: &t3dd_tasks::Scheduler,
    within: std::time::Duration,
) {
    let before = scheduler.stopping_worker_panic_count();
    let posted = scheduler.spawn_boxed(
        band,
        t3dd_tasks::TaskTraits::default(),
        Box::new(|_context| panic!("the trial panic of a worker")),
    );
    assert!(posted.is_ok(), "the task that panics is posted");
    wait_until(
        || scheduler.stopping_worker_panic_count() > before,
        "the worker panics",
        within,
    );
}

/// A panic stops the engine in order: the stop asked with the cause `StoppedOnPanic`; for the
/// first panic of a run only, the journal told and `engine.stopped_on_panic` told, with `source`
/// and `words` (`{what, place, origin, head of the message}`: for a node, the head of the hash of
/// its name, no place, its origin, no message; for a worker, its family, its place, the origin
/// and the head of the message). After a panic only: it may allocate.
pub(crate) fn stop_on_panic(commands: &Registry, source: PanicSource, words: [u64; PANIC_WORDS]) {
    let Some(ask) = t3dd_command::published::<StopAsk>(commands) else {
        return;
    };
    if !ask.ask_on_panic() {
        return;
    }
    let (word, name) = source.word_and_name();
    t3dd_journal::journal!(
        error,
        crate::CHANNEL,
        "a panic stops the engine in order, from the {}: {}, place {}, origin {}",
        name,
        words[0],
        words[1],
        words[2]
    );
    if let Some(topic) = commands.topic(set::STOPPED_ON_PANIC.name) {
        let _told = commands.emit(
            topic,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [word, words[0], words[1], words[2], words[3], 0],
        );
    }
}

/// A state the start publishes, or the refusal that says it is missing.
fn state<'a, T: 'static>(
    registry: &'a Registry,
    what: &'static str,
) -> Result<&'a T, CommandError> {
    t3dd_command::published::<T>(registry).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!("this host publishes no {what}", what = what),
        )
    })
}

#[t3dd_command::command_set(markers)]
mod set {
    use core::fmt::Write as _;

    use t3dd_alloc::FactOrigin;
    use t3dd_base::{RawHandle, TickIndex};
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoArgs, ObserveCtx,
        Plan, codes as command_codes,
    };
    use t3dd_journal::{
        JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSink, SubjectFilter,
    };
    use t3dd_settings::commands::SettingsService;
    use t3dd_settings::commands::forms::{FactArg, FactSimulateArgs};
    use t3dd_settings::fact_names::{
        CPU_CACHE_LINE_BYTES, MEMORY_ALLOWED_BYTES, MEMORY_PAGE_BYTES, MEMORY_PRESSURE,
        MEMORY_TOTAL_BYTES,
    };

    use super::codes::CodeTable;
    use super::forms::{
        EngineInfoResult, EngineStopArgs, EngineStopResult, ErrorCodeEntry, ErrorListArgs,
        ErrorListResult, JournalChannelEntry, JournalChannelList, JournalClearResult, JournalLine,
        JournalReadArgs, JournalReadResult, MemoryFactEntry, MemoryInfoResult,
        MemoryPressureResult, MemoryStatusResult, MemoryTagEntry, MemoryTagList, MemoryTagListArgs,
        NameEntry, NameGetArgs, NameGetResult, NameStatusResult, ProfilingStatusResult,
    };
    use super::loading::{LoadingOpenArgs, LoadingOpenResult, LoadingStatusResult};
    use super::memory::{
        MemoryArenaList, MemoryPoolList, MemoryPoolListArgs, MemoryPressureSimulateArgs,
        MemoryPressureSimulateResult, MemoryTrimArgs, MemoryTrimResult, TrimWork,
    };
    use super::{FoundationFacts, MULTIPLAYER_OPTIONS, StopAsk, composition, role_name, state};
    use t3dd_module::commands::board_of;

    /// What a read of the history gives, as lines.
    struct Lines(Vec<JournalLine>);

    impl JournalSink for Lines {
        fn record(&mut self, entry: &JournalEntry<'_>) {
            let mut text = String::new();
            let _written = entry.write_line(&mut text);
            self.0.push(JournalLine {
                sequence: entry.sequence(),
                gap: false,
                text,
            });
        }

        fn gap(&mut self, gap: &JournalGap) {
            let mut text = String::new();
            let _written = gap.write_line(&mut text);
            self.0.push(JournalLine {
                sequence: gap.sequence(),
                gap: true,
                text,
            });
        }
    }

    /// An argument refused, said by its name.
    fn invalid(what: &'static str) -> CommandError {
        CommandError::new(
            command_codes::INVALID_ARGUMENTS,
            t3dd_base::message!("{what}", what = what),
        )
    }

    /// Read the history of the journal: records formatted, their numbers, the gaps.
    ///
    /// Reads after `after`, or from the mark of reading; keeps the level, the channel, the
    /// subject (a handle, by its raw bits: its index below, its generation above) or the step
    /// asked. Without a lock shared with the frame.
    #[command(
        name = "journal.read",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::INVALID_ARGUMENTS),
        example(args = r#"{"level": "warn", "limit": 20}"#),
    )]
    fn journal_read(
        args: &JournalReadArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<JournalReadResult, CommandError> {
        let level = match args.level.as_deref() {
            None => JournalLevel::Trace,
            Some(text) => JournalLevel::from_text(text)
                .ok_or_else(|| invalid("the level is one of trace, debug, info, warn and error"))?,
        };
        let subject = match (args.subject, args.tick) {
            (Some(_), Some(_)) => return Err(invalid("a subject or a step, not both")),
            (Some(bits), None) => Some(SubjectFilter::Handle(
                RawHandle::from_word(bits)
                    .ok_or_else(|| invalid("a handle has a generation above zero"))?,
            )),
            (None, Some(tick)) => Some(SubjectFilter::Tick(TickIndex(tick))),
            (None, None) => None,
        };
        let filter = JournalFilter {
            level,
            channel: args.channel.as_deref(),
            subject,
            limit: args.limit.map_or(usize::MAX, |limit| {
                usize::try_from(limit).unwrap_or(usize::MAX)
            }),
        };
        let mut lines = Lines(Vec::new());
        let read = t3dd_journal::read_after(
            args.after.unwrap_or_else(t3dd_journal::read_mark),
            &filter,
            &mut lines,
        );
        Ok(JournalReadResult {
            lines: lines.0,
            last: read.last,
            missed: read.missed,
        })
    }

    /// List the channels of the journal: each with its level in force and its module.
    #[command(
        name = "journal.channel.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn journal_channel_list(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<JournalChannelList, CommandError> {
        Ok(JournalChannelList {
            channels: t3dd_journal::channels()
                .iter()
                .map(|channel| JournalChannelEntry {
                    name: channel.name().to_owned(),
                    level: channel.level().as_str().to_owned(),
                    module: channel.module().0.to_owned(),
                })
                .collect(),
        })
    }

    /// Move the mark of reading of the journal to its newest record; nothing is erased.
    ///
    /// `journal.read` without `after` then starts from this mark; a read after a number still
    /// finds what the history holds, and the numbers go on.
    #[command(
        name = "journal.clear",
        effect = control,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn journal_clear(
        _args: &NoArgs,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<JournalClearResult, CommandError> {
        Ok(JournalClearResult {
            mark: t3dd_journal::clear(),
        })
    }

    /// What `journal.clear` would move.
    #[plan]
    fn journal_clear_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: format!(
                "the mark of reading moves to the record {}; nothing is erased",
                t3dd_journal::newest_sequence()
            ),
            ..Plan::default()
        })
    }

    /// List the error codes of the host: each with its description and its owner.
    ///
    /// Every code of the foundation and of the modules present, sorted by text; `domain` keeps
    /// one domain. The version changes when a code is added or removed.
    #[command(
        name = "error.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = r#"{"domain": "memory"}"#),
    )]
    fn error_list(
        args: &ErrorListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ErrorListResult, CommandError> {
        let table = state::<CodeTable>(ctx.registry(), "table of error codes")?;
        Ok(ErrorListResult {
            codes: table
                .entries()
                .iter()
                .filter(|entry| {
                    args.domain
                        .as_deref()
                        .is_none_or(|domain| entry.code.domain() == domain)
                })
                .map(|entry| ErrorCodeEntry {
                    code: entry.code.as_str().to_owned(),
                    about: entry.about.clone(),
                    owner: entry.owner.name().to_owned(),
                })
                .collect(),
            version: table.version().to_owned(),
        })
    }

    /// State of the table of names: names interned, the bytes of their texts, its shards.
    #[command(
        name = "name.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn name_status(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<NameStatusResult, CommandError> {
        let status = t3dd_collections::name_status();
        Ok(NameStatusResult {
            names: status.names,
            text_bytes: status.text_bytes,
            shards: status.shards,
        })
    }

    /// Read names: the text of each identifier, the identifier of each text.
    ///
    /// Never interns a name: a text never interned answers `interned: false`.
    #[command(
        name = "name.get",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::INVALID_ARGUMENTS),
        example(args = r#"{"texts": ["main"]}"#),
    )]
    fn name_get(args: &NameGetArgs, _ctx: &ObserveCtx<'_>) -> Result<NameGetResult, CommandError> {
        if args.ids.is_empty() == args.texts.is_empty() {
            return Err(invalid("identifiers or texts, one of the two"));
        }
        let by_id = args.ids.iter().map(|&raw| {
            let text = t3dd_collections::NameId::from_raw(raw).map(|id| id.text().to_owned());
            NameEntry {
                id: Some(raw),
                interned: text.is_some(),
                text,
            }
        });
        let by_text = args.texts.iter().map(|text| {
            let id = t3dd_collections::find_name(text).map(t3dd_collections::NameId::raw);
            NameEntry {
                id,
                interned: id.is_some(),
                text: Some(text.clone()),
            }
        });
        Ok(NameGetResult {
            names: by_id.chain(by_text).collect(),
        })
    }

    /// State of the profiling: the instrumentation compiled, its mode, the profiler connected.
    #[command(
        name = "profiling.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn profiling_status(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<ProfilingStatusResult, CommandError> {
        Ok(ProfilingStatusResult {
            instrumented: t3dd_profiling::INSTRUMENTED,
            mode: t3dd_profiling::INSTRUMENTATION_MODE.label().to_owned(),
            connected: t3dd_profiling::is_profiler_connected(),
            port: u32::from(t3dd_profiling::TRACY_FIRST_PORT),
            protocol: t3dd_profiling::TRACY_RELEASE.to_owned(),
        })
    }

    /// One fact of the memory of the machine, with how it was known.
    fn fact(name: &str, value: Option<u64>, origin: FactOrigin) -> MemoryFactEntry {
        let (origin, reason) = match origin {
            FactOrigin::Read => ("read", ""),
            FactOrigin::Fallback { reason } | FactOrigin::NoReading { reason } => {
                ("fallback", reason)
            }
            FactOrigin::Given => ("given", ""),
        };
        MemoryFactEntry {
            name: name.to_owned(),
            value,
            origin: origin.to_owned(),
            reason: reason.to_owned(),
        }
    }

    /// State of the memory: resident, held under the tags, the facts of the machine.
    ///
    /// The resident memory, the bytes the tags explain and the rest; each fact of the machine,
    /// read, taken by default (and why) or given; the footprint, unavailable, with its reason.
    #[command(
        name = "memory.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn memory_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryStatusResult, CommandError> {
        let facts = state::<FoundationFacts>(ctx.registry(), "facts of the machine")?;
        let status = t3dd_alloc::memory_status(&facts.machine);
        let machine = &status.facts;
        let mut warning = String::new();
        if let Some(larger) = status.cache_line_warning {
            let _written = write!(warning, "{larger}");
        }
        Ok(MemoryStatusResult {
            resident_bytes: status.resident_bytes,
            tagged_bytes: status.tagged_bytes,
            untagged_bytes: status.untagged_bytes,
            facts: vec![
                fact(
                    MEMORY_PAGE_BYTES,
                    Some(u64::from(machine.page_bytes)),
                    machine.how_read.page,
                ),
                fact(
                    CPU_CACHE_LINE_BYTES,
                    machine.cache_line_bytes.map(u64::from),
                    machine.how_read.cache_line,
                ),
                fact(
                    MEMORY_TOTAL_BYTES,
                    machine.total_bytes,
                    machine.how_read.total,
                ),
                fact(
                    MEMORY_ALLOWED_BYTES,
                    Some(machine.allowed_bytes),
                    machine.how_read.allowed,
                ),
            ],
            cache_line_warning: warning,
            footprint_unavailable: status.footprint_unavailable.to_owned(),
        })
    }

    /// The global allocator: its name, its version and its statistics.
    ///
    /// Where its readings are not taken, their absence and why
    /// (`memory.allocator_readings_unavailable`).
    #[command(
        name = "memory.info",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn memory_info(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<MemoryInfoResult, CommandError> {
        let facts = state::<FoundationFacts>(ctx.registry(), "facts of the machine")?;
        let installed = facts.allocator.ok_or_else(|| {
            CommandError::new(
                command_codes::UNAVAILABLE,
                t3dd_base::message!(t3dd_base::joined_text!(
                    "the allocator ",
                    crate::settings::memory::MemorySettings::ALLOCATOR_NAME,
                    " chooses has no build on this target"
                )),
            )
        })?;
        let info = t3dd_alloc::allocator_info(installed);
        let mut unavailable = String::new();
        if let Some(why) = info.readings_unavailable {
            let _written = write!(unavailable, "{why}");
        }
        Ok(MemoryInfoResult {
            allocator: info.installed.name().to_owned(),
            version: info.version,
            stats_json: info.stats_json.unwrap_or_default(),
            readings_unavailable: unavailable,
        })
    }

    /// List the tags of the memory: the bytes held, the most held, the blocks of each.
    #[command(
        name = "memory.tag.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn memory_tag_list(
        args: &MemoryTagListArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryTagList, CommandError> {
        Ok(MemoryTagList {
            tags: t3dd_alloc::accounts()
                .filter(|stats| {
                    args.module.as_deref().is_none_or(|module| {
                        stats
                            .name
                            .split_once('.')
                            .is_some_and(|(owner, _)| owner == module)
                    })
                })
                .map(|stats| MemoryTagEntry {
                    name: stats.name.to_owned(),
                    reserved_bytes: stats.reserved_bytes,
                    high_water_bytes: stats.high_water_bytes,
                    blocks: stats.blocks,
                })
                .collect(),
        })
    }

    /// The pressure of the memory: the level in force, the level read, the level simulated.
    #[command(
        name = "memory.pressure.get",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn memory_pressure_get(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryPressureResult, CommandError> {
        let (read, simulated) = t3dd_alloc::pressure_parts();
        Ok(MemoryPressureResult {
            level: simulated.unwrap_or(read).as_str().to_owned(),
            read: read.as_str().to_owned(),
            simulated: simulated
                .map(|level| level.as_str().to_owned())
                .unwrap_or_default(),
        })
    }

    /// List the arenas of the workers: for each, its size, its high water, its resets.
    ///
    /// Each worker publishes its counts at the end of a stage and at its rest, when one changed:
    /// the list never waits for a worker.
    #[command(
        name = "memory.arena.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn memory_arena_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryArenaList, CommandError> {
        super::memory::arena_list(ctx.registry())
    }

    /// List the pools alive: for each, its capacity, its blocks, its values, its growths.
    ///
    /// Also its tag, its generations used up and what it does when full. The values are those of
    /// the last time its owner published them, at its service point; `tag` keeps one tag.
    #[command(
        name = "memory.pool.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn memory_pool_list(
        args: &MemoryPoolListArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<MemoryPoolList, CommandError> {
        Ok(super::memory::pool_list(args.tag.as_deref()))
    }

    /// Give back the memory kept for reuse: bytes given back, owner by owner.
    ///
    /// A job: it answers once the trim is done, and no lot of service waits for it. The world and
    /// the modules are trimmed by the next lots of service; the arenas, by each worker at its next
    /// stage or rest. No value and no object is lost: only empty blocks, room kept and caches
    /// their owner makes again. `scope` is `arenas`, `pools`, `buffers`, `all` or `allocator`,
    /// which adds what the global allocator keeps and is refused while `memory.release.on` is
    /// `never`. In a host without a track, `parts` says what has no object.
    #[command(
        name = "memory.trim",
        effect = control,
        phase = background,
        scope = global,
        errors(t3dd_alloc::codes::RELEASE_UNAVAILABLE, t3dd_command::codes::UNAVAILABLE),
        example(args = r#"{"scope": "all"}"#),
    )]
    fn memory_trim(
        args: &MemoryTrimArgs,
        out: &mut MemoryTrimResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let job = ctx.job();
        let work = ctx.state(|registry| TrimWork::start(registry, args, job))?;
        match work.answer()? {
            Some(result) => {
                *out = result;
                Ok(JobStep::Done)
            }
            None => {
                // Woken by the answer: one that came since `answer` is a wake kept.
                ctx.sleep();
                Ok(JobStep::Continue)
            }
        }
    }

    /// What `memory.trim` would give back; nothing is freed.
    #[plan]
    fn memory_trim_plan(args: &MemoryTrimArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        super::memory::trim_plan(ctx.registry(), args)
    }

    /// The fact `memory.pressure` at the level asked, as `setting.fact.simulate` takes it; none
    /// for `none`.
    fn simulated_fact(args: &MemoryPressureSimulateArgs) -> Result<Option<FactArg>, CommandError> {
        let level = args
            .level
            .ok_or_else(|| invalid("`level` is one of none, normal, warning and critical"))?;
        Ok(level.level().map(|level| FactArg {
            name: MEMORY_PRESSURE.to_owned(),
            value: level.as_str().to_owned(),
        }))
    }

    /// Whether the call must be confirmed: the rule of `setting.fact.simulate` and
    /// `setting.fact.clear` on the same fact.
    fn pressure_simulate_check(
        commands: &t3dd_command::Registry,
        args: &MemoryPressureSimulateArgs,
        grants: t3dd_command::Grants,
    ) -> Result<bool, CommandError> {
        match simulated_fact(args)? {
            Some(fact) => t3dd_settings::commands::fact_simulate_check(
                commands,
                &FactSimulateArgs {
                    facts: vec![fact],
                    ..FactSimulateArgs::default()
                },
                grants,
            ),
            None => t3dd_settings::commands::fact_clear_check(
                commands,
                &t3dd_settings::commands::forms::FactClearArgs {
                    names: vec![MEMORY_PRESSURE.to_owned()],
                },
                grants,
            ),
        }
    }

    /// Simulate a level of memory pressure, or give the reading back with `none` (development).
    ///
    /// `setting.fact.simulate` on the fact `memory.pressure`, by a shorter name: one simulated
    /// value, which the trims, the modules and the settings all see. `previous` is the level to
    /// give to come back.
    #[command(
        name = "memory.pressure.simulate",
        effect = control,
        undone_by = result,
        scope = global,
        checked_by = pressure_simulate_check,
        errors(
            t3dd_settings::codes::FACT_UNKNOWN,
            t3dd_settings::codes::ARGUMENT_INVALID,
            t3dd_settings::codes::OUT_OF_RANGE,
            t3dd_command::codes::UNAVAILABLE,
        ),
        example(args = r#"{"level": "warning"}"#),
    )]
    fn memory_pressure_simulate(
        args: &MemoryPressureSimulateArgs,
        result: &mut MemoryPressureSimulateResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let fact = simulated_fact(args)?;
        let call = ctx.site().invocation();
        let commands = ctx.site().registry();
        let (_read, before) = t3dd_alloc::pressure_parts();
        ctx.with_module_state::<SettingsService, _>(|service| match &fact {
            Some(fact) => t3dd_settings::commands::simulate_facts(
                service,
                call,
                commands,
                core::slice::from_ref(fact),
            ),
            None => t3dd_settings::commands::clear_facts(
                service,
                call,
                commands,
                &[MEMORY_PRESSURE.to_owned()],
            ),
        })
        .map_err(|_| {
            CommandError::new(
                command_codes::UNAVAILABLE,
                t3dd_base::message!("the settings service is not lent to this call"),
            )
        })??;
        let (_read, now) = t3dd_alloc::pressure_parts();
        *result = MemoryPressureSimulateResult {
            level: t3dd_alloc::pressure().as_str().to_owned(),
            previous: super::memory::simulated_name(before),
        };
        if before == now {
            return Ok(Applied::Unchanged);
        }
        // The level simulated before, or the reading of the system given back.
        ctx.site().undone_by(
            MemoryPressureSimulateCommand::NAME,
            &MemoryPressureSimulateArgs {
                level: Some(super::memory::MemoryPressureChoice::of(before)),
            },
        );
        Ok(Applied::Done)
    }

    /// The level simulated, and the settings that read it.
    #[plan]
    fn memory_pressure_simulate_plan(
        args: &MemoryPressureSimulateArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        match simulated_fact(args)? {
            Some(fact) => {
                t3dd_settings::commands::simulate_facts_plan(ctx, core::slice::from_ref(&fact))
            }
            None => t3dd_settings::commands::clear_facts_plan(ctx, &[MEMORY_PRESSURE.to_owned()]),
        }
    }

    /// The engine: its version, the host, the platform, the build, the modules, the seed.
    ///
    /// Also the facts the facade publishes: whether a caller may wait, the class of the device,
    /// the resolution of the clock, the threads past which a copy saturates once measured; and
    /// the role the program plays, what it is made as, the options of the multiplayer it is
    /// built with.
    #[command(
        name = "engine.info",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn engine_info(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<EngineInfoResult, CommandError> {
        let registry = ctx.registry();
        let facts = state::<FoundationFacts>(registry, "facts of the machine")?;
        let host = registry.host();
        Ok(EngineInfoResult {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            host: host.kind.as_str().to_owned(),
            profile: host.profile.as_str().to_owned(),
            capabilities: registry.capabilities().words().map(str::to_owned).collect(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            instrumented: t3dd_profiling::INSTRUMENTED,
            allocator: facts
                .allocator
                .map(|installed| installed.name().to_owned())
                .unwrap_or_default(),
            modules: registry.modules().map(str::to_owned).collect(),
            session_seed: host.session_seed.0,
            caller_may_wait: host.caller_may_wait,
            device_class: facts.device_class.clone(),
            clock_resolution_ns: facts.clock_resolution_ns,
            role: role_name(facts.role).to_owned(),
            composition: composition(facts.role).to_owned(),
            multiplayer_options: MULTIPLAYER_OPTIONS
                .iter()
                .filter(|(_, built)| *built)
                .map(|(option, _)| (*option).to_owned())
                .collect(),
            copy_saturation_threads: facts.copy_saturation(),
        })
    }

    /// Stop the engine in order: the modules in the reverse order of the start, then the host.
    ///
    /// A host without a track stops once the lot that served the call ends; a host with a
    /// conductor once its loop took back every lot. The copy of the changes not saved before
    /// the stop comes with the modules that keep such work: until one does, `discard_unsaved`
    /// is without effect.
    #[command(
        name = "engine.stop",
        effect = control,
        no_way_back(reason = "what the engine held in memory"),
        scope = global,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn engine_stop(
        _args: &EngineStopArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<EngineStopResult, CommandError> {
        let ask = state::<StopAsk>(ctx.registry(), "request of the stop")?;
        Ok(EngineStopResult {
            asked: ask.ask(crate::ExitCause::Asked),
        })
    }

    /// What `engine.stop` would stop.
    #[plan]
    fn engine_stop_plan(
        _args: &EngineStopArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let modules: Vec<&str> = ctx.registry().modules().collect();
        Ok(Plan {
            summary: String::from("the engine stops in order"),
            changes: modules
                .iter()
                .rev()
                .map(|module| format!("the module {module} stops"))
                .collect(),
            ..Plan::default()
        })
    }

    /// A panic stopped the engine in order: told once, before the stop.
    ///
    /// Where it came from (0 a node of the template of the step or an exclusive node of the
    /// lot of service, 1 a system under `task.panic.on_system = stop`, 2 the frontier of a
    /// worker under the same setting); then, for a node, the head of the hash of its name, 0,
    /// its origin (0 the application, 1 the engine) and 0; for a worker, its family (0 frame,
    /// 1 service), its place, the origin of the panic and the head of the hash of its message;
    /// then 0. The journal says it in clear, at the level `error`.
    #[event_topic(name = "engine.stopped_on_panic")]
    pub type StoppedOnPanic;

    /// Say the window of loading, the modules that hold it and the depots of loading.
    ///
    /// The window: its number, open or closed, since when. A window closes once every module that
    /// holds it said it done; it never closes on a timer.
    /// `holds` names who holds it now, with the last window each said done and the count it says
    /// it waits for; `depots` gives, for each depot, its posters, its taker, the values waiting
    /// and the refusals counted.
    #[command(
        name = "engine.loading.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(t3dd_command::codes::UNAVAILABLE),
        example(args = "{}"),
    )]
    fn engine_loading_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<LoadingStatusResult, CommandError> {
        let board = board_of(ctx.registry())?;
        Ok(LoadingStatusResult::of(&board.loading_report()))
    }

    /// Open a window of loading, as a module opens one at the loading of a level.
    ///
    /// `reason` says why, in the journal; `kind` is `loading_screen` (the default: no track
    /// plays) or `in_play` (a progressive loading while the game plays). The window closes once
    /// every module that holds it said it done; `engine.loading_opened` says it open and
    /// `engine.loading_done` says it closed. Refused while a window is open
    /// (`engine.loading_already_open`).
    #[command(
        name = "engine.loading.open",
        effect = control,
        scope = global,
        errors(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_module::codes::loading::LOADING_ALREADY_OPEN,
        ),
        example(args = "{\"reason\":\"the level loads\",\"kind\":\"loading_screen\"}"),
    )]
    fn engine_loading_open(
        args: &LoadingOpenArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<LoadingOpenResult, CommandError> {
        let board = board_of(ctx.registry())?;
        let epoch = board.open_loading(&args.reason, args.kind.unwrap_or_default())?;
        Ok(LoadingOpenResult { epoch })
    }

    /// What `engine.loading.open` would open.
    #[plan]
    fn engine_loading_open_plan(
        args: &LoadingOpenArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let board = board_of(ctx.registry())?;
        let summary = match board.loading_phase() {
            // The refusal of the call itself, with its code.
            t3dd_module::LoadingPhase::Open { epoch } => {
                return Err(t3dd_module::loading::already_open(epoch).into());
            }
            t3dd_module::LoadingPhase::Closed { epoch } => format!(
                "the window of loading {} opens, of the kind {}, for: {}",
                epoch.saturating_add(1),
                args.kind.unwrap_or_default().name(),
                args.reason
            ),
        };
        Ok(Plan {
            summary,
            ..Plan::default()
        })
    }

    /// A window of loading opened, or is said late.
    ///
    /// Its number; 1 when it is said late — open past `engine.loading.warn_after_ms`, said once,
    /// the journal naming the modules that hold it —, 0 when it opened; its kind (0 the screen of
    /// loading, 1 in play); then 0.
    #[event_topic(name = "engine.loading_opened")]
    pub type LoadingOpened;

    /// A window of loading closed: every module that held it said it done.
    ///
    /// Its number; the milliseconds it lasted; then 0.
    #[event_topic(name = "engine.loading_done")]
    pub type LoadingDone;

    /// Memory was given back, asked by `memory.trim` or set off by the memory pressure.
    ///
    /// The scope (0 the arenas, 1 the pools, 2 the buffers, 3 all, 4 with the allocator); the
    /// bytes given back; the owners that answered; then 0.
    #[event_topic(name = "memory.trimmed")]
    pub type MemoryTrimmed;

    /// The memory pressure in force changed.
    ///
    /// The level now, then the one before (0 normal, 1 warning, 2 critical); 1 when the level is
    /// simulated; then 0.
    #[event_topic(name = "memory.pressure.changed")]
    pub type MemoryPressureChanged;
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::{ASKED, StopAsk};
    use crate::ExitCause;

    /// A stop on a panic asked while a run ends, once the cause of that run is taken, belongs to
    /// the next run: neither erased nor changed into a stop asked; the next run ends on it, in
    /// failure.
    #[test]
    fn a_stop_on_a_panic_asked_during_the_end_of_a_run_is_kept_for_the_next() {
        let ask = StopAsk::default();
        if ask
            .during_end
            .set(|ask| {
                let _first = ask.ask_on_panic();
            })
            .is_err()
        {
            panic!("the hook of the end of a run is set once");
        }
        assert!(ask.ask(ExitCause::Asked), "the first stop is asked");
        assert_eq!(
            ask.end_of_run(),
            (ExitCause::Asked, false),
            "the run ends on its own stop, no panic told in it"
        );
        assert!(
            ask.state.load(Ordering::Acquire) & ASKED != 0,
            "the stop on the panic asked during the end is kept"
        );
        assert_eq!(
            ask.end_of_run(),
            (ExitCause::StoppedOnPanic, true),
            "the next run ends on the panic, in failure, told in it"
        );
    }
}

/// The public names of the commands of the foundation, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 19] = [
        "engine.info",
        "engine.loading.open",
        "engine.loading.status",
        "engine.stop",
        "error.list",
        "journal.channel.list",
        "journal.clear",
        "journal.read",
        "memory.arena.list",
        "memory.info",
        "memory.pool.list",
        "memory.pressure.get",
        "memory.pressure.simulate",
        "memory.status",
        "memory.tag.list",
        "memory.trim",
        "name.get",
        "name.status",
        "profiling.status",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
