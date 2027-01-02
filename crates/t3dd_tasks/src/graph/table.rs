//! The table of the graphs and of the ports of end (§3.7, §3.8): it grows off the run, by
//! segments of double size that never move, up to `task.graphs.limit`; a slot holds a version
//! on its own line and the body installed, under a borrow that only the installation takes
//! exclusively. Each participant keeps the bodies it runs in a cache of its own: one read per
//! task in steady state, a clone of the shared ownership once per participant and per
//! installation. A body replaced is kept in a list of retired ones, freed by a task of service
//! once every participant has said, at its rest, that its cache no longer holds it: the last
//! reference is never a participant's.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, OnceLock};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;
use t3dd_base::ErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_collections::BoundedQueue;

use super::body::{GraphBody, arm_past, hold_without_signals};
use super::config::{GraphConfig, GraphTunables, MOST_GRAPHS};
use super::error::GraphError;
use super::run::{CompletionPort, RunOutcome};
use super::spec::{NodeOrigin, RunInput};
use crate::atomics::{AtomicWord, Atomics, Hardware};
use crate::participant::{Occupant, Shared, in_task_zone, put_cell};
use crate::queue::{Band, Shelf, TaskRef, Token};

/// Fixed (structure): the segments the table may ever have (§9): 32 segments doubled from
/// two slots already pass what a reference of a task holds.
const SEGMENTS: usize = 32;

/// Fixed (structure): a write of an outcome moves its sequence by two: odd while it writes,
/// even once written.
const SEQUENCE_STEP: u64 = 2;

/// Fixed (structure): what a participant that holds no graph announces, past every installation:
/// no graph replaced waits for it.
pub(super) const HOLDS_NONE: u64 = u64::MAX;

/// A port that is none.
pub(crate) const NO_PORT: u32 = u32::MAX;

/// A slot of graph, reserved off the frame.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GraphSlot {
    pub(crate) index: u32,
    pub(crate) generation: u64,
}

impl GraphSlot {
    /// Its place in the table.
    pub fn index(self) -> u32 {
        self.index
    }
}

/// What a slot of graph says of its systems suspended after a panic, read at an instant
/// (`TaskContext::suspensions`): `Scheduler::suspensions_moved` says whether it changed since.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SuspensionMark {
    pub(crate) slot: GraphSlot,
    changes: u64,
}

impl SuspensionMark {
    /// The mark a step that obeys none of the last `resumes` resumes knows: not that of now, so
    /// that who kept it finds them (`Scheduler::suspensions_moved`).
    pub(crate) fn before(self, resumes: u64) -> Self {
        Self {
            changes: self.changes.wrapping_sub(resumes),
            ..self
        }
    }
}

/// A port of end, registered once.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PortId(pub(crate) u16);

/// The state of a run in flight in a slot: on its own line.
pub(crate) struct RunState {
    /// A run of the slot is in flight (or armed after another).
    pub(crate) busy: AtomicBool,
    /// Moved by each run that ends: the ticket of the next run.
    pub(crate) generation: AtomicU64,
    /// The runs closed: moved once a run that ended has made its slot free again, so that
    /// whoever reads it done may start the next one at once. A ticket is done once this is
    /// past it.
    pub(crate) closed: AtomicU64,
    /// The nodes not ended in this step.
    pub(crate) remaining: AtomicU32,
    /// The steps played by `RepeatStep`.
    pub(crate) steps: AtomicU32,
    /// The mark of the step in flight: moved at each start and each step armed again. A
    /// signal of a milestone carries the mark of its step; a signal of a step gone is dropped.
    pub(crate) step_mark: AtomicU32,
    /// The last resume the step in flight obeys (`Resumes`), read as it begins.
    pub(crate) resumes: AtomicU64,
    /// The signals of milestones posted and not played yet: the installation and the release
    /// of the slot wait for none.
    pub(crate) signals: AtomicU32,
    /// The base of versions of the step.
    pub(crate) version_base: AtomicU64,
    /// The band of the run, by its place.
    pub(crate) band: AtomicU8,
    /// The port of end, `NO_PORT` for none.
    pub(crate) port: AtomicU32,
    /// A node that panicked reads the mark of step of the input now, the input taken out: the
    /// others wait for their turn rather than read 0 (`step_of_the_input`).
    pub(crate) input_read: AtomicBool,
    /// The first fault: the node plus one in the high half, the low half unused (its code
    /// waits in the slot's `fault`); 0: none.
    pub(crate) failure: AtomicU64,
    /// The node that ended the run by `EndRun`, plus one; 0: none.
    pub(crate) ended_by: AtomicU32,
    /// The participant that waits for the run, plus one; 0: none.
    pub(crate) waiter: AtomicU64,
    /// A run armed to start at the end of this one: its slot plus one in the high half, its
    /// band in the low; 0: none.
    pub(crate) after: AtomicU64,
    /// The nodes run and skipped in this run.
    pub(crate) nodes_run: AtomicU32,
    pub(crate) nodes_skipped: AtomicU32,
    /// `task.node_timing`, read once at the start of the run and kept for all of it: a
    /// change during a run takes effect at the next, so that a time is never of a run timed
    /// in part.
    pub(crate) timed: AtomicBool,
}

/// A slot of the table.
pub(crate) struct SlotState {
    /// The version of the body installed: read once per task by each participant.
    pub(crate) version: CacheAligned<AtomicU64>,
    /// The body installed: borrowed exclusively only by the installation, when no run is in
    /// flight; shared once per participant and per installation.
    pub(crate) body: AtomicRefCell<Option<Arc<GraphBody>>>,
    /// The run in flight.
    pub(crate) run: CacheAligned<RunState>,
    /// The input of the run in flight, in a queue of one place: an exclusive node takes it
    /// out and puts it back — one take and one return, atomic, never a wait; found empty, it
    /// is taken (`task.input_busy`). A box moves between threads, never shared: a queue gives
    /// that without a lock.
    pub(crate) input: BoundedQueue<Box<dyn RunInput>>,
    /// The generation of the reservation: moved when the slot is released.
    pub(crate) reservation: AtomicU64,
    /// The code of the first fault of the run, in a queue of one place: the first that
    /// records the fault writes it, without a lock.
    pub(crate) fault: BoundedQueue<ErrorCode>,
    /// How the last run of the slot ended, with its generation: what `wait` and `is_done` give,
    /// until the next run of the slot ends.
    pub(super) outcome: KeptOutcome,
    /// Moved each time a system of the slot is suspended or resumed, or goes with its body while
    /// suspended: written after a panic only, read by whoever keeps what is suspended.
    suspensions: AtomicU64,
}

/// The cell of the body of a slot, held an instant by an installation or a release.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CellHeld;

/// No text: a node without a name kept, or a code that could not be kept.
pub(crate) const NO_TEXT: u32 = u32::MAX;

/// How a run ended, in words: its kind, the name of its node and its steps or its code, the
/// texts by the number the table of names gives them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OutcomeWords {
    kind: u32,
    node: u32,
    detail: u32,
}

/// Fixed (structure): the kind of `OutcomeWords` where every node ended, the first of the
/// four kinds.
const DONE: u32 = 0;
/// Fixed (structure): the kind of an outcome ended early by a node.
const ENDED: u32 = 1;
/// Fixed (structure): the kind of an outcome that failed at a system of a module, or without a
/// node.
const FAILED: u32 = 2;
/// Fixed (structure): the kind of an outcome that failed at a node of the template of the step.
const FAILED_IN_TEMPLATE: u32 = 3;

impl OutcomeWords {
    /// Every node ended.
    pub(crate) const DONE: Self = Self {
        kind: DONE,
        node: NO_TEXT,
        detail: 0,
    };

    /// Ended early by the node named `node`, after `steps` steps.
    pub(crate) const fn ended(node: u32, steps: u32) -> Self {
        Self {
            kind: ENDED,
            node,
            detail: steps,
        }
    }

    /// Failed at the node named `node`, a system, or without a node, with the code named `code`.
    pub(crate) const fn failed(node: u32, code: u32) -> Self {
        Self::failed_at(node, code, NodeOrigin::System)
    }

    /// Failed at the node named `node`, of `origin`, with the code named `code`: the origin in
    /// the kind, no word more.
    pub(crate) const fn failed_at(node: u32, code: u32, origin: NodeOrigin) -> Self {
        Self {
            kind: match origin {
                NodeOrigin::System => FAILED,
                NodeOrigin::Template => FAILED_IN_TEMPLATE,
            },
            node,
            detail: code,
        }
    }

    /// The outcome these words keep.
    fn outcome(self) -> RunOutcome {
        match self.kind {
            ENDED => RunOutcome::Ended {
                node: text_of(self.node),
                steps_completed: self.detail,
            },
            FAILED | FAILED_IN_TEMPLATE => {
                let code = text_of(self.detail);
                RunOutcome::Failed {
                    node: text_of(self.node),
                    origin: if self.kind == FAILED_IN_TEMPLATE {
                        NodeOrigin::Template
                    } else {
                        NodeOrigin::System
                    },
                    code: if t3dd_base::is_valid_error_code(code) {
                        ErrorCode::declare(code)
                    } else {
                        super::error::codes::NODE_PANICKED
                    },
                }
            }
            _ => RunOutcome::Done,
        }
    }
}

/// The text the table of names keeps under `raw`, read without a lock; empty for `NO_TEXT`.
fn text_of(raw: u32) -> &'static str {
    t3dd_collections::NameId::from_raw(raw).map_or("", t3dd_collections::NameId::text)
}

/// The outcome of the last run of a slot, in atomic words under a count of sequence: the worker
/// that ends a run writes them, odd count while it writes, and never waits; a reader reads the
/// count, the words, then the count again, and starts over when a write passed meanwhile. Nothing
/// is ever lost to a reader held off its core. Over the atomics `A`: the hardware's in the engine,
/// the model checker's in its model.
pub(super) struct KeptOutcome<A: Atomics = Hardware> {
    sequence: A::U64,
    generation: A::U64,
    kind: A::U32,
    node: A::U32,
    detail: A::U32,
}

impl<A: Atomics> KeptOutcome<A> {
    pub(super) fn new() -> Self {
        Self {
            sequence: A::U64::new(0),
            generation: A::U64::new(u64::MAX),
            kind: A::U32::new(DONE),
            node: A::U32::new(NO_TEXT),
            detail: A::U32::new(0),
        }
    }

    /// Writes the outcome of run `generation`: one writer at a time, the one that ends the
    /// run of the slot.
    pub(super) fn write(&self, generation: u64, words: OutcomeWords) {
        let sequence = self.sequence.load(Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(1), Ordering::Relaxed);
        A::fence(Ordering::Release);
        self.generation.store(generation, Ordering::Relaxed);
        self.kind.store(words.kind, Ordering::Relaxed);
        self.node.store(words.node, Ordering::Relaxed);
        self.detail.store(words.detail, Ordering::Relaxed);
        self.sequence
            .store(sequence.wrapping_add(SEQUENCE_STEP), Ordering::Release);
    }

    /// The generation and the words of the last outcome written, read whole.
    pub(super) fn read(&self) -> (u64, OutcomeWords) {
        let mut wait = crate::atomics::Backoff::default();
        loop {
            let before = self.sequence.load(Ordering::Acquire);
            if before & 1 == 0 {
                let generation = self.generation.load(Ordering::Relaxed);
                let words = OutcomeWords {
                    kind: self.kind.load(Ordering::Relaxed),
                    node: self.node.load(Ordering::Relaxed),
                    detail: self.detail.load(Ordering::Relaxed),
                };
                A::fence(Ordering::Acquire);
                if self.sequence.load(Ordering::Relaxed) == before {
                    return (generation, words);
                }
            }
            // A write under way, or one passed meanwhile.
            A::relax(&mut wait);
        }
    }
}

impl SlotState {
    fn new() -> Self {
        Self {
            version: CacheAligned(AtomicU64::new(0)),
            body: AtomicRefCell::new(None),
            run: CacheAligned(RunState {
                busy: AtomicBool::new(false),
                generation: AtomicU64::new(0),
                closed: AtomicU64::new(0),
                remaining: AtomicU32::new(0),
                steps: AtomicU32::new(0),
                step_mark: AtomicU32::new(0),
                resumes: AtomicU64::new(0),
                signals: AtomicU32::new(0),
                version_base: AtomicU64::new(0),
                band: AtomicU8::new(0),
                port: AtomicU32::new(NO_PORT),
                input_read: AtomicBool::new(false),
                failure: AtomicU64::new(0),
                ended_by: AtomicU32::new(0),
                waiter: AtomicU64::new(0),
                after: AtomicU64::new(0),
                nodes_run: AtomicU32::new(0),
                nodes_skipped: AtomicU32::new(0),
                timed: AtomicBool::new(false),
            }),
            input: BoundedQueue::new(NonZeroUsize::MIN),
            reservation: AtomicU64::new(0),
            fault: BoundedQueue::new(NonZeroUsize::MIN),
            outcome: KeptOutcome::new(),
            suspensions: AtomicU64::new(0),
        }
    }

    /// A system of the slot was suspended or resumed: after the word of its node, which this
    /// publishes.
    pub(crate) fn suspensions_changed(&self) {
        self.suspensions.fetch_add(1, Ordering::Release);
    }

    /// The body `old` left the slot: a system suspended in it is so no more.
    fn body_gone(&self, old: &GraphBody) {
        if (0..old.len()).any(|node| old.is_suspended(node)) {
            self.suspensions_changed();
        }
    }

    /// What the slot, of place `index`, says of its systems suspended: read before the words of
    /// its nodes, a change it misses is one a later reading finds. Two atomic loads.
    pub(crate) fn suspension_mark(&self, index: u32) -> SuspensionMark {
        SuspensionMark {
            slot: GraphSlot {
                index,
                generation: self.reservation.load(Ordering::Acquire),
            },
            changes: self.suspensions.load(Ordering::Acquire),
        }
    }

    /// How the run of generation `generation` ended, once it did: `Done` when a later run of
    /// the slot ended since. Off the frame (the host): it reads again when a write passed,
    /// never the other way round.
    pub(crate) fn outcome_of(&self, generation: u64) -> Option<RunOutcome> {
        if !self.closed_past(generation) {
            return None;
        }
        let (kept, words) = self.outcome.read();
        Some(if kept == generation {
            words.outcome()
        } else {
            RunOutcome::Done
        })
    }

    /// Whether the run of generation `generation` ended and its slot is free again: the count
    /// of closed runs alone.
    #[inline]
    pub(crate) fn closed_past(&self, generation: u64) -> bool {
        self.run.closed.load(Ordering::SeqCst) > generation
    }
}

/// A body replaced, with the installation it was replaced at.
struct Retired {
    epoch: u64,
    body: Arc<GraphBody>,
}

/// The place of a port of end: borrowed shared for the one call of an end of run, taken
/// exclusively only to register or unregister, off the frame.
type PortCell = AtomicRefCell<Option<Arc<dyn CompletionPort>>>;

/// The slots handed out and given back: off the frame, under an ordinary lock.
struct SlotBook {
    /// The slots made.
    made: u32,
    /// The slots handed out now.
    living: u32,
    /// The slots given back, for reuse.
    free: Vec<u32>,
}

/// The stack of a panic a body kept and has not written, taken out of the body when it is replaced
/// or given back: it survives the body until the pump writes it.
pub(crate) struct KeptStack {
    /// The node that panicked.
    pub(crate) node: &'static str,
    /// Its stack, captured without its symbols.
    pub(crate) stack: Box<Backtrace>,
}

/// The graphs and the ports of the scheduler: a field of `Shared`.
pub(crate) struct GraphRuntime {
    segments: [OnceLock<Box<[SlotState]>>; SEGMENTS],
    /// The slots of the first segment; each next one is twice the size of the one before.
    initial: u32,
    book: Mutex<SlotBook>,
    pub(super) ports: Box<[PortCell]>,
    /// Moved by each installation.
    install_epoch: CacheAligned<AtomicU64>,
    /// Per place of participant: the installation its cache was clean of, at its last rest;
    /// `HOLDS_NONE` while it holds no graph.
    announced: Box<[CacheAligned<AtomicU64>]>,
    retired: BoundedQueue<Retired>,
    /// The stacks of the bodies replaced or given back, not written yet: written to by an
    /// installation and read by the pump, both off the frame.
    kept_stacks: Mutex<VecDeque<KeptStack>>,
    /// The places of `retired` taken: reserved before a body is replaced, given back when it
    /// is freed — so that a body retired always finds its place, and the task of retirement,
    /// which takes one out and may put it back, always finds room.
    retired_taken: AtomicU32,
    /// A token of the retirement is posted, on its shelf or waiting in its list of resumes, and
    /// its task has not lowered this yet, at its start (`raise_posted`, `lower_posted`).
    retire_posted: AtomicBool,
    /// Per place of participant and band: the places of its inbox kept for bound nodes.
    kept_inbox: Box<[AtomicU32]>,
    /// The values that change at once.
    pub(crate) tunables: GraphTunables,
    /// The slots of the segments made, handed out or not: what the cache of a participant,
    /// indexed by slot, follows — from its making, then at its rest.
    made: AtomicU32,
    /// The cache of a participant missed a graph: a reading for the tests and `task.status`.
    pub(crate) cache_misses: AtomicU64,
    /// The participants woken to clean their cache after a replacement.
    pub(crate) retire_wakes: AtomicU64,
    /// The bodies retired whose destructor, code of the application, panicked as they were freed.
    pub(crate) retire_panics: AtomicU64,
    /// The last batches a slow helper gave back to the fast family.
    pub(crate) tail_handoffs: AtomicU64,
    /// Tests only: while this is set, a slow helper is held right after it gave a last batch back.
    #[cfg(test)]
    pub(crate) hold_handed_back: AtomicBool,
    /// Tests only: a slow helper is held now, a last batch given back.
    #[cfg(test)]
    pub(crate) held_handed_back: AtomicBool,
    /// The lists of waiting tasks grown during a run: every queue full and the list full too.
    pub(crate) spill_growths: AtomicU64,
    /// The codes of the closed lists of the scheduler, with their number in the table of
    /// names, given at start: an outcome keeps its code by that number, without a lock.
    known_codes: Box<[(ErrorCode, u32)]>,
    /// Tests only: while this is set, the task of retirement is held with a body it is about
    /// to put back out of the list.
    #[cfg(test)]
    hold_put_back: AtomicBool,
    /// Tests only: the task of retirement is held now, a body out of the list.
    #[cfg(test)]
    held_put_back: AtomicBool,
    /// Tests only: while this is set, no task of retirement is posted: the bodies retired stay
    /// in the list for the stop.
    #[cfg(test)]
    hold_retirement: AtomicBool,
}

/// The segment and the place within it of slot `index`, for a first segment of `initial`,
/// never 0: `task.graphs.initial` starts at 2, refused below at start.
#[inline]
fn locate(index: u32, initial: u32) -> (usize, usize) {
    t3dd_collections::doubling_segment(index as usize, initial as usize)
}

/// The slots of segment `segment`.
#[inline]
fn segment_size(segment: usize, initial: u32) -> usize {
    (initial as usize) << segment
}

/// Keeps in the table of names the names of the nodes of `body` it does not hold yet, off the
/// frame: an outcome names its node by that number. A name kept already costs one read; a new one
/// takes the lock of the table and allocates. A name the table refuses is asked again at the next
/// call.
pub(crate) fn keep_names(body: &GraphBody) {
    for (node, node_state) in body.nodes.iter().zip(body.state.iter()) {
        if node_state.name.load(Ordering::Relaxed) == NO_TEXT
            && let Ok(name) = t3dd_collections::intern(node.name)
        {
            node_state.name.store(name.raw(), Ordering::Relaxed);
        }
    }
}

impl GraphRuntime {
    /// The table of `config`, for `places` places of participant; its first segment made now.
    /// Its values are within the bounds of their declarations, which `Scheduler::start`
    /// checked first.
    pub(crate) fn new(config: &GraphConfig, places: usize) -> Self {
        let initial = config.graphs_initial;
        let retired = NonZeroUsize::new(usize::try_from(config.graphs_limit).unwrap_or(usize::MAX))
            .unwrap_or(NonZeroUsize::MIN);
        let runtime = Self {
            segments: core::array::from_fn(|_| OnceLock::new()),
            initial,
            book: Mutex::new(SlotBook {
                made: 0,
                living: 0,
                free: Vec::new(),
            }),
            ports: (0..config.ports_max)
                .map(|_| AtomicRefCell::new(None))
                .collect(),
            install_epoch: CacheAligned(AtomicU64::new(0)),
            announced: (0..places)
                .map(|_| CacheAligned(AtomicU64::new(0)))
                .collect(),
            retired: BoundedQueue::new(retired),
            kept_stacks: Mutex::new(VecDeque::new()),
            retired_taken: AtomicU32::new(0),
            retire_posted: AtomicBool::new(false),
            kept_inbox: (0..places * Band::COUNT)
                .map(|_| AtomicU32::new(0))
                .collect(),
            tunables: GraphTunables::new(config),
            made: AtomicU32::new(initial),
            cache_misses: AtomicU64::new(0),
            retire_wakes: AtomicU64::new(0),
            retire_panics: AtomicU64::new(0),
            tail_handoffs: AtomicU64::new(0),
            #[cfg(test)]
            hold_handed_back: AtomicBool::new(false),
            #[cfg(test)]
            held_handed_back: AtomicBool::new(false),
            spill_growths: AtomicU64::new(0),
            known_codes: super::error::codes::ALL
                .iter()
                .chain(crate::participant::codes::ALL.iter())
                .filter_map(|code| {
                    t3dd_collections::intern(code.as_str())
                        .ok()
                        .map(|name| (**code, name.raw()))
                })
                .collect(),
            #[cfg(test)]
            hold_put_back: AtomicBool::new(false),
            #[cfg(test)]
            held_put_back: AtomicBool::new(false),
            #[cfg(test)]
            hold_retirement: AtomicBool::new(false),
        };
        let _ = runtime.segments[0].set(Self::make_segment(0, initial));
        runtime
    }

    fn make_segment(segment: usize, initial: u32) -> Box<[SlotState]> {
        (0..segment_size(segment, initial))
            .map(|_| SlotState::new())
            .collect()
    }

    /// The slot of `index`, when its segment exists.
    #[inline]
    pub(crate) fn slot(&self, index: u32) -> Option<&SlotState> {
        let (segment, at) = locate(index, self.initial);
        self.segments.get(segment)?.get()?.get(at)
    }

    /// The slot of `slot`, when it is still the one reserved.
    pub(crate) fn reserved(&self, slot: GraphSlot) -> Result<&SlotState, GraphError> {
        let state = self.slot(slot.index).ok_or(GraphError::UnknownGraph)?;
        if state.reservation.load(Ordering::Acquire) != slot.generation {
            return Err(GraphError::UnknownGraph);
        }
        Ok(state)
    }

    /// Reserves a slot (§3.7): reuses one given back, or takes the next, growing the table by
    /// a segment when it must. Off the frame.
    pub(crate) fn reserve(&self) -> Result<GraphSlot, GraphError> {
        let limit = self.tunables.graphs_limit.load(Ordering::Relaxed);
        let mut book = self.book.locked();
        if book.living >= limit {
            return Err(GraphError::TooManyGraphs);
        }
        let index = match book.free.pop() {
            Some(index) => index,
            None => {
                if book.made >= MOST_GRAPHS {
                    return Err(GraphError::TooManyGraphs);
                }
                let index = book.made;
                let (segment, _) = locate(index, self.initial);
                let cell = self
                    .segments
                    .get(segment)
                    .ok_or(GraphError::TooManyGraphs)?;
                let _ = cell.get_or_init(|| Self::make_segment(segment, self.initial));
                book.made += 1;
                // The slots of every segment up to this one: `initial` doubled each time.
                // Never past what a reference of a task holds.
                let slots = (u64::from(self.initial) * ((1_u64 << (segment + 1)) - 1))
                    .min(u64::from(MOST_GRAPHS));
                self.made.fetch_max(
                    u32::try_from(slots).unwrap_or(MOST_GRAPHS),
                    Ordering::Release,
                );
                index
            }
        };
        book.living += 1;
        let state = self.slot(index).ok_or(GraphError::TooManyGraphs)?;
        let generation = state.reservation.load(Ordering::Acquire);
        Ok(GraphSlot { index, generation })
    }

    /// Gives a slot back (a track removed): no run may be in flight; its body is retired, its
    /// generation moves so that old tickets and handles read it gone. Off the frame.
    pub(crate) fn release(&self, shared: &Shared, slot: GraphSlot) -> Result<(), GraphError> {
        self.take_body(shared, slot, true)?;
        let mut book = self.book.locked();
        book.living = book.living.saturating_sub(1);
        book.free.push(slot.index);
        Ok(())
    }

    /// Empties `slot` without giving it back (a track that changes its graph): no run may be in
    /// flight; its reservation and its generation stay, its version moves, the places of the
    /// inboxes its body kept are given back and its stacks of panics kept for the pump; the body
    /// comes back, none for a slot already empty. The body also goes to the retired ones, as a
    /// body replaced does: the caches of the participants are cleaned of it, and its last
    /// reference is never a participant's. A swap of pointer, no allocation. Off the frame.
    pub(crate) fn clear(
        &self,
        shared: &Shared,
        slot: GraphSlot,
    ) -> Result<Option<Arc<GraphBody>>, GraphError> {
        self.take_body(shared, slot, false)
    }

    /// Takes the body out of `slot`, no run in flight, for `release` (`gives_back`: its
    /// generation moves, its version always) or `clear` (its version moves when a body was
    /// there): the places of the inboxes the body kept given back, its stacks of panics kept for
    /// the pump, the body retired, as a body replaced is. The body comes back for `clear`;
    /// `release` gives it to the retired ones without a copy of its reference.
    fn take_body(
        &self,
        shared: &Shared,
        slot: GraphSlot,
        gives_back: bool,
    ) -> Result<Option<Arc<GraphBody>>, GraphError> {
        let state = self.reserved(slot)?;
        if state
            .run
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(GraphError::Busy);
        }
        // A reader that holds the cell (a reading of the nodes, a signal on its way), or a
        // signal of a milestone still to be played, read with the cell held: nothing is taken
        // out by half.
        let Some(mut cell) = hold_without_signals::<Hardware, _>(&state.run.signals, || {
            state.body.try_borrow_mut().ok()
        }) else {
            state.run.busy.store(false, Ordering::Release);
            return Err(GraphError::Busy);
        };
        // A place among the retired ones first, never a body dropped while a participant may
        // hold it, nor left to a participant's cache.
        if cell.is_some() && !self.reserve_retirement() {
            drop(cell);
            state.run.busy.store(false, Ordering::Release);
            return Err(GraphError::RetiredFull);
        }
        let old = cell.take();
        drop(cell);
        if gives_back || old.is_some() {
            state.version.fetch_add(1, Ordering::AcqRel);
        }
        if gives_back {
            state.reservation.fetch_add(1, Ordering::AcqRel);
        }
        state.run.busy.store(false, Ordering::Release);
        let Some(old) = old else {
            return Ok(None);
        };
        self.unkeep_bound(&old.bound);
        self.keep_stacks(shared, &old);
        state.body_gone(&old);
        if gives_back {
            // Given back, the slot keeps nothing of it: the body goes to the retired ones whole.
            self.retire(shared, old);
            return Ok(None);
        }
        self.retire(shared, Arc::clone(&old));
        Ok(Some(old))
    }

    /// Time 3 (§3.7): installs `body` in `slot`, no run of it in flight. An exclusive take of
    /// the cell and a swap of pointer, no allocation; the version moves; the old body goes to
    /// the retired ones. Refused, the body comes back.
    pub(crate) fn install(
        &self,
        shared: &Shared,
        slot: GraphSlot,
        body: Arc<GraphBody>,
    ) -> Result<(), (GraphError, Arc<GraphBody>)> {
        let state = match self.reserved(slot) {
            Ok(state) => state,
            Err(error) => return Err((error, body)),
        };
        // Before the cell is taken, which stays held only for the swap.
        keep_names(&body);
        // A run in flight, or a signal of a milestone still to be played, read with the cell held:
        // it would read the new body.
        if state.run.busy.load(Ordering::Acquire) {
            return Err((GraphError::Busy, body));
        }
        let Some(mut cell) = hold_without_signals::<Hardware, _>(&state.run.signals, || {
            state.body.try_borrow_mut().ok()
        }) else {
            return Err((GraphError::Busy, body));
        };
        // A run started between the first reading and the cell taken: never a body replaced
        // in the middle of a run.
        if state.run.busy.load(Ordering::Acquire) {
            return Err((GraphError::Busy, body));
        }
        // The body replaced goes to the retired ones: a place there first, never a body
        // dropped while a participant may hold it.
        let replaces = cell.is_some();
        if replaces && !self.reserve_retirement() {
            return Err((GraphError::RetiredFull, body));
        }
        if !self.keep_bound(shared, &body.bound, cell.as_deref().map(|old| &*old.bound)) {
            if replaces {
                self.retired_taken.fetch_sub(1, Ordering::AcqRel);
            }
            return Err((GraphError::InboxTooSmall, body));
        }
        // Its milestones armed past the mark of the slot: none takes a signal before a run of
        // it opens a step.
        arm_past(body.milestone_words(), &state.run.step_mark);
        let old = cell.replace(body);
        drop(cell);
        state.version.fetch_add(1, Ordering::AcqRel);
        if let Some(old) = old {
            self.unkeep_bound(&old.bound);
            self.keep_stacks(shared, &old);
            state.body_gone(&old);
            self.retire(shared, old);
        }
        Ok(())
    }

    /// Takes out of `old` the stacks of panics it holds and has not written, for the pump:
    /// no run of it is in flight. Each is counted again once moved: a pump that read the table
    /// before the move, and the body after it, saw the stack in neither. Off the frame.
    fn keep_stacks(&self, shared: &Shared, old: &GraphBody) {
        for (node, state) in old.nodes.iter().zip(old.state.iter()) {
            if let Some(stack) = put_cell(&state.stack, None) {
                self.kept_stacks.locked().push_back(KeptStack {
                    node: node.name,
                    stack,
                });
                shared.signals.stack_kept();
            }
        }
    }

    /// The stacks taken out of the bodies replaced or given back that wait for the pump.
    pub(crate) fn kept_stacks_left(&self) -> usize {
        self.kept_stacks.locked().len()
    }

    /// The oldest stack taken out of the bodies replaced or given back, for the pump to write.
    pub(crate) fn take_kept_stack(&self) -> Option<KeptStack> {
        self.kept_stacks.locked().pop_front()
    }

    /// Keeps the places of the inboxes the bound nodes of a body need: for each
    /// `(place, band, count)` of `bound`, `count` places of the inbox of that place and band,
    /// net of what `old` kept there, each by one exchange that reads and adds at once, so that
    /// two installations led at once never promise the same places. Refused when an inbox is
    /// too small or missing (`task.inbox_too_small`): the places kept by this call are given
    /// back.
    fn keep_bound(
        &self,
        shared: &Shared,
        bound: &[(usize, Band, u32)],
        old: Option<&[(usize, Band, u32)]>,
    ) -> bool {
        let held = |place: usize, band: Band| {
            old.and_then(|old| {
                old.iter()
                    .find(|(at, kept, _)| *at == place && *kept == band)
                    .map(|entry| entry.2)
            })
            .unwrap_or(0)
        };
        for (done, &(place, band, count)) in bound.iter().enumerate() {
            let capacity = shared
                .slots
                .get(place)
                .and_then(|slot| slot.inbox.try_borrow().ok())
                .and_then(|inbox| {
                    inbox
                        .as_ref()
                        .and_then(|queues| queues.get(band.rank()).map(BoundedQueue::capacity))
                });
            let before = held(place, band);
            let kept = capacity.and_then(|capacity| {
                let kept = self.kept_inbox.get(place * Band::COUNT + band.rank())?;
                kept.try_update(Ordering::AcqRel, Ordering::Acquire, |kept| {
                    let wanted = kept.saturating_sub(before).saturating_add(count);
                    (usize::try_from(wanted).unwrap_or(usize::MAX) <= capacity)
                        .then(|| kept.saturating_add(count))
                })
                .ok()
            });
            if kept.is_none() {
                self.unkeep_bound(bound.get(..done).unwrap_or_default());
                return false;
            }
        }
        true
    }

    /// Gives back the places `bound` kept (the bound nodes of a body replaced or given back).
    fn unkeep_bound(&self, bound: &[(usize, Band, u32)]) {
        for &(place, band, count) in bound {
            if let Some(kept) = self.kept_inbox.get(place * Band::COUNT + band.rank()) {
                let _ = kept.try_update(Ordering::AcqRel, Ordering::Acquire, |held| {
                    Some(held.saturating_sub(count))
                });
            }
        }
    }

    /// Reserves a place in the list of the retired bodies: whether one was free — never more
    /// than its size, `task.graphs.limit` at start, taken at once.
    fn reserve_retirement(&self) -> bool {
        let places = t3dd_base::saturated_u32(self.retired.capacity());
        self.retired_taken
            .try_update(Ordering::AcqRel, Ordering::Acquire, |taken| {
                (taken < places).then_some(taken + 1)
            })
            .is_ok()
    }

    /// Retires `old`, in the place reserved for it (`reserve_retirement`): kept until every
    /// participant's cache is clean of it, then freed by a task of service — the last
    /// reference is never a participant's.
    fn retire(&self, shared: &Shared, old: Arc<GraphBody>) {
        let epoch = self.install_epoch.fetch_add(1, Ordering::AcqRel) + 1;
        // Never refused: every body in the list holds a place reserved, and no more places are
        // reserved than the list has.
        let _kept = self.retired.push(Retired { epoch, body: old });
        // Its own body is listed: the list is not looked at again. A task that took the body
        // out meanwhile reads the announcements again itself; at worst, one task finds the list
        // empty.
        if raise_posted::<Hardware>(&self.retire_posted, || true) {
            self.post_retirement(shared, usize::try_from(epoch).unwrap_or_default());
        }
    }

    /// Posts the token of the retirement, `task.graph.retire`, its flag raised by the caller
    /// (`raise_posted`), and wakes a participant from `start`: never refused — a full shelf
    /// keeps it in its list of resumes — and never a slot of the reserve.
    fn post_retirement(&self, shared: &Shared, start: usize) {
        #[cfg(test)]
        if self.hold_retirement.load(Ordering::Acquire) {
            return;
        }
        crate::job::post_background(
            shared,
            Shelf::Band(Band::Service),
            TaskRef::token(Token::Retire),
            start,
            true,
        );
    }

    /// The room of the list of waiting tasks of a participant: what one task posts at most
    /// before its loop takes one back — the successors planned at once, and the halves of the
    /// widest range of blocks.
    fn spill_room(&self) -> usize {
        self.tunables.inline_plans_max.load(Ordering::Relaxed) as usize
            + (u32::BITS - super::run::MOST_BLOCKS.leading_zeros()) as usize
    }

    /// A cache for a participant made now: a place per slot made, and the list of waiting
    /// tasks, reserved at once, never during an image.
    pub(crate) fn new_cache(&self) -> GraphCache {
        let mut entries = Vec::new();
        entries.resize_with(self.made.load(Ordering::Acquire) as usize, || None);
        GraphCache {
            bodies: BodyCache {
                entries,
                spare_slot: u32::MAX,
                spare: None,
            },
            spill: Vec::with_capacity(self.spill_room()),
            spill_high: 0,
            sampler: 0,
        }
    }

    /// At the rest of participant `place`: drops from its cache the bodies no longer
    /// installed, makes room for as many graphs as live, says its cache is clean up to now,
    /// and posts the retirement when bodies wait for it. `all`: it leaves, or sleeps where nothing
    /// wakes it; its cache is emptied, and no graph replaced waits for it.
    pub(crate) fn at_rest(&self, shared: &Shared, place: usize, cache: &mut GraphCache, all: bool) {
        let epoch = self.install_epoch.load(Ordering::Acquire);
        let bodies = &mut cache.bodies;
        bodies.spare = None;
        if all {
            bodies.entries.iter_mut().for_each(|entry| *entry = None);
        } else {
            // A body a cache holds is replaced or released only by a retirement, which moves
            // the epoch: a rest with no new one has nothing to drop, and never walks the
            // places of every slot made.
            let behind = self
                .announced
                .get(place)
                .is_none_or(|announced| announced.load(Ordering::Relaxed) != epoch);
            if behind {
                for (index, entry) in (0_u32..).zip(bodies.entries.iter_mut()) {
                    let current = self
                        .slot(index)
                        .map(|slot| slot.version.load(Ordering::Acquire));
                    if entry
                        .as_ref()
                        .is_some_and(|kept| Some(kept.version) != current)
                    {
                        *entry = None;
                    }
                }
            }
        }
        // A place for every slot made since, and room for as many waiting tasks as were
        // ever left at once: grown here, at rest, never during an image.
        let made = self.made.load(Ordering::Acquire) as usize;
        if bodies.entries.len() < made {
            bodies.entries.resize_with(made, || None);
        }
        let room = self.spill_room().max(cache.spill_high);
        if cache.spill.capacity() < room {
            cache.spill.reserve_exact(room - cache.spill.len());
        }
        // Written only when it moves: a rest without a new installation writes nothing, and
        // posts nothing — a participant behind never makes the others turn. Moved, it looks at
        // the list after a strong fence (`rest_posts`): a rest that does not move pays nothing
        // for it. Nor does it post when it held no graph back (`held_back`).
        let now = if all { HOLDS_NONE } else { epoch };
        let moved = self
            .announced
            .get(place)
            .and_then(|announced| announce::<Hardware>(announced, now));
        if let Some(before) = moved
            && rest_posts::<Hardware>(&self.retire_posted, || {
                held_back::<Hardware>(before, &self.install_epoch) && !self.retired.is_empty()
            })
        {
            self.post_retirement(shared, place);
        }
    }

    /// A participant takes place `place`: its announcement is the last installation, written
    /// before it reads any body (`announce_taken`), so that no body it may hold is freed before
    /// its rest. Called once the place is seen free, before the participant reads a graph.
    pub(crate) fn place_taken(&self, place: usize) {
        if let Some(announced) = self.announced.get(place) {
            announce_taken::<Hardware>(announced, &self.install_epoch);
        }
    }

    /// A participant that may never read a graph takes place `place`: a helper of preparation, or
    /// a thread attached that has played nothing yet (`reads_graphs`). It holds none, so no graph
    /// replaced waits for it, asleep or not.
    pub(crate) fn place_taken_idle(&self, place: usize) {
        if let Some(announced) = self.announced.get(place) {
            announced.store(HOLDS_NONE, Ordering::Release);
        }
    }

    /// The thread attached at `place` is about to play tasks, which may read a graph: were it
    /// holding none, it announces the last installation first, as one that takes its place
    /// (`place_taken`). Read by its own thread, its only writer: one load, off the path of a task.
    #[inline]
    pub(crate) fn reads_graphs(&self, place: usize) {
        if let Some(announced) = self.announced.get(place)
            && announced.load(Ordering::Relaxed) == HOLDS_NONE
        {
            announce_taken::<Hardware>(announced, &self.install_epoch);
        }
    }

    /// Tests only: the places of the bodies retired and not freed yet.
    #[cfg(test)]
    pub(crate) fn retired_held(&self) -> u32 {
        self.retired_taken.load(Ordering::Acquire)
    }

    /// Tests only: the installation participant `place` last said its cache clean up to;
    /// `HOLDS_NONE` while it holds no graph.
    #[cfg(test)]
    pub(crate) fn announced_at(&self, place: usize) -> Option<u64> {
        self.announced
            .get(place)
            .map(|announced| announced.load(Ordering::Acquire))
    }

    /// Whether the stop counts the worker of service at `place`, whose mark of rest is
    /// `resting`, as gone: at rest and its cache clean of every installation
    /// (`rest::gone_at_rest`).
    pub(crate) fn gone_at_rest(&self, place: usize, resting: &AtomicBool) -> bool {
        self.announced.get(place).is_some_and(|announced| {
            crate::participant::gone_at_rest::<Hardware>(resting, announced, &self.install_epoch)
        })
    }

    /// The stop that waited frees, on its own thread, the bodies retired that no participant still
    /// in place holds: the frame workers gone, the workers of service at rest clean of every
    /// installation or gone, the attached threads detached. By the same function as the task of
    /// retirement; a body some participant still holds — a worker the wait did not see leave —
    /// stays for it. A thread still attached as the stop waited — the main thread of a host, whose
    /// loop leaves last — calls it as it detaches: no task of retirement runs any more, and a body
    /// holds the registry of the commands, which holds the state of the scheduler. Of the two, the
    /// one that puts a body back reads the announcements again after a strong fence
    /// (`round_again`), so that none is left by both. No frontier is above this thread: a body
    /// whose destructor panics is caught here, told, and the next ones are freed — each panic took
    /// its body out of the list, so this ends.
    pub(crate) fn free_retired_at_stop(&self, shared: &Shared) {
        loop {
            // Unwind safe: `RetiredFall` gave back what the body held before the panic came here.
            match std::panic::catch_unwind(AssertUnwindSafe(|| self.free_clean(shared))) {
                Ok(true) => return,
                Ok(false) => {
                    let again = round_again::<Hardware>(&self.install_epoch, |newest| {
                        self.behind(shared, newest).next().is_some()
                    });
                    if !again {
                        return;
                    }
                }
                Err(payload) => {
                    // Its stack is not the one of a later panic of this thread; its text says it.
                    drop(crate::diagnostics::take_panic_stack());
                    let message = t3dd_base::panic_text(payload.as_ref());
                    t3dd_journal::journal!(
                        error,
                        crate::CHANNEL,
                        "a graph replaced panicked as the stop freed it; the stop goes on: {}",
                        message
                    );
                    if self.tunables.panic_stop.load(Ordering::Relaxed) {
                        shared.signals.stop_caught_panic(message);
                    }
                    crate::diagnostics::let_go_caught(payload);
                }
            }
        }
    }

    /// The places of the occupied participants whose caches are not said clean up to the
    /// installation `newest`.
    fn behind<'s>(&'s self, shared: &'s Shared, newest: u64) -> impl Iterator<Item = usize> + 's {
        shared
            .slots
            .iter()
            .zip(self.announced.iter())
            .enumerate()
            .filter(move |(_, (slot, announced))| {
                slot.occupant() != Occupant::Free && announced.load(Ordering::Acquire) < newest
            })
            .map(|(place, _)| place)
    }

    /// Frees each body retired every occupied participant has said its cache is clean of, the
    /// others put back: whether the list is empty after.
    fn free_clean(&self, shared: &Shared) -> bool {
        let clean = shared
            .slots
            .iter()
            .zip(self.announced.iter())
            .filter(|(slot, _)| slot.occupant() != Occupant::Free)
            .map(|(_, announced)| announced.load(Ordering::Acquire))
            .min()
            .unwrap_or(u64::MAX);
        for _ in 0..self.retired.len() {
            let Some(retired) = self.retired.pop() else {
                break;
            };
            if retired.epoch <= clean {
                // Every cache is clean of it: this is the last reference, here; its place is
                // free again.
                let fall = RetiredFall {
                    graphs: self,
                    returned: false,
                };
                drop(retired.body);
                fall.returned();
                self.retired_taken.fetch_sub(1, Ordering::AcqRel);
            } else {
                #[cfg(test)]
                crate::participant::hold_at_point(&self.hold_put_back, &self.held_put_back);
                // Put back in the place it just left, still reserved for it: never refused.
                let _kept = self.retired.push(retired);
            }
        }
        self.retired.is_empty()
    }

    /// The task of retirement, `task.graph.retire`: frees the bodies every occupied participant
    /// has said its cache is clean of; the others wait for the next rest. A body is out of the
    /// list while it is looked at, and a participant that announces its cache clean then finds
    /// the list without it and posts nothing: so once the bodies are put back, the task reads
    /// the announcements again (`round_again`) and, when no occupied participant is behind the
    /// last installation, goes round again instead of ending. That turn frees every body up to
    /// that installation, or finds a participant behind — one that took a place meanwhile —
    /// wakes it and ends: the task never waits, and past that turn goes round again only for
    /// a body that came to the list while it ran — from an installation, or put back by
    /// another task of retirement. A body whose destructor panics unwinds the task up to the
    /// frontier of its participant: `RetirementTurns` posts another task for the bodies left.
    fn retire_now(&self, shared: &Shared) {
        // Once per task, before the announcements and the list are first read: a rest that
        // found the flag raised by this task's own token counts on this lowering, which must
        // come after it. A turn that comes again acquires nothing: each turn keeps the order
        // bodies put back, strong fence, second look (`round_again`), which alone covers a rest
        // that finds the list empty; a flag raised since posted another task, whose own
        // lowering acquires what was written.
        lower_posted::<Hardware>(&self.retire_posted);
        loop {
            if self.free_clean(shared) {
                return;
            }
            // A participant asleep since before the replacement may still hold a body in its
            // cache, and would keep it until it next works: it is woken once, rests at once,
            // and says its cache is clean — a wake per participant behind, only after a
            // replacement, never in steady state.
            let again = round_again::<Hardware>(&self.install_epoch, |newest| {
                let mut behind = false;
                for place in self.behind(shared, newest) {
                    behind = true;
                    self.retire_wakes.fetch_add(1, Ordering::Relaxed);
                    crate::participant::unpark_participant(shared, place);
                }
                behind
            });
            if !again {
                return;
            }
        }
    }

    /// The body of slot `index` for participant cache `cache`: one read of its place and one
    /// comparison when it holds it at the version installed, whatever the number of graphs;
    /// otherwise a clone, once per participant and per installation, in its place. A slot made
    /// since the last rest of the participant uses the spare place, until that rest makes it one:
    /// never a growth here.
    ///
    /// `Err(CellHeld)` when the body must be read and its cell is held an instant by an
    /// installation or a release: the caller plays its task again a moment later, never drops
    /// it; `Ok(None)` when no body is installed.
    #[inline]
    pub(crate) fn body<'c>(
        &self,
        cache: &'c mut BodyCache,
        index: u32,
    ) -> Result<Option<&'c Arc<GraphBody>>, CellHeld> {
        let Some(state) = self.slot(index) else {
            return Ok(None);
        };
        let version = state.version.load(Ordering::Acquire);
        let place = match cache.entries.get_mut(index as usize) {
            Some(place) => place,
            None => {
                if cache.spare_slot != index {
                    cache.spare_slot = index;
                    cache.spare = None;
                }
                &mut cache.spare
            }
        };
        if !place.as_ref().is_some_and(|kept| kept.version == version) {
            self.cache_misses.fetch_add(1, Ordering::Relaxed);
            let cell = state.body.try_borrow().map_err(|_| CellHeld)?;
            let Some(body) = cell.as_ref() else {
                return Ok(None);
            };
            // The entry it replaces is still installed elsewhere or retired: never the last
            // reference.
            *place = Some(CacheEntry {
                version,
                body: Arc::clone(body),
            });
        }
        Ok(place.as_ref().map(|kept| &kept.body))
    }

    /// The number of `code` in the table of names, for an outcome kept in words: a code of the
    /// closed lists is found without a lock; another one — a fault a node of the owner gave
    /// — is kept by the table of names, on the path of a failed run only.
    pub(crate) fn code_text(&self, code: ErrorCode) -> u32 {
        self.known_codes
            .iter()
            .find(|(known, _)| *known == code)
            .map(|(_, raw)| *raw)
            .or_else(|| {
                t3dd_collections::intern(code.as_str())
                    .ok()
                    .map(|name| name.raw())
            })
            .unwrap_or(NO_TEXT)
    }

    /// Records the code of the first fault of the run of slot `index`.
    pub(crate) fn set_failure_code(&self, index: u32, code: ErrorCode) {
        if let Some(state) = self.slot(index) {
            let _ = state.fault.push(code);
        }
    }

    /// Takes the code of the fault of the run of slot `index`.
    pub(crate) fn take_failure_code(&self, index: u32) -> Option<ErrorCode> {
        self.slot(index)?.fault.pop()
    }

    /// Registers `port` (§3.8): once, off the frame.
    pub(crate) fn register_port(
        &self,
        port: Arc<dyn CompletionPort>,
    ) -> Result<PortId, GraphError> {
        // A place seen free in a shared reading, then taken exclusively and seen free again:
        // a place in use is never taken, even for an instant, from the run that ends through
        // it.
        for (at, cell) in self.ports.iter().enumerate() {
            let free = cell.try_borrow().is_ok_and(|place| place.is_none());
            if free
                && let Ok(mut place) = cell.try_borrow_mut()
                && place.is_none()
            {
                *place = Some(port);
                return Ok(PortId(t3dd_base::saturated_u16(at)));
            }
        }
        Err(GraphError::PortTableFull)
    }

    /// Unregisters `port`: no run in flight may use it. Off the frame.
    pub(crate) fn unregister_port(&self, port: PortId) -> Result<(), GraphError> {
        let cell = self
            .ports
            .get(usize::from(port.0))
            .ok_or(GraphError::UnknownPort)?;
        // The port leaves its cell, the cell is given back, then the port is dropped: its
        // destructor, code of the application, may read the cell again.
        let taken = cell.try_borrow_mut().map_err(|_| GraphError::Busy)?.take();
        taken.map(drop).ok_or(GraphError::UnknownPort)
    }

    /// Whether `port` is registered.
    pub(crate) fn has_port(&self, port: PortId) -> bool {
        self.port(u32::from(port.0))
            .is_some_and(|place| place.is_some())
    }

    /// The port of place `at`, lent for one call. Held an instant by a registration or an
    /// unregistration, its cell is read again: a port registered is never taken for one
    /// absent, and the input of a run is never dropped for it.
    pub(crate) fn port(
        &self,
        at: u32,
    ) -> Option<atomic_refcell::AtomicRef<'_, Option<Arc<dyn CompletionPort>>>> {
        let cell = self.ports.get(at as usize)?;
        loop {
            if let Ok(place) = cell.try_borrow() {
                return Some(place);
            }
            core::hint::spin_loop();
        }
    }

    /// Every slot handed out, for a reading off the frame.
    pub(crate) fn each_slot(&self, mut visit: impl FnMut(u32, &SlotState)) {
        let made = self.book.locked().made;
        for index in 0..made {
            if let Some(state) = self.slot(index) {
                visit(index, state);
            }
        }
    }

    /// Visits the body installed in each slot, with its slot: the body is copied out of its
    /// borrow, which is let go at once — an installation meanwhile is refused `Busy` only for
    /// the copy. A slot whose body an installation holds is passed over. Off the frame. Whether
    /// no slot was passed over.
    pub(crate) fn each_body(
        &self,
        mut visit: impl FnMut(GraphSlot, &SlotState, &GraphBody),
    ) -> bool {
        let mut whole = true;
        self.each_slot(|index, state| {
            let Ok(held) = state.body.try_borrow() else {
                whole = false;
                return;
            };
            let body = held.as_ref().map(Arc::clone);
            drop(held);
            if let Some(body) = body {
                let slot = GraphSlot {
                    index,
                    generation: state.reservation.load(Ordering::Acquire),
                };
                visit(slot, state, &body);
            }
        });
        whole
    }
}

/// An entry of the cache of a participant: the body of a slot at a version.
pub(crate) struct CacheEntry {
    version: u64,
    body: Arc<GraphBody>,
}

/// The bodies a participant holds: a place per slot made, by the number of the slot, and a
/// spare place for a slot made since its last rest.
pub(crate) struct BodyCache {
    entries: Vec<Option<CacheEntry>>,
    /// The slot the spare place serves.
    spare_slot: u32,
    spare: Option<CacheEntry>,
}

/// What a participant keeps for the graphs it runs: its cache of bodies, reserved when the
/// participant is made and grown only at its rest; the tasks every queue refused while it
/// ran, played by its loop rather than by a nested call, in room
/// reserved the same way, with the most it ever held; and its count of batches between two
/// timed ones.
pub(crate) struct GraphCache {
    pub(crate) bodies: BodyCache,
    pub(crate) spill: Vec<crate::graph::GraphWork>,
    pub(crate) spill_high: usize,
    pub(crate) sampler: u32,
}

// The protocol of the retirement of the bodies, written once over the atomics `A`: the
// hardware's in the engine, the model checker's in its model (`model_retire`). Two writers
// must each see the other, or one of them is lost: a rest writes its announcement then looks
// at the list and the flag; the task puts a body back then reads the announcements. Each puts
// a strong fence between its write and its read: of two such fences one comes first in their
// single order, and the reads after the later one see the writes before the earlier one. So
// either the rest finds the body listed — and raises the flag, or finds it raised by a task
// still to lower it — or the task reads the announcement. The flag is raised and lowered by
// exchanges only, and lowered once per task, at its start: every exchange reads the one before
// it, so the task that lowers the flag acquires what was written before every exchange that
// found it raised — the body an installation listed, an announcement. A token is posted only
// by the exchange that raises the flag, and the flag is lowered only once the token is taken:
// at most one token waits.

/// A participant at rest announces that its cache is clean of the installations up to `now`:
/// written only when it moves. What it announced before, when it moved.
#[inline]
pub(crate) fn announce<A: Atomics>(announced: &A::U64, now: u64) -> Option<u64> {
    let before = announced.load(Ordering::Relaxed);
    (before != now).then(|| {
        announced.store(now, Ordering::Release);
        before
    })
}

/// Whether a participant that announced `before` until this rest kept a body from the task: one
/// up to date, or that held none, kept none. `epoch`, the last installation, read after the fence
/// of the rest, never before it: a task that found the participant behind an installation come
/// meanwhile leaves the body to this rest.
#[inline]
pub(crate) fn held_back<A: Atomics>(before: u64, epoch: &A::U64) -> bool {
    before < epoch.load(Ordering::Acquire)
}

/// A participant that takes a place, or a thread attached that plays while it holds no graph,
/// announces the last installation `epoch`, not what the place held: `HOLDS_NONE` would let a task
/// free a body the newcomer reads before its first rest. Any body it may read is retired by an
/// installation that comes after this reading, so with a greater number; a body of a number at
/// most this one left its cell before, and the newcomer cannot read it. No fence: the
/// installation that replaces a body the newcomer read takes the cell after the newcomer let it
/// go, and a task posted by it, or whose lowering of the flag follows its exchange, comes after
/// it and reads this announcement. A task already running may read the announcements without
/// that installation, but its own participant is counted, and announced before it.
#[inline]
pub(crate) fn announce_taken<A: Atomics>(announced: &A::U64, epoch: &A::U64) {
    announced.store(epoch.load(Ordering::Acquire), Ordering::Release);
}

/// A rest whose announcement moved: whether it posts the task of retirement — after a strong
/// fence, bodies listed (`listed`), and the flag raised by it.
#[inline]
pub(crate) fn rest_posts<A: Atomics>(posted: &A::Bool, listed: impl FnOnce() -> bool) -> bool {
    A::fence(Ordering::SeqCst);
    raise_posted::<A>(posted, listed)
}

/// Whether the caller posts the task of retirement: bodies listed (`listed`), and the flag
/// raised by its exchange — found raised, a task is posted that has not lowered it yet.
#[inline]
pub(crate) fn raise_posted<A: Atomics>(posted: &A::Bool, listed: impl FnOnce() -> bool) -> bool {
    listed() && !posted.swap(true, Ordering::AcqRel)
}

/// A task of retirement begins, once, before its first turn: its flag lowered by an exchange,
/// never a plain write, which would not acquire a body an installation listed before finding
/// the flag raised.
#[inline]
pub(crate) fn lower_posted<A: Atomics>(posted: &A::Bool) {
    let _ = posted.swap(false, Ordering::AcqRel);
}

/// The bodies left in the list put back: after a strong fence, the last installation read
/// (`newest`) and `behind` given it, which wakes the participants behind it and says whether
/// there was one. Whether the task goes round again: none behind.
#[inline]
pub(crate) fn round_again<A: Atomics>(newest: &A::U64, behind: impl FnOnce(u64) -> bool) -> bool {
    A::fence(Ordering::SeqCst);
    !behind(newest.load(Ordering::Acquire))
}

/// The fall of a body retired, whose destructors are code of the application: unwound by a panic,
/// it gives back what the body held (`retired_unwound`); `returned` once they returned, when it
/// falls without a write.
struct RetiredFall<'a> {
    graphs: &'a GraphRuntime,
    /// Whether the destructors returned.
    returned: bool,
}

impl RetiredFall<'_> {
    /// The destructors returned: the guard falls without a write.
    #[inline]
    fn returned(mut self) {
        self.returned = true;
    }
}

impl Drop for RetiredFall<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            retired_unwound(self.graphs);
        }
    }
}

/// The destructor of a body retired was unwound by a panic: its place among the retired ones is
/// free again, the panic is counted, and the thread is marked with its number, a panic of the
/// application (§3.24 « 1 bis »). Given the graphs, not the guard, so that the guard is never
/// stored for it. Atomic operations and an access local to the thread: nothing in it can panic.
#[cold]
#[inline(never)]
fn retired_unwound(graphs: &GraphRuntime) {
    graphs.retired_taken.fetch_sub(1, Ordering::AcqRel);
    graphs.retire_panics.fetch_add(1, Ordering::Relaxed);
    crate::diagnostics::mark_application_panic();
}

/// The turns of a task of retirement: unwound by a panic, they leave the bodies still listed to
/// another task (`retirement_unwound`); `returned` once they ended, when it falls without a write.
/// The stop, which goes on by itself, has none.
struct RetirementTurns<'a> {
    shared: &'a Shared,
    /// Whether the turns ended.
    returned: bool,
}

impl Drop for RetirementTurns<'_> {
    #[inline]
    fn drop(&mut self) {
        if !self.returned {
            retirement_unwound(self.shared);
        }
    }
}

/// A task of retirement was unwound by a panic: it had lowered the flag and looks at the list no
/// more, so another is posted for the bodies left, unless one is already. Atomic operations and a
/// wake only: nothing in it can panic during an unwinding.
#[cold]
#[inline(never)]
fn retirement_unwound(shared: &Shared) {
    let graphs = &shared.graphs;
    if raise_posted::<Hardware>(&graphs.retire_posted, || !graphs.retired.is_empty()) {
        graphs.post_retirement(shared, 0);
    }
}

/// The name of the task of retirement: the text of its zone and of its measure of the probe.
const RETIREMENT: &str = "task.graph.retire";

/// The arm of the token of the retirement in `run_found`: the task, under the zone `task.run`
/// and the measure of the probe named after it, as a task of the reserve. No context of a task
/// is made: the retirement reads none.
pub(crate) fn run_retirement(shared: &Shared) {
    in_task_zone(Some(RETIREMENT), || {
        let mut turns = RetirementTurns {
            shared,
            returned: false,
        };
        shared.graphs.retire_now(shared);
        turns.returned = true;
    });
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;
    use t3dd_topology::test_support::one_level_machine;

    use t3dd_base::NanoDuration;

    use super::{GraphSlot, locate, segment_size};
    use crate::fixed::TaskPayload;
    use crate::graph::{
        ExclusiveOutcome, ExclusiveTask, GraphError, GraphSpec, MOST_GRAPHS, NodeKind, NodeSpec,
        RunInput, RunOutcome, TaskFault, VersionBase,
    };
    use crate::participant::{
        AttachedRole, AttachedThread, Count, RunWait, Scheduler, SchedulerConfig, TaskContext,
        TaskError, until,
    };
    use crate::queue::Band;
    use crate::test_support::{
        FinishingNode, IdleBlocks, finishes, installed, reserved_slot, start_without_workers,
        threadless_on_one_core,
    };
    use crate::threads::CoreOccupancy;

    /// A scheduler without workers nor threads, on `SchedulerConfig::for_tests(0, 0)`, its
    /// settings `adjust`ed.
    fn threadless(adjust: impl FnOnce(&mut SchedulerConfig)) -> Scheduler {
        let mut config = SchedulerConfig::for_tests(0, 0);
        adjust(&mut config);
        threadless_on_one_core(&config)
    }

    /// `attached` rests: a launch rests first; refused on the slot `empty`, it only says its cache
    /// is clean.
    fn rests(attached: &mut AttachedThread, empty: GraphSlot) {
        assert_eq!(
            attached.run_graph(empty, Band::Frame, VersionBase(0)).err(),
            Some(GraphError::UnknownGraph)
        );
    }

    /// Installs in `slot` a graph of one node that finishes.
    fn install_finishes(scheduler: &Scheduler, slot: GraphSlot) {
        installed(scheduler, slot, finishes());
    }

    #[test]
    fn the_segments_double_and_never_overlap() {
        let initial = 32;
        let mut next = 0_u32;
        for segment in 0..10 {
            for at in 0..segment_size(segment, initial) {
                assert_eq!(locate(next, initial), (segment, at));
                next += 1;
            }
        }
    }

    /// The cache of a participant reads the place of the slot, by its number: one read and
    /// one comparison per task, whatever the number of graphs.
    #[test]
    fn the_cache_reads_the_place_of_its_slot() {
        const GRAPHS: u32 = 300;
        let scheduler = threadless(|_| {});
        for _ in 0..GRAPHS {
            let slot = reserved_slot(&scheduler);
            install_finishes(&scheduler, slot);
        }
        let graphs = &scheduler.shared.graphs;
        let mut cache = graphs.new_cache();
        assert!(
            cache.bodies.entries.len() >= GRAPHS as usize,
            "a place per slot made"
        );
        let misses = || graphs.cache_misses.load(Ordering::Relaxed);
        for index in (0..GRAPHS).rev() {
            assert!(matches!(graphs.body(&mut cache.bodies, index), Ok(Some(_))));
        }
        let met = misses();
        // Each slot in its own place; read again, none is missed.
        for index in 0..GRAPHS {
            assert!(cache.bodies.entries[index as usize].is_some());
            assert!(matches!(graphs.body(&mut cache.bodies, index), Ok(Some(_))));
        }
        assert_eq!(misses(), met);
        assert!(cache.bodies.spare.is_none());
    }

    /// The cache of a participant never passes `MOST_GRAPHS` places, however many segments
    /// the table made.
    #[test]
    fn the_cache_never_passes_the_most_graphs() {
        let scheduler = threadless(|config| config.graph.graphs_limit = MOST_GRAPHS);
        let mut reserved = 0_u32;
        while scheduler.reserve_graph_slot().is_ok() {
            reserved += 1;
        }
        assert!(reserved > MOST_GRAPHS / 2, "{reserved} slots reserved");
        let cache = scheduler.shared.graphs.new_cache();
        assert!(
            cache.bodies.entries.len() <= MOST_GRAPHS as usize,
            "{} places in a cache",
            cache.bodies.entries.len()
        );
    }

    /// A participant that rests while the task of retirement holds a body out of the list
    /// announces its cache clean and finds the list without that body, so it posts nothing:
    /// the task reads the announcement once the body is back, and frees it. The task runs on a
    /// participant whose cache was clean before: no later rest of its own posts it again.
    #[test]
    fn a_rest_during_a_retirement_still_frees_the_graph() {
        let scheduler = threadless(|_| {});
        let attach = |name| match scheduler
            .attach_current_thread(AttachedRole::Participant(name), CoreOccupancy::Sleeping)
        {
            Ok(attached) => attached,
            Err(error) => panic!("not attached: {error}"),
        };
        let mut resting = attach("test.resting");
        let (slot, empty) = (reserved_slot(&scheduler), reserved_slot(&scheduler));
        let rest = |attached: &mut AttachedThread| rests(attached, empty);
        // It played: a graph replaced from here on waits for its next rest.
        rest(&mut resting);
        // The body replaced is retired, and its task of retirement posted.
        install_finishes(&scheduler, slot);
        install_finishes(&scheduler, slot);
        let graphs = &scheduler.shared.graphs;
        assert_eq!(graphs.retired.len(), 1);
        std::thread::scope(|scope| {
            // Inside the scope, so that a failure lets the runner go before the scope joins it.
            let hold_put_back_raised =
                t3dd_base::test_support::Lift::holding(&graphs.hold_put_back);
            let runner = scope.spawn(|| {
                let mut runner = attach("test.runner");
                rest(&mut runner);
                // Without workers, it takes the task of retirement, which finds the other
                // participant behind and is held with the body out of the list.
                let _ = runner.pump(NanoDuration(u64::MAX));
            });
            assert!(
                until(|| graphs.held_put_back.load(Ordering::Acquire)),
                "the task of retirement never held a body out of the list"
            );
            // The other participant rests then: every cache is clean, the body out of the list.
            rest(&mut resting);
            drop(hold_put_back_raised);
            assert!(runner.join().is_ok());
        });
        assert!(
            graphs.retired.is_empty(),
            "every cache is clean and the body retired is never freed"
        );
    }

    /// The main thread, attached, sleeps in the loop of the system and runs no task: it read no
    /// graph, so a graph replaced is freed without it, at one task of retirement (request 242). Nor
    /// does it hold one once a pump ended.
    #[test]
    fn a_main_thread_asleep_keeps_no_replaced_graph() {
        let scheduler = threadless(|_| {});
        let attach = |role| match scheduler.attach_current_thread(role, CoreOccupancy::Sleeping) {
            Ok(attached) => attached,
            Err(error) => panic!("not attached: {error}"),
        };
        let mut main = attach(AttachedRole::Main);
        for pumped in [false, true] {
            if pumped {
                assert!(main.pump(NanoDuration(u64::MAX)).is_ok());
            }
            let (slot, dropped) = sentinel_installed(&scheduler);
            install_finishes(&scheduler, slot);
            let mut runner = attach(AttachedRole::Participant("test.runner"));
            assert!(runner.pump(NanoDuration(u64::MAX)).is_ok());
            assert!(
                dropped.load(Ordering::Acquire),
                "the main thread asleep keeps the graph replaced, pumped before: {pumped}"
            );
        }
        let wakes = scheduler.shared.graphs.retire_wakes.load(Ordering::Relaxed);
        assert_eq!(wakes, 0, "a participant that holds no graph was woken");
    }

    /// The main thread, at rest while another participant keeps a graph replaced, posts no task of
    /// retirement: it kept nothing, and the task would free nothing and wake the other again.
    #[test]
    fn a_main_thread_that_keeps_nothing_posts_no_retirement() {
        let scheduler = threadless(|_| {});
        let attach = |role| match scheduler.attach_current_thread(role, CoreOccupancy::Sleeping) {
            Ok(attached) => attached,
            Err(error) => panic!("not attached: {error}"),
        };
        let mut main = attach(AttachedRole::Main);
        let mut behind = attach(AttachedRole::Participant("test.behind"));
        let (slot, empty) = (reserved_slot(&scheduler), reserved_slot(&scheduler));
        rests(&mut behind, empty);
        install_finishes(&scheduler, slot);
        install_finishes(&scheduler, slot);
        // One task played, without a rest: the retirement, which finds this participant behind.
        assert_eq!(behind.pump(NanoDuration(0)).map(|report| report.ran), Ok(1));
        let graphs = &scheduler.shared.graphs;
        assert_eq!(graphs.retired.len(), 1);
        assert!(main.pump(NanoDuration(u64::MAX)).is_ok());
        assert!(
            !graphs.retire_posted.load(Ordering::Acquire),
            "a retirement posted for a graph the main thread did not keep"
        );
        rests(&mut behind, empty);
        assert!(behind.pump(NanoDuration(u64::MAX)).is_ok());
        assert!(graphs.retired.is_empty());
    }

    /// An exclusive node that finishes and raises its flag when it is dropped.
    struct Sentinel(std::sync::Arc<core::sync::atomic::AtomicBool>);

    impl ExclusiveTask for Sentinel {
        fn run(
            &self,
            ctx: &TaskContext<'_>,
            input: &mut dyn RunInput,
        ) -> Result<ExclusiveOutcome, TaskFault> {
            FinishingNode.run(ctx, input)
        }
    }

    impl Drop for Sentinel {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A slot of `scheduler` holding a graph of one `Sentinel`, installed: the slot, and the flag
    /// its drop raises.
    fn sentinel_installed(
        scheduler: &Scheduler,
    ) -> (GraphSlot, std::sync::Arc<core::sync::atomic::AtomicBool>) {
        let slot = reserved_slot(scheduler);
        let dropped = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
        installed(
            scheduler,
            slot,
            GraphSpec::new(
                "test",
                vec![NodeSpec::new(
                    "sentinel",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Exclusive(Box::new(Sentinel(std::sync::Arc::clone(&dropped)))),
                )],
            ),
        );
        (slot, dropped)
    }

    /// A body replaced, its task of retirement posted and never run (no worker): the stop that
    /// waits — the threads of the system, which let the caller wait — frees it on its own thread,
    /// before it returns, the scheduler still held.
    #[test]
    fn stop_here_frees_the_retired_graphs_on_its_thread() {
        let topology = one_level_machine(1);
        let Ok(scheduler) =
            start_without_workers(&topology, Box::new(crate::threads::NativeThreads))
        else {
            panic!("no scheduler");
        };
        let (slot, dropped) = sentinel_installed(&scheduler);
        install_finishes(&scheduler, slot);
        let graphs = &scheduler.shared.graphs;
        assert_eq!(graphs.retired.len(), 1, "the body replaced is retired");
        assert!(!dropped.load(Ordering::Acquire));
        let _report = scheduler.stop_here();
        assert!(
            dropped.load(Ordering::Acquire),
            "the stop freed the body retired, on its thread"
        );
        assert!(graphs.retired.is_empty());
    }

    /// A body replaced while a thread attached that ran it may hold it (one that played nothing
    /// holds none, `place_taken_idle`): a stop that waits from another thread leaves it, and the
    /// thread attached frees it as it detaches, the scheduler still held. Fault posed: nothing
    /// freed at the detachment → the body, and what it holds, outlive the scheduler for as long as
    /// its state is held.
    #[test]
    fn a_thread_detached_after_the_stop_frees_the_graphs_it_kept() {
        let topology = one_level_machine(1);
        let Ok(scheduler) =
            start_without_workers(&topology, Box::new(crate::threads::NativeThreads))
        else {
            panic!("no scheduler");
        };
        let (slot, dropped) = sentinel_installed(&scheduler);
        let mut attached = match scheduler.attach_current_thread(
            AttachedRole::Participant("test.launcher"),
            CoreOccupancy::Sleeping,
        ) {
            Ok(attached) => attached,
            Err(error) => panic!("not attached: {error}"),
        };
        // One that ran no graph holds none, and keeps no body.
        let ran = attached
            .run_graph(slot, Band::Frame, VersionBase(0))
            .map(|ticket| attached.wait(ticket));
        assert_eq!(ran.ok(), Some(Ok(RunWait::Finished(RunOutcome::Done))));
        install_finishes(&scheduler, slot);
        std::thread::scope(|scope| {
            let _stopped = scope.spawn(|| scheduler.stop_here());
        });
        assert!(
            !dropped.load(Ordering::Acquire),
            "a thread attached may hold the body"
        );
        drop(attached);
        assert!(
            dropped.load(Ordering::Acquire),
            "the thread detached freed the body"
        );
        assert!(scheduler.shared.graphs.retired.is_empty());
    }

    /// A scheduler whose one worker of service ran a node of a graph — the only worker, the
    /// frame helped by the service — and sleeps; the graph is then replaced, its task of
    /// retirement held back: the worker holds the body in its cache, behind the installation.
    /// The scheduler, the place of the worker, and the flag the drop of the body raises.
    fn service_worker_behind() -> (
        Scheduler,
        usize,
        std::sync::Arc<core::sync::atomic::AtomicBool>,
    ) {
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.service_helps_frame = crate::participant::Choice::On;
        let topology = one_level_machine(2);
        let Ok(scheduler) =
            Scheduler::start_with(&config, &topology, Box::new(crate::threads::NativeThreads))
        else {
            panic!("no scheduler");
        };
        let (slot, dropped) = sentinel_installed(&scheduler);
        let graphs = &scheduler.shared.graphs;
        let runs = || graphs.cache_misses.load(Ordering::Acquire);
        {
            let mut launcher = match scheduler.attach_current_thread(
                AttachedRole::Participant("test.launcher"),
                CoreOccupancy::Sleeping,
            ) {
                Ok(launcher) => launcher,
                Err(error) => panic!("not attached: {error}"),
            };
            let before = runs();
            // Launched, never pumped here: the worker of service runs the node.
            assert!(
                launcher
                    .run_graph(slot, Band::Frame, VersionBase(0))
                    .is_ok()
            );
            assert!(
                until(|| runs() > before),
                "the worker of service ran the node"
            );
            // Detached: its cache emptied, its place given back.
        }
        let worker = scheduler
            .shared
            .slots
            .iter()
            .position(|slot| slot.occupant() == crate::participant::Occupant::ServiceWorker);
        let Some(worker) = worker else {
            panic!("a worker of service");
        };
        let service = &scheduler.shared.sleep.sleepers[crate::participant::Family::Service.rank()];
        assert!(
            until(|| scheduler.shared.slots[worker]
                .state
                .resting
                .load(Ordering::Acquire)
                && service.count() == 1),
            "the worker of service sleeps"
        );
        graphs.hold_retirement.store(true, Ordering::Release);
        install_finishes(&scheduler, slot);
        assert_eq!(graphs.retired.len(), 1, "the body replaced is retired");
        assert!(
            !dropped.load(Ordering::Acquire),
            "the worker holds the body"
        );
        (scheduler, worker, dropped)
    }

    /// A worker of service ran a node of a graph and sleeps; the graph is replaced: the worker
    /// holds the body in its cache, behind the installation. The stop that waits wakes it, waits
    /// until it gives its place back, its cache emptied, then frees the body on its own thread. The
    /// thread of the timekeeper, behind the installation too, is waited for until it gave its place
    /// back
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
    /// the body is freed whenever that thread leaves.
    #[test]
    fn stop_here_frees_a_body_a_sleeping_service_worker_cached() {
        let (scheduler, _, dropped) = service_worker_behind();
        let _report = scheduler.stop_here();
        assert!(
            dropped.load(Ordering::Acquire),
            "the stop waited for the worker behind, then freed the body on its thread"
        );
    }

    /// A worker of service behind an installation retired while it slept keeps its hold of life
    /// past the mark of rest it poses at the stop, until it gives its place back
    /// (`ParticipantSlot::life`): the stop does not count it gone on its mark, and waits on the
    /// hold — lending it its class — while the worker empties its cache and leaves. The worker is
    /// held just after that mark, the stop waiting: the hold is still taken. Fault posed: the hold
    /// let go at the mark whenever the stop is written — the stop parks without lending its class
    /// while the worker still has its way out to make.
    #[test]
    fn a_worker_behind_an_installation_keeps_its_hold_of_life_until_it_leaves() {
        let (scheduler, worker, dropped) = service_worker_behind();
        let shared = &scheduler.shared;
        let slot = &shared.slots[worker];
        let (came, kept, stopped_first) = std::thread::scope(|scope| {
            // Inside the scope, so that a failure lets the worker go before the scope joins the
            // stop.
            let hold_at_rest_raised =
                t3dd_base::test_support::Lift::holding(&slot.state.hold_at_rest);
            let stop = scope.spawn(|| scheduler.stop_here());
            let came = until(|| slot.state.held_at_rest.load(Ordering::Acquire));
            let stopped_first = shared.stopping.load(Ordering::Acquire);
            let kept = slot.life_held();
            drop(hold_at_rest_raised);
            assert!(stop.join().is_ok());
            (came, kept, stopped_first)
        });
        assert!(
            came,
            "the worker of service never came to its rest at the stop"
        );
        assert!(stopped_first, "the worker came to its rest before the stop");
        assert!(
            kept,
            "the worker behind let its hold of life go before it gave its place back"
        );
        assert_eq!(
            slot.occupant(),
            crate::participant::Occupant::Free,
            "the stop returned before the worker behind gave its place back"
        );
        assert!(
            dropped.load(Ordering::Acquire),
            "the stop freed the body on its thread"
        );
    }

    /// Plays a retirement whose participant rests while a shelf or the reserve is full: the
    /// scheduler of `adjust`, one participant, a body retired; its first task finds the
    /// participant behind and puts the body back; the band `Service` filled until a post is
    /// refused with `refusal`; the participant rests, which posts the retirement; every task
    /// is then played. Whether the body was freed, and the tokens a full shelf kept.
    fn retire_while_full(
        adjust: impl FnOnce(&mut SchedulerConfig),
        refusal: TaskError,
    ) -> (bool, u64) {
        let scheduler = threadless(adjust);
        let mut me = match scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        {
            Ok(attached) => attached,
            Err(error) => panic!("not attached: {error}"),
        };
        let (slot, empty) = (reserved_slot(&scheduler), reserved_slot(&scheduler));
        // It played: a graph replaced from here on waits for its next rest.
        rests(&mut me, empty);
        install_finishes(&scheduler, slot);
        install_finishes(&scheduler, slot);
        let graphs = &scheduler.shared.graphs;
        assert_eq!(graphs.retired.len(), 1);
        // One task played, without a rest: the retirement, which finds this participant behind.
        assert_eq!(me.pump(NanoDuration(0)).map(|report| report.ran), Ok(1));
        assert_eq!(graphs.retired.len(), 1);
        // Filled until a post is refused.
        let most = scheduler.status().global_queue_slots;
        let refused = (0..=most).find_map(|_| {
            scheduler
                .spawn_fixed(
                    &crate::test_support::DOES_NOTHING,
                    TaskPayload::default(),
                    Band::Service,
                )
                .err()
        });
        assert_eq!(refused, Some(refusal));
        // The participant rests: its announcement moves, and it posts the retirement.
        rests(&mut me, empty);
        // Every task played, the fillers and the retirement.
        let _ = me.pump(NanoDuration(u64::MAX));
        (
            graphs.retired.is_empty(),
            scheduler.shared.jobs.status().overflowed,
        )
    }

    /// The band `Service` full when the last participant behind rests: its token of
    /// retirement is refused by the shelf, kept in the list of resumes, and taken back when
    /// the shelf empties; the body is freed, and the refusal counted in `task.overflowed`.
    #[test]
    fn a_retirement_refused_by_a_full_shelf_still_frees_the_graph() {
        let slots = *crate::commands::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start();
        let (freed, overflowed) = retire_while_full(
            |config| config.global_queue_slots = Count::Set(slots),
            TaskError::QueueFull,
        );
        assert!(freed, "a retirement refused by a full shelf is never freed");
        assert_eq!(overflowed, 1);
    }

    /// The reserve of the tasks full when the last participant behind rests: the token of
    /// retirement takes no slot of it, goes onto its shelf, and the body is freed; nothing is
    /// counted in `task.overflowed`.
    #[test]
    fn a_retirement_on_a_full_reserve_still_frees_the_graph() {
        let reserve = *crate::commands::TaskSettings::FIXED_TASK_SLOTS_RANGE.start();
        let (freed, overflowed) = retire_while_full(
            |config| {
                config.fixed_task_slots = Count::Set(reserve);
                config.global_queue_slots = Count::Set(reserve.saturating_mul(2));
            },
            TaskError::PoolFull,
        );
        assert!(freed, "a retirement on a full reserve is never freed");
        assert_eq!(overflowed, 0);
    }

    /// Installs in `slot` a graph of a parallel node of eight blocks: whether it was installed.
    fn install_blocks(scheduler: &Scheduler, slot: GraphSlot) -> bool {
        scheduler
            .compile_graph(GraphSpec::new(
                "test",
                vec![NodeSpec::new(
                    "blocks",
                    t3dd_base::test_support::TEST_MODULE,
                    NodeKind::Parallel(Box::new(IdleBlocks::new(8))),
                )],
            ))
            .ok()
            .and_then(|compiled| compiled.bind(&mut ()).ok())
            .is_some_and(|bound| scheduler.install_graph(slot, bound).is_ok())
    }

    /// A participant W that takes again a place left — whose announcement said `HOLDS_NONE` —
    /// and runs a batch of a graph before its first rest holds that graph in its cache: once
    /// the graph is replaced, the task of retirement keeps it until W rests, so that the last
    /// reference is never W's. W and the other participant C hand over by a barrier; each side
    /// keeps what it sees and the test says it once every hand-over is done, so that a failure
    /// on one side never leaves the other waiting at the barrier.
    #[test]
    fn a_place_taken_again_never_holds_the_last_reference() {
        let scheduler = threadless(|_| {});
        let attach = |name| {
            scheduler
                .attach_current_thread(AttachedRole::Participant(name), CoreOccupancy::Sleeping)
                .ok()
        };
        // W leaves its place, whose announcement says so, then takes it again.
        let place = |attached: &AttachedThread| attached.id().map(|id| id.participant());
        let left = attach("test.w").map(|attached| place(&attached));
        let Some(mut w) = attach("test.w") else {
            panic!("W not attached");
        };
        assert_eq!(Some(place(&w)), left);
        let (slot, empty) = (reserved_slot(&scheduler), reserved_slot(&scheduler));
        assert!(
            install_blocks(&scheduler, slot),
            "the first graph not installed"
        );
        let graphs = &scheduler.shared.graphs;
        // A launch refused on the empty slot only rests: whether it was refused so.
        let rest = |attached: &mut AttachedThread| {
            attached.run_graph(empty, Band::Frame, VersionBase(0)).err()
                == Some(GraphError::UnknownGraph)
        };
        let turn = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let other = scope.spawn(|| {
                let mut c = attach("test.c");
                let ticket = c
                    .as_mut()
                    .and_then(|c| c.run_graph(slot, Band::Frame, VersionBase(0)).ok());
                let started = ticket.is_some();
                turn.wait();
                // W ran a batch; the run ends here.
                turn.wait();
                let finished = c.as_mut().zip(ticket).is_some_and(|(c, ticket)| {
                    matches!(c.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)))
                });
                turn.wait();
                // The graph replaced: C rests, then plays the task of retirement.
                turn.wait();
                let rested = c.as_mut().is_some_and(|c| {
                    let rested = rest(c);
                    let _ = c.pump(NanoDuration(u64::MAX));
                    rested
                });
                turn.wait();
                // W rested: the task it posted runs.
                turn.wait();
                if let Some(c) = c.as_mut() {
                    let _ = c.pump(NanoDuration(u64::MAX));
                }
                turn.wait();
                [c.is_some(), started, finished, rested]
            });
            turn.wait();
            // A batch of the run, without a rest: the graph in W's cache. A refusal cannot come
            // (this thread runs no task) and reads as nothing ran: a panic here would hold the
            // other threads behind their barriers.
            let ran = w.pump(NanoDuration(0)).map_or(0, |report| report.ran);
            turn.wait();
            turn.wait();
            let replaced = install_blocks(&scheduler, slot);
            turn.wait();
            turn.wait();
            let kept = graphs.retired.len();
            let w_rested = rest(&mut w);
            turn.wait();
            turn.wait();
            let Ok([attached, started, finished, c_rested]) = other.join() else {
                panic!("C failed");
            };
            assert!(attached, "C not attached");
            assert!(started, "the run of C refused");
            assert_eq!(ran, 1, "W ran no batch of the run before its first rest");
            assert!(finished, "the run of C not finished");
            assert!(replaced, "the graph not replaced");
            assert!(c_rested, "C did not rest");
            assert_eq!(
                kept, 1,
                "a body was freed while a participant that took a place again may hold it"
            );
            assert!(w_rested, "W did not rest");
        });
        assert!(
            graphs.retired.is_empty(),
            "W rested and the body is never freed"
        );
    }

    /// Two installations led at once that each ask more than half the room of one inbox: never
    /// both kept — the reading and the adding of the places kept are one exchange. Many rounds,
    /// each started by a barrier, so that the two askings cross.
    #[test]
    fn two_installations_at_once_never_keep_the_same_places() {
        let scheduler = threadless(|_| {});
        let me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping);
        let Some(place) = me.as_ref().ok().and_then(AttachedThread::id) else {
            panic!("the test thread holds a place");
        };
        let shared = &scheduler.shared;
        let room = shared.slots[place.place]
            .inbox
            .try_borrow()
            .ok()
            .and_then(|inbox| {
                inbox
                    .as_ref()
                    .and_then(|queues| queues.get(Band::Frame.rank()).map(|queue| queue.capacity()))
            });
        let Some(room) = room.and_then(|room| u32::try_from(room).ok()) else {
            panic!("the attached thread has an inbox");
        };
        let asked = [(place.place, Band::Frame, room / 2 + 1)];
        let graphs = &shared.graphs;
        /// Fixed (test): the rounds of the two askings.
        const ROUNDS: usize = 20_000;
        let barrier = std::sync::Barrier::new(2);
        // One round: the two ask at once, then each gives back what it kept, before the next.
        let ask = || {
            (0..ROUNDS)
                .map(|_| {
                    barrier.wait();
                    let kept = graphs.keep_bound(shared, &asked, None);
                    barrier.wait();
                    if kept {
                        graphs.unkeep_bound(&asked);
                    }
                    barrier.wait();
                    kept
                })
                .collect::<Vec<bool>>()
        };
        let both = std::thread::scope(|scope| {
            let other = scope.spawn(ask);
            let mine = ask();
            let theirs = other.join().unwrap_or_default();
            mine.iter()
                .zip(theirs.iter())
                .filter(|(mine, theirs)| **mine && **theirs)
                .count()
        });
        assert_eq!(both, 0, "two installations kept the same places");
        drop(me);
    }
}
