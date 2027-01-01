//! The federation of a provider outside the host (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1 part
//! B): a program the host does not link (the tooling of the repository, the tool `t3dd`) offers
//! its commands; the host inscribes them after its freeze, in a new generation of its catalogue,
//! and serves each call of one as a job of its own, whose answer comes back through a transport
//! (`ProviderTransport`) that another crate implements, outside the foundation.
//!
//! - **The declaration** (`Registry::declare_provider`): a name, its domains (domains of the tool
//!   or of the tooling, taken by no command of the host nor by another provider), its transport
//!   and its wake. Nothing is launched: the provider is off until `command.provider.enable`.
//! - **The inscription**: the catalogue the provider writes, read through the transport, its
//!   entries in the domains of the provider kept as they are, the others skipped and counted;
//!   the table of the federated names gives each name a rank it keeps the life of the registry
//!   (its `CommandId` is the number of the commands of the host plus that rank); the catalogue of
//!   today, merged once per generation, is published by an exchange of a pointer and read by the
//!   surfaces (`Registry::catalog`, `describe`).
//! - **A call** of a federated command is a job, whatever its class: its first step hands it to
//!   the transport and parks; the answer (`ProviderReply::answer`) is put in the case of the place
//!   of the job, a mark in a bounded mailbox, and the wake of the provider called; the pass of
//!   service (`Registry::service_providers`) takes the job up, whose second step relays the
//!   envelope the provider wrote. The lines of events of the provider move `job.progress`, its
//!   ratio drawn from the pairs of the tooling (`grammar::PROGRESS_PAIRS`).
//! - **Nothing waits**: no thread is made here; the transport waits on its own, outside the
//!   foundation (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
//!
//! Under the option `federation` only: a shipped game holds nothing of it.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, Weak};

use serde_json::Value;
use t3dd_base::sync::{MutexThroughPoison, RwLockThroughPoison};
use t3dd_base::{BuiltDetail, RawHandle, TrackId};
use t3dd_collections::{BoundedQueue, ContentHash, NameId, SeededMap, SeededSet, intern};
use t3dd_reflect::Reflect;

use crate::catalog::{self, Catalog, CatalogCommand};
use crate::codes;
use crate::decl::{CommandDecl, CommandId, Effect, Entry, JobStep, Phase, Plan, Scope};
use crate::envelope::{Envelope, Status, WrittenEnvelope};
use crate::error::{BUILT, CommandError};
use crate::grammar::{PROGRESS_PAIRS, check_command_name, domain_of, is_tool_domain};
use crate::ids::{InvocationId, JobId, SourceId};
use crate::registry::{Registry, ServiceWaker};
use crate::search::MoreDocuments;
use crate::settings::names;

/// The marker of the option, kept in the program that takes it (`core::hint::black_box`) and
/// never in one that does not: what proves a shipped game holds nothing of the federation.
const MARKER: &str = "t3dd-option:t3dd_command:federation";

// --- The interface of a transport --------------------------------------------------------

/// What carries the calls of the host to a provider outside it and its answers back: a program
/// launched and stopped, its output read (implemented outside the foundation, by the crate of
/// the transport of processes, and by a stand-in in the tests). None of its functions waits:
/// each hands its request to the thread of the transport and returns; the answer comes through
/// `reply`. None calls the registry back on the thread that called it: the registry calls
/// `call`, `read_catalog` and `close` under the lock of the hand over of the provider, which is
/// not reentrant (an answer given at once through `reply` is allowed: it takes another lock). A
/// reply let go without its answer answers by itself (`ProviderReply`).
pub trait ProviderTransport: Send + Sync {
    /// Reads the catalogue of the provider (`t3dd.catalog.v1`), at most `read.most_bytes`.
    fn read_catalog(&self, read: ProviderRead, reply: ProviderReply);
    /// Hands one call to the provider; the lines of events it says on the way go to
    /// `ProviderReply::event`, its envelope to `ProviderReply::answer`.
    fn call(&self, call: ProviderCall, reply: ProviderReply);
    /// Cancels the call `call`: skipped while it waits in the queue of the transport
    /// (`Cancelled { started: false }`), its tree of processes stopped in flight
    /// (`Cancelled { started: true }`); nothing for a call it does not know (ended already).
    fn cancel(&self, call: ProviderCallId);
    /// Stops every call it holds, each answered; a later call or reading starts again.
    fn close(&self);
    /// Stops every call it holds, as `close` does, then waits until the tree of processes of each
    /// is stopped and reaped. What `Registry::close_providers` calls when the program stops, the
    /// provider marked closed before, so that the federation refuses every later call or reading
    /// whatever the transport (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1). By default, `close`: a transport that holds no
    /// process has nothing to wait for.
    fn close_and_wait(&self) {
        self.close();
    }
}

/// A reading of the catalogue of a provider.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProviderRead {
    /// The most bytes read of its output (`command.provider.read_bytes_max`): past it, the
    /// transport answers `TooLarge`.
    pub most_bytes: u64,
}

/// One call handed to a provider.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ProviderCall {
    /// The call, opaque to the transport: what `cancel` names.
    pub id: ProviderCallId,
    /// The name of the command.
    pub command: Box<str>,
    /// Its arguments, in JSON, as its caller gave them.
    pub args: Box<str>,
    /// A dry run: the transport asks the provider for one (`grammar::DRY_RUN_OPTION`).
    pub dry_run: bool,
    /// The most bytes read of its output (`command.provider.read_bytes_max`).
    pub most_bytes: u64,
}

/// The word of a call handed to a provider: the job of the host that carries it, opaque to the
/// transport.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ProviderCallId(pub u64);

/// What became of a call or of a reading, as the transport answers it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ProviderOutcome {
    /// The bytes the provider wrote on its output: an envelope, or the catalogue.
    Written(Vec<u8>),
    /// The queue of the transport is full: nothing was launched.
    Busy,
    /// The deadline passed: the tree of its processes is stopped; `setting` names the setting
    /// of the deadline, that the program of the transport reads.
    TimedOut {
        /// How long it waited, in milliseconds.
        waited_ms: u64,
        /// The setting of the deadline.
        setting: &'static str,
    },
    /// No output that reads: the program missing, not built, a thread of the transport fallen.
    Failed {
        /// The end of its error output, bounded by the program of the transport: not to trust.
        error_tail: String,
        /// How it ended: a code, a signal, or why it did not run.
        exit: String,
    },
    /// An output past `most_bytes`.
    TooLarge {
        /// The bytes it wrote, at least.
        bytes: u64,
    },
    /// The call was cancelled, before it left (`false`) or in flight (`true`).
    Cancelled {
        /// Whether it had left.
        started: bool,
    },
}

/// The way back of one call or reading: the lines of events said on the way, then one answer.
/// Let go without its answer (a thread of the transport fallen, a panic), it answers `Failed`
/// by itself: a call never waits for an answer that will not come. It holds the state the host
/// shares with the transport, the job it answers and the wake of its provider; nothing of the
/// registry.
pub struct ProviderReply {
    shared: Arc<Shared>,
    job: JobId,
    wake: Arc<dyn ServiceWaker>,
    answered: bool,
}

impl ProviderReply {
    /// The call it answers.
    pub fn call(&self) -> ProviderCallId {
        ProviderCallId(self.job.raw().to_word())
    }

    /// A line of an event the provider said during the call (`dev.check.step_done step=3
    /// steps=12 …`): counted, its pair of progress read; the pass of service publishes one
    /// `job.progress` for the lines that came since the last, never one per line. Lock-free.
    pub fn event(&self, line: &str) {
        let Some(case) = self.shared.case_of(self.job) else {
            return;
        };
        case.lines.fetch_add(1, Ordering::Relaxed);
        if let Some(permille) = progress_of(line) {
            case.permille.store(permille, Ordering::Relaxed);
        }
        if !case.progress_marked.swap(true, Ordering::SeqCst) {
            // A place per job and per kind of mark: never full (`Shared::new`). Were it full,
            // the mark is lowered, so that the next line marks again, and the service is woken
            // all the same.
            if self.shared.mailbox.push(Mark::Progress(self.job)).is_err() {
                case.progress_marked.store(false, Ordering::SeqCst);
            }
            self.wake.wake();
        }
    }

    /// Answers the call: the outcome put in the case of its job, a mark in the mailbox, the
    /// wake of its provider called.
    pub fn answer(mut self, outcome: ProviderOutcome) {
        self.answered = true;
        self.deposit(outcome);
    }

    /// Puts `outcome` in the case of the job, then its mark: the job taken up reads it. The job
    /// is read again under the lock of the case, where every writer of the job writes it: an
    /// answer whose job the case no longer waits for (ended, cancelled, its place taken again)
    /// is let go, never read by the next job of the place.
    fn deposit(&self, outcome: ProviderOutcome) {
        let Some((_, mut held)) = self.shared.held_for(self.job) else {
            return;
        };
        *held = Some(outcome);
        drop(held);
        // A place per job and per kind of mark: never full (`Shared::new`); the service is woken
        // all the same.
        let _pushed = self.shared.mailbox.push(Mark::End(self.job));
        self.wake.wake();
    }
}

impl Drop for ProviderReply {
    fn drop(&mut self) {
        if !self.answered {
            self.deposit(ProviderOutcome::Failed {
                error_tail: String::new(),
                exit: REPLY_LET_GO.to_owned(),
            });
        }
    }
}

/// The refusal of a second reading of a catalogue while one is in flight: `job.wait` follows the
/// job in flight.
static READING_IN_FLIGHT: t3dd_base::MessageTemplate =
    t3dd_base::MessageTemplate::checked("{what}", &["what"], None, Some(crate::JOB_WAIT));

/// What a reply let go without its answer says of the end of the call.
const REPLY_LET_GO: &str = "the transport let the call go without its answer";

/// The ratio in thousandths a line of an event of the tooling says, from the first pair of
/// `PROGRESS_PAIRS` it carries whole (a rank counted from 1, and a number not nil): the rank
/// times a thousand over the number, at most a thousand. `None` for a line without such a pair.
fn progress_of(line: &str) -> Option<u32> {
    let value = |key: &str| {
        line.split_ascii_whitespace().find_map(|word| {
            let (name, value) = word.split_once('=')?;
            (name == key).then(|| value.parse::<u64>().ok()).flatten()
        })
    };
    PROGRESS_PAIRS.iter().find_map(|(rank, count)| {
        let count = value(count).filter(|count| *count > 0)?;
        let rank = value(rank)?;
        let permille = rank
            .saturating_mul(u64::from(crate::settings::PERMILLE_WHOLE))
            .checked_div(count)?
            .min(u64::from(crate::settings::PERMILLE_WHOLE));
        u32::try_from(permille).ok()
    })
}

/// What wakes the service of a registry when one of its providers answers: through a weak
/// reference to the registry, its wake (`Registry::wake_service`); nothing once the registry is
/// gone. The waker a program that holds the registry gives a provider it declares
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md §4).
pub struct WakeThroughRegistry(pub Weak<Registry>);

impl ServiceWaker for WakeThroughRegistry {
    fn wake(&self) {
        if let Some(registry) = self.0.upgrade() {
            registry.wake_service();
        }
    }
}

/// A provider as the program that holds the host declares it.
pub struct ProviderDecl {
    /// Its name: a segment of a name (`dev`, `t3dd`).
    pub name: &'static str,
    /// Its domains: domains of the tool or of the tooling (`grammar::is_tool_domain`).
    pub domains: &'static [&'static str],
    /// Its transport.
    pub transport: Box<dyn ProviderTransport>,
    /// What wakes the service of the host when an answer or a progress of the provider comes:
    /// the wake the program sets with `Registry::set_service_waker`, or, in a host the facade
    /// carries, one that calls `Registry::wake_service`.
    pub wake: Box<dyn ServiceWaker>,
}

// --- The state shared with the transports -----------------------------------------------

/// What the host shares with the transports, made once at the first declaration of a provider:
/// a case per place of the table of jobs, and the mailbox.
pub(crate) struct Shared {
    cases: Box<[Case]>,
    /// The marks of the answers and of the progress, taken by the pass of service: twice the
    /// places of the table of jobs, each job holding at most one mark of each kind at a time.
    mailbox: BoundedQueue<Mark>,
}

/// The case of one place of the table of jobs.
struct Case {
    /// The job whose call waits for its answer here, by its word; 0 for none.
    job: AtomicU64,
    /// Its provider, by its rank among the providers declared.
    provider: AtomicU32,
    /// The call that started the job, its source and its rank in the source, and its track, by
    /// their words: what its events carry.
    source: AtomicU64,
    seq: AtomicU32,
    track: AtomicU32,
    /// The answer, put by the transport, taken by the job, never on the path of a frame. Every
    /// write of `job` is made under this lock, so that an answer is put for the job the case
    /// waits for, and for no other.
    outcome: Mutex<Option<ProviderOutcome>>,
    /// The lines of events received since the call left.
    lines: AtomicU32,
    /// The ratio of the last pair of progress received, in thousandths.
    permille: AtomicU32,
    /// A mark of progress waits in the mailbox for this place.
    progress_marked: AtomicBool,
}

/// A mark in the mailbox.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark {
    /// Lines of events came for the job.
    Progress(JobId),
    /// The answer of the job came.
    End(JobId),
}

impl Shared {
    /// The state of `places` places of jobs.
    fn new(places: core::num::NonZeroUsize) -> Self {
        Self {
            cases: (0..places.get())
                .map(|_| Case {
                    job: AtomicU64::new(0),
                    provider: AtomicU32::new(0),
                    source: AtomicU64::new(0),
                    seq: AtomicU32::new(0),
                    track: AtomicU32::new(0),
                    outcome: Mutex::new(None),
                    lines: AtomicU32::new(0),
                    permille: AtomicU32::new(0),
                    progress_marked: AtomicBool::new(false),
                })
                .collect(),
            mailbox: BoundedQueue::new(places.saturating_mul(MARKS_PER_JOB)),
        }
    }

    /// The case of the place of `job`, whatever it waits for.
    fn place_of(&self, job: JobId) -> Option<&Case> {
        self.cases.get(usize::try_from(job.raw().index()).ok()?)
    }

    /// The case of `job` and its answer locked, while its call waits there: the job read again
    /// under the lock, where every writer of the job writes it.
    fn held_for(&self, job: JobId) -> Option<(&Case, MutexGuard<'_, Option<ProviderOutcome>>)> {
        let case = self.case_of(job)?;
        let held = case.outcome.locked();
        (case.job.load(Ordering::SeqCst) == job.raw().to_word()).then_some((case, held))
    }

    /// The case of `job` while its call waits there.
    fn case_of(&self, job: JobId) -> Option<&Case> {
        let case = self.place_of(job)?;
        (case.job.load(Ordering::Acquire) == job.raw().to_word()).then_some(case)
    }
}

/// Fixed (structure): the marks one job holds at most in the mailbox, one of its answer and one
/// of its progress: the mailbox holds twice the places of the table of jobs, and never fills.
const MARKS_PER_JOB: core::num::NonZeroUsize = match core::num::NonZeroUsize::new(2) {
    Some(two) => two,
    None => core::num::NonZeroUsize::MIN,
};

// --- The federation of a registry ---------------------------------------------------------

/// The federation of a registry: its providers, the table of its federated names, the book of
/// its inscriptions, the catalogue of today and the state shared with the transports.
pub(crate) struct Federation {
    shared: Arc<Shared>,
    providers: RwLock<Vec<Arc<Provider>>>,
    /// The table of the federated names, `command.provider.commands_max` places made at once,
    /// each written once and kept the life of the registry: the rank of a name never changes.
    names: Box<[OnceLock<NameId>]>,
    /// What holds each federated name, by its rank, read without a lock by the jobs and the gate:
    /// its provider, its class and its need of the scope `admin` (`HeldWord`), written by the
    /// inscriptions; 0 for a place no name took yet.
    held: Box<[AtomicU64]>,
    /// What the inscriptions keep of each name, and the inscriptions themselves, one at a time.
    book: Mutex<Book>,
    /// The catalogue of today: none while no provider has a command inscribed. Taken the time
    /// of a copy of the pointer, never on the path of a frame nor of a call of the host.
    today: RwLock<Option<Arc<Today>>>,
    /// For the tests: the reads of the catalogue of today.
    #[cfg(test)]
    pub(crate) today_reads: AtomicU64,
    /// For the tests: called by the first step of `command.provider.enable` before its case
    /// waits for the reading.
    #[cfg(test)]
    pub(crate) before_reading: OnceLock<crate::jobs::StepHook>,
    /// For the tests: called by the gate between its read of the epoch of a provider and its read
    /// of the catalogue of today.
    #[cfg(test)]
    pub(crate) at_the_gate: OnceLock<TestHook>,
    /// For the tests: called by a hand over between its read of the epoch and `transport.call`.
    #[cfg(test)]
    pub(crate) before_the_transport: OnceLock<TestHook>,
    /// For the tests: called by `command.provider.enable` between its take of the catalogue and
    /// its inscription.
    #[cfg(test)]
    pub(crate) before_inscription: OnceLock<TestHook>,
}

/// A call a test places within the federation.
#[cfg(test)]
pub(crate) type TestHook = Box<dyn Fn(&Registry) + Send + Sync>;

/// A provider declared.
struct Provider {
    name: &'static str,
    domains: &'static [&'static str],
    transport: Box<dyn ProviderTransport>,
    wake: Arc<dyn ServiceWaker>,
    state: Mutex<ProviderState>,
    /// One more at each `command.provider.disable`, written under the book: a call admitted, or
    /// a reading begun, in an earlier epoch never reaches the transport closed since, nor
    /// inscribes anything.
    epoch: AtomicU64,
    /// Held by a hand over to the transport from its read of the epoch to `transport.call` or
    /// `read_catalog`, which never wait, and by `command.provider.disable` from its raise of the
    /// epoch to `transport.close`: no call of an earlier epoch reaches the transport after its
    /// close. Never held with the lock of a case, which a transport that answers at once takes.
    hand: Mutex<()>,
    /// Closed by the program that stops (`Registry::close_providers`), written under the hand
    /// over: no call nor reading reaches the transport after it.
    closed: AtomicBool,
}

impl Provider {
    /// Its epoch, as it stands.
    fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    /// Whether the program that stops closed it: read under the hand over.
    fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// The lock of the hand over to its transport.
    fn hand(&self) -> MutexGuard<'_, ()> {
        self.hand.locked()
    }
}

/// What a provider declared is doing.
#[derive(Default)]
struct ProviderState {
    /// The job that reads its catalogue, when one does.
    reading: Option<JobId>,
    /// The code and the message of its last reading that failed; empty after one that read.
    last_error: Option<(String, String)>,
    /// The generation its commands last changed in; 0 before.
    generation: u64,
}

/// What the inscriptions keep.
#[derive(Default)]
struct Book {
    /// The rank of each federated name: names read from a catalogue another program wrote, so a
    /// table seeded for the process.
    by_name: SeededMap<&'static str, u32>,
    /// What each rank holds, in the order of the ranks.
    ranks: Vec<RankBook>,
}

/// What the book keeps of one federated name.
#[derive(Clone, Copy)]
struct RankBook {
    /// The generation its entry, as it stands, appeared in.
    generation: u64,
    /// The fingerprint of its entry without texts.
    fingerprint: ContentHash,
}

/// What holds a federated name, as one word: the mark of a name taken (bit 63), its need of the
/// scope `admin` (bit 40), its class (bits 32 to 39, its rank in `Effect::ALL`) and its provider
/// (bits 0 to 31).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HeldWord {
    provider: usize,
    effect: Effect,
    admin: bool,
}

/// Fixed (structure): the bit of a word of `Federation::held` that says a name took its place.
const HELD_TAKEN: u64 = 1 << 63;
/// Fixed (structure): the bit of the need of the scope `admin`.
const HELD_ADMIN: u64 = 1 << 40;
/// Fixed (structure): the shift of the class.
const HELD_EFFECT_SHIFT: u32 = 32;
/// Fixed (structure): the mask of the class, once shifted.
const HELD_EFFECT_MASK: u64 = 0xFF;
/// Fixed (structure): the mask of the provider.
const HELD_PROVIDER_MASK: u64 = 0xFFFF_FFFF;

impl HeldWord {
    /// The word.
    fn write(self) -> u64 {
        HELD_TAKEN
            | if self.admin { HELD_ADMIN } else { 0 }
            | ((self.effect as u64) << HELD_EFFECT_SHIFT)
            | (u64::try_from(self.provider).unwrap_or(HELD_PROVIDER_MASK) & HELD_PROVIDER_MASK)
    }

    /// Reads `word`: `None` for a place no name took.
    fn read(word: u64) -> Option<Self> {
        if word & HELD_TAKEN == 0 {
            return None;
        }
        let effect = usize::try_from((word >> HELD_EFFECT_SHIFT) & HELD_EFFECT_MASK).ok()?;
        Some(Self {
            provider: usize::try_from(word & HELD_PROVIDER_MASK).ok()?,
            effect: Effect::from_rank(effect)?,
            admin: word & HELD_ADMIN != 0,
        })
    }
}

/// A federated name of a registry, kept by the one that replaces it
/// (`RegistryBuilder::after`): its generation and the fingerprint of its entry.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NameBefore {
    name: &'static str,
    generation: u64,
    fingerprint: ContentHash,
}

/// The catalogue of today: the frozen catalogue merged with the commands inscribed, made once per
/// generation, immutable.
pub(crate) struct Today {
    /// The catalogue merged: the commands of the host, then the federated, in the order of their
    /// names.
    pub(crate) catalog: Catalog,
    /// The commands inscribed, counted for the search after those of the frozen index
    /// (`SearchIndex::search_with`).
    search: MoreDocuments,
    /// The commands inscribed, in the order of their names.
    commands: Vec<Federated>,
    /// The rank of each among `commands`: names read from a catalogue another program wrote,
    /// so a table seeded for the process.
    by_name: SeededMap<&'static str, usize>,
}

/// One command a provider inscribed: cloned for each catalogue of today, its encoding and the
/// fields its search reads shared, made once at its inscription.
#[derive(Clone)]
pub(crate) struct Federated {
    name: &'static str,
    rank: u32,
    provider: usize,
    effect: Effect,
    admin: bool,
    /// Whether it loses the work of a person, as its entry says: she agrees to each call.
    loses_work: bool,
    generation: u64,
    fingerprint: ContentHash,
    /// The fingerprint of its whole entry, texts included: an entry whose texts alone changed
    /// is written again in the catalogue of today, in a generation of the registry, what each
    /// name holds untouched.
    whole: ContentHash,
    /// What each catalogue of today reads of it, made once.
    parts: Arc<Parts>,
}

/// What each catalogue of today reads of a command a provider inscribed: its encoding, the
/// fields its search reads (its name, summary, details and example, in that order: its summary
/// is the one `command.list` says), and its phase.
pub(crate) struct Parts {
    encoded: catalog::Encoded,
    search: [String; crate::search::FIELDS],
    phase: String,
}

impl Federated {
    /// Its name.
    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    /// Its class.
    pub(crate) fn effect(&self) -> Effect {
        self.effect
    }

    /// Its summary, as the provider wrote it; empty when it wrote none.
    pub(crate) fn summary(&self) -> &str {
        let [_, summary, _, _] = &self.parts.search;
        summary
    }

    /// Its phase, as the provider wrote it; empty when it wrote none.
    pub(crate) fn phase(&self) -> &str {
        &self.parts.phase
    }
}

impl Today {
    /// The commands the providers inscribed, in the order of their names: borrowed, so that a
    /// listing allocates only for the ones it keeps.
    pub(crate) fn federated(&self) -> &[Federated] {
        &self.commands
    }

    /// The description of the command inscribed of rank `rank`; empty past the last.
    pub(crate) fn description(&self, rank: usize) -> &[u8] {
        self.commands
            .get(rank)
            .map_or(&[][..], |command| command.parts.encoded.describe.as_slice())
    }
}

/// An entry of a catalogue a provider wrote, kept for its inscription: its name not interned yet,
/// so that a catalogue refused leaves nothing in the table of names of the process.
struct Kept {
    name: String,
    effect: Effect,
    admin: bool,
    loses_work: bool,
    fingerprint: ContentHash,
    whole: ContentHash,
    /// The entry as read, its module written `null`, and its form without texts: encoded only
    /// on a path that publishes (`Kept::parts`).
    entry: Value,
    textless: Value,
}

impl Kept {
    /// What each catalogue of today reads of the entry, for a build that holds texts when
    /// `texts`: made only by an inscription that publishes. Without texts, the search reads the
    /// form without texts, as the description does.
    fn parts(&self, texts: bool) -> Parts {
        Parts {
            encoded: catalog::encode_federated(&self.entry, &self.textless, texts),
            search: catalog::search_fields_of(if texts { &self.entry } else { &self.textless }),
            phase: self.entry[catalog::PHASE_KEY]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        }
    }
}

/// How many of the commands `after` are not among `before`, and of `before` not among `after`:
/// both in the order of their names, counted in one merge.
fn added_and_withdrawn(before: &[&Federated], after: &[Federated]) -> (usize, usize) {
    let (mut old, mut new) = (before.iter().peekable(), after.iter().peekable());
    let (mut added, mut withdrawn) = (0, 0);
    loop {
        match (old.peek(), new.peek()) {
            (Some(known), Some(command)) => match known.name.cmp(command.name) {
                core::cmp::Ordering::Less => {
                    withdrawn += 1;
                    old.next();
                }
                core::cmp::Ordering::Greater => {
                    added += 1;
                    new.next();
                }
                core::cmp::Ordering::Equal => {
                    old.next();
                    new.next();
                }
            },
            (Some(_), None) => return (added, withdrawn + old.count()),
            (None, _) => return (added + new.count(), withdrawn),
        }
    }
}

/// What became of a call handed to its provider.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Handed {
    /// It left: its answer comes to its case.
    Left,
    /// Its provider was disabled since the gate admitted it: it never left.
    Disabled,
}

/// A command a provider inscribed, as the gate reads it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FederatedCall {
    pub(crate) id: CommandId,
    pub(crate) name: &'static str,
    pub(crate) effect: Effect,
    pub(crate) admin: bool,
    pub(crate) loses_work: bool,
    pub(crate) generation: u64,
    /// Its provider, by its rank.
    pub(crate) provider: u32,
    /// The epoch of its provider at the gate.
    pub(crate) epoch: u64,
}

impl FederatedCall {
    /// The declaration its job runs under.
    pub(crate) fn carrier(&self) -> &'static CommandDecl {
        carrier_of(self.effect, self.admin)
    }
}

impl Federation {
    /// The federation of a registry of `places` places of jobs and `names` places of federated
    /// names.
    fn new(places: core::num::NonZeroUsize, names: u32) -> Self {
        Self {
            shared: Arc::new(Shared::new(places)),
            providers: RwLock::new(Vec::new()),
            names: (0..names).map(|_| OnceLock::new()).collect(),
            held: (0..names).map(|_| AtomicU64::new(0)).collect(),
            book: Mutex::new(Book::default()),
            today: RwLock::new(None),
            #[cfg(test)]
            today_reads: AtomicU64::new(0),
            #[cfg(test)]
            before_reading: OnceLock::new(),
            #[cfg(test)]
            at_the_gate: OnceLock::new(),
            #[cfg(test)]
            before_the_transport: OnceLock::new(),
            #[cfg(test)]
            before_inscription: OnceLock::new(),
        }
    }

    /// Whether answers or progress wait for the pass of service: one atomic read.
    pub(crate) fn answered(&self) -> bool {
        !self.shared.mailbox.is_empty()
    }

    /// The catalogue of today, when a provider has commands inscribed: a copy of the pointer.
    fn today(&self) -> Option<Arc<Today>> {
        #[cfg(test)]
        self.today_reads.fetch_add(1, Ordering::Relaxed);
        self.today.read_locked().clone()
    }

    /// The providers declared.
    fn providers(&self) -> Vec<Arc<Provider>> {
        self.providers.read_locked().clone()
    }

    /// The provider of rank `rank`.
    fn provider(&self, rank: usize) -> Option<Arc<Provider>> {
        self.providers.read_locked().get(rank).cloned()
    }

    /// The provider whose domains hold `domain`, and its rank.
    fn provider_of_domain(&self, domain: &str) -> Option<(usize, Arc<Provider>)> {
        self.providers
            .read_locked()
            .iter()
            .enumerate()
            .find(|(_, provider)| provider.domains.contains(&domain))
            .map(|(rank, provider)| (rank, Arc::clone(provider)))
    }

    /// The rank of the provider named `name`.
    fn provider_rank(&self, name: &str) -> Option<usize> {
        self.providers
            .read_locked()
            .iter()
            .position(|provider| provider.name == name)
    }

    /// What holds the federated name of rank `rank`: its provider, its class and its need of the
    /// scope `admin`. One atomic read.
    fn held(&self, rank: usize) -> Option<HeldWord> {
        HeldWord::read(self.held.get(rank)?.load(Ordering::Acquire))
    }

    /// The book of the inscriptions.
    fn book(&self) -> std::sync::MutexGuard<'_, Book> {
        self.book.locked()
    }

    /// Publishes `today`: the readers that hold the catalogue before keep it while they hold it.
    fn publish(&self, today: Option<Arc<Today>>) {
        *self.today.write_locked() = today;
    }

    /// Makes the case of the place of `job` wait for its answer, and the reply that answers it.
    fn reply(
        &self,
        job: JobId,
        provider: usize,
        call: (InvocationId, TrackId),
        wake: Arc<dyn ServiceWaker>,
    ) -> Option<ProviderReply> {
        let case = self.shared.place_of(job)?;
        let mut held = case.outcome.locked();
        let stale = held.take();
        case.provider
            .store(u32::try_from(provider).ok()?, Ordering::Relaxed);
        case.source
            .store(call.0.source.to_word(), Ordering::Relaxed);
        case.seq.store(call.0.seq, Ordering::Relaxed);
        case.track
            .store(u32::from(call.1.to_raw()), Ordering::Relaxed);
        case.lines.store(0, Ordering::Relaxed);
        case.permille.store(0, Ordering::Relaxed);
        case.progress_marked.store(false, Ordering::Relaxed);
        // The job last, under the lock: a reply, a cancel or the pass of service that sees it
        // sees the rest.
        case.job.store(job.raw().to_word(), Ordering::SeqCst);
        drop(held);
        drop(stale);
        Some(ProviderReply {
            shared: Arc::clone(&self.shared),
            job,
            wake,
            answered: false,
        })
    }

    /// Takes the answer of `job`, when it came: the case of its place then waits for no one.
    fn take_outcome(&self, job: JobId) -> Option<ProviderOutcome> {
        let (case, mut held) = self.shared.held_for(job)?;
        let outcome = held.take()?;
        case.job.store(0, Ordering::SeqCst);
        Some(outcome)
    }

    /// The case of the place of `job` waits for no one any more, its answer let go if one came:
    /// what the end of every job calls, so that a job ended before its answer (a reading
    /// cancelled) leaves neither its catalogue in the case nor its case to a late answer. One
    /// atomic read when the case does not wait for `job`.
    fn release(&self, job: JobId) {
        let Some((case, mut held)) = self.shared.held_for(job) else {
            return;
        };
        case.job.store(0, Ordering::SeqCst);
        let stale = held.take();
        drop(held);
        drop(stale);
    }

    /// The provider whose call `job` waits for its answer, when it does.
    fn waiting_provider(&self, job: JobId) -> Option<usize> {
        let case = self.shared.case_of(job)?;
        usize::try_from(case.provider.load(Ordering::Relaxed)).ok()
    }

    /// The jobs whose calls wait for the answer of the provider of rank `provider`.
    fn calls_of(&self, provider: usize) -> impl Iterator<Item = JobId> + '_ {
        self.shared.cases.iter().filter_map(move |case| {
            let job =
                RawHandle::from_word(case.job.load(Ordering::Acquire)).map(JobId::from_raw)?;
            (usize::try_from(case.provider.load(Ordering::Relaxed)).ok()? == provider)
                .then_some(job)
        })
    }
}

impl Drop for Federation {
    /// The end of the registry closes each transport: its calls stop, each answered to no one.
    fn drop(&mut self) {
        for provider in self.providers() {
            provider.transport.close();
        }
    }
}

// --- The declaration of the jobs of the federated commands -------------------------------

/// The arguments of the job of a federated command: its name and its arguments in JSON, as its
/// caller gave them. Made by the gate, never read from JSON.
#[crate::command_args]
#[reflect(name = "command.federated_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FederatedArgs {
    /// The name of the command.
    pub(crate) command: String,
    /// Its arguments, in JSON.
    pub(crate) args: String,
    /// Its provider, by its rank among the providers declared.
    pub(crate) provider: u32,
    /// The epoch of its provider when the gate admitted the call: a provider disabled since
    /// refuses the call before it leaves (`Provider::epoch`).
    pub(crate) epoch: u64,
}

/// The step of the declaration of a federated job: never run, the registry handing the call to
/// the transport itself (`Registry::step_job`).
fn carrier_step(
    _args: &dyn Reflect,
    _result: &mut dyn Reflect,
    _ctx: &mut crate::context::JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    Err(crate::gate::internal())
}

/// The plan of a federated command, for a person who must confirm it: the provider answers its
/// dry run itself.
fn carrier_plan(
    raw: &dyn Reflect,
    _ctx: &mut crate::context::ObserveCtx<'_>,
) -> Result<Plan, CommandError> {
    let args = t3dd_reflect::value_as::<FederatedArgs>(raw).ok_or_else(crate::gate::internal)?;
    Ok(Plan {
        summary: format!(
            "{} runs in the provider outside the host that inscribed it; its own dry run says what it would change",
            args.command
        ),
        changes: vec![args.args.clone()],
        starts_job: true,
        ..Plan::default()
    })
}

/// The declaration of the jobs of the federated commands of class `effect`, needing the scope
/// `admin` when `admin` says so: of the phase of jobs, global (no track, no boundary).
const fn carrier(effect: Effect, admin: bool) -> CommandDecl {
    CommandDecl {
        phase: Phase::Background,
        scope: Scope::Global,
        admin,
        plan: Some(carrier_plan),
        ..CommandDecl::new(
            CARRIER_NAME,
            "a command a provider outside the host inscribed",
            <FederatedArgs as t3dd_reflect::Reflected>::TYPE_DESC,
            <crate::commands::NoResult as t3dd_reflect::Reflected>::TYPE_DESC,
            Entry::Background {
                effect,
                run: carrier_step,
            },
        )
    }
}

/// Fixed (structure): the name the declarations of the federated jobs carry, never in a
/// catalogue: each job says the name of its own command.
const CARRIER_NAME: &str = "command.provider.call";

/// Fixed (structure): the declarations of the federated jobs per class, without then with the
/// scope `admin`.
const CARRIERS_PER_CLASS: usize = 2;

/// The declarations of the federated jobs: one per class and per need of the scope `admin`, in
/// the order of `Effect::ALL`, without then with `admin`.
static CARRIERS: [CommandDecl; CARRIERS_PER_CLASS * Effect::ALL.len()] = [
    carrier(Effect::Observe, false),
    carrier(Effect::Observe, true),
    carrier(Effect::Control, false),
    carrier(Effect::Control, true),
    carrier(Effect::Edit, false),
    carrier(Effect::Edit, true),
    carrier(Effect::Persist, false),
    carrier(Effect::Persist, true),
    carrier(Effect::Destroy, false),
    carrier(Effect::Destroy, true),
    carrier(Effect::External, false),
    carrier(Effect::External, true),
];

/// The declaration of the jobs of the federated commands of class `effect` and of `admin`.
fn carrier_of(effect: Effect, admin: bool) -> &'static CommandDecl {
    &CARRIERS[effect as usize * CARRIERS_PER_CLASS + usize::from(admin)]
}

/// Whether `decl` is one of the declarations of the federated jobs: two comparisons of
/// addresses.
pub(crate) fn is_carrier(decl: &CommandDecl) -> bool {
    CARRIERS.as_ptr_range().contains(&core::ptr::from_ref(decl))
}

// --- The registry ----------------------------------------------------------------------------

impl Registry {
    /// Declares a provider outside the host on the frozen registry, at the start of the program
    /// that holds the host (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). Nothing is launched:
    /// the provider is off until `command.provider.enable`. Refused `command.invalid_arguments`
    /// for a name that is not a segment of a name or a domain that is not one of the tool or of
    /// the tooling; `command.id_conflict` for a name declared already or a domain a command of
    /// the host or another provider takes. The first declaration makes the federation: the table
    /// of the names (`command.provider.commands_max` places) and the state shared with the
    /// transports.
    pub fn declare_provider(&self, provider: ProviderDecl) -> Result<(), CommandError> {
        core::hint::black_box(MARKER);
        if !t3dd_base::is_name_segment(provider.name) {
            return Err(refused(
                codes::INVALID_ARGUMENTS,
                format!(
                    "the name of a provider is a segment of a name: {}",
                    provider.name
                ),
            ));
        }
        if let Some(domain) = provider
            .domains
            .iter()
            .find(|domain| !is_tool_domain(domain))
        {
            return Err(refused(
                codes::INVALID_ARGUMENTS,
                format!("a provider offers domains of the tool or of the tooling, not {domain}"),
            ));
        }
        if let Some(domain) = provider.domains.iter().find(|domain| {
            self.commands
                .iter()
                .any(|command| domain_of(command.decl.name) == **domain)
        }) {
            return Err(refused(
                codes::ID_CONFLICT,
                format!("the domain {domain} is taken by a command of the host"),
            ));
        }
        let federation = self.federation.get_or_init(|| {
            Box::new(Federation::new(
                self.jobs.places(),
                crate::settings::LiveSettings::get(&self.live.provider_commands_max),
            ))
        });
        let mut providers = federation.providers.write_locked();
        if providers.iter().any(|known| known.name == provider.name) {
            return Err(refused(
                codes::ID_CONFLICT,
                format!("the provider {} is declared already", provider.name),
            ));
        }
        if let Some(domain) = provider
            .domains
            .iter()
            .find(|domain| providers.iter().any(|known| known.domains.contains(domain)))
        {
            return Err(refused(
                codes::ID_CONFLICT,
                format!("the domain {domain} is taken by another provider"),
            ));
        }
        providers.push(Arc::new(Provider {
            name: provider.name,
            domains: provider.domains,
            transport: provider.transport,
            wake: Arc::from(provider.wake),
            state: Mutex::new(ProviderState::default()),
            epoch: AtomicU64::new(0),
            hand: Mutex::new(()),
            closed: AtomicBool::new(false),
        }));
        Ok(())
    }

    /// Takes the answers and the progress of the providers outside the host: what the pass of
    /// node S2 calls beside `service_storage`, and a host without a track at each of its passes.
    /// A progress publishes one `job.progress` of its job, the lines received and the ratio of
    /// their last pair; an answer takes its job up. One atomic read when nothing came; nothing
    /// without a provider declared. The number of jobs taken up.
    pub fn service_providers(&self) -> usize {
        let Some(federation) = self.federation.get() else {
            return 0;
        };
        let mut taken = 0;
        while let Some(mark) = federation.shared.mailbox.pop() {
            match mark {
                Mark::Progress(job) => {
                    let Some(case) = federation.shared.case_of(job) else {
                        continue;
                    };
                    // Lowered before the counts are read: a line that comes after the read marks
                    // again, and none is left unsaid.
                    case.progress_marked.store(false, Ordering::SeqCst);
                    let stage = case.lines.load(Ordering::Relaxed);
                    let permille = case.permille.load(Ordering::Relaxed);
                    let invocation = InvocationId {
                        source: SourceId::from_word(case.source.load(Ordering::Relaxed)),
                        seq: case.seq.load(Ordering::Relaxed),
                    };
                    let track = TrackId::from_raw(t3dd_base::saturated_u16_of_u32(
                        case.track.load(Ordering::Relaxed),
                    ));
                    self.publish_job_progress(job, (invocation, track), permille, stage);
                }
                Mark::End(job) => {
                    if self.wake_job(job) {
                        taken += 1;
                    }
                }
            }
        }
        taken
    }

    /// Marks every provider declared closed, under its hand over, so that its later calls and
    /// readings are refused before they reach its transport, and tells its transport to close,
    /// without waiting for anything: what a program that stops and cannot wait calls, the trees of
    /// the calls ending by themselves (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1). Nothing without a provider declared.
    pub fn close_providers_at_once(&self) {
        for provider in self.providers_declared() {
            let hand = provider.hand();
            provider.closed.store(true, Ordering::SeqCst);
            provider.transport.close();
            drop(hand);
        }
    }

    /// Closes every provider declared as `close_providers_at_once` does, then waits until the
    /// tree of processes of each call they held is stopped and reaped: every transport told before
    /// any is waited for, so that the wait lasts the longest stop, not their sum. What a program
    /// that stops calls before it exits, so that no process of a provider outlives it whatever
    /// thread holds the registry last (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1). Nothing without a provider declared. Off
    /// the frame: it waits for the end of processes.
    pub fn close_providers(&self) {
        self.close_providers_at_once();
        for provider in self.providers_declared() {
            provider.transport.close_and_wait();
        }
    }

    /// The providers declared; none without a federation.
    fn providers_declared(&self) -> Vec<Arc<Provider>> {
        self.federation
            .get()
            .map(|federation| federation.providers())
            .unwrap_or_default()
    }

    /// The federation, once a provider is declared.
    fn federation_or_none(&self) -> Result<&Federation, CommandError> {
        self.federation
            .get()
            .map(Box::as_ref)
            .ok_or_else(|| refused(codes::NOT_FOUND, "no provider is declared".to_owned()))
    }

    /// The catalogue of today, when a provider has commands inscribed.
    pub(crate) fn today(&self) -> Option<Arc<Today>> {
        self.federation.get()?.today()
    }

    /// The command a provider inscribed under `name`, and the catalogue of today it is in, by its
    /// rank among the federated commands of that catalogue.
    pub(crate) fn find_federated(&self, name: &str) -> Option<(Arc<Today>, usize)> {
        let today = self.today()?;
        let rank = *today.by_name.get(name)?;
        Some((today, rank))
    }

    /// The command a provider inscribed under `name`, as the gate reads it.
    ///
    /// The epoch of its provider, found by the domain of the name, is read before the catalogue
    /// of today, against `withdraw`, which publishes the catalogue without its commands, then
    /// raises the epoch: a call read with the new epoch never finds a command withdrawn.
    pub(crate) fn find_federated_call(&self, name: &str) -> Option<FederatedCall> {
        let federation = self.federation.get()?;
        let (provider, declared) = federation.provider_of_domain(domain_of(name))?;
        let epoch = declared.epoch();
        #[cfg(test)]
        if let Some(hook) = federation.at_the_gate.get() {
            hook(self);
        }
        let (today, rank) = self.find_federated(name)?;
        let command = today
            .commands
            .get(rank)
            .filter(|command| command.provider == provider)?;
        Some(FederatedCall {
            id: self.federated_id(command.rank)?,
            name: command.name,
            effect: command.effect,
            admin: command.admin,
            loses_work: command.loses_work,
            generation: command.generation,
            provider: u32::try_from(command.provider).ok()?,
            epoch,
        })
    }

    /// The `CommandId` of the federated name of rank `rank`: after the commands of the host.
    fn federated_id(&self, rank: u32) -> Option<CommandId> {
        let host = u32::try_from(self.commands.len()).ok()?;
        host.checked_add(rank).map(CommandId)
    }

    /// The rank among the federated names of `id`, when it names one.
    fn federated_rank(&self, id: CommandId) -> Option<usize> {
        id.index().checked_sub(self.commands.len())
    }

    /// The name of the federated command `id`, whatever its generation, interned for the life of
    /// the process.
    pub(crate) fn federated_name(&self, id: CommandId) -> Option<&'static str> {
        self.federated_name_id(id).map(NameId::text)
    }

    /// The number of the name of the federated command `id` in the table of names of the
    /// process.
    pub(crate) fn federated_name_number(&self, id: CommandId) -> Option<u32> {
        self.federated_name_id(id).map(NameId::raw)
    }

    /// The interned name of the federated command `id`, once a name took its rank.
    fn federated_name_id(&self, id: CommandId) -> Option<NameId> {
        let rank = self.federated_rank(id)?;
        self.federation.get()?.names.get(rank)?.get().copied()
    }

    /// The declaration the jobs of the federated command `id` run under, and its name.
    pub(crate) fn federated_call_decl(
        &self,
        id: CommandId,
    ) -> Option<(&'static CommandDecl, &'static str)> {
        let rank = self.federated_rank(id)?;
        let federation = self.federation.get()?;
        let name = federation.names.get(rank)?.get()?.text();
        let held = federation.held(rank)?;
        Some((carrier_of(held.effect, held.admin), name))
    }

    /// The name of the provider that inscribes `name` today, whatever its domain
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3): what a line recorded from another
    /// provider is refused for.
    pub(crate) fn federated_holder(&self, name: &str) -> Option<&'static str> {
        let (today, rank) = self.find_federated(name)?;
        let provider = today.commands.get(rank)?.provider;
        Some(self.federation.get()?.provider(provider)?.name)
    }

    /// The federated names of this registry, with their generations and their entries: what the
    /// registry that replaces it keeps (`RegistryBuilder::after`).
    pub(crate) fn federated_names(&self) -> Vec<NameBefore> {
        let Some(federation) = self.federation.get() else {
            return Vec::new();
        };
        let book = federation.book();
        book.by_name
            .iter()
            .filter_map(|(name, rank)| {
                let held = book.ranks.get(usize::try_from(*rank).ok()?)?;
                Some(NameBefore {
                    name,
                    generation: held.generation,
                    fingerprint: held.fingerprint,
                })
            })
            .collect()
    }

    /// Hands the call of the federated job `job` to the transport of its provider: the command
    /// `id`, its arguments as given, `dry_run`; its answer comes to the case of the place of the
    /// job. A provider disabled since the gate admitted the call, or closed by the program that
    /// stops (`Registry::close_providers`), refuses it before it leaves (`Handed::Disabled`).
    pub(crate) fn hand_to_provider(
        &self,
        job: JobId,
        id: CommandId,
        args: &dyn Reflect,
        (invocation, track, dry_run): (InvocationId, TrackId, bool),
    ) -> Result<Handed, CommandError> {
        let federation = self.federation_or_none()?;
        let name = self.federated_name(id).ok_or_else(crate::gate::internal)?;
        let args =
            t3dd_reflect::value_as::<FederatedArgs>(args).ok_or_else(crate::gate::internal)?;
        let provider_rank = usize::try_from(args.provider).map_err(|_| crate::gate::internal())?;
        let provider = federation
            .provider(provider_rank)
            .ok_or_else(crate::gate::internal)?;
        // The epoch read and the call handed under the lock of the hand over, which
        // `command.provider.disable` holds from its raise of the epoch to its close.
        let hand = provider.hand();
        // Disabled since the gate admitted it, or closed by the program that stops.
        if provider.closed() || provider.epoch() != args.epoch {
            return Ok(Handed::Disabled);
        }
        #[cfg(test)]
        if let Some(hook) = federation.before_the_transport.get() {
            hook(self);
        }
        let reply = federation
            .reply(
                job,
                provider_rank,
                (invocation, track),
                Arc::clone(&provider.wake),
            )
            .ok_or_else(crate::gate::internal)?;
        provider.transport.call(
            ProviderCall {
                id: reply.call(),
                command: Box::from(name),
                args: Box::from(args.args.as_str()),
                dry_run,
                most_bytes: self.read_bytes_max(),
            },
            reply,
        );
        drop(hand);
        Ok(Handed::Left)
    }

    /// `command.provider.read_bytes_max`, as it stands.
    fn read_bytes_max(&self) -> u64 {
        self.live.provider_read_bytes_max.load(Ordering::Relaxed)
    }

    /// The case of `job` waits for no one any more: what the end of every job calls.
    pub(crate) fn release_provider_case(&self, job: JobId) {
        if let Some(federation) = self.federation.get() {
            federation.release(job);
        }
    }

    /// Takes the answer of the federated job `job`, when it came.
    pub(crate) fn take_provider_outcome(&self, job: JobId) -> Option<ProviderOutcome> {
        self.federation.get()?.take_outcome(job)
    }

    /// Hands the cancel of `job` to the transport of its provider, when its call or its reading
    /// waits for an answer: the answer ends the job. Whether it did.
    pub(crate) fn cancel_provider_call(&self, job: JobId) -> bool {
        let Some(federation) = self.federation.get() else {
            return false;
        };
        let Some(provider) = federation
            .waiting_provider(job)
            .and_then(|rank| federation.provider(rank))
        else {
            return false;
        };
        provider
            .transport
            .cancel(ProviderCallId(job.raw().to_word()));
        true
    }

    /// The end of the federated job of `decl`, its answer `outcome` come, cancelled when
    /// `cancelled`: its envelope relays the envelope the provider wrote, or says why it does not
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). The state it ends in.
    pub(crate) fn settle_federated(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        outcome: ProviderOutcome,
        cancelled: bool,
    ) -> crate::jobs::JobState {
        use crate::jobs::JobState;
        let provider = envelope
            .command
            .and_then(|id| self.provider_of(id))
            .unwrap_or_default();
        let effect = decl.effect();
        if cancelled || matches!(outcome, ProviderOutcome::Cancelled { .. }) {
            // Once cancelled, cancelled, whatever came: what came says what was written.
            envelope.fail(cancelled_error(provider, written_after(effect, &outcome)));
            return JobState::Cancelled;
        }
        match outcome {
            ProviderOutcome::Written(bytes) => {
                let most = self.read_bytes_max();
                if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > most {
                    envelope.fail(too_large(provider, bytes.len(), most));
                    return JobState::Failed;
                }
                let Some(written) = WrittenEnvelope::read(&bytes) else {
                    envelope.fail(provider_failed(
                        provider,
                        ("", ""),
                        "its output is not an envelope t3dd.result.v1",
                    ));
                    return JobState::Failed;
                };
                let (status, relayed) = written.into_relayed();
                match status {
                    Status::Done | Status::Unchanged | Status::Failed => {
                        envelope.status = status;
                        envelope.result = None;
                        envelope.relayed = Some(Box::new(relayed));
                        if status == Status::Failed {
                            JobState::Failed
                        } else {
                            JobState::Finished
                        }
                    }
                    Status::Pending => {
                        envelope.fail(provider_failed(
                            provider,
                            ("", ""),
                            "its envelope says pending: its call did not end",
                        ));
                        JobState::Failed
                    }
                }
            }
            outcome => {
                envelope.fail(self.outcome_error(provider, outcome, envelope.track));
                JobState::Failed
            }
        }
    }

    /// The name of the provider of the federated command `id`, whatever its generation: what
    /// a line of an export names in `provider` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3
    /// (e)).
    pub(crate) fn provider_of(&self, id: CommandId) -> Option<&'static str> {
        let rank = self.federated_rank(id)?;
        let federation = self.federation.get()?;
        let provider = federation.held(rank)?.provider;
        federation.provider(provider).map(|provider| provider.name)
    }

    /// The error of an answer that is no output: the queue of the transport full, a deadline
    /// passed, no output that reads, an output too long.
    fn outcome_error(
        &self,
        provider: &str,
        outcome: ProviderOutcome,
        track: TrackId,
    ) -> CommandError {
        match outcome {
            ProviderOutcome::Busy => {
                let retry_after_ms = self.retry_after_ms(track);
                CommandError::built(
                    codes::BUSY,
                    &BUILT,
                    format!(
                        "the queue of the transport of the provider {provider} is full; retry in {retry_after_ms} ms"
                    ),
                    vec![
                        (PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned())),
                        ("retry_after_ms", BuiltDetail::Unsigned(retry_after_ms)),
                    ],
                )
                .worth_retrying()
            }
            ProviderOutcome::TimedOut { waited_ms, setting } => CommandError::built(
                codes::PROVIDER_TIMED_OUT,
                &BUILT,
                format!(
                    "the call of the provider {provider} passed its deadline after {waited_ms} ms: the tree of its processes is stopped; `{setting}` sets the deadline"
                ),
                vec![
                    (PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned())),
                    ("waited_ms", BuiltDetail::Unsigned(waited_ms)),
                    (SETTING_DETAIL, BuiltDetail::Text(setting.to_owned())),
                ],
            ),
            ProviderOutcome::Failed { error_tail, exit } => provider_failed(
                provider,
                (&exit, &error_tail),
                "it gave no output that reads",
            ),
            ProviderOutcome::TooLarge { bytes } => too_large(
                provider,
                usize::try_from(bytes).unwrap_or(usize::MAX),
                self.read_bytes_max(),
            ),
            ProviderOutcome::Cancelled { .. } => cancelled_error(provider, None),
            // Not reached: an output is relayed or read by its caller.
            ProviderOutcome::Written(_) => crate::gate::internal(),
        }
    }

    // --- The inscription ----------------------------------------------------------------

    /// Inscribes the catalogue the provider of rank `provider` wrote (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md,
    /// §3.14.1), on the thread of the job that read it, the reading begun in the
    /// epoch `epoch` of the provider: its entries in the domains of the provider kept as they are,
    /// the others skipped and counted; refused whole, nothing inscribed, for a text that is no
    /// catalogue `t3dd.catalog.v1` of this level of API, past `command.provider.read_bytes_max`,
    /// whose new names pass the free places of the table, or for a provider disabled since the
    /// reading began (`command.cancelled`). All or nothing: every refusal is decided on the names
    /// as read, every rank prepared and checked, then the names interned, before the book, the
    /// table, the generation or the catalogue of today move; a catalogue refused leaves nothing
    /// in the table of names of the process. A catalogue whose commands and fingerprint are those
    /// of today makes no generation: nothing at all when its entries are the same to the byte, or
    /// when the build holds no texts (`unchanged`); when only their texts changed, the catalogue
    /// is not unchanged: one generation of the registry more and its event, the catalogue of
    /// today made again with the texts, what each name holds untouched, so the approval of a
    /// person kept (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1). Otherwise one generation more, the catalogue of today made
    /// once and exchanged, then `command.catalog_changed`.
    fn inscribe(
        &self,
        provider: usize,
        epoch: u64,
        bytes: &[u8],
    ) -> Result<Inscribed, CommandError> {
        let federation = self.federation_or_none()?;
        let declared = federation
            .provider(provider)
            .ok_or_else(crate::gate::internal)?;
        let most = self.read_bytes_max();
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > most {
            return Err(too_large(declared.name, bytes.len(), most));
        }
        let texts = self.catalog.texts;
        let (mut kept, skipped) =
            kept_entries(declared.domains, read_catalog(declared.name, bytes)?);
        kept.sort_by(|left, right| left.name.cmp(&right.name));
        // One inscription at a time: the book, the table and the catalogue of today move together.
        let mut book = federation.book();
        if declared.epoch() != epoch {
            return Err(disabled_while_read(declared.name));
        }
        let today = federation.today();
        let before: Vec<&Federated> = today
            .iter()
            .flat_map(|today| today.commands.iter())
            .filter(|command| command.provider == provider)
            .collect();
        let commands: Vec<String> = kept.iter().map(|command| command.name.clone()).collect();
        let same_forms = before.len() == kept.len()
            && before.iter().zip(&kept).all(|(known, command)| {
                known.name == command.name && known.fingerprint == command.fingerprint
            });
        if same_forms {
            // Without texts in the build, texts changed alone change nothing it says.
            let same_texts = !texts
                || before
                    .iter()
                    .zip(&kept)
                    .all(|(known, command)| known.whole == command.whole);
            let mut generation = self.generation();
            if !same_texts {
                // The same forms, other texts: a catalogue that is not unchanged, so a generation
                // of the registry and its event, for the surfaces that keep their pages by
                // generation (MCP); what each name holds (its rank, its generation, its
                // fingerprint) untouched, so the approval of a person is kept. Only this
                // provider is encoded.
                generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
                let mut federated: Vec<Federated> = others_of(today.as_deref(), provider);
                federated.extend(before.iter().zip(kept).map(|(known, command)| Federated {
                    name: known.name,
                    rank: known.rank,
                    provider: known.provider,
                    effect: known.effect,
                    admin: known.admin,
                    loses_work: known.loses_work,
                    generation: known.generation,
                    fingerprint: known.fingerprint,
                    whole: command.whole,
                    parts: Arc::new(command.parts(texts)),
                }));
                self.publish_today(federation, federated, generation);
                set_provider_generation(&declared, generation);
            }
            return Ok(Inscribed {
                generation,
                commands,
                added: 0,
                withdrawn: 0,
                skipped,
                unchanged: same_texts,
            });
        }
        // Every rank prepared and checked, nothing moved yet: a name the table holds keeps its
        // rank, a new one takes the next free place.
        let used = book.ranks.len();
        let new = kept
            .iter()
            .filter(|command| !book.by_name.contains_key(command.name.as_str()))
            .count();
        if used.saturating_add(new) > federation.names.len() {
            return Err(table_full(declared.name, new, federation, used));
        }
        let mut free = used;
        let mut placed = Vec::with_capacity(kept.len());
        for command in &kept {
            placed.push(match book.by_name.get(command.name.as_str()) {
                Some(&rank) => usize::try_from(rank)
                    .ok()
                    .filter(|index| *index < used)
                    .map(|index| Placed::Known { rank, index })
                    .ok_or_else(crate::gate::internal)?,
                None => {
                    let place = free;
                    free += 1;
                    match u32::try_from(place) {
                        Ok(rank) if place < federation.names.len() => Placed::New { rank, place },
                        _ => return Err(crate::gate::internal()),
                    }
                }
            });
        }
        // The last refusal past: the names interned now, and nothing refused after them.
        let mut names = Vec::with_capacity(kept.len());
        for command in &kept {
            names.push(intern(&command.name).map_err(|error| {
                refused(
                    codes::LIMIT_EXCEEDED,
                    format!(
                        "the name {} does not enter the table of names: {error}",
                        command.name
                    ),
                )
            })?);
        }
        // Applied at once: nothing can fail past here.
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        let mut inscribed = Vec::with_capacity(kept.len());
        for ((command, placed), interned) in kept.into_iter().zip(placed).zip(names) {
            let name = interned.text();
            let (rank, held_generation) = match placed {
                Placed::Known { rank, index } => {
                    let mut held_generation = generation;
                    if let Some(held) = book.ranks.get_mut(index) {
                        // A name back with its entry changed takes this generation: a person
                        // approves it again.
                        if held.fingerprint != command.fingerprint {
                            held.generation = generation;
                            held.fingerprint = command.fingerprint;
                        }
                        held_generation = held.generation;
                    }
                    (rank, held_generation)
                }
                Placed::New { rank, place } => {
                    // Written once: a name keeps its rank the life of the registry.
                    if let Some(slot) = federation.names.get(place) {
                        let _ = slot.set(interned);
                    }
                    // A name of the registry this one replaced, back with the same entry, keeps
                    // the generation it appeared in.
                    let kept_before = self
                        .federated_before
                        .iter()
                        .find(|known| {
                            known.name == name && known.fingerprint == command.fingerprint
                        })
                        .map_or(generation, |known| known.generation);
                    book.ranks.push(RankBook {
                        generation: kept_before,
                        fingerprint: command.fingerprint,
                    });
                    book.by_name.insert(name, rank);
                    (rank, kept_before)
                }
            };
            inscribed.push(Federated {
                name,
                rank,
                provider,
                effect: command.effect,
                admin: command.admin,
                loses_work: command.loses_work,
                generation: held_generation,
                fingerprint: command.fingerprint,
                whole: command.whole,
                parts: Arc::new(command.parts(texts)),
            });
        }
        let (added, withdrawn) = added_and_withdrawn(&before, &inscribed);
        let mut federated = others_of(today.as_deref(), provider);
        federated.extend(inscribed);
        // Published under the book, then what holds each name, in the same hold: the gate, the
        // jobs and the catalogue of today say the same thing once the book is let go.
        self.publish_today(federation, federated, generation);
        drop(book);
        set_provider_generation(&declared, generation);
        Ok(Inscribed {
            generation,
            commands,
            added: t3dd_base::saturated_u32(added),
            withdrawn: t3dd_base::saturated_u32(withdrawn),
            skipped,
            unchanged: false,
        })
    }

    /// Withdraws the commands of the provider of rank `provider` in a new generation, when it has
    /// any, then raises its epoch, both under the book: the generation of today, and how many it
    /// withdrew. The catalogue without its commands is published before the epoch moves, so that
    /// the gate, which reads the epoch before the catalogue, never admits with the new epoch a
    /// command being withdrawn; a call admitted before never leaves, a reading begun before
    /// inscribes nothing.
    fn withdraw(&self, provider: usize) -> Result<(u64, u32), CommandError> {
        let federation = self.federation_or_none()?;
        let declared = federation
            .provider(provider)
            .ok_or_else(crate::gate::internal)?;
        let book = federation.book();
        let today = federation.today();
        let withdrawn = today
            .iter()
            .flat_map(|today| today.commands.iter())
            .filter(|command| command.provider == provider)
            .count();
        let generation = if withdrawn == 0 {
            self.generation()
        } else {
            let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
            self.publish_today(
                federation,
                others_of(today.as_deref(), provider),
                generation,
            );
            generation
        };
        declared.epoch.fetch_add(1, Ordering::SeqCst);
        drop(book);
        if withdrawn > 0 {
            set_provider_generation(&declared, generation);
        }
        Ok((generation, t3dd_base::saturated_u32(withdrawn)))
    }

    /// Makes the catalogue of today of the commands `federated` on the frozen catalogue, whose
    /// commands are never encoded again, nor those of `federated`, each encoded once at its
    /// inscription; publishes it (none when there are none: the frozen catalogue again), writes
    /// what holds each name, then, for a new generation `generation`, says it
    /// (`command.catalog_changed`). On the thread of the inscription, under the book.
    fn publish_today(
        &self,
        federation: &Federation,
        mut federated: Vec<Federated>,
        generation: u64,
    ) {
        federated.sort_by(|left, right| left.name.cmp(right.name));
        if federated.is_empty() {
            federation.publish(None);
        } else {
            let module_names: Vec<&str> = self.modules().collect();
            let encoded: Vec<&catalog::Encoded> = federated
                .iter()
                .map(|command| &command.parts.encoded)
                .collect();
            let merged = catalog::with_federated(&self.catalog, &module_names, &encoded);
            drop(encoded);
            let documents: Vec<[&str; crate::search::FIELDS]> = federated
                .iter()
                .map(|command| {
                    let [name, summary, details, example] = &command.parts.search;
                    [
                        name.as_str(),
                        summary.as_str(),
                        details.as_str(),
                        example.as_str(),
                    ]
                })
                .collect();
            let search = self.search.more_documents(&documents);
            drop(documents);
            let by_name = federated
                .iter()
                .enumerate()
                .map(|(rank, command)| (command.name, rank))
                .collect();
            for command in &federated {
                if let Some(word) = usize::try_from(command.rank)
                    .ok()
                    .and_then(|rank| federation.held.get(rank))
                {
                    word.store(
                        HeldWord {
                            provider: command.provider,
                            effect: command.effect,
                            admin: command.admin,
                        }
                        .write(),
                        Ordering::Release,
                    );
                }
            }
            federation.publish(Some(Arc::new(Today {
                catalog: merged,
                search,
                commands: federated,
                by_name,
            })));
        }
        self.counters.catalog_builds.fetch_add(1, Ordering::Relaxed);
        self.announce_catalog(self.fingerprint(), generation);
    }

    /// The search of `query` in the catalogue of today, best first, at most `limit`: each hit's
    /// name and summary, and its score.
    pub(crate) fn search_today(
        &self,
        query: &str,
        limit: usize,
    ) -> Option<Vec<(String, String, f64)>> {
        let today = self.today()?;
        let host = self.commands.len();
        Some(
            self.search
                .search_with(&today.search, query, limit)
                .into_iter()
                .filter_map(|hit| match hit.rank.checked_sub(host) {
                    None => self
                        .hit_of_the_host(hit.rank)
                        .map(|(name, summary)| (name.to_owned(), summary.to_owned(), hit.score)),
                    Some(rank) => today.commands.get(rank).map(|command| {
                        (
                            command.name.to_owned(),
                            command.summary().to_owned(),
                            hit.score,
                        )
                    }),
                })
                .collect(),
        )
    }
}

/// Where a name an inscription keeps takes its rank, checked before anything moves.
#[derive(Clone, Copy)]
enum Placed {
    /// The table holds it already, at this rank, its place in the book at this index.
    Known { rank: u32, index: usize },
    /// It takes this free place of the table, of this rank.
    New { rank: u32, place: usize },
}

/// The commands of today of every provider but `provider`: their encodings and their fields of
/// search shared, never made again.
fn others_of(today: Option<&Today>, provider: usize) -> Vec<Federated> {
    today
        .iter()
        .flat_map(|today| today.commands.iter())
        .filter(|command| command.provider != provider)
        .cloned()
        .collect()
}

/// `command.limit_exceeded`: the catalogue of `provider` holds `new` new names, past the places
/// left of the table of the federated names, `used` of them taken.
fn table_full(provider: &str, new: usize, federation: &Federation, used: usize) -> CommandError {
    refused_with(
        codes::LIMIT_EXCEEDED,
        format!(
            "the catalogue of the provider {provider} holds {new} new names, past the {} places left of the table of the federated names",
            federation.names.len().saturating_sub(used)
        ),
        vec![
            (
                SETTING_DETAIL,
                BuiltDetail::Text(names::COMMAND_PROVIDER_COMMANDS_MAX.to_owned()),
            ),
            (
                VALUE_DETAIL,
                BuiltDetail::Unsigned(u64::try_from(federation.names.len()).unwrap_or(u64::MAX)),
            ),
        ],
    )
}

/// The entries of `read` an inscription keeps, each with its name as read (never interned
/// here), its two fingerprints and what each catalogue of today reads of it, encoded once for a
/// build that holds texts when `texts`; and the names it skips: an entry without a name (counted
/// as an empty name), a name that does not follow the grammar, outside `domains`, of an unknown
/// class, or met again (its first entry that reads kept). A command a provider inscribed belongs
/// to no module: its member `module` is written `null` before anything reads it.
fn kept_entries(domains: &[&str], read: Vec<Value>) -> (Vec<Kept>, Vec<String>) {
    let mut skipped = Vec::new();
    let mut seen: SeededSet<String> = SeededSet::default();
    let mut kept = Vec::with_capacity(read.len());
    for mut entry in read {
        let command = CatalogCommand::read(&entry);
        let Some(name) = command.name else {
            skipped.push(String::new());
            continue;
        };
        let effect = command.effect.and_then(Effect::parse).filter(|_| {
            check_command_name(name).is_ok()
                && domains.contains(&domain_of(name))
                && !seen.contains(name)
        });
        let Some(effect) = effect else {
            skipped.push(name.to_owned());
            continue;
        };
        let name = name.to_owned();
        let admin = command.admin;
        let loses_work = command.loses_work;
        seen.insert(name.clone());
        catalog::of_no_module(&mut entry);
        let textless = catalog::textless_entry(&entry);
        let fingerprint = ContentHash::of(&serde_json::to_vec(&textless).unwrap_or_default());
        let whole = ContentHash::of(&serde_json::to_vec(&entry).unwrap_or_default());
        kept.push(Kept {
            name,
            effect,
            admin,
            loses_work,
            fingerprint,
            whole,
            entry,
            textless,
        });
    }
    (kept, skipped)
}

/// `command.cancelled`: the provider was disabled while its catalogue was read; nothing is
/// inscribed.
fn disabled_while_read(provider: &str) -> CommandError {
    refused_with(
        codes::CANCELLED,
        format!(
            "the provider {provider} was disabled while its catalogue was read: nothing is inscribed"
        ),
        vec![(PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned()))],
    )
}

/// For the tests: whether the case of the place of `job` waits for it, and whether an answer
/// sits in that case.
#[cfg(test)]
impl Registry {
    pub(crate) fn provider_case(&self, job: JobId) -> (bool, bool) {
        let Some(case) = self
            .federation
            .get()
            .and_then(|federation| federation.shared.place_of(job))
        else {
            return (false, false);
        };
        let held = case.outcome.locked();
        (
            case.job.load(Ordering::SeqCst) == job.raw().to_word(),
            held.is_some(),
        )
    }
}

/// What an inscription did.
struct Inscribed {
    generation: u64,
    commands: Vec<String>,
    added: u32,
    withdrawn: u32,
    skipped: Vec<String>,
    unchanged: bool,
}

/// Notes that the commands of `provider` changed in `generation`.
fn set_provider_generation(provider: &Provider, generation: u64) {
    provider.state.locked().generation = generation;
}

/// The entries of the catalogue `bytes` a provider wrote: refused `command.provider_failed`, the
/// reason in the details, for a text that is not a catalogue `t3dd.catalog.v1` of this level of
/// API.
fn read_catalog(provider: &str, bytes: &[u8]) -> Result<Vec<Value>, CommandError> {
    let mut read: Value = serde_json::from_slice(bytes).map_err(|error| {
        provider_failed(
            provider,
            ("", ""),
            &format!("its catalogue is not JSON: {error}"),
        )
    })?;
    if read[catalog::FORMAT_KEY].as_str() != Some(catalog::CATALOG_FORMAT) {
        return Err(provider_failed(
            provider,
            ("", ""),
            &format!(
                "its catalogue is not of the format {}",
                catalog::CATALOG_FORMAT
            ),
        ));
    }
    if read[catalog::API_LEVEL_KEY].as_u64() != Some(u64::from(catalog::API_LEVEL)) {
        return Err(provider_failed(
            provider,
            ("", ""),
            &format!(
                "its catalogue is not of the level of API {}",
                catalog::API_LEVEL
            ),
        ));
    }
    catalog::take_catalog_commands(&mut read).ok_or_else(|| {
        provider_failed(
            provider,
            ("", ""),
            "its catalogue holds no list of commands",
        )
    })
}

/// Fixed (format): the detail that names the provider of an error.
const PROVIDER_DETAIL: &str = "provider";
/// Fixed (format): the detail that names a setting.
const SETTING_DETAIL: &str = "setting";
/// Fixed (format): the detail of the value of a setting.
const VALUE_DETAIL: &str = "value";
/// Fixed (format): the detail that says what a call cancelled wrote.
const WRITTEN_DETAIL: &str = "written";

/// An error with a built text and its details.
fn refused_with(
    code: t3dd_base::ErrorCode,
    text: String,
    details: Vec<(&'static str, BuiltDetail)>,
) -> CommandError {
    CommandError::built(code, &BUILT, text, details)
}

/// An error with a built text and no detail.
fn refused(code: t3dd_base::ErrorCode, text: String) -> CommandError {
    crate::error::built(code, text)
}

/// `command.provider_failed`: no output that reads, `(exit, error_tail)` as the transport said
/// them (the tail not to trust, marked in the schema of the envelope), `why` the reason.
fn provider_failed(provider: &str, (exit, error_tail): (&str, &str), why: &str) -> CommandError {
    refused_with(
        codes::PROVIDER_FAILED,
        format!("the provider {provider} failed: {why}"),
        vec![
            (PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned())),
            ("exit", BuiltDetail::Text(exit.to_owned())),
            (
                crate::schema::ERROR_TAIL_DETAIL,
                BuiltDetail::Text(error_tail.to_owned()),
            ),
            ("reason", BuiltDetail::Text(why.to_owned())),
        ],
    )
}

/// `command.limit_exceeded`: an output of `bytes` past `most`, the setting named.
fn too_large(provider: &str, bytes: usize, most: u64) -> CommandError {
    refused_with(
        codes::LIMIT_EXCEEDED,
        format!(
            "the output of the provider {provider} passes {most} bytes (`{setting}`)",
            setting = names::COMMAND_PROVIDER_READ_BYTES_MAX
        ),
        vec![
            (PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned())),
            (
                SETTING_DETAIL,
                BuiltDetail::Text(names::COMMAND_PROVIDER_READ_BYTES_MAX.to_owned()),
            ),
            (VALUE_DETAIL, BuiltDetail::Unsigned(most)),
            (
                "bytes",
                BuiltDetail::Unsigned(u64::try_from(bytes).unwrap_or(u64::MAX)),
            ),
        ],
    )
}

/// `command.cancelled` for a federated call, with what it wrote when it is said.
fn cancelled_error(provider: &str, written: Option<&'static str>) -> CommandError {
    let mut details = vec![(PROVIDER_DETAIL, BuiltDetail::Text(provider.to_owned()))];
    if let Some(written) = written {
        details.push((WRITTEN_DETAIL, BuiltDetail::Text(written.to_owned())));
    }
    refused_with(
        codes::CANCELLED,
        format!("the call of the provider {provider} was cancelled"),
        details,
    )
}

/// What a federated call of class `effect` cancelled wrote, as its answer `outcome` says it
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1): `none` for a call that never left; for a write of files or a loss
/// in flight, `unknown`, or what the envelope that came says (`all` done, `none` unchanged,
/// `unknown` failed); nothing said for another class.
fn written_after(effect: Effect, outcome: &ProviderOutcome) -> Option<&'static str> {
    if matches!(outcome, ProviderOutcome::Cancelled { started: false }) {
        return Some(WRITTEN_NONE);
    }
    if !matches!(effect, Effect::Persist | Effect::Destroy) {
        return None;
    }
    Some(match outcome {
        ProviderOutcome::Written(bytes) => {
            match WrittenEnvelope::read(bytes).map(|read| read.status()) {
                Some(Status::Done) => WRITTEN_ALL,
                Some(Status::Unchanged) => WRITTEN_NONE,
                _ => WRITTEN_UNKNOWN,
            }
        }
        // Refused before it left.
        ProviderOutcome::Busy => WRITTEN_NONE,
        _ => WRITTEN_UNKNOWN,
    })
}

/// Fixed (format): every file of the call is written.
const WRITTEN_ALL: &str = "all";
/// Fixed (format): no file of the call is written.
const WRITTEN_NONE: &str = "none";
/// Fixed (format): what the call wrote is not known: its caller reads again.
const WRITTEN_UNKNOWN: &str = "unknown";

// --- The commands of the federation -------------------------------------------------------

/// The commands of the federation (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
pub use declared::SET as FEDERATION_SET;
/// The markers of the commands that inscribe and withdraw a provider, which the tests call.
#[cfg(test)]
pub(crate) use declared::{ProviderDisableCommand, ProviderEnableCommand};

#[crate::command_set]
mod declared {
    use t3dd_base::sync::MutexThroughPoison;

    use crate::codes;
    use crate::context::{ControlCtx, JobCtx, ObserveCtx};
    use crate::decl::{Applied, HandlerResult, JobStep, Plan};
    use crate::endpoint::Grants;
    use crate::error::CommandError;
    use crate::registry::Registry;

    use super::{Federation, ProviderRead, ProviderState, READING_IN_FLIGHT, refused};

    /// Fixed (format): the longest name of a provider an argument holds: a segment of a name.
    const PROVIDER_ARG_MAX_BYTES: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::NAME_MAX_BYTES);

    /// A provider, by its name.
    #[crate::command_args]
    #[reflect(name = "command.provider_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ProviderArgs {
        /// The name of the provider (`dev`, `t3dd`).
        #[reflect(length(1..=PROVIDER_ARG_MAX_BYTES))]
        pub provider: String,
    }

    /// What a reading of the catalogue of a provider inscribed.
    #[crate::command_result]
    #[reflect(name = "command.provider_inscribed", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ProviderInscribed {
        /// The provider.
        #[reflect(trusted)]
        pub provider: String,
        /// The generation of the catalogue its commands are in now.
        pub generation: u64,
        /// The names of its commands inscribed, in their order.
        #[reflect(untrusted)]
        pub commands: Vec<String>,
        /// How many of them are new.
        pub added: u32,
        /// How many of its commands went.
        pub withdrawn: u32,
        /// The names of the entries of its catalogue not inscribed: outside its domains, of a
        /// name that does not follow the grammar, of an unknown class, or met again; an empty
        /// name for an entry without one.
        #[reflect(untrusted)]
        pub skipped: Vec<String>,
    }

    /// What the withdrawal of a provider did.
    #[crate::command_result]
    #[reflect(name = "command.provider_withdrawn", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ProviderWithdrawn {
        /// The provider.
        #[reflect(trusted)]
        pub provider: String,
        /// The generation of the catalogue now.
        pub generation: u64,
        /// How many of its commands went.
        pub withdrawn: u32,
        /// How many of its calls in flight were stopped.
        pub calls_stopped: u32,
    }

    /// One provider declared, and what it is doing.
    #[crate::command_result]
    #[reflect(name = "command.provider_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ProviderEntry {
        /// Its name.
        #[reflect(trusted)]
        pub name: String,
        /// Its domains.
        #[reflect(trusted)]
        pub domains: Vec<String>,
        /// `off` (declared, nothing inscribed), `reading` (a reading in flight), `on` (commands
        /// inscribed) or `failed` (nothing inscribed, its last reading failed).
        #[reflect(trusted)]
        pub state: String,
        /// The generation its commands last changed in; 0 before.
        pub generation: u64,
        /// Its commands inscribed.
        pub commands: u32,
        /// Its calls waiting for their answer.
        pub calls_in_flight: u32,
        /// The code of its last reading that failed; empty after one that read.
        #[reflect(trusted)]
        pub last_error: String,
        /// The message of its last reading that failed: it may carry the end of an error output.
        #[reflect(untrusted)]
        pub last_error_message: String,
    }

    /// The providers declared.
    #[crate::command_result]
    #[reflect(name = "command.provider_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ProviderList {
        /// Each provider, in the order of its declaration.
        pub providers: Vec<ProviderEntry>,
    }

    /// Fixed (format): the states of a provider.
    const STATE_OFF: &str = "off";
    const STATE_READING: &str = "reading";
    const STATE_ON: &str = "on";
    const STATE_FAILED: &str = "failed";

    /// Where the reading of `command.provider.enable` stands, from one step of its job to the
    /// next.
    enum Reading {
        /// Nothing asked.
        Start,
        /// The catalogue of the provider of this rank is asked, in this epoch of the provider.
        Asked(usize, u64),
    }

    /// Read the catalogue of a provider outside the host again and inscribe its commands.
    #[command(
        name = "command.provider.enable",
        effect = control,
        phase = background,
        scope = global,
        priority = background,
        example(args = "{\"provider\":\"dev\"}"),
        errors(
            codes::PROVIDER_FAILED,
            codes::PROVIDER_TIMED_OUT,
            codes::LIMIT_EXCEEDED,
            codes::INVALID_STATE,
            codes::NOT_FOUND,
            codes::BUSY,
        ),
        checked_by = check_enable,
    )]
    pub(crate) fn provider_enable(
        args: &ProviderArgs,
        out: &mut ProviderInscribed,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let registry = ctx.registry();
        let federation = registry.federation_or_none()?;
        let job = ctx.job();
        let call = (ctx.control.invocation, ctx.control.track);
        let step = ctx.state(|_| Ok(Reading::Start))?;
        let (rank, epoch) = match *step {
            Reading::Start => {
                let rank = provider_rank(federation, &args.provider)?;
                let provider = federation
                    .provider(rank)
                    .ok_or_else(crate::gate::internal)?;
                claim_reading(registry, &provider.state, job)?;
                #[cfg(test)]
                if let Some(hook) = federation.before_reading.get() {
                    hook(registry, job);
                }
                let reply = federation
                    .reply(job, rank, call, std::sync::Arc::clone(&provider.wake))
                    .ok_or_else(crate::gate::internal)?;
                // The epoch read once its case waits, across a barrier, and with the reading
                // handed, under the lock of the hand over, which `command.provider.disable` holds
                // from its raise of the epoch to its close.
                core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
                let hand = provider.hand();
                // Cancelled meanwhile (by a disable that closed the transport while it held the
                // lock, or by `job.cancel`): the reading never leaves, and the next step ends the
                // job cancelled.
                if registry.job_cancel_asked(job) {
                    drop(hand);
                    federation.release(job);
                    drop(reply);
                    return Ok(JobStep::Continue);
                }
                // Closed by the program that stops: the reading never leaves.
                if provider.closed() {
                    drop(hand);
                    federation.release(job);
                    drop(reply);
                    return Err(refused(
                        codes::INVALID_STATE,
                        format!(
                            "the provider {} is closed: its program stops",
                            provider.name
                        ),
                    ));
                }
                let epoch = provider.epoch();
                *step = Reading::Asked(rank, epoch);
                provider.transport.read_catalog(
                    ProviderRead {
                        most_bytes: registry.read_bytes_max(),
                    },
                    reply,
                );
                drop(hand);
                // Against `job.cancel`, which writes the cancel, passes a barrier, then looks for
                // the reading in its case: one of the two sees the other, and the transport hears
                // it, the cancel come before the case waited or after.
                core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
                if ctx.is_cancelled() {
                    registry.cancel_provider_call(job);
                }
                ctx.sleep();
                return Ok(JobStep::Continue);
            }
            Reading::Asked(rank, epoch) => (rank, epoch),
        };
        let Some(outcome) = federation.take_outcome(job) else {
            ctx.sleep();
            return Ok(JobStep::Continue);
        };
        let provider = federation
            .provider(rank)
            .ok_or_else(crate::gate::internal)?;
        #[cfg(test)]
        if let Some(hook) = federation.before_inscription.get() {
            hook(registry);
        }
        let inscribed = match outcome {
            super::ProviderOutcome::Written(bytes) => registry.inscribe(rank, epoch, &bytes),
            outcome => Err(registry.outcome_error(provider.name, outcome, ctx.control.track)),
        };
        let mut state = provider.state.locked();
        state.reading = None;
        let inscribed = match inscribed {
            Ok(inscribed) => {
                state.last_error = None;
                inscribed
            }
            Err(error) => {
                state.last_error = Some((
                    error.code().as_str().to_owned(),
                    crate::envelope::message_text(&error),
                ));
                return Err(error);
            }
        };
        drop(state);
        ctx.control.unchanged = inscribed.unchanged;
        *out = ProviderInscribed {
            provider: provider.name.to_owned(),
            generation: inscribed.generation,
            commands: inscribed.commands,
            added: inscribed.added,
            withdrawn: inscribed.withdrawn,
            skipped: inscribed.skipped,
        };
        Ok(JobStep::Done)
    }

    /// What `command.provider.enable` would change.
    #[plan]
    fn provider_enable_plan(
        args: &ProviderArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let registry = ctx.registry();
        let federation = registry.federation_or_none()?;
        let rank = provider_rank(federation, &args.provider)?;
        Ok(Plan {
            summary: format!(
                "reads the catalogue of {} again; {} commands inscribed now",
                args.provider,
                inscribed_count(registry, rank)
            ),
            starts_job: true,
            ..Plan::default()
        })
    }

    /// The check of `command.provider.enable` at the gate: the provider declared, no reading of
    /// its catalogue in flight; then the scopes of its class.
    fn check_enable(
        registry: &Registry,
        args: &ProviderArgs,
        grants: Grants,
    ) -> Result<bool, CommandError> {
        let federation = registry.federation_or_none()?;
        let rank = provider_rank(federation, &args.provider)?;
        let provider = federation
            .provider(rank)
            .ok_or_else(crate::gate::internal)?;
        if let Some(job) = reading_job(registry, &provider.state) {
            return Err(reading_in_flight(job));
        }
        Registry::admit_scopes(
            <ProviderEnableCommand as crate::decl::TypedCommand>::DECL,
            grants,
            true,
        )
    }

    /// Withdraw the commands of a provider outside the host and stop its calls.
    #[command(
        name = "command.provider.disable",
        effect = control,
        phase = immediate,
        example(args = "{\"provider\":\"dev\"}"),
        errors(codes::NOT_FOUND),
    )]
    pub(crate) fn provider_disable(
        args: &ProviderArgs,
        out: &mut ProviderWithdrawn,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let federation = registry.federation_or_none()?;
        let rank = provider_rank(federation, &args.provider)?;
        let provider = federation
            .provider(rank)
            .ok_or_else(crate::gate::internal)?;
        // Held from the raise of the epoch to the close: a hand over reads the epoch and hands
        // its call under it, so that either its call is in a case here, cancelled before the
        // close, or it reads the epoch raised and never leaves.
        let hand = provider.hand();
        let (generation, withdrawn) = registry.withdraw(rank)?;
        // Each call in flight cancelled, then the transport closed: each answers, and its job
        // ends `cancelled`.
        let calls: Vec<_> = federation.calls_of(rank).collect();
        let mut calls_stopped = 0_u32;
        for job in calls {
            if registry.cancel_job(job).unwrap_or(false) {
                calls_stopped = calls_stopped.saturating_add(1);
            }
        }
        provider.transport.close();
        drop(hand);
        *out = ProviderWithdrawn {
            provider: provider.name.to_owned(),
            generation,
            withdrawn,
            calls_stopped,
        };
        Ok(if withdrawn == 0 && calls_stopped == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        })
    }

    /// What `command.provider.disable` would change.
    #[plan]
    fn provider_disable_plan(
        args: &ProviderArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let registry = ctx.registry();
        let federation = registry.federation_or_none()?;
        let rank = provider_rank(federation, &args.provider)?;
        Ok(Plan {
            summary: format!(
                "withdraws the {} commands of {} and stops its calls; command.provider.enable inscribes them again",
                inscribed_count(registry, rank),
                args.provider
            ),
            ..Plan::default()
        })
    }

    // The refusal of a line of a provider names this command by the name of `commands.rs`: the
    // declaration below carries the same, or the crate does not build.
    const _: () = assert!(
        t3dd_base::same_text(
            ProviderListCommand::REF.name.as_bytes(),
            crate::commands::PROVIDER_LIST.as_bytes(),
        ),
        "the name of command.provider.list differs from that of commands.rs",
    );

    /// List the providers outside the host, their state, their generation and their last error.
    #[command(
        name = "command.provider.list",
        effect = observe,
        phase = immediate,
        example(args = "{}"),
    )]
    fn provider_list(
        _args: &crate::commands::NoArgs,
        out: &mut ProviderList,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let registry = ctx.registry();
        let Some(federation) = registry.federation.get() else {
            return Ok(Applied::Done);
        };
        for (rank, provider) in federation.providers().iter().enumerate() {
            let commands = inscribed_count(registry, rank);
            let reading = reading_job(registry, &provider.state).is_some();
            let state = provider.state.locked();
            let (last_error, last_error_message) = state.last_error.clone().unwrap_or_default();
            out.providers.push(ProviderEntry {
                name: provider.name.to_owned(),
                domains: provider
                    .domains
                    .iter()
                    .map(|domain| (*domain).to_owned())
                    .collect(),
                state: if reading {
                    STATE_READING
                } else if commands > 0 {
                    STATE_ON
                } else if state.last_error.is_some() {
                    STATE_FAILED
                } else {
                    STATE_OFF
                }
                .to_owned(),
                generation: state.generation,
                commands,
                calls_in_flight: t3dd_base::saturated_u32(federation.calls_of(rank).count()),
                last_error,
                last_error_message,
            });
        }
        Ok(Applied::Done)
    }

    /// The rank of the provider named `name`: `command.not_found` when none is declared so.
    fn provider_rank(federation: &Federation, name: &str) -> Result<usize, CommandError> {
        federation
            .provider_rank(name)
            .ok_or_else(|| refused(codes::NOT_FOUND, format!("no provider is named {name}")))
    }

    /// The commands the provider of rank `rank` has inscribed.
    fn inscribed_count(registry: &Registry, rank: usize) -> u32 {
        t3dd_base::saturated_u32(registry.today().map_or(0, |today| {
            today
                .commands
                .iter()
                .filter(|command| command.provider == rank)
                .count()
        }))
    }

    /// The job that reads the catalogue of a provider, while it runs.
    fn reading_job(
        registry: &Registry,
        state: &std::sync::Mutex<ProviderState>,
    ) -> Option<crate::ids::JobId> {
        let job = state.locked().reading?;
        registry
            .job_info(job)
            .is_some_and(|info| !info.state.is_over())
            .then_some(job)
    }

    /// Notes `job` as the one that reads the catalogue: refused `command.invalid_state`, with the
    /// job in flight, while another runs.
    fn claim_reading(
        registry: &Registry,
        state: &std::sync::Mutex<ProviderState>,
        job: crate::ids::JobId,
    ) -> Result<(), CommandError> {
        let mut held = state.locked();
        if let Some(other) = held.reading.filter(|other| {
            *other != job
                && registry
                    .job_info(*other)
                    .is_some_and(|info| !info.state.is_over())
        }) {
            return Err(reading_in_flight(other));
        }
        held.reading = Some(job);
        Ok(())
    }

    /// `command.invalid_state`: a reading of the catalogue of the provider is in flight, by the
    /// job `job`, which `job.wait` follows.
    fn reading_in_flight(job: crate::ids::JobId) -> CommandError {
        CommandError::built(
            codes::INVALID_STATE,
            &READING_IN_FLIGHT,
            format!("a reading of the catalogue of this provider is in flight: the job {job}"),
            vec![("job", t3dd_base::BuiltDetail::Text(job.to_string()))],
        )
    }
}

/// The public names of the commands of the federation, `command.provider.*`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 3] = [
        "command.provider.disable",
        "command.provider.enable",
        "command.provider.list",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        crate::test_support::assert_names_pinned(&super::declared::SET, &NAMES);
    }
}
