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
//! server (amendment 33 point 11 (c)). A wait (`job.wait`, `event.read` with a duration)
//! answers `pending` at once: the gate does not hold the call until its answer of end. At each
//! wake the router serves the waits of the source (amendment 33 point 12 (c)): a wait whose
//! job ended or whose events came, or whose time is past, gives its place back, and its answer
//! of end, which no call waits for, stays with the registry and is counted; the agent reads the
//! result by `job.status`, or calls again. Until the lot `commandes-L4e` (the call held until
//! its answer, the router asleep until the nearest time), a wait whose time is not past keeps
//! its place, and one whose time passed is served at the next wake.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering, fence};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::thread::Thread;

use serde_json::{Value, json};
use t3dd_base::ErrorCode;
use t3dd_command::{
    CallRequest, CallSource, CallTicket, Envelope, InvocationId, OutboundWaker, RESULT_FORMAT,
    Registry, Status,
};

use crate::host::{HostCall, McpHost};
use crate::plan_b::ServeThreads;
use crate::settings::McpSettings;

/// The name of the thread that hands the envelopes to the calls that wait for them.
const ROUTER_THREAD: &str = "t3dd-mcp-answers";

/// Fixed (format): the code of a call the gate of the host will not answer, its connection gone
/// (docs/design/commandes.md §3.5.3): the caller calls again with the same key of request. A code
/// of the module `link`, which `t3dd_command` does not declare (its codes are those of the
/// domain `command`, `t3dd_command::codes`): declared here, by the grammar of the codes of the
/// foundation, until the lot `commandes-L4e` gives an envelope of refusal a public constructor
/// (amendment 33 point 11 (e)).
const LINK_INTERRUPTED: ErrorCode = ErrorCode::declare("link.interrupted");

/// The text of a call answered `link.interrupted`.
const INTERRUPTED_MESSAGE: &str = "the host stopped serving its commands before this call was \
answered: call again with the same key of request";

/// One place of the table of the answers.
enum Slot {
    /// Free.
    Free,
    /// Taken by a call on its way through the gate.
    Reserved,
    /// A call queued for a boundary waits for the envelope of its invocation.
    Waiting(InvocationId),
    /// The envelope of the call that waits here.
    Answered(Box<Envelope>),
    /// The gate closed while the call waited here.
    Interrupted,
}

/// The table of the answers, under its lock.
struct Table {
    slots: Box<[Slot]>,
    /// Closed: every call that waits, and every call that comes, hears `link.interrupted`.
    closed: bool,
    /// An envelope the router found while a call was on its way through the gate, no call
    /// waiting for it yet: perhaps the envelope of that very call, which the gate queued and the
    /// boundary answered before the call took its place. The router takes nothing more from the
    /// registry until that call took it or left it.
    held: Option<Box<Envelope>>,
}

/// What the router reads and the waker of the registry writes.
struct Router {
    /// The router's thread, once it started: what the waker unparks.
    thread: OnceLock<Thread>,
    /// Woken since its last round.
    woken: AtomicBool,
    /// The gate closed: its last round, then it ends.
    closing: AtomicBool,
    /// The rounds it ended: one per wake, never one on its own, counted once the round is over
    /// (its waits served too).
    rounds: AtomicU64,
    /// It ended.
    ended: Mutex<bool>,
    /// Wakes who waits for its end.
    ended_wake: Condvar,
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
    /// The router found the source held by a call on its way through the gate: that call wakes
    /// it once it gave the source back, to serve the waits of the source.
    waits_due: AtomicBool,
    router: Router,
    /// The envelopes no call waited for, left with the registry.
    unclaimed: AtomicU64,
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
            }),
            called: (0..places).map(|_| Condvar::new()).collect(),
            room: Condvar::new(),
            depositing: AtomicBool::new(false),
            waits_due: AtomicBool::new(false),
            router: Router {
                thread: OnceLock::new(),
                woken: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                rounds: AtomicU64::new(0),
                ended: Mutex::new(false),
                ended_wake: Condvar::new(),
            },
            unclaimed: AtomicU64::new(0),
        }
    }

    /// The table; a poisoned lock is taken as it is (every place stays whole).
    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes the router: lock-free, allocates nothing.
    fn wake_router(&self) {
        self.router.woken.store(true, Ordering::SeqCst);
        if let Some(thread) = self.router.thread.get() {
            thread.unpark();
        }
    }

    /// A free place, the caller asleep until one is given back; `None` once the gate closed.
    fn reserve(&self) -> Option<usize> {
        let mut table = self.table();
        loop {
            if table.closed {
                return None;
            }
            if let Some(rank) = table
                .slots
                .iter()
                .position(|slot| matches!(slot, Slot::Free))
            {
                table.slots[rank] = Slot::Reserved;
                return Some(rank);
            }
            table = self
                .room
                .wait(table)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Gives back the place `rank`, to a call that waits for one.
    fn free(&self, table: &mut Table, rank: usize) {
        table.slots[rank] = Slot::Free;
        self.room.notify_one();
    }

    /// The end of the deposit of the call in place `rank`, under the lock of the table: what the
    /// gate answered becomes where the call stands. An envelope the router held meanwhile is
    /// this call's, or no call's (every other call took its place before its deposit ended):
    /// taken, or left with the registry and counted; the router, which stopped for it, is woken
    /// to go on.
    fn deposited(&self, table: &mut Table, rank: usize, ticket: CallTicket) -> Deposited {
        self.depositing.store(false, Ordering::SeqCst);
        let held = table.held.take();
        let resume = held.is_some();
        let (deposited, unclaimed) = match ticket {
            CallTicket::Ready(envelope) => (Deposited::Now(envelope), held),
            CallTicket::Queued(invocation) => match held {
                Some(held) if held.invocation == invocation => (Deposited::Now(held), None),
                other if table.closed => (Deposited::Interrupted(Some(invocation)), other),
                other => {
                    table.slots[rank] = Slot::Waiting(invocation);
                    (Deposited::Wait(invocation), other)
                }
            },
        };
        if !matches!(deposited, Deposited::Wait(_)) {
            self.free(table, rank);
        }
        if let Some(envelope) = unclaimed {
            self.unclaimed.fetch_add(1, Ordering::Relaxed);
            drop(envelope);
        }
        if resume {
            self.wake_router();
        }
        deposited
    }

    /// The envelope of the call in place `rank`, asleep until the router hands it; `None` when
    /// the gate closed first. The place is given back either way.
    fn answer_in(&self, mut table: MutexGuard<'_, Table>, rank: usize) -> Option<Box<Envelope>> {
        while matches!(table.slots[rank], Slot::Waiting(_)) {
            table = self.called[rank]
                .wait(table)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let answer = match std::mem::replace(&mut table.slots[rank], Slot::Free) {
            Slot::Answered(envelope) => Some(envelope),
            _ => None,
        };
        self.free(&mut table, rank);
        answer
    }

    /// Hands `envelope` to the call that waits for it, under the lock of the table. `false` when
    /// it is held, a call being on its way through the gate: the router takes nothing more until
    /// that call took it or left it. No call waits for it otherwise: it stays with the registry,
    /// counted.
    fn route(&self, table: &mut Table, envelope: Box<Envelope>) -> bool {
        let waiting = table.slots.iter().position(
            |slot| matches!(slot, Slot::Waiting(invocation) if *invocation == envelope.invocation),
        );
        match waiting {
            Some(rank) => {
                table.slots[rank] = Slot::Answered(envelope);
                self.called[rank].notify_one();
                true
            }
            None if self.depositing.load(Ordering::SeqCst) => {
                table.held = Some(envelope);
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
    /// the endpoint, until none is left or one is held; then the waits of the source.
    fn round(&self, commands: &Registry, source: &Mutex<CallSource>) {
        {
            let mut table = self.table();
            if let Some(held) = table.held.take()
                && !self.route(&mut table, held)
            {
                return;
            }
        }
        while let Some(envelope) = commands.take_outbound() {
            if !self.route(&mut self.table(), envelope) {
                return;
            }
        }
        self.serve_waits(commands, source);
    }

    /// The waits of the source (amendment 33 point 12 (c)): those whose job ended, whose events
    /// came, or whose time is past, answered by the registry and their places given back; their
    /// answers go to the calls that wait for them, or are counted. The source is taken only if no
    /// call holds it: a call on its way through the gate holds it, and wakes the router once it
    /// gave it back. Never a wait of the router.
    fn serve_waits(&self, commands: &Registry, source: &Mutex<CallSource>) {
        let Some(mut source) = first_look(source).or_else(|| self.second_look(source)) else {
            return;
        };
        let answered = commands.service_waits(&mut source);
        // Handed while the router holds the source: no call starts its way through the gate
        // meanwhile (a call takes the source first), so none is held for a deposit and each
        // answer goes to its call, or is counted. The router holds the source the time of a few
        // looks at the table, never of a wait. The table is taken once for them all, and not at
        // all when none was answered.
        if !answered.is_empty() {
            let mut table = self.table();
            for envelope in answered {
                self.route(&mut table, envelope);
            }
        }
        drop(source);
    }

    /// The router found the source held: it says so (`waits_due`), then looks again. No
    /// interleaving with a call that gives the source back loses the wake: the two fences, this
    /// one and that of [`Answers::source_given_back`], are in one total order. If the call's
    /// fence comes first, the source it gave back before it is seen free by the look after this
    /// fence, and the router takes it (or another call holds it again, and gives it back the same
    /// way). If this fence comes first, the flag stored before it is seen by the call after its
    /// fence, and the call wakes the router. A round for nothing can come of both, never a wake
    /// lost.
    fn second_look<'s>(&self, source: &'s Mutex<CallSource>) -> Option<MutexGuard<'s, CallSource>> {
        self.waits_due.store(true, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        let taken = first_look(source)?;
        // Taken after all: no call holds it now, none has to wake the router for it.
        self.waits_due.store(false, Ordering::SeqCst);
        Some(taken)
    }

    /// After a call gave the source back: the router woken when it found the source held (see
    /// [`Answers::second_look`] for why no wake is lost).
    fn source_given_back(&self) {
        fence(Ordering::SeqCst);
        if self.waits_due.load(Ordering::SeqCst) && self.waits_due.swap(false, Ordering::AcqRel) {
            self.wake_router();
        }
    }

    /// The router, on its thread: a round at each wake, asleep between two, until the gate
    /// closes.
    fn run_router(&self, commands: &Registry, source: &Mutex<CallSource>) {
        let _published = self.router.thread.set(std::thread::current());
        loop {
            self.router.woken.store(false, Ordering::SeqCst);
            self.round(commands, source);
            self.router.rounds.fetch_add(1, Ordering::Release);
            if self.router.closing.load(Ordering::SeqCst) {
                return;
            }
            // A wake between the round and here is not lost: the flag says it, and an unpark
            // before the park makes the park return at once.
            while !self.router.woken.load(Ordering::SeqCst)
                && !self.router.closing.load(Ordering::SeqCst)
            {
                std::thread::park();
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
                    if matches!(slot, Slot::Waiting(_)) {
                        *slot = Slot::Interrupted;
                        self.called[rank].notify_one();
                    }
                }
                self.room.notify_all();
            }
        }
        self.router.closing.store(true, Ordering::SeqCst);
        self.wake_router();
        let mut ended = self
            .router
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while !*ended {
            ended = self
                .router
                .ended_wake
                .wait(ended)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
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
        let router = &self.0.router;
        *router.ended.lock().unwrap_or_else(PoisonError::into_inner) = true;
        router.ended_wake.notify_all();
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
    /// `McpSettings::call_threads` places, made now; the router starts on a thread of `threads`
    /// and is installed as the one waker of the registry. An error when its thread does not
    /// start, or when the registry already wakes another endpoint (one way out for its
    /// answers, amendment 33 point 6).
    pub fn new(
        commands: Arc<Registry>,
        mut source: CallSource,
        settings: &McpSettings,
        threads: &dyn ServeThreads,
    ) -> io::Result<Self> {
        source.set_grants(source.grants().without_approve());
        let answers = Arc::new(Answers::new(settings.call_threads()));
        // The waker first: refused, nothing has started and nothing of the other endpoint is
        // taken; a wake before the router starts only raises its flag, which its first round
        // covers.
        if !commands.set_waker(Box::new(RouterWaker(Arc::clone(&answers)))) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the registry already wakes another endpoint: its answers have one way out",
            ));
        }
        let source = Arc::new(Mutex::new(source));
        let (routed, registry, served) = (
            Arc::clone(&answers),
            Arc::clone(&commands),
            Arc::clone(&source),
        );
        threads.spawn(
            ROUTER_THREAD,
            Box::new(move || {
                // Made on the thread: a router that never started says nothing.
                let ended = RouterEnded(routed);
                // Bound after `ended`: on an unwind too, they go before it.
                let (registry, served) = (registry, served);
                ended.0.run_router(&registry, &served);
                // The registry and the source go before the router says it ended.
                drop(served);
                drop(registry);
                drop(ended);
            }),
        )?;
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

    /// The rounds the router ended: the first, and one per wake (by the registry, by the end of
    /// a deposit that held an envelope, by a call that gave back the source the router found
    /// held, by the close); none at rest. A round is counted once it is over.
    pub fn router_rounds(&self) -> u64 {
        self.gate.answers.router.rounds.load(Ordering::Acquire)
    }

    /// The envelope `envelope`, as JSON `t3dd.result.v1`.
    fn written(&self, envelope: &Envelope) -> Vec<u8> {
        let mut out = Vec::new();
        if envelope.write_json(&self.gate.commands, &mut out).is_err() {
            out.clear();
        }
        out
    }
}

/// The envelope of a call the gate will not answer: `link.interrupted`, retryable, of the
/// invocation of the call when the gate gave one, of no call otherwise; the members the schema
/// of the envelope requires (`t3dd_command::envelope_schema`).
fn interrupted(invocation: Option<InvocationId>) -> Vec<u8> {
    let envelope = json!({
        "format": RESULT_FORMAT,
        "status": Status::Failed.as_str(),
        "result": Value::Null,
        "error": {
            "code": LINK_INTERRUPTED.as_str(),
            "message": INTERRUPTED_MESSAGE,
            "retryable": true,
            "details": {},
        },
        "invocation": {"id": invocation.unwrap_or(InvocationId::NONE).to_string()},
    });
    serde_json::to_vec(&envelope).unwrap_or_default()
}

impl McpHost for GateHost {
    fn generation(&self) -> u64 {
        self.gate.commands.generation()
    }

    fn catalog(&self) -> Vec<u8> {
        self.gate.commands.catalog().full.clone()
    }

    fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
        let answers = self.gate.answers.as_ref();
        let Some(rank) = answers.reserve() else {
            return interrupted(None);
        };
        let mut taken = Taken {
            answers,
            rank: Some(rank),
        };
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
        let ticket = self
            .gate
            .commands
            .call(&mut source, CallRequest::json(call.name, call.args));
        let mut table = answers.table();
        deposit.over = true;
        // From here the place is the table's: given back by the end of the call, below.
        taken.rank = None;
        let deposited = answers.deposited(&mut table, rank, ticket);
        // The source is free for the next call before this one waits.
        drop(source);
        answers.source_given_back();
        match deposited {
            Deposited::Now(envelope) => {
                drop(table);
                self.written(&envelope)
            }
            Deposited::Interrupted(invocation) => {
                drop(table);
                interrupted(invocation)
            }
            Deposited::Wait(invocation) => match answers.answer_in(table, rank) {
                Some(envelope) => self.written(&envelope),
                None => interrupted(Some(invocation)),
            },
        }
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

    #[test]
    fn the_wake_of_a_source_given_back_is_never_lost() {
        let answers = Answers::new(1);
        let source = source();
        // A call holds the source: the first look of the router fails.
        let held = source.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(first_look(&source).is_none());
        // The call gives it back and looks at the flag before the router says anything: it
        // wakes no one.
        drop(held);
        answers.source_given_back();
        assert!(!answers.router.woken.load(Ordering::SeqCst));
        // The router says so, then looks again: it takes the source, the waits are served.
        assert!(answers.second_look(&source).is_some());
        assert!(!answers.waits_due.load(Ordering::SeqCst));
        // The other order: the router says so while the call holds the source; the call, once
        // it gave it back, wakes the router.
        let held = source.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(answers.second_look(&source).is_none());
        drop(held);
        answers.source_given_back();
        assert!(answers.router.woken.load(Ordering::SeqCst));
        assert!(!answers.waits_due.load(Ordering::SeqCst));
    }
}
