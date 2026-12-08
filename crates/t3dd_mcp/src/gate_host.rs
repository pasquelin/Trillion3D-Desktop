//! The gate of a registry in the same process, as the MCP surface sees it (docs/design/
//! commandes.md, amendment 33 points 5 to 7 and 10): what a host that is never a game serves MCP
//! with, on its own standard input and output.
//!
//! A call goes through the one gate (`Registry::call`) with the source of the connection: of
//! the origin `link`, made by an agent, never with `approve`. That source is held under a lock
//! while the call is deposited, never while it waits. A call answered at once goes back at
//! once. A call queued for a boundary waits, asleep, in a place of the table of the answers,
//! made once at the construction with `McpSettings::call_threads` places; the router, a thread
//! the host gives, woken by the registry when envelopes wait, hands each one to the call that
//! waits for it, by its invocation. An envelope no call waits for (the end of a job already
//! answered `pending`) stays with the registry, which keeps the outcome of a job for
//! `job.status`, and is counted. At rest, the router sleeps. When the host stops serving its
//! registry, [`GateHost::close`] answers `link.interrupted` to every call that waits, and to
//! every call that comes after: never a silence (§3.9.3).
//!
//! A call its client cancels gets nothing written: its place is given back when its envelope
//! comes, at the next boundary of the host, or at the close, and the envelope is dropped by the
//! server; a wait held, cancelled (by its client, or by the end of its connection), leaves at
//! once: its wait leaves the source, its place and its thread are given back, and nothing
//! answers it. A wait (`job.wait`, `event.read` with a duration) is held until its answer of end:
//! the gate answers it `pending` now, marked `answer_follows`, and a wait of the source gives
//! that answer later; the call waits for it in its place, as a call queued for a boundary does,
//! never holding the source. At each wake, and at the nearest deadline of the waits of the
//! source (read without the lock of the source), the router serves those waits: a wait whose
//! job ended, whose events came, or whose time is past gives its place back, and its answer goes
//! to its call. Between two, the router sleeps: no round at rest, none before a deadline, and a
//! wait wakes it only when it brings that deadline earlier.
//!
//! The source keeps its keys of request (amendment 43 points 28 to 30, `mcp.request_keys_kept`
//! and `mcp.request_keys_bytes`): every answer of a call that holds a key is given to
//! `CallSource::remember` under the lock of the source before any call reads it, so that a call
//! again by its key finds either its first call in flight or its answer kept, never neither. The
//! answer of a call is taken by the call itself, which holds the source; an answer the router
//! hands holds the source first, tried, never waited for: held, it waits for the call that holds
//! the source, as an envelope held for a deposit does. An answer is measured off every lock of
//! the table; one longer than `mcp.request_keys_bytes`, or without JSON, is kept as a short
//! refusal that says the call ran; an answer the table would not keep (a kept answer given
//! again, a dry run, a refusal) is never measured. One call at most waits for an invocation: a
//! call again whose first call still waits, or leaves, is refused `busy` at once, never kept, its
//! key left in flight. A call again that joins a first call nobody waits for any more (one
//! cancelled while its job runs, one waiting for a person) waits for its answer as long as its
//! own `wait_ms` allows, then hears `command.timeout`, worth retrying by the same key; it can be
//! cancelled, and its cancellation leaves the wait of no other call.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::thread::Thread;
use std::time::{Duration, Instant};

use t3dd_base::{ErrorCode, ErrorMessage, MessageArgs, MessageTemplate};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, CommandError, Envelope, InvocationId, JsonMeasure,
    KeyTaking, MAIN_TRACK, NearestWait, OutboundWaker, Registry, Status, codes,
};

use crate::host::{HostCall, McpHost};
use crate::plan_b::ServeThreads;
use crate::settings::McpSettings;

/// The name of the thread that hands the envelopes to the calls that wait for them.
const ROUTER_THREAD: &str = "t3dd-mcp-answers";

/// The refusal of a call again of a key whose first call still waits in the gate (amendment 43
/// point 42).
static CALL_AGAIN_WAITS: MessageTemplate = MessageTemplate::checked(
    "a call of this key already waits on this connection: its answer goes to it; call again once it is answered, in {retry_after_ms} ms at the earliest",
    &["retry_after_ms"],
    None,
    None,
);

/// The answer of a call again joined under its key whose wait ran out, its first call running
/// still: nothing kept, the key left in flight.
static FIRST_RUNS_STILL: MessageTemplate = MessageTemplate::checked(
    "the first call of this key runs still, and did not answer within the wait: call again by the same key in {retry_after_ms} ms to wait for its answer",
    &["retry_after_ms"],
    None,
    None,
);

/// The refusal kept under a key in the place of an answer longer than
/// `mcp.request_keys_bytes` (amendment 43 point 30 (c)).
static TOO_LONG_TO_KEEP: MessageTemplate = MessageTemplate::checked(
    "the call was applied, and its answer is too long to keep under its key: do not call it again; read its result again, in parts smaller than mcp.request_keys_bytes",
    &[],
    None,
    None,
);

/// The refusal kept under a key in the place of an answer without JSON (amendment 43 point 43).
static UNWRITABLE: MessageTemplate = MessageTemplate::checked(
    "the call ran, and its answer cannot be written: do not call it again; read its result another way",
    &[],
    None,
    None,
);

/// What a key of request keeps of an answer, measured once, off every lock of the table: the
/// answer itself when `in_place` is empty, or that short envelope; the bytes it counts; and
/// what the table does with it, when read under the lock of the source still held until it is
/// given (`None`: looked for again then).
struct Kept {
    in_place: Option<Box<Envelope>>,
    bytes: u64,
    taken: Option<KeyTaking>,
}

/// An envelope on its way to its call, with what its key keeps of it while not yet given to
/// the source: `None` for an answer without a key, when the gate keeps none, or once given.
struct Outbound {
    envelope: Box<Envelope>,
    kept: Option<Kept>,
}

/// Gives the source what the key of `envelope` keeps of it, if it keeps something.
fn remember(source: &mut CallSource, envelope: &Envelope, kept: Option<&Kept>) {
    let Some(kept) = kept else {
        return;
    };
    let given = kept.in_place.as_deref().unwrap_or(envelope);
    match kept.taken {
        Some(taken) => source.remember_taken(taken, given, kept.bytes),
        None => source.remember(given, kept.bytes),
    }
}

/// The short envelope a key keeps in the place of `envelope`, said with `code` and the text of
/// `template`: for an answer `pending` (the call runs still), a short `pending` of the same
/// invocation and job, without result, which the end of the call replaces; for an answer of
/// end, its refusal, not worth retrying, since the call ran.
fn in_place_of(
    envelope: &Envelope,
    code: ErrorCode,
    template: &'static MessageTemplate,
) -> Envelope {
    let mut kept = refusal(envelope.invocation, code, template, MessageArgs::EMPTY);
    if envelope.status == Status::Pending {
        kept.status = Status::Pending;
        kept.error = None;
        kept.job = envelope.job;
    }
    kept.command = envelope.command;
    kept.track = envelope.track;
    kept.request_key.clone_from(&envelope.request_key);
    kept
}

/// The answer, worth retrying by the same key and never kept, of a call again joined under its
/// key: the refusal `busy` of one whose first call still waits (of no invocation,
/// `CALL_AGAIN_WAITS`), or the `command.timeout` of one whose own wait ran out
/// (`FIRST_RUNS_STILL`).
fn call_again_refused(
    invocation: InvocationId,
    code: ErrorCode,
    template: &'static MessageTemplate,
    args: MessageArgs,
) -> Box<Envelope> {
    let mut refused = refusal(invocation, code, template, args);
    refused.error = refused.error.map(CommandError::worth_retrying);
    Box::new(refused)
}

/// The answer of a call again joined under its key to the call `invocation`, its own wait run
/// out or none asked: `command.timeout`, worth retrying by the same key after
/// `retry_after_ms`, never kept.
fn first_runs_still(invocation: InvocationId, retry_after_ms: u64) -> Box<Envelope> {
    call_again_refused(
        invocation,
        codes::TIMEOUT,
        &FIRST_RUNS_STILL,
        retry_args(retry_after_ms),
    )
}

/// The arguments of a refusal worth retrying: the delay it advises, `retry_after_ms`.
fn retry_args(retry_after_ms: u64) -> MessageArgs {
    let mut args = MessageArgs::EMPTY;
    args.writer().write_all(&[&retry_after_ms]);
    args
}

/// The wait `call` asked: the field `wait_ms` of the arguments of `command.call`, the one way a
/// call carries a key of request to this host; 0 for any other call, or arguments without a key
/// (no call again can be joined without one) or without a wait. Read before the gate, off every
/// lock, and parsed only for a call by name that names a key.
fn asked_wait_ms(call: &HostCall<'_>) -> u32 {
    if call.name != t3dd_command::CALL_BY_NAME
        || !call.args.contains(t3dd_command::CALL_BY_NAME_KEY_FIELD)
    {
        return 0;
    }
    serde_json::from_str::<AskedWait>(call.args)
        .ok()
        .and_then(|asked| asked.0)
        .map_or(0, t3dd_base::noise::saturated_u32_of)
}

/// The field `wait_ms` of the arguments of `command.call`, read alone: every other field is
/// skipped, no tree of values is made, and no name is copied.
struct AskedWait(Option<u64>);

impl<'de> serde::Deserialize<'de> for AskedWait {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(AskedWaitVisitor)
    }
}

/// Reads [`AskedWait`] from the object of the arguments.
struct AskedWaitVisitor;

impl<'de> serde::de::Visitor<'de> for AskedWaitVisitor {
    type Value = AskedWait;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("the arguments of command.call, an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<AskedWait, A::Error> {
        let mut wait = None;
        while let Some(WaitField(found)) = map.next_key()? {
            if found {
                wait = map.next_value::<Option<u64>>()?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        Ok(AskedWait(wait))
    }
}

/// A name of a field of the arguments of `command.call`: whether it is
/// `t3dd_command::CALL_BY_NAME_WAIT_FIELD`, compared where it is read, never copied.
struct WaitField(bool);

impl<'de> serde::Deserialize<'de> for WaitField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_identifier(WaitFieldVisitor)
    }
}

/// Reads [`WaitField`].
struct WaitFieldVisitor;

impl serde::de::Visitor<'_> for WaitFieldVisitor {
    type Value = WaitField;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("the name of a field")
    }

    fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<WaitField, E> {
        Ok(WaitField(name == t3dd_command::CALL_BY_NAME_WAIT_FIELD))
    }
}

/// A refusal the gate makes of the call `invocation`, with `code` and the text of `template`
/// filled with `args`:
/// an envelope that never enters the registry.
fn refusal(
    invocation: InvocationId,
    code: ErrorCode,
    template: &'static MessageTemplate,
    args: MessageArgs,
) -> Envelope {
    let mut refusal = Envelope::link_interrupted(invocation);
    refusal.error = Some(CommandError::new(
        code,
        ErrorMessage::Encoded { template, args },
    ));
    refusal
}

/// One place of the table of the answers.
enum Slot {
    /// Free.
    Free,
    /// Taken by a call on its way through the gate.
    Reserved,
    /// A call waits for the envelope of its invocation: queued for a boundary, or held for a
    /// wait. A wait held carries what finds it when it is cancelled ([`caller_of`] its flag),
    /// when the server gave one.
    Waiting {
        invocation: InvocationId,
        caller: Option<usize>,
    },
    /// The envelope of the call that waits here.
    Answered(Box<Envelope>),
    /// The gate closed while the call waited here.
    Interrupted,
    /// The wait held here for `invocation` was cancelled: its call leaves without an answer, and
    /// gives the place back once its wait left the source; till then, a call again of its key
    /// is refused `busy`, as while it waited.
    Left { invocation: InvocationId },
}

impl Slot {
    /// The call that waits here leaves, its wait cancelled; whether one waited.
    fn leave(&mut self) -> bool {
        let Self::Waiting { invocation, .. } = *self else {
            return false;
        };
        *self = Self::Left { invocation };
        true
    }
}

/// The table of the answers, under its lock.
struct Table {
    slots: Box<[Slot]>,
    /// Closed: every call that waits, and every call that comes, hears `link.interrupted`.
    closed: bool,
    /// An envelope the router found while a call was on its way through the gate, no call
    /// waiting for it yet: perhaps the envelope of that very call, which the gate queued and the
    /// boundary answered before the call took its place. Or an answer under a key the router
    /// found while a call held the source, not yet given to it. The router takes nothing more
    /// from the registry until that call took it or left it.
    held: Option<Outbound>,
    /// The router found the source held by a call on its way through the gate: that call wakes
    /// it once it gave the source back, to serve the waits of the source.
    waits_due: bool,
    /// The calls asleep until a place is given back, every place taken: counted by those calls
    /// alone, never by a call that finds a place.
    waiting_for_place: usize,
}

/// Where the router's thread stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Life {
    /// Started, held: it takes nothing until the gate is made, or refused.
    Held,
    /// Let go: it serves.
    Released,
    /// The gate was refused: it ends without a round.
    Refused,
    /// It ended.
    Ended,
}

/// What the router reads and the waker of the registry writes.
struct Router {
    /// The router's thread, once it started: what the waker unparks.
    thread: OnceLock<Thread>,
    /// Woken since its last round.
    woken: AtomicBool,
    /// The gate closed: its last round, then it ends.
    closing: AtomicBool,
    /// The rounds it ended (`GateHost::router_rounds`): the first, then one for the wakes that
    /// came since the last round began; counted once the round is over (its waits served too).
    rounds: AtomicU64,
    /// The times it fell asleep, no wake waiting: counted once each, by the router alone.
    sleeps: AtomicU64,
    /// Where its thread stands.
    life: Mutex<Life>,
    /// Wakes the router held at its start, and who waits for its end.
    life_wake: Condvar,
}

/// The answers of the calls of a gate: the table, what wakes each call, and the router.
struct Answers {
    table: Mutex<Table>,
    /// One per place: wakes the call that waits there, alone.
    called: Box<[Condvar]>,
    /// Wakes a call that waits for a free place.
    room: Condvar,
    /// A call is on its way through the gate, under the lock of the source: at most one.
    depositing: AtomicBool,
    router: Router,
    /// The envelopes no call waited for, left with the registry.
    unclaimed: AtomicU64,
    /// The bytes the answers kept under the keys of the source may take
    /// (`mcp.request_keys_bytes`); `None` when the source keeps no key (`mcp.request_keys_kept`
    /// at 0), and no answer is measured.
    keys_bytes: Option<u64>,
}

/// What the router read of the key of an answer, with a short look at the source.
enum KeyRead {
    /// The table takes nothing of it (no key, a source that keeps none, a key not of this
    /// call): nothing to give, the source not taken to hand it.
    Nothing,
    /// Its call ran nothing: given unmeasured, it lets the key go.
    NothingRan,
    /// The table keeps it: measured.
    Keeps,
    /// A call held the source: measured, given under the source later.
    Unread,
}

/// What a call that waited in its place got.
enum Awaited {
    /// The envelope of its invocation.
    Given(Box<Envelope>),
    /// The gate closed first: `link.interrupted`. Its place is given back.
    Interrupted,
    /// It was cancelled first: no answer. Its place is still its own, left, until its wait left
    /// the source.
    Left,
    /// A call again joined under its key: its own wait ran out first. Its place is given back.
    RanOut,
}

/// What the gate gave a call, read under the lock of the source.
struct Gave {
    ticket: CallTicket,
    /// What the key of its answer now keeps of it, measured.
    kept: Option<Kept>,
    /// Its answer now announces a second one (the mark `answer_follows`).
    answered_later: bool,
    /// What finds the call held when it is cancelled.
    caller: Option<usize>,
    /// A call again joined under its key, with no wait in the source: its own wait bounds it.
    rejoined: bool,
    /// The wait it asked, bounded (`Registry::joined_wait`): none answers it at once.
    wait: Option<Duration>,
    /// The delay a refusal worth retrying advises (`Registry::retry_after_ms`).
    retry_after_ms: u64,
    /// The invocation a call that waits was given, when it is not one its source just drew for
    /// it: a call again joined under its key, or a call that started a job, which drew the
    /// number of its job after its own.
    joined: Option<InvocationId>,
}

/// Where a call stands once the gate answered it.
enum Deposited {
    /// Its envelope, now.
    Now(Box<Envelope>),
    /// Queued: it waits in its place for the envelope of its invocation.
    Wait(InvocationId),
    /// The gate closed: `link.interrupted`, with its invocation when the gate gave one.
    Interrupted(Option<InvocationId>),
}

impl Answers {
    /// `places` places, all free, the router not started; the answers kept under the keys of
    /// the source within `keys_bytes`, `None` when it keeps none.
    fn new(places: usize, keys_bytes: Option<u64>) -> Self {
        Self {
            table: Mutex::new(Table {
                slots: (0..places).map(|_| Slot::Free).collect(),
                closed: false,
                held: None,
                waits_due: false,
                waiting_for_place: 0,
            }),
            called: (0..places).map(|_| Condvar::new()).collect(),
            room: Condvar::new(),
            depositing: AtomicBool::new(false),
            router: Router {
                thread: OnceLock::new(),
                woken: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                rounds: AtomicU64::new(0),
                sleeps: AtomicU64::new(0),
                life: Mutex::new(Life::Held),
                life_wake: Condvar::new(),
            },
            unclaimed: AtomicU64::new(0),
            keys_bytes,
        }
    }

    /// What the table of the source does with `envelope`, read now with a short look at it, let
    /// go at once.
    fn key_read(&self, source: &Mutex<CallSource>, envelope: &Envelope) -> KeyRead {
        if self.keys_bytes.is_none() || envelope.request_key.is_none() {
            return KeyRead::Nothing;
        }
        let Some(source) = first_look(source) else {
            return KeyRead::Unread;
        };
        match source.key_taking(envelope) {
            None => KeyRead::Nothing,
            Some(taken) if taken.keeps() => KeyRead::Keeps,
            Some(_) => KeyRead::NothingRan,
        }
    }

    /// What the key of `envelope` keeps of it, as the source held now reads it: one search of
    /// its table ([`CallSource::key_taking`]), applied without another while the source stays
    /// held; nothing when the table takes nothing of it.
    fn kept_under(
        &self,
        registry: &Registry,
        envelope: &Envelope,
        source: &CallSource,
    ) -> Option<Kept> {
        self.keys_bytes?;
        let taken = source.key_taking(envelope)?;
        let mut kept = self.kept_of(registry, envelope, Some(taken.keeps()))?;
        kept.taken = Some(taken);
        Some(kept)
    }

    /// What the key of `envelope` keeps of it, measured without being written, no further than
    /// `mcp.request_keys_bytes`: `None` for an answer without a key, or when the source keeps
    /// none. One serialization that stops at the bound, for an answer under a key alone. An
    /// answer the table does not keep (`awaits` false) is not measured: it is given unmeasured,
    /// which lets a key go when nothing ran and does nothing else. Unread (`None`: a call held
    /// the source), it is measured. No race loses an answer the table keeps: what the table does
    /// with one envelope only goes from something to nothing (`CallSource::key_taking`), so an
    /// answer read as not kept is never kept later.
    fn kept_of(
        &self,
        registry: &Registry,
        envelope: &Envelope,
        awaits: Option<bool>,
    ) -> Option<Kept> {
        let most = self.keys_bytes?;
        envelope.request_key.as_ref()?;
        if awaits == Some(false) {
            return Some(Kept {
                in_place: None,
                bytes: 0,
                taken: None,
            });
        }
        let (code, template) = match envelope.measure_json(registry, most) {
            JsonMeasure::Fits(bytes) => {
                return Some(Kept {
                    in_place: None,
                    bytes,
                    taken: None,
                });
            }
            JsonMeasure::Past => (codes::ANSWER_TOO_LARGE, &TOO_LONG_TO_KEEP),
            JsonMeasure::Unwritable => (codes::IO_FAILED, &UNWRITABLE),
        };
        let short = in_place_of(envelope, code, template);
        // Unbounded, a short envelope always fits.
        let bytes = match short.measure_json(registry, u64::MAX) {
            JsonMeasure::Fits(bytes) => bytes,
            JsonMeasure::Past | JsonMeasure::Unwritable => 0,
        };
        Some(Kept {
            in_place: Some(Box::new(short)),
            bytes,
            taken: None,
        })
    }

    /// The table; a poisoned lock is taken as it is (every place stays whole).
    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes the router: lock-free, allocates nothing. Raised by an exchange, as the router
    /// lowers it: every write of the flag reads the one before, so that the exchange of the
    /// router takes what each wake before it published, not only what the last one did.
    fn wake_router(&self) {
        let _raised = self.router.woken.swap(true, Ordering::SeqCst);
        if let Some(thread) = self.router.thread.get() {
            thread.unpark();
        }
    }

    /// A free place, the caller asleep until one is given back; `None` once the gate closed.
    /// Only a call that finds no place counts itself among those waiting for one.
    fn reserve(&self) -> Option<usize> {
        let mut table = self.table();
        let asked = match take_place(&mut table) {
            Some(asked) => asked,
            None => {
                table.waiting_for_place += 1;
                let asked = loop {
                    table = self
                        .room
                        .wait(table)
                        .unwrap_or_else(PoisonError::into_inner);
                    if let Some(asked) = take_place(&mut table) {
                        break asked;
                    }
                };
                table.waiting_for_place -= 1;
                asked
            }
        };
        match asked {
            PlaceAsked::Taken(rank) => Some(rank),
            PlaceAsked::Closed => None,
        }
    }

    /// Gives back the place `rank`, to a call that waits for one, woken only when one does. No
    /// wake is lost: the count and the places are read and written under the same lock of the
    /// table. A call counts itself before it sleeps and gives the lock back only by sleeping:
    /// counted, it sleeps already, or wakes to look again. Not yet counted, it looks at the
    /// places after this one is given back, and takes it.
    fn free(&self, table: &mut Table, rank: usize) {
        table.slots[rank] = Slot::Free;
        if table.waiting_for_place > 0 {
            self.room.notify_one();
        }
    }

    /// The end of the deposit of the call in place `rank`, under the lock of the table: what the
    /// gate answered becomes where the call stands. A call answered `pending` now whose answer
    /// announces a second one (`answered_later`, the mark `answer_follows`) waits for that answer
    /// in its place, as a call queued for a boundary does, found by `caller` when it is
    /// cancelled. An envelope the router held meanwhile
    /// is this call's, or no call's (every other call took its place before its deposit ended):
    /// taken, or left with the registry and counted; the router, which stopped for it, is woken
    /// to go on.
    ///
    /// Under the lock of the source too, which the call holds: its answer now, and an envelope
    /// held under a key, are given to the source before any other call reads it. A call again
    /// joined under its key while its first call waits, or leaves, in a place is refused `busy`
    /// at once, never kept, its key left in flight for that first call (amendment 43 point 42).
    fn deposited(
        &self,
        table: &mut Table,
        rank: usize,
        gave: Gave,
        source: &mut CallSource,
    ) -> Deposited {
        self.depositing.store(false, Ordering::SeqCst);
        let held = table.held.take();
        let resume = held.is_some();
        let refused = gave
            .joined
            .is_some_and(|invocation| awaited(table, invocation));
        let (deposited, other) = if refused {
            let busy = call_again_refused(
                InvocationId::NONE,
                codes::BUSY,
                &CALL_AGAIN_WAITS,
                retry_args(gave.retry_after_ms),
            );
            (Deposited::Now(busy), held)
        } else {
            match gave.ticket {
                // Its answer of end comes from a service of the waits, never through the
                // outbound queue: no envelope held is its own, and its answer now is dropped
                // for it.
                CallTicket::Ready(envelope) if gave.answered_later => {
                    (wait_in(table, rank, envelope.invocation, gave.caller), held)
                }
                CallTicket::Ready(envelope) => {
                    remember(source, &envelope, gave.kept.as_ref());
                    (Deposited::Now(envelope), held)
                }
                CallTicket::Queued(invocation) => match held {
                    Some(held) if held.envelope.invocation == invocation => {
                        remember(source, &held.envelope, held.kept.as_ref());
                        (Deposited::Now(held.envelope), None)
                    }
                    // A call again that asked no wait never takes a place to wait in: answered
                    // now, as a poll without a wait is.
                    other if gave.rejoined && gave.wait.is_none() => {
                        let now = first_runs_still(invocation, gave.retry_after_ms);
                        (Deposited::Now(now), other)
                    }
                    other => (wait_in(table, rank, invocation, gave.caller), other),
                },
            }
        };
        if !matches!(deposited, Deposited::Wait(_)) {
            self.free(table, rank);
        }
        // Another call's, or no call's: handed, or left with the registry and counted.
        if let Some(other) = other {
            remember(source, &other.envelope, other.kept.as_ref());
            self.route(table, other.envelope);
        }
        if resume {
            self.wake_router();
        }
        deposited
    }

    /// What the call in place `rank` gets, asleep until the router hands it its envelope, the
    /// gate closes, `until` passes (a call again joined under its key, bounded by its own wait),
    /// or, for a wait held, its flag `cancelled` is set and told ([`GateHost::call_cancelled`]).
    /// The flag is read once, under the lock of the table, before the first sleep: set before,
    /// the call leaves at once; set after, the tell finds it asleep (it gave the lock back only
    /// by sleeping). The place is given back, but by a call that left: its place stays left,
    /// and a call again of its key `busy`, until its wait left the source and it gives the
    /// place back ([`GateHost::left`]).
    fn answer_in(
        &self,
        mut table: MutexGuard<'_, Table>,
        rank: usize,
        cancelled: Option<&AtomicBool>,
        until: Option<Instant>,
    ) -> Awaited {
        if cancelled.is_some_and(|cancelled| cancelled.load(Ordering::Acquire)) {
            table.slots[rank].leave();
        }
        while matches!(table.slots[rank], Slot::Waiting { .. }) {
            let Some(until) = until else {
                table = self.called[rank]
                    .wait(table)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                // An answer that comes later finds no call, and is counted: its key keeps it.
                self.free(&mut table, rank);
                return Awaited::RanOut;
            }
            table = match self.called[rank].wait_timeout(table, left) {
                Ok((table, _)) => table,
                Err(poisoned) => poisoned.into_inner().0,
            };
        }
        if matches!(table.slots[rank], Slot::Left { .. }) {
            return Awaited::Left;
        }
        let awaited = match std::mem::replace(&mut table.slots[rank], Slot::Reserved) {
            Slot::Answered(envelope) => Awaited::Given(envelope),
            _ => Awaited::Interrupted,
        };
        self.free(&mut table, rank);
        awaited
    }

    /// Hands `envelope`, already given to the source when it has a key, to the call that waits
    /// for it, under the lock of the table. `false` when it is held, a call being on its way
    /// through the gate: the router takes nothing more until that call took it or left it. No
    /// call waits for it otherwise: it stays with the registry, counted.
    fn route(&self, table: &mut Table, envelope: Box<Envelope>) -> bool {
        let waiting = table.slots.iter().position(|slot| {
            matches!(slot, Slot::Waiting { invocation, .. } if *invocation == envelope.invocation)
        });
        match waiting {
            Some(rank) => {
                table.slots[rank] = Slot::Answered(envelope);
                self.called[rank].notify_one();
                true
            }
            None if self.depositing.load(Ordering::SeqCst) => {
                table.held = Some(Outbound {
                    envelope,
                    kept: None,
                });
                false
            }
            None => {
                self.unclaimed.fetch_add(1, Ordering::Relaxed);
                drop(envelope);
                true
            }
        }
    }

    /// One round of the router: the envelope it held, then every envelope the registry has for
    /// the endpoint, until none is left or one is held; then the waits of the source, those the
    /// ends of jobs just taken meet among them, and the calls of the source a person approved:
    /// only when the source has a wait (`nearest`) or the registry an approved call to take,
    /// both read without a lock, so that a round with nothing to serve never looks at the source.
    /// Whether it went to its end: a round cut short (an envelope held for a deposit, the source
    /// held by a call) is owed a wake by the call that cut it.
    fn round(
        &self,
        commands: &Registry,
        source: &Mutex<CallSource>,
        nearest: &NearestWait,
    ) -> bool {
        let held = self.table().held.take();
        if let Some(held) = held
            && !self.deliver(source, held)
        {
            return false;
        }
        while let Some(envelope) = commands.take_outbound() {
            // A short look at the source, let go before the measure: an answer it will not keep
            // is never serialized, and one it takes nothing of never takes the source.
            let kept = match self.key_read(source, &envelope) {
                KeyRead::Nothing => None,
                KeyRead::NothingRan => self.kept_of(commands, &envelope, Some(false)),
                KeyRead::Keeps => self.kept_of(commands, &envelope, Some(true)),
                KeyRead::Unread => self.kept_of(commands, &envelope, None),
            };
            if !self.deliver(source, Outbound { envelope, kept }) {
                return false;
            }
        }
        if nearest.time_left(commands).is_none() && commands.approved_calls_to_take() == 0 {
            return true;
        }
        self.serve_waits(commands, source)
    }

    /// Hands `outbound` to its call ([`Answers::route`]); an answer under a key is given to the
    /// source first, which the router only tries: held by a call, the answer is held for that
    /// call, which takes it in its deposit or wakes the router once it gave the source back
    /// ([`Answers::second_look`]). Whether it was handed or counted (`false`: held).
    fn deliver(&self, source: &Mutex<CallSource>, outbound: Outbound) -> bool {
        if outbound.kept.is_none() {
            return self.route(&mut self.table(), outbound.envelope);
        }
        let Some(mut taken) = first_look(source).or_else(|| self.second_look(source)) else {
            self.table().held = Some(outbound);
            return false;
        };
        remember(&mut taken, &outbound.envelope, outbound.kept.as_ref());
        // The source held while it is handed: no call reads the key between the two.
        let handed = self.route(&mut self.table(), outbound.envelope);
        drop(taken);
        handed
    }

    /// The waits of the source (amendment 33 point 12 (c)): those whose job ended, whose events
    /// came, or whose time is past, answered by the registry and their places given back; their
    /// answers go to the calls that wait for them, or are counted. The source is taken only if no
    /// call holds it: a call on its way through the gate holds it, and wakes the router once it
    /// gave it back. Never a wait of the router. Whether they were served (`false`: the source
    /// was held, and the call that holds it owes the wake).
    fn serve_waits(&self, commands: &Registry, source: &Mutex<CallSource>) -> bool {
        let Some(mut source) = first_look(source).or_else(|| self.second_look(source)) else {
            return false;
        };
        let answered = commands.service_waits(&mut source);
        // Handed while the router holds the source: no call starts its way through the gate
        // meanwhile (a call takes the source first), so none is held for a deposit and each
        // answer goes to its call, or is counted; an answer under a key is given to the source
        // first. The router holds the source the time of a few looks at the table, and of the
        // measure of an answer under a key, never of a wait. The table is taken once for them
        // all, and not at all when none was answered.
        if !answered.is_empty() {
            for envelope in &answered {
                let kept = self.kept_under(commands, envelope, &source);
                remember(&mut source, envelope, kept.as_ref());
            }
            let mut table = self.table();
            for envelope in answered {
                self.route(&mut table, envelope);
            }
        }
        drop(source);
        true
    }

    /// The router found the source held: under the lock of the table, it says so (`waits_due`),
    /// then looks again. No wake is lost, by the exclusion of that lock alone: a call gives the
    /// source back, and reads the flag, under the same lock ([`Answers::source_given_back`]).
    /// If the router's look comes first, the call sees the flag and wakes the router. If the
    /// call's comes first, the source it gave back is seen free by the look, and the router
    /// takes it; or another call holds it again, and gives it back the same way, under the
    /// lock, after this look: it sees the flag. The look never blocks: the source is only tried,
    /// so the router never holds the table while it waits for the source. A call never pays
    /// more than a read of the flag under a lock it holds already.
    fn second_look<'s>(&self, source: &'s Mutex<CallSource>) -> Option<MutexGuard<'s, CallSource>> {
        let mut table = self.table();
        table.waits_due = true;
        let taken = first_look(source)?;
        // Taken after all: no call holds it now, none has to wake the router for it.
        table.waits_due = false;
        Some(taken)
    }

    /// After a call gave the source back, under the lock of the table it holds: the router
    /// woken when it found the source held (see [`Answers::second_look`] for why no wake is
    /// lost).
    fn source_given_back(&self, table: &mut Table) {
        if std::mem::take(&mut table.waits_due) {
            self.wake_router();
        }
    }

    /// Whether the router's thread, held at its start, is let go to serve: asleep until the
    /// gate is made or refused.
    fn released(&self) -> bool {
        let life = self
            .router
            .life_wake
            .wait_while(self.life(), |life| *life == Life::Held)
            .unwrap_or_else(PoisonError::into_inner);
        *life == Life::Released
    }

    /// Where the router's thread stands, under its lock; a poisoned lock is taken as it is.
    fn life(&self) -> MutexGuard<'_, Life> {
        self.router
            .life
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Says where the router's thread stands (`life`), to the router held at its start and to
    /// who waits for its end.
    fn set_life(&self, life: Life) {
        *self.life() = life;
        self.router.life_wake.notify_all();
    }

    /// Asleep until the router's thread ended.
    fn router_ended(&self) {
        drop(
            self.router
                .life_wake
                .wait_while(self.life(), |life| *life != Life::Ended)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }

    /// The router, on its thread: a round at each wake and at the nearest deadline of the waits
    /// of the source (`nearest`), asleep between two, until the gate closes.
    fn run_router(&self, commands: &Registry, source: &Mutex<CallSource>, nearest: &NearestWait) {
        let _published = self.router.thread.set(std::thread::current());
        loop {
            // Taken by an exchange, never written over: a wake that comes as it is taken is read
            // by it, and what that wake tells (the level of the sorter, the nearest deadline)
            // is seen by the round; one that comes after is seen before the sleep.
            let _taken = self.router.woken.swap(false, Ordering::SeqCst);
            let whole = self.round(commands, source, nearest);
            self.router.rounds.fetch_add(1, Ordering::Release);
            if self.router.closing.load(Ordering::SeqCst) {
                return;
            }
            // A round cut short is owed a wake: the waits need the source the call holds, so no
            // deadline brings a round before that call's wake does.
            self.sleep(commands, whole.then_some(nearest));
        }
    }

    /// Asleep until a wake, the close, or the nearest deadline of the waits `nearest` reads
    /// (none when the source has no wait, or when no deadline is asked): no round at rest, and
    /// none before a deadline. A wake between the round and the park is not lost: the flag says
    /// it, and an unpark before the park makes the park return at once. A wait registered after
    /// the deadline was read wakes the router (`GateHost::call`), which reads it again. Asleep,
    /// it is counted once, whatever returns the park early; a deadline already passed brings the
    /// next round without a sleep.
    fn sleep(&self, commands: &Registry, nearest: Option<&NearestWait>) {
        let mut asleep = false;
        while !self.router.woken.load(Ordering::SeqCst)
            && !self.router.closing.load(Ordering::SeqCst)
        {
            let left = nearest.and_then(|nearest| nearest.time_left(commands));
            if left.is_some_and(|left| left.is_zero()) {
                return;
            }
            if !asleep {
                self.router.sleeps.fetch_add(1, Ordering::Release);
                asleep = true;
            }
            match left {
                Some(left) => std::thread::park_timeout(left),
                None => std::thread::park(),
            }
        }
    }

    /// Closes the gate: every call that waits hears `link.interrupted`, and so does every call
    /// that comes; the router ends, and this returns once it has. Again, it only waits for that
    /// end, already there.
    fn close(&self) {
        {
            let mut table = self.table();
            if !table.closed {
                table.closed = true;
                for (rank, slot) in table.slots.iter_mut().enumerate() {
                    if matches!(slot, Slot::Waiting { .. }) {
                        *slot = Slot::Interrupted;
                        self.called[rank].notify_one();
                    }
                }
                self.room.notify_all();
            }
        }
        self.router.closing.store(true, Ordering::SeqCst);
        self.wake_router();
        self.router_ended();
    }
}

/// What a call that asked a place of the table got.
enum PlaceAsked {
    /// The place `rank`, taken.
    Taken(usize),
    /// No place: the gate closed.
    Closed,
}

/// What a call that asks a place of `table` gets now; `None` when every place is taken, and it
/// must wait for one.
fn take_place(table: &mut Table) -> Option<PlaceAsked> {
    if table.closed {
        return Some(PlaceAsked::Closed);
    }
    let rank = table
        .slots
        .iter()
        .position(|slot| matches!(slot, Slot::Free))?;
    table.slots[rank] = Slot::Reserved;
    Some(PlaceAsked::Taken(rank))
}

/// Whether a call waits in `table` for the answer of `invocation`, or leaves its place, its wait
/// cancelled: one look at the places, for a call again joined under its key alone.
fn awaited(table: &Table, invocation: InvocationId) -> bool {
    table.slots.iter().any(|slot| {
        matches!(slot, Slot::Waiting { invocation: waits, .. } | Slot::Left { invocation: waits }
            if *waits == invocation)
    })
}

/// The call in place `rank` of `table` waits there for the answer of `invocation`, found by
/// `caller` when it is cancelled; once the gate closed, it hears `link.interrupted` at once.
fn wait_in(
    table: &mut Table,
    rank: usize,
    invocation: InvocationId,
    caller: Option<usize>,
) -> Deposited {
    if table.closed {
        return Deposited::Interrupted(Some(invocation));
    }
    table.slots[rank] = Slot::Waiting { invocation, caller };
    Deposited::Wait(invocation)
}

/// What finds a wait held when its call is cancelled: the address of its flag of cancellation
/// (`HostCall::cancelled`), which no other call in flight shares, since the flag lives as long
/// as its call.
fn caller_of(cancelled: &AtomicBool) -> usize {
    std::ptr::from_ref(cancelled).addr()
}

/// The source, when no call holds it; a poisoned lock is taken as it is.
fn first_look(source: &Mutex<CallSource>) -> Option<MutexGuard<'_, CallSource>> {
    match source.try_lock() {
        Ok(source) => Some(source),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// Says the router ended when dropped, whether it returns or unwinds.
struct RouterEnded(Arc<Answers>);

impl Drop for RouterEnded {
    fn drop(&mut self) {
        self.0.set_life(Life::Ended);
    }
}

/// What the registry calls when envelopes wait for the endpoint: wakes the router.
struct RouterWaker(Arc<Answers>);

impl OutboundWaker for RouterWaker {
    fn wake(&self) {
        self.0.wake_router();
    }
}

/// The deposit of a call through the gate: says it is over when dropped, whether the gate
/// answered or unwound, so that the router never waits for it in vain.
struct Deposit<'a> {
    answers: &'a Answers,
    over: bool,
}

impl Drop for Deposit<'_> {
    fn drop(&mut self) {
        if !self.over {
            self.answers.depositing.store(false, Ordering::SeqCst);
            self.answers.wake_router();
        }
    }
}

/// A place of the table taken by a call: given back when dropped before the call ended, whether
/// the gate unwound or not.
struct Taken<'a> {
    answers: &'a Answers,
    rank: Option<usize>,
}

impl Drop for Taken<'_> {
    fn drop(&mut self) {
        if let Some(rank) = self.rank {
            self.answers.free(&mut self.answers.table(), rank);
        }
    }
}

/// What the handles of a gate share; the gate closes when the last handle goes.
struct Gate {
    commands: Arc<Registry>,
    /// The source of the connection: held while a call is deposited, never while it waits;
    /// shared with the router, which serves its waits.
    source: Arc<Mutex<CallSource>>,
    answers: Arc<Answers>,
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.answers.close();
    }
}

/// The gate of a registry in the same process, as the MCP surface sees it: the host of calls of
/// a host that serves MCP itself (docs/design/commandes.md, amendment 33 point 5). A handle:
/// the server holds one, the host keeps another to close it when it stops serving its registry;
/// the gate closes when the last handle goes.
#[derive(Clone)]
pub struct GateHost {
    gate: Arc<Gate>,
}

impl GateHost {
    /// The gate of `commands` for the connection `source`: of the origin `link`, made by an
    /// agent, with the scopes of `mcp.grants`, `mcp.confirm_classes` and `--grant`; `approve` is
    /// taken from it here, whatever it held. The table of the answers has
    /// `McpSettings::call_threads` places, made now; the source keeps `mcp.request_keys_kept`
    /// keys of request within `mcp.request_keys_bytes`; the router starts on a thread of `threads`
    /// and is installed as the one waker of the registry. An error when its thread does not
    /// start, or when the registry already wakes another endpoint (one way out for its
    /// answers, amendment 33 point 6); either way nothing is left behind: no waker installed
    /// when the thread did not start, and a router refused ends, waited for, without taking
    /// anything of the other endpoint.
    pub fn new(
        commands: Arc<Registry>,
        mut source: CallSource,
        settings: &McpSettings,
        threads: &dyn ServeThreads,
    ) -> io::Result<Self> {
        source.set_grants(source.grants().without_approve());
        let keys = usize::try_from(settings.request_keys_kept()).unwrap_or(usize::MAX);
        source.keep_request_keys(keys, settings.request_keys_bytes());
        let nearest = source.nearest_wait();
        let answers = Arc::new(Answers::new(
            settings.call_threads(),
            (keys > 0).then_some(settings.request_keys_bytes()),
        ));
        let source = Arc::new(Mutex::new(source));
        let (routed, registry, served) = (
            Arc::clone(&answers),
            Arc::clone(&commands),
            Arc::clone(&source),
        );
        // Started held: it takes nothing until the waker is installed.
        threads.spawn(
            ROUTER_THREAD,
            Box::new(move || {
                // Made on the thread: a router that never started says nothing.
                let ended = RouterEnded(routed);
                // Bound after `ended`: on an unwind too, they go before it.
                let (registry, served) = (registry, served);
                if ended.0.released() {
                    ended.0.run_router(&registry, &served, &nearest);
                }
                // The registry and the source go before the router says it ended.
                drop(served);
                drop(registry);
                drop(ended);
            }),
        )?;
        // A wake before the router is let go only raises its flag, which its first round covers.
        if !commands.set_waker(Box::new(RouterWaker(Arc::clone(&answers)))) {
            answers.set_life(Life::Refused);
            answers.router_ended();
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the registry already wakes another endpoint: its answers have one way out",
            ));
        }
        answers.set_life(Life::Released);
        Ok(Self {
            gate: Arc::new(Gate {
                commands,
                source,
                answers,
            }),
        })
    }

    /// Answers every waiting call with `link.interrupted`, and every call that comes after; the
    /// router ends, and this returns once it has. Called again, or while a call goes through
    /// the gate, it neither blocks nor panics.
    pub fn close(&self) {
        self.gate.answers.close();
    }

    /// The envelopes no call waited for (the end of a job already answered `pending`, a call
    /// whose caller left), left with the registry: counted here, never handed to anyone.
    pub fn unclaimed_envelopes(&self) -> u64 {
        self.gate.answers.unclaimed.load(Ordering::Relaxed)
    }

    /// The rounds the router ended: the first, then one for the wakes that came since the
    /// last round began (by the registry, by the end of a deposit that held an envelope, by a
    /// call that gave back the source the router found held, by a call held for a wait, by the
    /// close), and one at each nearest deadline of the waits of the source reached asleep: wakes
    /// that come during a round make one round more between them; none at rest. A round is
    /// counted once it is over.
    pub fn router_rounds(&self) -> u64 {
        self.gate.answers.router.rounds.load(Ordering::Acquire)
    }

    /// The calls asleep until a place of the table is given back, every place taken; counted
    /// under the lock of the table by those calls alone, never by a call that finds a place.
    pub fn calls_waiting_for_a_place(&self) -> usize {
        self.gate.answers.table().waiting_for_place
    }

    /// The times the router fell asleep: once each time a round ends with no wake waiting and
    /// no deadline of the waits of the source passed, but the last round, that of the close,
    /// after which it ends without sleeping (wakes that came during a round give one more round
    /// first, and one sleep after it); written by the router alone, once per sleep, never by a
    /// call: counting the sleeps adds nothing to the path of a call.
    pub fn router_sleeps(&self) -> u64 {
        self.gate.answers.router.sleeps.load(Ordering::Acquire)
    }

    /// The wait held in place `rank` for `invocation` was cancelled: it leaves the source, under
    /// its lock, so that no service answers it any more and neither its place among
    /// `command.max_waiting_calls` nor its deadline counts; then its place of the table is given
    /// back. The source is taken as a call takes it, before the table, and given back under the
    /// lock of the table: a router that found it held is woken
    /// ([`Answers::source_given_back`]). An envelope routed to it meanwhile went to no call, and
    /// is counted. A call again joined under its key (`joined`) has no wait of its own: it gives
    /// its place back at once, without taking the source, and never the wait of the call it
    /// joined.
    fn left(&self, rank: usize, invocation: InvocationId, joined: bool) {
        let answers = self.gate.answers.as_ref();
        if joined {
            // Nothing of its own in the source: the place goes back now, whoever holds it.
            answers.free(&mut answers.table(), rank);
            return;
        }
        let mut source = self
            .gate
            .source
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        source.drop_wait(invocation);
        let mut table = answers.table();
        drop(source);
        answers.source_given_back(&mut table);
        answers.free(&mut table, rank);
    }

    /// The envelope `envelope`, as JSON `t3dd.result.v1`: the text the tool reads.
    fn written(&self, envelope: &Envelope) -> Vec<u8> {
        #[cfg(test)]
        tests::count_written();
        let mut out = Vec::new();
        if envelope.write_json(&self.gate.commands, &mut out).is_err() {
            out.clear();
        }
        out
    }

    /// The envelope of a call the gate will not answer: `link.interrupted`, of the invocation of
    /// the call when the gate gave one, of no call otherwise.
    fn interrupted(invocation: Option<InvocationId>) -> Box<Envelope> {
        Box::new(Envelope::link_interrupted(
            invocation.unwrap_or(InvocationId::NONE),
        ))
    }

    /// One call through the gate, to its end: the envelope it answers, or nothing for a call
    /// cancelled before the gate or while the gate held it.
    fn answer(&self, call: &HostCall<'_>) -> Option<Box<Envelope>> {
        let answers = self.gate.answers.as_ref();
        let Some(rank) = answers.reserve() else {
            return Some(Self::interrupted(None));
        };
        let mut taken = Taken {
            answers,
            rank: Some(rank),
        };
        // A call cancelled while it waited for its place never passes the gate: its place goes
        // back as `taken` goes, and nothing answers it. One read of its flag, once placed.
        if call
            .cancelled
            .is_some_and(|cancelled| cancelled.load(Ordering::Acquire))
        {
            return None;
        }
        let commands = self.gate.commands.as_ref();
        // Read before the gate, off every lock: the wait a call again would ask (parsed only for
        // a call by name with a key, while keys are kept), and the delay a refusal advises (one
        // atomic read).
        let wait = answers
            .keys_bytes
            .and_then(|_| commands.joined_wait(asked_wait_ms(call)));
        let retry_after_ms = commands.retry_after_ms(MAIN_TRACK);
        let mut source = self
            .gate
            .source
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        answers.depositing.store(true, Ordering::SeqCst);
        let mut deposit = Deposit {
            answers,
            over: false,
        };
        let ticket = commands.call(&mut source, CallRequest::json(call.name, call.args));
        // The mark of the gate: a `pending` that announces its answer of end; one read of a field.
        let answered_later =
            matches!(&ticket, CallTicket::Ready(envelope) if envelope.answer_follows);
        // A call held for a wait of its source: answered `pending` now and marked, or queued
        // with a wait the source holds for it (a job started, waited for; its end comes through
        // the outbound queue). One look at the waits of the source, for a call queued alone.
        let own_wait = match &ticket {
            CallTicket::Ready(_) => answered_later,
            CallTicket::Queued(invocation) => source.answers_later(*invocation),
        };
        // Whether its wait brought the nearest deadline earlier: read for a call held only.
        let nearer = own_wait && source.take_nearest_advanced();
        // A call that waits, given an invocation its source did not just draw: one comparison.
        let joined = match &ticket {
            CallTicket::Ready(envelope) if answered_later => Some(envelope.invocation),
            CallTicket::Ready(_) => None,
            CallTicket::Queued(invocation) => Some(*invocation),
        }
        .filter(|invocation| !source.is_latest_invocation(*invocation));
        // A call again joined under its key: the gate queues it on the first call's invocation
        // and registers no wait for it (a call that started a job, which drew the number of its
        // job after its own, holds a wait of its own). Its wait is its own, bounded by the wait
        // it asked.
        let rejoined = matches!(ticket, CallTicket::Queued(_)) && joined.is_some() && !own_wait;
        // What finds the call held when it is cancelled: read for a call held only.
        let caller = call
            .cancelled
            .filter(|_| own_wait || rejoined)
            .map(caller_of);
        // Its answer now, measured before the table is taken, when its key keeps it.
        let kept = match &ticket {
            CallTicket::Ready(envelope) if !answered_later => {
                answers.kept_under(commands, envelope, &source)
            }
            _ => None,
        };
        let gave = Gave {
            ticket,
            kept,
            answered_later,
            caller,
            rejoined,
            wait,
            retry_after_ms,
            joined,
        };
        let mut table = answers.table();
        deposit.over = true;
        // From here the place is the table's: given back by the end of the call, below.
        taken.rank = None;
        let deposited = answers.deposited(&mut table, rank, gave, &mut source);
        // The source is free for the next call before this one waits.
        drop(source);
        answers.source_given_back(&mut table);
        // A wait that brought the nearest deadline earlier: the router reads it again, which it
        // may have read before this wait came. A later one wakes nothing: the router sleeps until
        // an earlier deadline, or is awake and reads the word again before it sleeps.
        if nearer && matches!(deposited, Deposited::Wait(_)) {
            answers.wake_router();
        }
        match deposited {
            Deposited::Now(envelope) => {
                drop(table);
                Some(envelope)
            }
            Deposited::Interrupted(invocation) => {
                drop(table);
                Some(Self::interrupted(invocation))
            }
            Deposited::Wait(invocation) => {
                // A call again waits as long as it asked, read before the gate.
                let until = wait.filter(|_| rejoined).map(|wait| Instant::now() + wait);
                let cancelled = call.cancelled.filter(|_| caller.is_some());
                match answers.answer_in(table, rank, cancelled, until) {
                    Awaited::Given(envelope) => Some(envelope),
                    Awaited::Interrupted => Some(Self::interrupted(Some(invocation))),
                    // The delay `busy` advises, so that a client never loops on the lock.
                    Awaited::RanOut => Some(first_runs_still(invocation, retry_after_ms)),
                    Awaited::Left => {
                        self.left(rank, invocation, rejoined);
                        None
                    }
                }
            }
        }
    }
}

impl McpHost for GateHost {
    fn generation(&self) -> u64 {
        self.gate.commands.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.gate.commands.catalog().full.clone()
    }

    /// The wait held for the call whose flag is `cancelled`, if one is, leaves its place now:
    /// woken alone, under the lock of the table, it leaves without an answer. A call not held
    /// yet reads its flag before it sleeps; one answered already keeps its answer, which the
    /// server drops. A look at the places, on a cancellation only.
    fn call_cancelled(&self, cancelled: &AtomicBool) {
        let caller = Some(caller_of(cancelled));
        let answers = self.gate.answers.as_ref();
        let mut table = answers.table();
        let held = table.slots.iter().position(
            |slot| matches!(slot, Slot::Waiting { caller: found, .. } if *found == caller),
        );
        if let Some(rank) = held
            && table.slots[rank].leave()
        {
            answers.called[rank].notify_one();
        }
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        self.answer(call)
            .map(|envelope| self.written(&envelope))
            .unwrap_or_default()
    }

    /// The same path as [`McpHost::call`], its envelope built as a value: no text written for a
    /// server in this process to read again.
    fn call_value(&self, call: &HostCall<'_>) -> serde_json::Value {
        self.answer(call)
            .map_or(serde_json::Value::Null, |envelope| {
                envelope.json_value(&self.gate.commands)
            })
    }
}

#[cfg(test)]
mod tests {
    use t3dd_command::{AuthorKind, CallOrigin, Grants};

    use super::*;

    /// A source of the tests, alone.
    fn source() -> Mutex<CallSource> {
        Mutex::new(CallSource::new(
            1,
            CallOrigin::Link,
            Grants::NONE,
            (AuthorKind::Agent, 0),
            false,
        ))
    }

    /// The two orders of the router's second look and of a call that gives the source back,
    /// each played whole, one after the other: the logic of each order, step by step. That the
    /// two never interleave is the exclusion of the lock of the table, which this does not play.
    #[test]
    fn either_order_of_a_second_look_and_a_source_given_back_takes_the_source_or_wakes() {
        let answers = Answers::new(1, None);
        let source = source();
        // A call holds the source: the first look of the router fails.
        let held = source.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(first_look(&source).is_none());
        // The call gives it back first: it finds no flag and wakes no one.
        drop(held);
        answers.source_given_back(&mut answers.table());
        assert!(!answers.router.woken.load(Ordering::SeqCst));
        // The router's second look after it: it takes the source, the flag down.
        assert!(answers.second_look(&source).is_some());
        assert!(!answers.table().waits_due);
        // The other order: the router's second look while the call holds the source raises the
        // flag; the call, once it gave the source back, wakes the router, the flag down.
        let held = source.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(answers.second_look(&source).is_none());
        assert!(answers.table().waits_due);
        drop(held);
        answers.source_given_back(&mut answers.table());
        assert!(answers.router.woken.load(Ordering::SeqCst));
        assert!(!answers.table().waits_due);
    }

    /// A wait held, cancelled before its call reads its answer: its place stays left, and a
    /// call again of its key is refused `busy`, until the call that left gives the place back,
    /// once its wait and its key left the source; never a place given back before (a call again
    /// joined in between would wait for an answer nothing gives any more).
    #[test]
    fn a_wait_cancelled_stays_left_until_it_gives_its_place_back() {
        let answers = Answers::new(1, None);
        let invocation = InvocationId::NONE;
        let cancelled = AtomicBool::new(true);
        answers.table().slots[0] = Slot::Waiting {
            invocation,
            caller: Some(caller_of(&cancelled)),
        };
        let got = answers.answer_in(answers.table(), 0, Some(&cancelled), None);
        assert!(matches!(got, Awaited::Left));
        assert!(matches!(answers.table().slots[0], Slot::Left { .. }));
        assert!(awaited(&answers.table(), invocation));
        // `GateHost::left`, once the wait left the source.
        answers.free(&mut answers.table(), 0);
        assert!(!awaited(&answers.table(), invocation));
    }

    /// What a key keeps of an answer `pending` that does not hold in its bound: a short
    /// `pending` of the same invocation and key, without error, which the end replaces; of an
    /// answer of end, its refusal, not worth retrying.
    #[test]
    fn a_short_envelope_kept_in_place_keeps_pending_or_says_the_call_ran() {
        let mut pending = Envelope::link_interrupted(InvocationId::NONE);
        pending.status = Status::Pending;
        pending.error = None;
        pending.request_key = Some("key".to_owned());
        let short = in_place_of(&pending, codes::ANSWER_TOO_LARGE, &TOO_LONG_TO_KEEP);
        assert_eq!(short.status, Status::Pending);
        assert!(short.error.is_none());
        assert_eq!(short.request_key.as_deref(), Some("key"));
        let mut ended = pending.duplicate();
        ended.status = Status::Done;
        let refused = in_place_of(&ended, codes::ANSWER_TOO_LARGE, &TOO_LONG_TO_KEEP);
        assert_eq!(refused.error_code(), Some(codes::ANSWER_TOO_LARGE));
        assert!(
            refused
                .error
                .as_ref()
                .is_some_and(|error| !error.0.retryable)
        );
    }

    /// The wait a call by name asks is read alone, whatever comes around it; nothing for a call
    /// without a key, or without a wait.
    #[test]
    fn the_wait_of_a_call_by_name_is_read_alone() {
        let by_name =
            |args: &'static str| asked_wait_ms(&HostCall::new(t3dd_command::CALL_BY_NAME, args));
        assert_eq!(
            by_name(r#"{"name":"a.b.get","args":{"wait_ms":9},"request_key":"k","wait_ms":40}"#),
            40
        );
        assert_eq!(by_name(r#"{"name":"a.b.get","request_key":"k"}"#), 0);
        assert_eq!(by_name(r#"{"name":"a.b.get","wait_ms":40}"#), 0);
        assert_eq!(by_name(r#"{"wait_ms":null,"request_key":"k"}"#), 0);
        assert_eq!(
            asked_wait_ms(&HostCall::new(
                "job.wait",
                r#"{"wait_ms":40,"request_key":"k"}"#
            )),
            0
        );
    }

    /// A call again joined under its key whose own wait runs out gives its place back, and
    /// hears that its first call runs still.
    #[test]
    fn a_joined_wait_runs_out_at_its_bound() {
        let answers = Answers::new(1, None);
        answers.table().slots[0] = Slot::Waiting {
            invocation: InvocationId::NONE,
            caller: None,
        };
        let awaited = answers.answer_in(answers.table(), 0, None, Some(Instant::now()));
        assert!(matches!(awaited, Awaited::RanOut));
        assert!(matches!(answers.table().slots[0], Slot::Free));
    }

    std::thread_local! {
        /// The envelopes written as text on this thread (`GateHost::written`).
        static WRITTEN: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    }

    /// One envelope written as text on this thread.
    pub(super) fn count_written() {
        WRITTEN.with(|written| written.set(written.get() + 1));
    }

    /// The envelopes written as text on this thread so far.
    fn written() -> u64 {
        WRITTEN.with(core::cell::Cell::get)
    }

    /// A gate over a registry of the foundation alone, for an agent granted every class.
    fn foundation_gate() -> Result<GateHost, Box<dyn std::error::Error>> {
        let facts = t3dd_command::HostFacts {
            kind: t3dd_base::HostKind::Tool,
            profile: t3dd_base::HostProfile::Headless,
            ..t3dd_command::HostFacts::for_tests()
        };
        let mut builder = t3dd_command::test_support::test_registry_builder(&[], facts);
        builder.add_set(&t3dd_command::CORE_SET)?;
        let source = CallSource::new(
            1,
            CallOrigin::Link,
            Grants::NONE.grant_all(),
            (AuthorKind::Agent, 0),
            false,
        );
        Ok(GateHost::new(
            Arc::new(builder.freeze()?),
            source,
            &McpSettings::default(),
            &crate::plan_b::StdThreads,
        )?)
    }

    #[test]
    fn a_call_in_the_process_writes_no_text() -> Result<(), Box<dyn std::error::Error>> {
        let gate = foundation_gate()?;
        let calls = [
            HostCall::new(t3dd_command::COMMAND_LIST, "{}"),
            HostCall::new("nothing.here.get", "{}"),
        ];
        for call in &calls {
            let before = written();
            let answer = gate.call_value(call);
            assert!(answer.is_object(), "{answer}");
            assert_eq!(written(), before, "{}: no text for a value", call.name);
            // The text, for the tool: written once.
            let _text = gate.call(call);
            assert_eq!(written(), before + 1);
        }
        // The gate closed: `link.interrupted`, as a value too.
        gate.close();
        let before = written();
        let interrupted = gate.call_value(&calls[0]);
        assert_eq!(interrupted["error"]["code"], "link.interrupted");
        assert_eq!(written(), before);
        Ok(())
    }
}
