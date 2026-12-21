//! The gate of a registry in the same process, as the MCP surface sees it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md
//! , §3.12.2): what a host that is never a game serves MCP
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
//! The source keeps its keys of request (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2, under
//! `command.request_keys_kept` and `command.request_keys_bytes`, which the gate reads): every
//! answer of a call that holds a key is given to `CallSource::remember` under the lock of the
//! source before any call reads it, so that a call again by its key finds either its first call in
//! flight or its answer kept, never neither. The answer of a call is taken by the call itself,
//! which holds the source; an answer the router hands holds the source first, tried, never waited
//! for: held, it waits for the call that holds the source, as an envelope held for a deposit does.
//! An answer is measured off every lock of the table; one longer than `command.request_keys_bytes`,
//! or without JSON, is kept as a short refusal that says the call ran; an answer the table would
//! not keep (a kept answer given again, a dry run, a refusal) is never measured. One call at most
//! waits for an invocation: a call again whose first call still waits, or leaves, is refused `busy`
//! at once, never kept, its key left in flight. A call again that joins a first call nobody waits
//! for any more (one cancelled while its job runs, one waiting for a person) waits for its answer
//! as long as its own `wait_ms` allows, then hears `command.timeout`, worth retrying by the same
//! key; it can be cancelled, and its cancellation leaves the wait of no other call.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::Thread;
use std::time::{Duration, Instant};

use t3dd_base::TrackId;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, Envelope, InvocationId, KeyTaking, NearestWait,
    OutboundWaker, Registry, Status, WakerHold,
};

use crate::host::{HostCall, McpHost};
use crate::plan_b::ServeThreads;
use crate::settings::McpSettings;

/// The name of the thread that hands the envelopes to the calls that wait for them.
const ROUTER_THREAD: &str = "t3dd-mcp-answers";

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

/// The wait `call` asked: the field `wait_ms` of the arguments of `command.call`, the one way a
/// call carries a key of request to this host; 0 for any other call, or arguments without a key
/// (no call again can be joined without one) or without a wait. Read before the gate, off every
/// lock, and parsed only for a call by name that names a key
/// ([`t3dd_command::call_by_name_wait_ms`]).
fn asked_wait_ms(call: &HostCall<'_>) -> u32 {
    if call.name != t3dd_command::CALL_BY_NAME
        || !call.args.contains(t3dd_command::CALL_BY_NAME_KEY_FIELD)
    {
        return 0;
    }
    t3dd_command::call_by_name_wait_ms(call.name, call.args)
}

/// What a call that waits in its place waits for.
enum Awaits {
    /// The envelope a boundary gives its call: cancelled, the call keeps its place until that
    /// envelope comes (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2); a `pending` marked that its answer follows
    /// then makes it leave, without a wait of the source.
    Boundary,
    /// The answer of end of its own wait of the source, or of the first call it joined under
    /// its key: cancelled, it leaves at once.
    Wait,
    /// The end of a call whose `pending` came by the boundary, marked that its answer follows
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): that envelope kept here, given, its mark
    /// taken off, at the deadline of the wait of the source that holds the call
    /// (`Registry::hold_marked_answer`), unless the end comes first. Cancelled, it leaves at once,
    /// its wait with it.
    End(Box<Envelope>),
}

impl Awaits {
    /// Whether a wait of the source holds the end of its marked answer.
    fn holds_end(&self) -> bool {
        matches!(self, Self::End(_))
    }
}

/// One place of the table of the answers.
enum Slot {
    /// Free.
    Free,
    /// Taken by a call on its way through the gate.
    Reserved,
    /// A call waits for the envelope of its invocation: queued for a boundary, or held for a
    /// wait. It carries what finds it when it is cancelled ([`caller_of`] its flag), when the
    /// server gave one; `cancelled`, a call queued for a boundary was cancelled and keeps its
    /// place until its envelope comes.
    Waiting {
        invocation: InvocationId,
        caller: Option<usize>,
        awaits: Awaits,
        cancelled: bool,
    },
    /// The envelope of the call that waits here.
    Answered(Box<Envelope>),
    /// The gate closed while the call waited here.
    Interrupted,
    /// The wait held here for `invocation` was cancelled: its call leaves without an answer, and
    /// gives the place back once its wait left the source; till then, a call again of its key
    /// is refused `busy`, as while it waited. `held`: a wait of the source holds the end of its
    /// marked answer, which the call takes out too.
    Left {
        invocation: InvocationId,
        held: bool,
    },
}

impl Slot {
    /// The call that waits here is cancelled: a call held, its own wait or the end of its marked
    /// answer, leaves at once; a call queued for a boundary is marked so, and keeps its place
    /// until its envelope comes. Whether a call left.
    fn cancel(&mut self) -> bool {
        let Self::Waiting {
            invocation,
            awaits,
            cancelled,
            ..
        } = self
        else {
            return false;
        };
        if matches!(awaits, Awaits::Boundary) {
            *cancelled = true;
            return false;
        }
        *self = Self::Left {
            invocation: *invocation,
            held: awaits.holds_end(),
        };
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
}

/// What the router read of the key of an answer, with a short look at the source.
enum KeyRead {
    /// The table takes nothing of it (no key, a source that keeps none, a key not of this
    /// call): nothing to give, the source not taken to hand it.
    Nothing,
    /// Its call ran nothing: given unmeasured, it lets the key go.
    NothingRan,
    /// The table keeps it: measured against what the table holds, as it read it
    /// (`CallSource::request_keys_bytes`); unmeasured when it keeps no key.
    Keeps(Option<u64>),
    /// A call held the source: measured against the settings of the moment, given under the
    /// source later (which keeps the key of an answer past its own bound as its refusal).
    Unread,
}

/// What a call that waited in its place got.
enum Awaited {
    /// The envelope of its invocation. Its place is given back.
    Given(Box<Envelope>),
    /// The gate closed first: `link.interrupted`. Its place is given back.
    Interrupted,
    /// It was cancelled first: no answer. Its place is still its own, left, until its wait left
    /// the source; `held`: a wait of the source held the end of its marked answer.
    Left { held: bool },
    /// A call again joined under its key: its own wait ran out first. Its place is given back.
    RanOut,
}

/// What the gate gave a call, read under the lock of the source.
struct Gave<'c> {
    ticket: CallTicket,
    /// What the key of its answer now keeps of it, measured.
    kept: Option<Kept>,
    /// Its answer now announces a second one (the mark `answer_follows`).
    answered_later: bool,
    /// What finds the call when it is cancelled.
    caller: Option<usize>,
    /// Its flag of cancellation, when the server gave one: read when its marked answer comes
    /// while it deposits.
    cancelled: Option<&'c AtomicBool>,
    /// It leaves its place at once when cancelled: a wait of its own, or a call again joined under
    /// its key.
    leaves_at_once: bool,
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
    /// `places` places, all free, the router not started.
    fn new(places: usize) -> Self {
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
        }
    }

    /// What the table of the source does with `envelope`, read now with a short look at it, let
    /// go at once.
    fn key_read(source: &Mutex<CallSource>, envelope: &Envelope) -> KeyRead {
        if envelope.request_key.is_none() {
            return KeyRead::Nothing;
        }
        let Some(source) = source.try_locked() else {
            return KeyRead::Unread;
        };
        match source.key_taking(envelope) {
            None => KeyRead::Nothing,
            Some(taken) if taken.keeps() => KeyRead::Keeps(source.request_keys_bytes()),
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
        let taken = source.key_taking(envelope)?;
        let most = source.request_keys_bytes().filter(|_| taken.keeps());
        let mut kept = Self::kept_of(registry, envelope, most)?;
        kept.taken = Some(taken);
        Some(kept)
    }

    /// What the key of `envelope` keeps of it, measured without being written, no further than
    /// `most`, the bytes the table of its source keeps: `None` for an answer without a key. One
    /// serialization that stops at the bound, for an answer under a key alone. An answer the table
    /// does not keep, or a table that keeps no key (`most` none), is not measured: it is given
    /// unmeasured, which lets a key go and does nothing else, no answer serialized for nothing. No
    /// race loses an answer the table keeps: what the table does with one envelope only goes from
    /// something to nothing (`CallSource::key_taking`), so an answer read as not kept is never kept
    /// later.
    fn kept_of(registry: &Registry, envelope: &Envelope, most: Option<u64>) -> Option<Kept> {
        envelope.request_key.as_ref()?;
        let Some(most) = most else {
            return Some(Kept {
                in_place: None,
                bytes: 0,
                taken: None,
            });
        };
        // No head: this host writes the envelope alone.
        let (in_place, bytes) = envelope.kept_measure(registry, most, 0);
        Some(Kept {
            in_place: in_place.map(Box::new),
            bytes,
            taken: None,
        })
    }

    /// The table; a poisoned lock is taken as it is (every place stays whole).
    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.locked()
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
                    table = self.room.wait_locked(table);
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

    /// Where a call cancelled while queued for its boundary stands once its marked `pending`
    /// came: it leaves, holding no wait, and that answer goes to no call, counted.
    fn left_unclaimed(&self, invocation: InvocationId) -> Slot {
        self.unclaimed.fetch_add(1, Ordering::Relaxed);
        Slot::Left {
            invocation,
            held: false,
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
    /// at once, never kept, its key left in flight for that first call (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2).
    ///
    /// A call queued for a boundary whose envelope held is its `pending`, marked that its answer
    /// follows (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1), waits in its place for its end,
    /// held by a wait of the source ([`held_for_end`]), or hears that `pending` now, unmarked,
    /// when the source holds no wait more; once the gate closed, `link.interrupted`.
    fn deposited(
        &self,
        commands: &Registry,
        table: &mut Table,
        rank: usize,
        gave: Gave<'_>,
        source: &mut CallSource,
    ) -> Deposited {
        self.depositing.store(false, Ordering::SeqCst);
        let held = table.held.take();
        let resume = held.is_some();
        let refused = gave
            .joined
            .is_some_and(|invocation| awaited(table, invocation));
        let awaits = if gave.leaves_at_once {
            Awaits::Wait
        } else {
            Awaits::Boundary
        };
        let (deposited, other) = if refused {
            let busy = Box::new(Envelope::call_again_waits(gave.retry_after_ms));
            (Deposited::Now(busy), held)
        } else {
            match gave.ticket {
                // Its answer of end comes from a service of the waits, never through the
                // outbound queue: no envelope held is its own, and its answer now is dropped
                // for it.
                CallTicket::Ready(envelope) if gave.answered_later => (
                    wait_in(
                        table,
                        rank,
                        (envelope.invocation, gave.caller),
                        Awaits::Wait,
                    ),
                    held,
                ),
                CallTicket::Ready(envelope) => {
                    remember(source, &envelope, gave.kept.as_ref());
                    (Deposited::Now(envelope), held)
                }
                CallTicket::Queued(invocation) => match held {
                    // Its `pending`, come by the boundary marked that its answer follows: it waits
                    // here for its end; once the gate closed, it hears `link.interrupted`.
                    Some(held)
                        if held.envelope.invocation == invocation
                            && held.envelope.answer_follows
                            && !gave.leaves_at_once =>
                    {
                        let cancelled = gave
                            .cancelled
                            .is_some_and(|cancelled| cancelled.load(Ordering::Acquire));
                        let waits = if table.closed {
                            Deposited::Interrupted(Some(invocation))
                        } else if cancelled {
                            // Cancelled already: it leaves, as [`Answers::hand`] makes it leave,
                            // and its marked answer goes to no call, counted.
                            table.slots[rank] = self.left_unclaimed(invocation);
                            Deposited::Wait(invocation)
                        } else {
                            match held_for_end(commands, source, held.envelope) {
                                Ok(end) => {
                                    if source.take_nearest_advanced() {
                                        self.wake_router();
                                    }
                                    wait_in(table, rank, (invocation, gave.caller), end)
                                }
                                Err(now) => Deposited::Now(now),
                            }
                        };
                        (waits, None)
                    }
                    Some(held) if held.envelope.invocation == invocation => {
                        remember(source, &held.envelope, held.kept.as_ref());
                        (Deposited::Now(held.envelope), None)
                    }
                    // A call again that asked no wait never takes a place to wait in: answered
                    // now, as a poll without a wait is.
                    other if gave.rejoined && gave.wait.is_none() => {
                        let now =
                            Box::new(Envelope::first_runs_still(invocation, gave.retry_after_ms));
                        (Deposited::Now(now), other)
                    }
                    other => (
                        wait_in(table, rank, (invocation, gave.caller), awaits),
                        other,
                    ),
                },
            }
        };
        if !matches!(deposited, Deposited::Wait(_)) {
            self.free(table, rank);
        }
        // Another call's, or no call's: handed, or left with the registry and counted.
        if let Some(other) = other {
            self.hand(commands, table, source, other, false);
        }
        if resume {
            self.wake_router();
        }
        deposited
    }

    /// What the call in place `rank` gets, asleep until the router hands it its envelope, the
    /// gate closes, `until` passes (a call again joined under its key, bounded by its own wait),
    /// or, for a call held, its flag `cancelled` is set and told ([`GateHost::call_cancelled`]).
    /// The flag is read under the lock of the table before each sleep: set before, a call held
    /// leaves at once, and a call queued for a boundary is marked cancelled in its place
    /// ([`Slot::cancel`]), which it keeps until its envelope comes; set after, the tell finds it
    /// asleep (it gave the lock back only by sleeping). The place is given back, but by a call
    /// that left: its place stays left, and a call again of its key `busy`, until its wait left
    /// the source and it gives the place back ([`GateHost::left`]).
    fn answer_in(
        &self,
        mut table: MutexGuard<'_, Table>,
        rank: usize,
        cancelled: Option<&AtomicBool>,
        until: Option<Instant>,
    ) -> Awaited {
        while matches!(table.slots[rank], Slot::Waiting { .. }) {
            if cancelled.is_some_and(|cancelled| cancelled.load(Ordering::Acquire))
                && table.slots[rank].cancel()
            {
                break;
            }
            let Some(until) = until else {
                table = self.called[rank].wait_locked(table);
                continue;
            };
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                // An answer that comes later finds no call, and is counted: its key keeps it. A
                // call bounded so is a call again, never one whose end a wait holds.
                self.free(&mut table, rank);
                return Awaited::RanOut;
            }
            table = self.called[rank].wait_timeout_locked(table, left).0;
        }
        if let Slot::Left { held, .. } = table.slots[rank] {
            return Awaited::Left { held };
        }
        let awaited = match std::mem::replace(&mut table.slots[rank], Slot::Reserved) {
            Slot::Answered(envelope) => Awaited::Given(envelope),
            _ => Awaited::Interrupted,
        };
        self.free(&mut table, rank);
        awaited
    }

    /// Hands `outbound` to its call, the source and the table held, in this order
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1). To a call queued for a boundary, a
    /// `pending` marked that its answer follows makes it wait for its end, held by a wait of the
    /// source ([`held_for_end`]); cancelled already, the call leaves, and that `pending` goes to no
    /// call, counted. To a call that waits for its end, that end is given, and the wait that held
    /// it taken out of the source now; at the deadline of that wait, its `pending` without a mark
    /// says so, and the call is given the marked answer it kept, its mark taken off. Any other
    /// envelope is given to the source when it has a key, then handed as [`Answers::route`] hands
    /// it. `by_router`: the router hands it, which reads the nearest deadline of the source again
    /// before it sleeps; any other caller wakes it when a wait brought that deadline earlier.
    /// Whether it was handed or counted (`false`: held).
    fn hand(
        &self,
        commands: &Registry,
        table: &mut Table,
        source: &mut CallSource,
        outbound: Outbound,
        by_router: bool,
    ) -> bool {
        let Outbound { envelope, kept } = outbound;
        let invocation = envelope.invocation;
        let marked = envelope.answer_follows;
        let waiting = waiting_rank(table, invocation);
        let held_here = waiting.filter(|&rank| {
            matches!(&table.slots[rank], Slot::Waiting { awaits, .. }
                if awaits.holds_end() || (marked && matches!(awaits, Awaits::Boundary)))
        });
        let Some(rank) = held_here else {
            if !marked {
                remember(source, &envelope, kept.as_ref());
            }
            return self.route(table, waiting, envelope);
        };
        table.slots[rank] = match std::mem::replace(&mut table.slots[rank], Slot::Reserved) {
            // The deadline of the wait that held its end, gone with it (`service_waits`).
            Slot::Waiting {
                awaits: Awaits::End(kept_marked),
                ..
            } if !marked && envelope.status == Status::Pending => unmarked(kept_marked),
            // Its end, before that deadline: the wait leaves the source, held here already.
            Slot::Waiting {
                awaits: Awaits::End(_),
                ..
            } => {
                source.drop_wait(invocation);
                remember(source, &envelope, kept.as_ref());
                Slot::Answered(envelope)
            }
            // Cancelled while queued for its boundary: it leaves, and holds no wait.
            Slot::Waiting {
                cancelled: true, ..
            } => {
                drop(envelope);
                self.left_unclaimed(invocation)
            }
            Slot::Waiting { caller, .. } => match held_for_end(commands, source, envelope) {
                Ok(end) => Slot::Waiting {
                    invocation,
                    caller,
                    awaits: end,
                    cancelled: false,
                },
                Err(now) => Slot::Answered(now),
            },
            other => other,
        };
        // Told either way: answered or left, it wakes; held, it reads its flag again.
        self.called[rank].notify_one();
        if source.take_nearest_advanced() && !by_router {
            self.wake_router();
        }
        true
    }

    /// Hands `envelope`, already given to the source when it has a key, to the call that waits
    /// for it in place `waiting` ([`waiting_rank`]), under the lock of the table. `false` when it
    /// is held, a call being on its way through the gate: the router takes nothing more until
    /// that call took it or left it. No call waits for it otherwise: it stays with the registry,
    /// counted.
    fn route(&self, table: &mut Table, waiting: Option<usize>, envelope: Box<Envelope>) -> bool {
        match waiting {
            Some(rank) => {
                table.slots[rank] = match std::mem::replace(&mut table.slots[rank], Slot::Reserved)
                {
                    // The deadline of the wait that held the end of a marked answer, which says
                    // it by a `pending` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1), answered by the service of the
                    // waits with the source held: the call is given its marked answer, its mark
                    // taken off; that wait is gone already. Every other envelope for such a call
                    // passes by [`Answers::hand`], which takes its wait out of the source.
                    Slot::Waiting {
                        awaits: Awaits::End(marked),
                        ..
                    } if envelope.status == Status::Pending => unmarked(marked),
                    _ => Slot::Answered(envelope),
                };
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
            && !self.deliver(commands, source, held)
        {
            return false;
        }
        while let Some(envelope) = commands.take_outbound() {
            // A short look at the source, let go before the measure: an answer it will not keep
            // is never serialized, and one it takes nothing of never takes the source. A `pending`
            // marked that its answer follows is never kept: its end is.
            let read = if envelope.answer_follows {
                KeyRead::Nothing
            } else {
                Self::key_read(source, &envelope)
            };
            let kept = match read {
                KeyRead::Nothing => None,
                KeyRead::NothingRan => Self::kept_of(commands, &envelope, None),
                KeyRead::Keeps(most) => Self::kept_of(commands, &envelope, most),
                KeyRead::Unread => {
                    // Measured whatever the count: the source, read later, says what it keeps.
                    let (_, bytes) = commands.request_keys_bounds();
                    Self::kept_of(commands, &envelope, Some(bytes))
                }
            };
            if !self.deliver(commands, source, Outbound { envelope, kept }) {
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
    ///
    /// An envelope marked that its answer follows, or for a call whose end a wait of the source
    /// holds, passes by [`Answers::hand`] too, which takes that wait out: the look at the places
    /// and the route are made under one lock of the table, so that no place turns into one that
    /// waits for its end between the two.
    fn deliver(&self, commands: &Registry, source: &Mutex<CallSource>, outbound: Outbound) -> bool {
        if outbound.kept.is_none() && !outbound.envelope.answer_follows {
            let mut table = self.table();
            let waiting = waiting_rank(&table, outbound.envelope.invocation);
            let waits_for_its_end = waiting.is_some_and(|rank| {
                matches!(&table.slots[rank], Slot::Waiting { awaits, .. } if awaits.holds_end())
            });
            if !waits_for_its_end {
                return self.route(&mut table, waiting, outbound.envelope);
            }
        }
        let Some(mut taken) = source.try_locked().or_else(|| self.second_look(source)) else {
            self.table().held = Some(outbound);
            return false;
        };
        // The source held while it is handed: no call reads the key, nor the waits, between the
        // two.
        let handed = self.hand(commands, &mut self.table(), &mut taken, outbound, true);
        drop(taken);
        handed
    }

    /// The waits of the source (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): those whose job ended, whose events
    /// came, or whose time is past, answered by the registry and their places given back; their
    /// answers go to the calls that wait for them, or are counted. The source is taken only if no
    /// call holds it: a call on its way through the gate holds it, and wakes the router once it
    /// gave it back. Never a wait of the router. Whether they were served (`false`: the source
    /// was held, and the call that holds it owes the wake).
    fn serve_waits(&self, commands: &Registry, source: &Mutex<CallSource>) -> bool {
        let Some(mut source) = source.try_locked().or_else(|| self.second_look(source)) else {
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
                let waiting = waiting_rank(&table, envelope.invocation);
                self.route(&mut table, waiting, envelope);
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
        let taken = source.try_locked()?;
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
            .wait_while_locked(self.life(), |life| *life == Life::Held);
        *life == Life::Released
    }

    /// Where the router's thread stands, under its lock; a poisoned lock is taken as it is.
    fn life(&self) -> MutexGuard<'_, Life> {
        self.router.life.locked()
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
                .wait_while_locked(self.life(), |life| *life != Life::Ended),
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
        matches!(
            slot,
            Slot::Waiting { invocation: waits, .. } | Slot::Left { invocation: waits, .. }
                if *waits == invocation
        )
    })
}

/// The place of `table` where a call waits for the envelope of `invocation`: one look at the
/// places, whose answer both the choice of the way and the route read.
fn waiting_rank(table: &Table, invocation: InvocationId) -> Option<usize> {
    table.slots.iter().position(
        |slot| matches!(slot, Slot::Waiting { invocation: waits, .. } if *waits == invocation),
    )
}

/// The marked answer a call kept while it waited for its end, given at the deadline of the wait
/// that held that end (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1), its mark taken off.
fn unmarked(mut marked: Box<Envelope>) -> Slot {
    marked.answer_follows = false;
    Slot::Answered(marked)
}

/// The call in place `rank` of `table` waits there for what `awaits` says of `invocation`, found
/// by `caller` when it is cancelled; once the gate closed, it hears `link.interrupted` at once.
fn wait_in(
    table: &mut Table,
    rank: usize,
    (invocation, caller): (InvocationId, Option<usize>),
    awaits: Awaits,
) -> Deposited {
    if table.closed {
        return Deposited::Interrupted(Some(invocation));
    }
    table.slots[rank] = Slot::Waiting {
        invocation,
        caller,
        awaits,
        cancelled: false,
    };
    Deposited::Wait(invocation)
}

/// A wait of `source` holds the end of the call whose `pending`, `envelope`, came by the boundary
/// marked that its answer follows (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.7.1): no thread
/// blocked, its deadline `job.wait_max_ms` from now (`Registry::hold_marked_answer`); its call
/// waits for that end with `envelope` kept. Refused (the waits of the source full, a caller that
/// may not wait), `envelope` is its answer now, its mark taken off: `pending`, never a wait
/// without end.
fn held_for_end(
    commands: &Registry,
    source: &mut CallSource,
    mut envelope: Box<Envelope>,
) -> Result<Awaits, Box<Envelope>> {
    if commands.hold_marked_answer(source, envelope.invocation) {
        return Ok(Awaits::End(envelope));
    }
    envelope.answer_follows = false;
    Err(envelope)
}

/// What finds a wait held when its call is cancelled: the address of its flag of cancellation
/// (`HostCall::cancelled`), which no other call in flight shares, since the flag lives as long
/// as its call.
fn caller_of(cancelled: &AtomicBool) -> usize {
    std::ptr::from_ref(cancelled).addr()
}

/// Says the router ended when dropped, whether it returns or unwinds.
struct RouterEnded(Arc<Answers>);

impl Drop for RouterEnded {
    fn drop(&mut self) {
        self.0.set_life(Life::Ended);
    }
}

/// What the registry calls when envelopes wait for the endpoint: wakes the router. The registry
/// keeps it until the gate closes: the answers of the gate are not held by it.
struct RouterWaker(Weak<Answers>);

impl OutboundWaker for RouterWaker {
    fn wake(&self) {
        if let Some(answers) = self.0.upgrade() {
            answers.wake_router();
        }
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
    /// The waker of the router in its place in the registry, taken out at the close: the next
    /// endpoint of the registry installs its own. `None` once closed.
    waker: Mutex<Option<WakerHold>>,
}

impl Gate {
    /// The end of the connection: every call that waits hears it and the router ends, its waker
    /// leaves the registry, then the source ends with the registry (`Registry::end_source`): its
    /// subscriptions, its calls waiting for a person and its waits go with it. Called again, it
    /// ends what is ended already. A call that holds the source is never waited for: it ends the
    /// source itself ([`Gate::source_back`]).
    fn close(&self) {
        self.answers.close();
        let waker = self.waker.locked().take();
        drop(waker);
        // Since the table is closed, whoever holds the source has not looked at the table yet, or
        // gives the source back under the lock this closing has had already.
        if let Some(mut source) = self.source.try_locked() {
            self.commands.end_source(&mut source);
        }
    }

    /// The table, for a call that holds the source and gives it back: once the gate closed, the
    /// source is ended first, again if it was already — the call may have opened a subscription
    /// or a wait since —, since the closing found it held. The source goes under the lock of the
    /// table, for the router (see [`Answers::second_look`]) as for a closing: one that comes
    /// later finds the source free.
    fn source_back<'t>(
        &'t self,
        mut source: MutexGuard<'_, CallSource>,
        mut table: MutexGuard<'t, Table>,
    ) -> MutexGuard<'t, Table> {
        if table.closed {
            // Out of the lock of the table: the end of the waits goes to their modules.
            drop(table);
            self.commands.end_source(&mut source);
            table = self.answers.table();
        }
        drop(source);
        self.answers.source_given_back(&mut table);
        table
    }
}

impl Drop for Gate {
    /// The last handle goes: no call holds the source any more.
    fn drop(&mut self) {
        self.close();
    }
}

/// The gate of a registry in the same process, as the MCP surface sees it: the host of calls of
/// a host that serves MCP itself (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.12.2). A handle:
/// the server holds one, the host keeps another to close it when it stops serving its registry;
/// the gate closes when the last handle goes.
#[derive(Clone)]
pub struct GateHost {
    gate: Arc<Gate>,
}

impl GateHost {
    /// The gate of `commands` for the connection `source`: of the origin `link`, made by an agent,
    /// with the scopes of `mcp.grants`, `mcp.confirm_classes` and `--grant`; `approve` is taken
    /// from it here, whatever it held. The table of the answers has `McpSettings::call_threads`
    /// places, made now; the source keeps its keys of request as the gate reads
    /// `command.request_keys_kept` and `command.request_keys_bytes`; the router starts on a thread
    /// of `threads` and is the one waker of the registry until the gate closes. An error when its
    /// thread does not start, or when the registry already wakes another endpoint (one way out for
    /// its answers, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2); either way nothing is left behind: no waker installed when
    /// the thread did not start, and a router refused ends, waited for, without taking anything of
    /// the other endpoint.
    pub fn new(
        commands: Arc<Registry>,
        mut source: CallSource,
        settings: &McpSettings,
        threads: &dyn ServeThreads,
    ) -> io::Result<Self> {
        source.set_grants(source.grants().without_approve());
        // Every answer of its calls with a key is given to `remember`.
        source
            .follow_request_key_settings()
            .follow_request_keys(commands.request_keys_bounds());
        let nearest = source.nearest_wait();
        let answers = Arc::new(Answers::new(settings.call_threads()));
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
        let waker = commands.hold_waker(Box::new(RouterWaker(Arc::downgrade(&answers))));
        if waker.is_none() {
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
                waker: Mutex::new(waker),
            }),
        })
    }

    /// Answers every waiting call with `link.interrupted`, and every call that comes after; the
    /// router ends, and this returns once it has. The connection ends with it, whoever keeps
    /// another handle: what it holds in the engine (its subscriptions, its calls waiting for a
    /// person) is given back now, or, when a call is going through the gate, as that call leaves
    /// it. Called again, or while a call goes through the gate, it neither blocks nor panics.
    pub fn close(&self) {
        self.gate.close();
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
    /// lock of the table: a router that found it held is woken ([`Answers::source_given_back`]).
    /// An envelope routed to it meanwhile went to no call, and is counted. A call again joined
    /// under its key (`joined`) has no wait of its own: it gives its place back at once, without
    /// taking the source, and never the wait of the call it joined.
    fn left(&self, rank: usize, invocation: InvocationId, joined: bool) {
        let answers = self.gate.answers.as_ref();
        if joined {
            // Nothing of its own in the source: the place goes back now, whoever holds it.
            answers.free(&mut answers.table(), rank);
            return;
        }
        let mut source = self.gate.source.locked();
        source.drop_wait(invocation);
        let mut table = self.gate.source_back(source, answers.table());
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
        // a call by name with a key), and the delay a refusal advises (one atomic read).
        let wait = commands.joined_wait(asked_wait_ms(call));
        let retry_after_ms = commands.retry_after_ms(TrackId::MAIN);
        let mut source = self.gate.source.locked();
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
        // What finds the call when it is cancelled: a call held leaves at once; a call queued for
        // a boundary, once its marked answer came (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.1).
        let caller = call.cancelled.map(caller_of);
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
            cancelled: call.cancelled,
            leaves_at_once: own_wait || rejoined,
            rejoined,
            wait,
            retry_after_ms,
            joined,
        };
        let mut table = answers.table();
        deposit.over = true;
        // From here the place is the table's: given back by the end of the call, below.
        taken.rank = None;
        let deposited = answers.deposited(commands, &mut table, rank, gave, &mut source);
        // The source is free for the next call before this one waits.
        let table = self.gate.source_back(source, table);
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
                match answers.answer_in(table, rank, call.cancelled, until) {
                    Awaited::Given(envelope) => Some(envelope),
                    Awaited::Interrupted => Some(Self::interrupted(Some(invocation))),
                    // The delay `busy` advises, so that a client never loops on the lock.
                    Awaited::RanOut => Some(Box::new(Envelope::first_runs_still(
                        invocation,
                        retry_after_ms,
                    ))),
                    Awaited::Left { held } => {
                        self.left(rank, invocation, rejoined && !held);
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
    /// server drops; one queued for a boundary keeps its place until its envelope comes, or its
    /// marked answer, which makes it read its flag again. A look at the places, on a cancellation
    /// only.
    fn call_cancelled(&self, cancelled: &AtomicBool) {
        let caller = Some(caller_of(cancelled));
        let answers = self.gate.answers.as_ref();
        let mut table = answers.table();
        let held = table.slots.iter().position(
            |slot| matches!(slot, Slot::Waiting { caller: found, .. } if *found == caller),
        );
        if let Some(rank) = held
            && table.slots[rank].cancel()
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
    use t3dd_base::test_support::Outcome;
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
        let answers = Answers::new(1);
        let source = source();
        // A call holds the source: the first look of the router fails.
        let held = source.locked();
        assert!(source.try_locked().is_none());
        // The call gives it back first: it finds no flag and wakes no one.
        drop(held);
        answers.source_given_back(&mut answers.table());
        assert!(!answers.router.woken.load(Ordering::SeqCst));
        // The router's second look after it: it takes the source, the flag down.
        assert!(answers.second_look(&source).is_some());
        assert!(!answers.table().waits_due);
        // The other order: the router's second look while the call holds the source raises the
        // flag; the call, once it gave the source back, wakes the router, the flag down.
        let held = source.locked();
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
        let answers = Answers::new(1);
        let invocation = InvocationId::NONE;
        let cancelled = AtomicBool::new(true);
        answers.table().slots[0] = Slot::Waiting {
            invocation,
            caller: Some(caller_of(&cancelled)),
            awaits: Awaits::Wait,
            cancelled: false,
        };
        let got = answers.answer_in(answers.table(), 0, Some(&cancelled), None);
        assert!(matches!(got, Awaited::Left { held: false }));
        assert!(matches!(answers.table().slots[0], Slot::Left { .. }));
        assert!(awaited(&answers.table(), invocation));
        // `GateHost::left`, once the wait left the source.
        answers.free(&mut answers.table(), 0);
        assert!(!awaited(&answers.table(), invocation));
    }

    /// The registry keeps the waker of a gate until the gate closes, never the answers of the gate.
    #[test]
    fn the_waker_kept_by_the_registry_holds_nothing_of_a_gate_gone() {
        let answers = Arc::new(Answers::new(1));
        let waker = RouterWaker(Arc::downgrade(&answers));
        waker.wake();
        assert!(answers.router.woken.load(Ordering::SeqCst));
        assert_eq!(Arc::strong_count(&answers), 1);
        drop(answers);
        // A wake after the gate: nothing to wake.
        waker.wake();
    }

    /// The `pending` of `invocation` that came by the boundary, marked that its answer follows.
    fn marked_pending(invocation: InvocationId) -> Outbound {
        let mut envelope = Box::new(Envelope::link_interrupted(invocation));
        envelope.status = Status::Pending;
        envelope.answer_follows = true;
        Outbound {
            envelope,
            kept: None,
        }
    }

    /// Place 0 of `answers` taken by a call of `invocation` queued for its boundary, found by
    /// `cancelled`.
    fn queued_for_its_boundary(
        answers: &Answers,
        invocation: InvocationId,
        cancelled: &AtomicBool,
    ) {
        answers.table().slots[0] = Slot::Waiting {
            invocation,
            caller: Some(caller_of(cancelled)),
            awaits: Awaits::Boundary,
            cancelled: false,
        };
    }

    /// Hands the marked `pending` of `invocation` to the table of `gate`, as the router does,
    /// the source and the table held.
    fn hand_marked(gate: &GateHost, invocation: InvocationId) {
        let answers = gate.gate.answers.as_ref();
        let mut source = gate.gate.source.locked();
        let mut table = answers.table();
        assert!(answers.hand(
            gate.gate.commands.as_ref(),
            &mut table,
            &mut source,
            marked_pending(invocation),
            false
        ));
    }

    /// Cancelled once its marked answer was handed: the call held for its end leaves at once,
    /// its wait taken out of the source as it gives its place back, and no answer went to no
    /// call. The order played step by step, each step seen directly.
    #[test]
    fn a_call_cancelled_after_its_marked_answer_leaves_with_its_wait() -> Outcome {
        let gate = foundation_gate()?;
        let answers = gate.gate.answers.as_ref();
        let invocation = InvocationId::NONE;
        let cancelled = AtomicBool::new(false);
        queued_for_its_boundary(answers, invocation, &cancelled);
        hand_marked(&gate, invocation);
        // Held for its end: a wait of the source holds it.
        assert!(matches!(
            answers.table().slots[0],
            Slot::Waiting {
                awaits: Awaits::End(_),
                ..
            }
        ));
        assert!(gate.gate.source.locked().answers_later(invocation));
        cancelled.store(true, Ordering::Release);
        let got = answers.answer_in(answers.table(), 0, Some(&cancelled), None);
        assert!(matches!(got, Awaited::Left { held: true }));
        gate.left(0, invocation, false);
        assert!(!gate.gate.source.locked().answers_later(invocation));
        assert!(matches!(answers.table().slots[0], Slot::Free));
        assert_eq!(gate.unclaimed_envelopes(), 0);
        Ok(())
    }

    /// Cancelled while queued for its boundary: the call keeps its place, marked; its marked
    /// answer then makes it leave without a wait of the source, and goes to no call, counted.
    #[test]
    fn a_call_cancelled_before_its_marked_answer_leaves_without_a_wait() -> Outcome {
        let gate = foundation_gate()?;
        let answers = gate.gate.answers.as_ref();
        let invocation = InvocationId::NONE;
        let cancelled = AtomicBool::new(true);
        queued_for_its_boundary(answers, invocation, &cancelled);
        assert!(!answers.table().slots[0].cancel(), "it keeps its place");
        hand_marked(&gate, invocation);
        assert!(matches!(
            answers.table().slots[0],
            Slot::Left { held: false, .. }
        ));
        assert!(!gate.gate.source.locked().answers_later(invocation));
        assert_eq!(gate.unclaimed_envelopes(), 1);
        let got = answers.answer_in(answers.table(), 0, Some(&cancelled), None);
        assert!(matches!(got, Awaited::Left { held: false }));
        // It gives its place back, no wait of its own in the source.
        gate.left(0, invocation, false);
        assert!(matches!(answers.table().slots[0], Slot::Free));
        assert!(!gate.gate.source.locked().answers_later(invocation));
        Ok(())
    }

    /// A table that keeps no key measures nothing: an answer is given unmeasured, at 0 bytes,
    /// never serialized for nothing, even one without JSON; with a bound, it is measured.
    #[test]
    fn an_answer_to_a_table_that_keeps_no_key_is_not_measured() -> Outcome {
        let gate = foundation_gate()?;
        let registry = gate.gate.commands.as_ref();
        let mut envelope = Envelope::link_interrupted(InvocationId::NONE);
        envelope.request_key = Some("key".to_owned());
        let unmeasured = Answers::kept_of(registry, &envelope, None).ok_or("kept")?;
        assert!(unmeasured.in_place.is_none());
        assert_eq!(unmeasured.bytes, 0);
        let measured = Answers::kept_of(registry, &envelope, Some(u64::MAX)).ok_or("kept")?;
        assert!(measured.bytes > 0);
        Ok(())
    }

    /// What this host adds to the reading of `t3dd_command`: the wait of a call by name is read
    /// only when its arguments carry a key (no call again is joined without one); the reading
    /// itself is checked where it is written.
    #[test]
    fn the_wait_of_a_call_by_name_is_read_alone() {
        let by_name =
            |args: &'static str| asked_wait_ms(&HostCall::new(t3dd_command::CALL_BY_NAME, args));
        assert_eq!(by_name(r#"{"name":"a.b.get","wait_ms":40}"#), 0);
        assert_eq!(
            by_name(r#"{"name":"a.b.get","request_key":"k","wait_ms":40}"#),
            40
        );
    }

    /// A call again joined under its key whose own wait runs out gives its place back, and
    /// hears that its first call runs still.
    #[test]
    fn a_joined_wait_runs_out_at_its_bound() {
        let answers = Answers::new(1);
        answers.table().slots[0] = Slot::Waiting {
            invocation: InvocationId::NONE,
            caller: None,
            awaits: Awaits::Wait,
            cancelled: false,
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
    fn foundation_gate() -> Outcome<GateHost> {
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
    fn a_call_in_the_process_writes_no_text() -> Outcome {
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
