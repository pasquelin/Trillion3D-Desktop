//! The decider of the switches: one decider, the host, applies each request taken from the
//! queue whole, with the view of every module, which nobody else writes. No atomic, no thread:
//! two entries — apply a request, and an event of the host (an act done, an outcome, a failure,
//! a panic, the stop of the host, its drop) — each of which gives back, in buffers made when
//! the host is born, the answers to say, the modules whose demand changed, the acts to do and
//! the modules whose published state changed, which the host carries out.
//!
//! **The rules**, R(X) being X and its requirements at any depth whose demand is withdrawn, in
//! the order of the sort, and D(X) the dependents of X at any depth whose demand is posed;
//! « runs »: the phase on.
//!
//! Switch X on: (i) X asked and running: started, unchanged; (ii) X asked and blocked: refused
//! `module.blocked`, with its capability and its reason; (iii) a module of R(X) needs `admin`
//! and the request has not the bit: refused `command.permission_denied`, naming it; (iv) X not
//! running and its list holding already the bound of switch-ons: refused
//! `module.switches_busy`; (v) else each module of R(X) asked on, in order, the switch-offs
//! waiting on them undone (`module.stop_cancelled`), the outcome naming those of R(X) that do
//! not run; (vi) then X running: started, unchanged; else the request joins the list of X.
//!
//! Switch X off: (i) X not asked and off: stopped, unchanged; (ii) D(X) not empty without
//! `cascade`: refused `module.required`, naming D(X) — a dependent running with its demand
//! withdrawn does not count, its stop is due already; (iii) a module whose demand would change
//! (X, and D(X) under `cascade`) needs `admin` and the request has not the bit: refused
//! `command.permission_denied`; (iv) X not off and its list holding already the bound of
//! switch-offs: refused `module.switches_busy`; (v) else X and, under `cascade`, D(X), in the
//! reverse order, their demand withdrawn, the switch-ons waiting on them undone
//! (`module.start_cancelled`), the outcome naming those that run or prepare; (vi) then X off:
//! stopped, unchanged; else the request joins the list of X.
//!
//! **The acts answer the lists**: an installation, started for each switch-on waiting; a stop,
//! or the end of a module that had not run, stopped for each switch-off waiting; a failure,
//! start failed with its code for each switch-on waiting, and requirement failed for those
//! waiting on the dependents it fails. A preparation that says it blocked answers nothing.
//!
//! **The invariant D**: a module asked on has its requirements asked on. It holds by the
//! rules: a switch-on asks R(X) at any depth; a switch-off is refused under a dependent asked,
//! save `cascade`, which withdraws D(X) at any depth; a failure withdraws every dependent at any
//! depth before the first stop. It is checked as a debug assertion.

use t3dd_collections::{WORD_BITS, bit_place};

use super::board::StateByte;
use super::history::ChangeCause;
use super::switch_outcomes::{Direction, OutcomeHead, SwitchDecision, SwitchKind, SwitchRequest};

/// Fixed (structure): no place, the end of a list.
const NO_PLACE: u32 = u32::MAX;

/// Where a module is, as the decider knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RulePhase {
    /// Nothing prepared, nothing installed.
    Off,
    /// Its preparation runs.
    Preparing,
    /// Prepared, waiting for its installation.
    Prepared,
    /// Its preparation said it blocked.
    Blocked,
    /// Installed and running.
    On,
}

/// The heads of the codes the decider answers with, hashed once when the host is born.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RuleCodes {
    pub(crate) start_cancelled: u64,
    pub(crate) stop_cancelled: u64,
    pub(crate) required: u64,
    pub(crate) permission_denied: u64,
    pub(crate) switches_busy: u64,
    pub(crate) host_stopped: u64,
    pub(crate) blocked: u64,
    pub(crate) requirement_failed: u64,
    pub(crate) panicked: u64,
    pub(crate) unavailable: u64,
}

/// An end: its cause and the head of its code, 0 for none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ending {
    pub(crate) cause: ChangeCause,
    pub(crate) code: u64,
}

/// What a module waiting blocked misses.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct BlockedBy {
    /// The head of the hash of the capability.
    pub(crate) capability: u64,
    /// The rank of the reason in the table of the reasons, plus one; 0 for none.
    pub(crate) reason: u64,
    /// Whether the reason could not be kept.
    pub(crate) not_kept: bool,
}

/// One module, as the decider keeps it.
#[derive(Clone)]
struct RuleModule {
    asked: bool,
    phase: RulePhase,
    /// The invocation that last changed its demand, 0 for the host.
    asked_by: u64,
    /// The end of a switch-on failed while it prepares: what its outcome records.
    fall: Option<Ending>,
    /// An end the decider imposed, whose act is not done yet.
    ending: Option<Ending>,
    /// The requests waiting on it, in the order they came, and their counts by sense.
    first: u32,
    last: u32,
    enables: u32,
    disables: u32,
    blocked: BlockedBy,
    needs_admin: bool,
    requires: Box<[usize]>,
    required_by: Box<[usize]>,
}

/// What the decider keeps of the request of one place, from its application to its answer.
#[derive(Clone)]
struct PlaceDecision {
    invocation: u64,
    kind: SwitchKind,
    /// The modules its outcome names, one bit per module.
    named: Box<[u64]>,
    /// The next request waiting on the same module.
    next: u32,
}

/// An act the host does for the decider: an end it imposed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Act {
    /// Stop the module running.
    Stop(usize),
    /// End the module prepared or blocked, which never ran.
    EndUnstarted(usize),
    /// Leave the preparation that runs: its outcome drops when it comes.
    LeavePreparation(usize),
    /// Drop the module running whose code panicked, without its `stop`.
    TearDown(usize),
}

/// An answer to say: the place, and the head of its outcome; the bits are the decider's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Answered {
    pub(crate) place: u32,
    pub(crate) invocation: u64,
    pub(crate) head: OutcomeHead,
}

/// A switch-on that ended without the module running: its demand withdrawn while it was not
/// on. Said once by the host (`module.start_failed`), unless a switch-on waiting on the module
/// says it by its own answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FailedStart {
    pub(crate) module: usize,
    /// The invocation that asked the module on, 0 for the host.
    pub(crate) invocation: u64,
    /// The cause of the end, and the head of its code.
    pub(crate) cause: ChangeCause,
    pub(crate) code: u64,
    /// Whether a switch-on waiting on the module answers it.
    pub(crate) answered: bool,
}

/// What one entry of the decider gives the host to carry out, in buffers made at its birth.
#[derive(Clone)]
pub(crate) struct Effects {
    /// The answers, in the order to say them.
    pub(crate) answers: Vec<Answered>,
    /// The switch-ons that ended without the module running, in the order they ended.
    pub(crate) failed_starts: Vec<FailedStart>,
    /// The modules whose demand changed: the generation wanted rises, and they are marked.
    pub(crate) wanted: Vec<usize>,
    /// The acts to do, in order; each, once done, is told back.
    pub(crate) acts: Vec<Act>,
    /// The modules whose published state changed, in the order the entry touched them: each is
    /// published in its own word, so no reader depends on that order.
    pub(crate) changed: Vec<usize>,
    /// The modules touched by the entry, whose published state is looked at: by flag, and in
    /// the order of their first touch, so that the end of an entry looks at them alone.
    touched: Vec<bool>,
    touched_list: Vec<usize>,
}

impl Effects {
    /// Buffers for `places` places and `modules` modules.
    pub(crate) fn with_room(places: usize, modules: usize) -> Self {
        Self {
            // One entry answers each place once at most: an answered place leaves its list.
            answers: Vec::with_capacity(places),
            // One entry ends the switch-on of each module once at most.
            failed_starts: Vec::with_capacity(modules),
            // One entry changes the demand of each module once at most.
            wanted: Vec::with_capacity(modules),
            // One entry ends each module once at most.
            acts: Vec::with_capacity(modules),
            changed: Vec::with_capacity(modules),
            touched: vec![false; modules],
            // Each module enters once at most, at its first touch.
            touched_list: Vec::with_capacity(modules),
        }
    }

    /// Empties them, keeping their room: the flags of the modules touched alone are lowered.
    pub(crate) fn clear(&mut self) {
        self.answers.clear();
        self.failed_starts.clear();
        self.wanted.clear();
        self.acts.clear();
        self.changed.clear();
        for &module in &self.touched_list {
            if let Some(flag) = self.touched.get_mut(module) {
                *flag = false;
            }
        }
        self.touched_list.clear();
    }
}

/// An event of the host.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HostEvent {
    /// The host asks the module on itself, at the launch: what it requires is asked already.
    AskedByHost(usize),
    /// The launch failed: the switch-on of the module, prepared or blocked and not installed,
    /// is cancelled, what it held dropped already.
    LaunchCancelled(usize),
    /// The preparation of the module is posted.
    PreparationPosted(usize),
    /// The module asked on is prepared.
    Prepared(usize),
    /// The preparation of the module asked on said it blocked.
    Blocked { module: usize, by: BlockedBy },
    /// The module blocked is prepared again.
    Unblocked(usize),
    /// The outcome of the preparation of a module no longer asked on came, and dropped.
    PreparationEnded(usize),
    /// The preparation of the module asked on fell, with the code of head `code`.
    Fell { module: usize, code: u64 },
    /// A switch-on of a module not running failed with the code of head `code`: its post was
    /// refused, its preparation fell, its installation was refused, its graphs were refused,
    /// what it waits for outlived its time. What it held is dropped already.
    StartFailed { module: usize, code: u64 },
    /// The module is installed.
    Installed(usize),
    /// The module running stopped.
    Stopped(usize),
    /// The module prepared or blocked, which never ran, ended.
    EndedUnstarted(usize),
    /// The preparation of the module was left: its outcome drops when it comes.
    PreparationLeft(usize),
    /// The code of the module running panicked.
    Panicked(usize),
    /// The module whose code panicked is dropped.
    TornDown(usize),
    /// The host stops, for the cause given: every request deposited was applied.
    HostStops(ChangeCause),
    /// The host is dropped without its stop: the values of the module are dropped.
    ModuleDropped(usize),
}

/// Under the tests, the form `$faulty` when the fault `$fault` is posed on the decider
/// `$rules`, the form `$right` otherwise — nothing, for a fault that only adds a statement.
/// Outside the tests, `$right` alone: neither the fault nor its form is compiled, and the right
/// form is written once.
#[cfg(test)]
macro_rules! fault {
    ($rules:expr, $fault:ident, $faulty:expr, $right:expr) => {
        if $rules.faulty(RuleFault::$fault) {
            $faulty
        } else {
            $right
        }
    };
    ($rules:expr, $fault:ident, $faulty:expr) => {
        if $rules.faulty(RuleFault::$fault) {
            $faulty
        }
    };
}

/// Outside the tests: the right form alone.
#[cfg(not(test))]
macro_rules! fault {
    ($rules:expr, $fault:ident, $faulty:expr, $right:expr) => {
        $right
    };
    ($rules:expr, $fault:ident, $faulty:expr) => {};
}

/// A fault posed by the exhaustive test, to show its checks find it: only in the tests, each
/// place that names one going through `fault!`.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RuleFault {
    /// RF1: a switch-on undone is left without its answer.
    UndoneLeftUnanswered,
    /// RF2: a switch-off under a dependent asked is not refused.
    DisableUnderDependent,
    /// RF3: the stops go in the order of the sort.
    StopsInStartOrder,
    /// RF4: a switch-on asks the module alone, not its requirements.
    EnableWithoutRequirements,
    /// RF5: the stop of the host does not say the state it changes.
    StopNotPublished,
    /// RF6: two switch-ons joined are answered once.
    JoinedAnsweredOnce,
    /// RF7: a switch-on of a module running is left in its list.
    EnableOfRunningLeft,
    /// RF8: a switch-off of a module that never ran is left in its list.
    DisableOfOffLeft,
    /// RF9: the refusal counts the dependents running.
    RefusalCountsRunning,
    /// RF10: a switch-on without `admin` asks a requirement that needs it.
    AdminRequirementSwitched,
    /// RF11: the requirements are asked on one level only.
    RequirementsOneLevel,
    /// RF12: the cascade goes one level only.
    CascadeOneLevel,
    /// RF13: a failure withdraws one level only.
    FailureOneLevel,
    /// RF14: a switch-on of a module blocked joins its list.
    BlockedJoined,
    /// RF15: a cascade without `admin` withdraws a dependent that needs it.
    CascadeWithoutAdmin,
    /// RF16: the bound counts the requests of both senses.
    BoundBothSenses,
    /// RF20: a failure poses its fall, and its end, on a module whose demand was withdrawn.
    FallOnWithdrawn,
    /// RF21: the drop of the host says a module that ran unchanged.
    DropSaysRunningUnchanged,
    /// RF22: a switch-off does not undo the switch-ons waiting on its own module.
    ListBothSenses,
    /// RF23: a switch-off of a module that never ran, answered at its end, is said done.
    OffOfUnstartedSaidDone,
    /// RF24: the dependents of a failed start end in the order of the sort.
    EndsInSortOrder,
    /// RF25: a module not asked on that prepares, keeping a fall or ending by it, nothing
    /// waiting to switch it off, is shown starting.
    FallShownStarting,
    /// RF26: a failure takes no dependent behind a module off and not asked.
    FailureStopsAtOff,
}

/// The decider.
#[derive(Clone)]
pub(crate) struct SwitchRules {
    modules: Vec<RuleModule>,
    places: Vec<PlaceDecision>,
    codes: RuleCodes,
    /// `module.switch_requests_per_module`: the most requests of one sense waiting on a module.
    bound: u32,
    /// The published state of each module, as the host wrote it last.
    published: Vec<StateByte>,
    /// The modules reached by a walk, by flag, and the stack of the walk: made at birth.
    reach: Vec<bool>,
    stack: Vec<usize>,
    #[cfg(test)]
    fault: Option<RuleFault>,
    /// Whether the stop of the host was decided, for the fault that mutes what it publishes.
    #[cfg(test)]
    host_stopped: bool,
    /// The links looked at by the walks of the requirements, for the test that bounds them.
    #[cfg(test)]
    links_looked: u64,
    /// The modules looked at by the searches of the stops due, for the test that bounds them.
    #[cfg(test)]
    stop_looks: core::cell::Cell<u64>,
    /// The modules looked at by the ends of the entries, for the test that bounds them.
    #[cfg(test)]
    settle_looks: u64,
}

impl SwitchRules {
    /// The decider of the modules linked by `links` (what each requires, what requires each,
    /// in the order of the sort), each needing the scope `admin` to be switched as
    /// `needs_admin` says, for a reserve of `places` places, `bound` requests of one sense per
    /// module, answering with the codes `codes`. Every module off, not asked.
    pub(crate) fn new(
        links: &[(Vec<usize>, Vec<usize>)],
        needs_admin: &[bool],
        places: usize,
        bound: u32,
        codes: RuleCodes,
    ) -> Self {
        let count = links.len();
        let words = count.div_ceil(WORD_BITS);
        let modules = links
            .iter()
            .enumerate()
            .map(|(at, (requires, required_by))| RuleModule {
                asked: false,
                phase: RulePhase::Off,
                asked_by: 0,
                fall: None,
                ending: None,
                first: NO_PLACE,
                last: NO_PLACE,
                enables: 0,
                disables: 0,
                blocked: BlockedBy::default(),
                needs_admin: needs_admin.get(at).copied().unwrap_or(false),
                requires: requires.clone().into_boxed_slice(),
                required_by: required_by.clone().into_boxed_slice(),
            })
            .collect();
        Self {
            modules,
            places: (0..places)
                .map(|_| PlaceDecision {
                    invocation: 0,
                    kind: SwitchKind::Enable,
                    named: vec![0; words].into_boxed_slice(),
                    next: NO_PLACE,
                })
                .collect(),
            codes,
            bound,
            published: vec![StateByte::Off; count],
            reach: vec![false; count],
            // One more than the modules: the walk of a failure pushes its start unmarked.
            stack: Vec::with_capacity(count.saturating_add(1)),
            #[cfg(test)]
            fault: None,
            #[cfg(test)]
            host_stopped: false,
            #[cfg(test)]
            links_looked: 0,
            #[cfg(test)]
            stop_looks: core::cell::Cell::new(0),
            #[cfg(test)]
            settle_looks: 0,
        }
    }

    /// The same decider, with `fault` posed.
    #[cfg(test)]
    pub(crate) fn with_fault(mut self, fault: RuleFault) -> Self {
        self.fault = Some(fault);
        self
    }

    /// Whether `fault` is posed.
    #[cfg(test)]
    fn faulty(&self, fault: RuleFault) -> bool {
        self.fault == Some(fault)
    }

    // --- What the host reads.

    /// Whether a request waits on the module at `module`.
    #[cfg(test)]
    pub(crate) fn has_waiting(&self, module: usize) -> bool {
        self.modules
            .get(module)
            .is_some_and(|it| it.first != NO_PLACE)
    }

    /// Whether the module at `module` is asked on.
    pub(crate) fn asked(&self, module: usize) -> bool {
        self.modules.get(module).is_some_and(|it| it.asked)
    }

    /// The phase of the module at `module`.
    pub(crate) fn phase(&self, module: usize) -> RulePhase {
        self.modules
            .get(module)
            .map_or(RulePhase::Off, |it| it.phase)
    }

    /// What the module at `module`, blocked, misses.
    pub(crate) fn blocked_by(&self, module: usize) -> BlockedBy {
        self.modules
            .get(module)
            .map(|it| it.blocked)
            .unwrap_or_default()
    }

    /// The bits of the modules the outcome of the request at `place` names.
    pub(crate) fn named(&self, place: u32) -> &[u64] {
        self.place(place).map_or(&[], |it| &it.named)
    }

    /// The state to publish for the module at `module`: of its demand and its phase alone.
    /// Asked on: on when it runs, blocked when it is, starting otherwise (off, preparing,
    /// prepared). Not asked: off when off, stopping otherwise — whether it keeps a fall or
    /// not, whatever waits on it, whatever withdrew it, its end imposed done or not. A fall
    /// decides what the end records and answers, never what is shown.
    pub(crate) fn published(&self, module: usize) -> StateByte {
        let Some(it) = self.modules.get(module) else {
            return StateByte::Off;
        };
        match (it.asked, it.phase) {
            (true, RulePhase::On) => StateByte::On,
            (true, RulePhase::Blocked) => StateByte::Blocked,
            (true, _) => StateByte::Starting,
            (false, RulePhase::Off) => StateByte::Off,
            (false, _) => fault!(
                self,
                FallShownStarting,
                {
                    let fell = it.fall.is_some()
                        || it
                            .ending
                            .is_some_and(|end| end.cause == ChangeCause::Failure);
                    if it.phase == RulePhase::Preparing && fell && it.disables == 0 {
                        StateByte::Starting
                    } else {
                        StateByte::Stopping
                    }
                },
                StateByte::Stopping
            ),
        }
    }

    /// The cause of a change of the module at `module` the host records: the end imposed, or
    /// the command that last changed its demand, or the start of the host.
    pub(crate) fn cause_of_change(&self, module: usize) -> ChangeCause {
        let Some(it) = self.modules.get(module) else {
            return ChangeCause::HostStart;
        };
        if let Some(ending) = it.ending {
            return ending.cause;
        }
        match it.asked_by {
            0 => ChangeCause::HostStart,
            invocation => ChangeCause::Command { invocation },
        }
    }

    /// The fall kept for the module at `module`, preparing: what the outcome records.
    pub(crate) fn fall(&self, module: usize) -> Option<Ending> {
        self.modules.get(module).and_then(|it| it.fall)
    }

    /// The end imposed on the module at `module` whose act is not done yet.
    pub(crate) fn ending(&self, module: usize) -> Option<Ending> {
        self.modules.get(module).and_then(|it| it.ending)
    }

    /// Whether a switch-on waits on the module at `module`.
    fn enable_waits(&self, module: usize) -> bool {
        let mut at = self.modules.get(module).map_or(NO_PLACE, |it| it.first);
        while at != NO_PLACE {
            let Some(decision) = self.place(at) else {
                break;
            };
            if decision.kind.sense() == Direction::On {
                return true;
            }
            at = decision.next;
        }
        false
    }

    /// Notes that the switch-on of the module at `module` ends without its running, for
    /// `cause` and the code of head `code`, when it is asked on and not running: before its
    /// demand is withdrawn and its list answered.
    fn note_failed_start(&self, module: usize, cause: ChangeCause, code: u64, out: &mut Effects) {
        let Some(it) = self.modules.get(module) else {
            return;
        };
        if !it.asked || it.phase == RulePhase::On {
            return;
        }
        out.failed_starts.push(FailedStart {
            module,
            invocation: it.asked_by,
            cause,
            code,
            answered: self.enable_waits(module),
        });
    }

    /// The next stop due below the rank `below`, in the reverse order of the sort: a module not
    /// asked, running, prepared or blocked, with no end imposed on it in flight. A pass starts
    /// at the top and passes the rank of the module it has just ended: a stop, or an end
    /// without having run, withdraws and poses no demand, so it makes no module of a higher
    /// rank due — each module is looked at once a pass.
    pub(crate) fn next_stop(&self, below: usize) -> Option<usize> {
        let below = below.min(self.modules.len());
        let due = |at: usize| {
            #[cfg(test)]
            self.stop_looks.set(self.stop_looks.get().saturating_add(1));
            self.modules.get(at).is_some_and(|it| {
                !it.asked
                    && it.ending.is_none()
                    && matches!(
                        it.phase,
                        RulePhase::On | RulePhase::Prepared | RulePhase::Blocked
                    )
            })
        };
        fault!(
            self,
            StopsInStartOrder,
            (0..below).find(|&at| due(at)),
            (0..below).rev().find(|&at| due(at))
        )
    }

    /// The next start due from `from` on, in the order of the sort: a module asked, off, to
    /// prepare; or asked, prepared, every requirement running, to install.
    pub(crate) fn next_start(&self, from: usize) -> Option<(usize, Start)> {
        (from..self.modules.len()).find_map(|at| {
            let it = self.modules.get(at)?;
            if !it.asked || it.ending.is_some() {
                return None;
            }
            match it.phase {
                RulePhase::Off => Some((at, Start::Prepare)),
                RulePhase::Prepared if self.requirements_run(at) => Some((at, Start::Install)),
                _ => None,
            }
        })
    }

    /// Whether every module the module at `module` requires runs.
    fn requirements_run(&self, module: usize) -> bool {
        self.modules.get(module).is_some_and(|it| {
            it.requires
                .iter()
                .all(|&required| self.phase(required) == RulePhase::On)
        })
    }

    /// The decision kept for `place`.
    fn place(&self, place: u32) -> Option<&PlaceDecision> {
        self.places.get(usize::try_from(place).ok()?)
    }

    /// The decision kept for `place`, to write.
    fn place_mut(&mut self, place: u32) -> Option<&mut PlaceDecision> {
        self.places.get_mut(usize::try_from(place).ok()?)
    }

    // --- The entries.

    /// Applies the request of `invocation` in `place`, `request` its word: the rules of its
    /// kind, with the view of every module.
    pub(crate) fn apply(&mut self, place: u32, invocation: u64, request: u64, out: &mut Effects) {
        out.clear();
        let request = SwitchRequest::of_word(request);
        if !self.keep_request(place, invocation, request.kind) {
            return;
        }
        let module = usize::try_from(request.module).unwrap_or(usize::MAX);
        if module >= self.modules.len() {
            let head = self.failed(request.kind, self.codes.unavailable);
            self.answer(place, head, out);
            return;
        }
        match request.kind {
            SwitchKind::Enable => self.enable(place, module, request.admin, out),
            SwitchKind::Disable => self.disable(place, module, false, request.admin, out),
            SwitchKind::DisableCascade => self.disable(place, module, true, request.admin, out),
            SwitchKind::Reopen => {
                let head = self.failed(request.kind, self.codes.unavailable);
                self.answer(place, head, out);
            }
        }
        self.settle(out);
    }

    /// Refuses the request of `invocation` in `place`, taken once the host stopped:
    /// `module.host_stopped`, nothing applied.
    pub(crate) fn refuse_stopped(
        &mut self,
        place: u32,
        invocation: u64,
        request: u64,
        out: &mut Effects,
    ) {
        out.clear();
        let request = SwitchRequest::of_word(request);
        self.keep_request(place, invocation, request.kind);
        let head = self.failed(request.kind, self.codes.host_stopped);
        self.answer(place, head, out);
    }

    /// Keeps for `place` the request of `invocation`, of `kind`, in no list and naming nothing
    /// yet: whether the place is one of the reserve.
    fn keep_request(&mut self, place: u32, invocation: u64, kind: SwitchKind) -> bool {
        let Some(decision) = self.place_mut(place) else {
            return false;
        };
        decision.invocation = invocation;
        decision.kind = kind;
        decision.next = NO_PLACE;
        decision.named.fill(0);
        true
    }

    /// An event of the host.
    pub(crate) fn event(&mut self, event: HostEvent, out: &mut Effects) {
        out.clear();
        match event {
            HostEvent::AskedByHost(module) => {
                if let Some(it) = self.modules.get_mut(module)
                    && !it.asked
                {
                    it.asked = true;
                    it.asked_by = 0;
                    out.wanted.push(module);
                }
                self.touch(module, out);
            }
            HostEvent::LaunchCancelled(module) => {
                debug_assert!(
                    self.asked(module),
                    "a launch cancels only a module the host asked"
                );
                let cancelled = Ending {
                    cause: ChangeCause::HostStart,
                    code: self.codes.start_cancelled,
                };
                self.fail_one(module, cancelled, out);
            }
            HostEvent::PreparationPosted(module) | HostEvent::Unblocked(module) => {
                self.set_phase(module, RulePhase::Preparing, out);
            }
            HostEvent::Prepared(module) => {
                if let Some(it) = self.modules.get_mut(module) {
                    // Asked on again since a fall of this preparation: the fall is forgotten.
                    it.fall = None;
                }
                self.set_phase(module, RulePhase::Prepared, out);
            }
            HostEvent::Blocked { module, by } => {
                if let Some(it) = self.modules.get_mut(module) {
                    it.fall = None;
                    it.blocked = by;
                }
                self.set_phase(module, RulePhase::Blocked, out);
            }
            HostEvent::PreparationEnded(module) => self.preparation_ended(module, out),
            HostEvent::Fell { module, code } => {
                if let Some(it) = self.modules.get_mut(module) {
                    it.fall = None;
                }
                self.set_phase(module, RulePhase::Off, out);
                self.start_failed(module, code, out);
            }
            HostEvent::StartFailed { module, code } => {
                self.start_failed(module, code, out);
            }
            HostEvent::Installed(module) => self.installed(module, out),
            HostEvent::Stopped(module) | HostEvent::TornDown(module) => {
                self.ended(module, false, out);
            }
            HostEvent::EndedUnstarted(module) | HostEvent::PreparationLeft(module) => {
                self.ended(module, true, out);
            }
            HostEvent::Panicked(module) => self.panicked(module, out),
            HostEvent::HostStops(cause) => self.host_stops(cause, out),
            HostEvent::ModuleDropped(module) => self.dropped(module, out),
        }
        self.settle(out);
    }

    // --- The rules of a request.

    /// Switch the module at `x` on.
    fn enable(&mut self, place: u32, x: usize, admin: bool, out: &mut Effects) {
        let kind = SwitchKind::Enable;
        let (asked, phase) = (self.asked(x), self.phase(x));
        if asked && phase == RulePhase::On {
            let head = self.unchanged(kind, ChangeCause::Command { invocation: 0 });
            self.answer(place, head, out);
            return;
        }
        if asked && phase == RulePhase::Blocked && fault!(self, BlockedJoined, false, true) {
            let by = self.blocked_by(x);
            let mut head = self.failed(kind, self.codes.blocked);
            head.capability = by.capability;
            head.reason = by.reason;
            head.reason_not_kept = by.not_kept;
            self.name(place, x);
            self.answer(place, head, out);
            return;
        }
        self.walk_requirements(x);
        if !admin && fault!(self, AdminRequirementSwitched, false, true) {
            let needs =
                (0..self.modules.len()).find(|&at| self.reach[at] && self.modules[at].needs_admin);
            if let Some(module) = needs {
                self.refuse(place, module, kind, self.codes.permission_denied, out);
                return;
            }
        }
        if phase != RulePhase::On && self.busy(x, kind) {
            self.refuse(place, x, kind, self.codes.switches_busy, out);
            return;
        }
        let invocation = self.place(place).map_or(0, |it| it.invocation);
        for module in 0..self.modules.len() {
            if !self.reach[module] {
                continue;
            }
            self.modules[module].asked = true;
            self.modules[module].asked_by = invocation;
            out.wanted.push(module);
            self.touch(module, out);
            if self.modules[module].phase != RulePhase::On {
                self.name(place, module);
            }
            let cancelled = self.codes.stop_cancelled;
            self.undo(module, SwitchKind::Disable, cancelled, out);
        }
        if self.phase(x) == RulePhase::On && fault!(self, EnableOfRunningLeft, false, true) {
            let head = self.unchanged(kind, ChangeCause::Command { invocation });
            self.answer(place, head, out);
            return;
        }
        self.join(place, x, kind);
        self.touch(x, out);
    }

    /// Switch the module at `x` off, with `cascade` or not.
    fn disable(&mut self, place: u32, x: usize, cascade: bool, admin: bool, out: &mut Effects) {
        let kind = if cascade {
            SwitchKind::DisableCascade
        } else {
            SwitchKind::Disable
        };
        let (asked, phase) = (self.asked(x), self.phase(x));
        if !asked && phase == RulePhase::Off {
            let head = self.unchanged(kind, ChangeCause::Command { invocation: 0 });
            self.answer(place, head, out);
            return;
        }
        self.walk_dependents(x);
        let dependents = (0..self.modules.len()).any(|at| at != x && self.reach[at]);
        if dependents && !cascade && fault!(self, DisableUnderDependent, false, true) {
            for at in 0..self.modules.len() {
                if at != x && self.reach[at] {
                    self.name(place, at);
                }
            }
            let head = self.failed(kind, self.codes.required);
            self.answer(place, head, out);
            return;
        }
        // Past the refusal, a switch-off without `cascade` has no dependent asked: the walk
        // marked X alone. Only the fault that lets it pass has dependents to unmark.
        fault!(
            self,
            DisableUnderDependent,
            if !cascade {
                self.reach.fill(false);
                if let Some(flag) = self.reach.get_mut(x) {
                    *flag = true;
                }
            }
        );
        debug_assert!(
            cascade || (0..self.modules.len()).all(|at| at == x || !self.reach[at]),
            "a switch-off without cascade withdraws its module alone"
        );
        if !admin && fault!(self, CascadeWithoutAdmin, false, true) {
            let needs = (0..self.modules.len())
                .find(|&at| self.reach[at] && self.modules[at].needs_admin && (at != x || asked));
            if let Some(module) = needs {
                self.refuse(place, module, kind, self.codes.permission_denied, out);
                return;
            }
        }
        if phase != RulePhase::Off && self.busy(x, kind) {
            self.refuse(place, x, kind, self.codes.switches_busy, out);
            return;
        }
        let invocation = self.place(place).map_or(0, |it| it.invocation);
        for module in (0..self.modules.len()).rev() {
            if !self.reach[module] {
                continue;
            }
            let cancelled = ChangeCause::Command { invocation };
            self.note_failed_start(module, cancelled, self.codes.start_cancelled, out);
            if self.modules[module].asked {
                self.modules[module].asked = false;
                self.modules[module].asked_by = invocation;
                out.wanted.push(module);
            }
            self.touch(module, out);
            if self.modules[module].phase != RulePhase::Off {
                self.name(place, module);
            }
            let cancelled = self.codes.start_cancelled;
            fault!(
                self,
                ListBothSenses,
                if module != x {
                    self.undo(module, SwitchKind::Enable, cancelled, out);
                },
                self.undo(module, SwitchKind::Enable, cancelled, out)
            );
        }
        if self.phase(x) == RulePhase::Off && fault!(self, DisableOfOffLeft, false, true) {
            let head = self.unchanged(kind, ChangeCause::Command { invocation });
            self.answer(place, head, out);
            return;
        }
        self.join(place, x, kind);
        self.touch(x, out);
    }

    /// Whether the list of the module at `x` holds the bound of requests of the sense of
    /// `kind` already.
    fn busy(&self, x: usize, kind: SwitchKind) -> bool {
        let Some(it) = self.modules.get(x) else {
            return false;
        };
        let held = fault!(
            self,
            BoundBothSenses,
            it.enables.saturating_add(it.disables),
            if kind == SwitchKind::Enable {
                it.enables
            } else {
                it.disables
            }
        );
        held >= self.bound
    }

    /// Marks in `reach` the module at `x` and its requirements at any depth whose demand is
    /// withdrawn (R(X)). A module is marked when it is pushed, so it is pushed once at most and
    /// the stack never outgrows the room made at birth; the walk never goes below a module
    /// asked, whose requirements are asked already (the invariant D). The requirements of a
    /// module are looked at when it is popped, once: nothing allocated, at most one look per
    /// link.
    fn walk_requirements(&mut self, x: usize) {
        self.reach.fill(false);
        self.stack.clear();
        if self.modules.get(x).is_none_or(|it| it.asked) {
            return;
        }
        if let Some(flag) = self.reach.get_mut(x) {
            *flag = true;
        }
        self.stack.push(x);
        while let Some(at) = self.stack.pop() {
            let Some(it) = self.modules.get(at) else {
                continue;
            };
            fault!(self, EnableWithoutRequirements, continue);
            fault!(
                self,
                RequirementsOneLevel,
                if at != x {
                    continue;
                }
            );
            for &required in &it.requires {
                #[cfg(test)]
                {
                    self.links_looked = self.links_looked.saturating_add(1);
                }
                let withdrawn = self.modules.get(required).is_some_and(|dep| !dep.asked);
                if withdrawn
                    && let Some(flag) = self.reach.get_mut(required)
                    && !*flag
                {
                    *flag = true;
                    self.stack.push(required);
                }
            }
        }
    }

    /// Marks in `reach` the module at `x` and its dependents at any depth whose demand is
    /// posed (D(X), with X). Nothing allocated.
    fn walk_dependents(&mut self, x: usize) {
        self.reach.fill(false);
        self.stack.clear();
        if let Some(flag) = self.reach.get_mut(x) {
            *flag = true;
        }
        self.stack.push(x);
        while let Some(at) = self.stack.pop() {
            fault!(
                self,
                CascadeOneLevel,
                if at != x {
                    continue;
                }
            );
            let Some(it) = self.modules.get(at) else {
                continue;
            };
            for &dependent in &it.required_by {
                let counted = self.modules.get(dependent).is_some_and(|dep| {
                    fault!(
                        self,
                        RefusalCountsRunning,
                        dep.asked || dep.phase == RulePhase::On,
                        dep.asked
                    )
                });
                if counted
                    && let Some(flag) = self.reach.get_mut(dependent)
                    && !*flag
                {
                    *flag = true;
                    self.stack.push(dependent);
                }
            }
        }
    }

    // --- The rules of an event.

    /// Sets the phase of the module at `module`.
    fn set_phase(&mut self, module: usize, phase: RulePhase, out: &mut Effects) {
        if let Some(it) = self.modules.get_mut(module) {
            it.phase = phase;
        }
        self.touch(module, out);
    }

    /// The module at `module` is installed: started for each switch-on waiting.
    fn installed(&mut self, module: usize, out: &mut Effects) {
        self.set_phase(module, RulePhase::On, out);
        let cause = self.cause_of_change(module);
        self.answer_list(module, Some(SwitchDecision::Done), cause, 0, out);
    }

    /// The module at `module` ended: stopped, or, `unstarted`, without having run. Its list is
    /// answered: each switch-off said stopped, each switch-on said failed with the code of the
    /// end imposed, or cancelled.
    fn ended(&mut self, module: usize, unstarted: bool, out: &mut Effects) {
        let ending = self.modules.get_mut(module).and_then(|it| {
            it.phase = RulePhase::Off;
            it.ending.take()
        });
        self.answer_ended(module, ending, unstarted, out);
    }

    /// The outcome of the preparation of the module at `module`, no longer asked on, dropped:
    /// it is off. A fall kept is the end recorded; the switch-offs waiting are said after,
    /// unchanged: it never ran.
    fn preparation_ended(&mut self, module: usize, out: &mut Effects) {
        let fall = self.modules.get_mut(module).and_then(|it| {
            it.phase = RulePhase::Off;
            it.ending = None;
            it.fall.take()
        });
        self.answer_ended(module, fall, true, out);
    }

    /// The module at `module`, now off, ended by `end` (none: its cause of change, the start
    /// cancelled): touched, and its list answered.
    fn answer_ended(
        &mut self,
        module: usize,
        end: Option<Ending>,
        unstarted: bool,
        out: &mut Effects,
    ) {
        self.touch(module, out);
        let cause = end.map_or_else(|| self.cause_of_change(module), |end| end.cause);
        let code = end.map_or(self.codes.start_cancelled, |end| end.code);
        self.answer_ends(module, cause, code, unstarted, out);
    }

    /// Answers the list of the module at `module`, ended for `cause`: switch-offs said stopped
    /// (unchanged when it had not run), switch-ons said failed with `code`.
    fn answer_ends(
        &mut self,
        module: usize,
        cause: ChangeCause,
        code: u64,
        unstarted: bool,
        out: &mut Effects,
    ) {
        let mut at = self.modules.get(module).map_or(NO_PLACE, |it| it.first);
        while at != NO_PLACE {
            let Some(decision) = self.place(at) else {
                break;
            };
            let (kind, next) = (decision.kind, decision.next);
            let head = if kind.sense() == Direction::Off {
                // A module that never ran is off as it was: one form, whenever it comes.
                if unstarted {
                    fault!(
                        self,
                        OffOfUnstartedSaidDone,
                        OutcomeHead {
                            unchanged: true,
                            ..self.done(kind, cause)
                        },
                        self.unchanged(kind, cause)
                    )
                } else {
                    self.done(kind, cause)
                }
            } else {
                OutcomeHead {
                    cause: kind_of(cause),
                    ..self.failed(kind, code)
                }
            };
            self.answer(at, head, out);
            at = next;
        }
        self.empty_list(module);
    }

    /// The switch-on of the module at `module`, asked on and not running, failed with `code`:
    /// its dependents at any depth, in the reverse order, then the module itself. A dependent
    /// asked on fails with `module.requirement_failed` — preparing, it keeps the fall for its
    /// outcome; prepared or blocked, it is ended by an act —; one whose demand is withdrawn
    /// already keeps the end of that withdrawal, and is ended by an act when prepared or
    /// blocked. The module loses its demand, its switch-ons said failed with `code`.
    fn start_failed(&mut self, module: usize, code: u64, out: &mut Effects) {
        debug_assert!(
            self.asked(module),
            "the module whose start fails is asked on"
        );
        self.walk_failed(module);
        let required = Ending {
            cause: ChangeCause::Failure,
            code: self.codes.requirement_failed,
        };
        let count = self.modules.len();
        for step in 0..count {
            let dependent = fault!(self, EndsInSortOrder, step, count - 1 - step);
            if dependent == module || !self.reach[dependent] {
                continue;
            }
            match self.phase(dependent) {
                RulePhase::Prepared | RulePhase::Blocked => {
                    self.end_unstarted_dependent(dependent, required, out);
                }
                _ => self.fail_one(dependent, required, out),
            }
        }
        let failure = Ending {
            cause: ChangeCause::Failure,
            code,
        };
        self.fail_one(module, failure, out);
    }

    /// The end imposed on the dependent at `module` by the failure of a requirement: `failure`
    /// while it is asked on; else the end of its withdrawal — the cause that withdrew it, read
    /// before the act is posed, and `code`.
    fn withdrawn_end(&self, module: usize, failure: Ending, code: u64) -> Ending {
        if self.asked(module) || fault!(self, FallOnWithdrawn, true, false) {
            failure
        } else {
            Ending {
                cause: self.cause_of_change(module),
                code,
            }
        }
    }

    /// The dependent at `module`, prepared or blocked, taken by the failure of a requirement:
    /// its failed start noted, then ended by an act, with `required` while it is asked on, else
    /// the end of its withdrawal and `module.start_cancelled`.
    fn end_unstarted_dependent(&mut self, module: usize, required: Ending, out: &mut Effects) {
        let ending = self.withdrawn_end(module, required, self.codes.start_cancelled);
        self.note_failed_start(module, required.cause, required.code, out);
        self.impose(module, ending, Act::EndUnstarted(module), out);
    }

    /// Withdraws the demand of the module at `module` and imposes on it the end `ending`, which
    /// `act` does.
    fn impose(&mut self, module: usize, ending: Ending, act: Act, out: &mut Effects) {
        self.withdraw(module, out);
        if let Some(it) = self.modules.get_mut(module) {
            it.ending = Some(ending);
        }
        out.acts.push(act);
    }

    /// The module at `module`, asked on and not running, fails with `failure`: its demand
    /// withdrawn, its switch-ons said failed; preparing, it keeps the first fall, never
    /// replaced; else it is off, its switch-offs said. A module whose demand is withdrawn
    /// already gets nothing, whatever its phase: it keeps the end of that withdrawal.
    fn fail_one(&mut self, module: usize, failure: Ending, out: &mut Effects) {
        if !self.asked(module) && fault!(self, FallOnWithdrawn, false, true) {
            return;
        }
        self.note_failed_start(module, failure.cause, failure.code, out);
        self.withdraw(module, out);
        let preparing = self.phase(module) == RulePhase::Preparing;
        if preparing {
            let replaced = fault!(self, FallOnWithdrawn, true, false);
            if let Some(it) = self.modules.get_mut(module) {
                if replaced {
                    it.fall = Some(failure);
                } else {
                    it.fall.get_or_insert(failure);
                }
            }
            self.answer_list(module, None, failure.cause, failure.code, out);
            return;
        }
        self.set_phase(module, RulePhase::Off, out);
        if let Some(it) = self.modules.get_mut(module) {
            it.ending = None;
        }
        self.answer_ends(module, failure.cause, failure.code, true, out);
    }

    /// Withdraws the demand of the module at `module`, by the host.
    fn withdraw(&mut self, module: usize, out: &mut Effects) {
        if let Some(it) = self.modules.get_mut(module)
            && it.asked
        {
            it.asked = false;
            it.asked_by = 0;
            out.wanted.push(module);
        }
        self.touch(module, out);
    }

    /// Marks in `reach` the dependents at any depth of the module at `x` that a failure takes:
    /// every module that requires it through every link, whatever the demand and the phase of
    /// the modules passed through — each then follows its own rule. Each link is looked at
    /// once at most.
    fn walk_failed(&mut self, x: usize) {
        self.reach.fill(false);
        self.stack.clear();
        self.stack.push(x);
        while let Some(at) = self.stack.pop() {
            fault!(
                self,
                FailureOneLevel,
                if at != x {
                    continue;
                }
            );
            let Some(it) = self.modules.get(at) else {
                continue;
            };
            for &dependent in &it.required_by {
                let taken = fault!(
                    self,
                    FailureStopsAtOff,
                    self.modules
                        .get(dependent)
                        .is_some_and(|dep| dep.asked || dep.phase != RulePhase::Off),
                    true
                );
                if taken
                    && let Some(flag) = self.reach.get_mut(dependent)
                    && !*flag
                {
                    *flag = true;
                    self.stack.push(dependent);
                }
            }
        }
    }

    /// The code of the module running at `module` panicked: every dependent at any depth loses
    /// its demand before the first stop; the acts, in the reverse order: the dependents running
    /// stopped, those prepared or blocked ended, `module.requirement_failed` — one whose demand
    /// was withdrawn already keeping the end of that withdrawal —; those asked on, off or
    /// preparing, fail at once; then the module torn down, `module.panicked`.
    fn panicked(&mut self, module: usize, out: &mut Effects) {
        if self.phase(module) != RulePhase::On {
            return;
        }
        self.walk_failed(module);
        let required = Ending {
            cause: ChangeCause::Failure,
            code: self.codes.requirement_failed,
        };
        for dependent in (0..self.modules.len()).rev() {
            if dependent == module || !self.reach[dependent] {
                continue;
            }
            match self.phase(dependent) {
                RulePhase::On => {
                    let ending = self.withdrawn_end(dependent, required, 0);
                    self.impose(dependent, ending, Act::Stop(dependent), out);
                }
                RulePhase::Prepared | RulePhase::Blocked => {
                    self.end_unstarted_dependent(dependent, required, out);
                }
                RulePhase::Off | RulePhase::Preparing => {
                    self.fail_one(dependent, required, out);
                }
            }
        }
        let panicked = Ending {
            cause: ChangeCause::Failure,
            code: self.codes.panicked,
        };
        self.impose(module, panicked, Act::TearDown(module), out);
    }

    /// The host stops, every request deposited applied: every module loses its demand; the
    /// acts, in the reverse order: a module running stopped, one prepared or blocked ended, a
    /// preparation left; a module off has its list answered at once — switch-ons cancelled,
    /// switch-offs unchanged, the first giving the cause.
    fn host_stops(&mut self, cause: ChangeCause, out: &mut Effects) {
        #[cfg(test)]
        {
            self.host_stopped = true;
        }
        let stop = Ending {
            cause,
            code: self.codes.start_cancelled,
        };
        for module in (0..self.modules.len()).rev() {
            // Read once: nothing below takes a switch-off out of the list.
            let cause = self.end_cause(module, stop.cause);
            self.note_failed_start(module, cause, stop.code, out);
            self.withdraw(module, out);
            let act = match self.phase(module) {
                RulePhase::On => Some(Act::Stop(module)),
                RulePhase::Prepared | RulePhase::Blocked => Some(Act::EndUnstarted(module)),
                RulePhase::Preparing => Some(Act::LeavePreparation(module)),
                RulePhase::Off => None,
            };
            match act {
                Some(act) => {
                    let fall = self.modules[module].fall.take();
                    if fall.is_some() {
                        // A fall kept is the end recorded; a switch-on asked since the fall is
                        // said cancelled, with its own code.
                        self.undo(module, SwitchKind::Enable, stop.code, out);
                    }
                    self.modules[module].ending = Some(fall.unwrap_or(Ending {
                        cause,
                        code: stop.code,
                    }));
                    out.acts.push(act);
                }
                None => self.answer_ends(module, cause, stop.code, true, out),
            }
        }
    }

    /// The cause of the end of the module at `module`: the first switch-off waiting on it, or
    /// `otherwise`.
    fn end_cause(&self, module: usize, otherwise: ChangeCause) -> ChangeCause {
        let first = self.modules.get(module).map_or(NO_PLACE, |it| it.first);
        let mut at = first;
        while at != NO_PLACE {
            let Some(decision) = self.place(at) else {
                break;
            };
            if decision.kind.sense() == Direction::Off {
                return ChangeCause::Command {
                    invocation: decision.invocation,
                };
            }
            at = decision.next;
        }
        otherwise
    }

    /// The host is dropped without its stop: the module at `module`, its values dropped, is
    /// off; switch-ons waiting refused `module.host_stopped`, switch-offs said done when it ran,
    /// unchanged when it never did, the first giving the cause.
    fn dropped(&mut self, module: usize, out: &mut Effects) {
        let cause = self.end_cause(module, ChangeCause::HostStop);
        self.note_failed_start(module, cause, self.codes.host_stopped, out);
        self.withdraw(module, out);
        let ran = self.modules.get_mut(module).is_some_and(|it| {
            let ran = it.phase == RulePhase::On;
            it.phase = RulePhase::Off;
            it.fall = None;
            it.ending = None;
            ran
        });
        let code = self.codes.host_stopped;
        let unstarted = fault!(self, DropSaysRunningUnchanged, true, !ran);
        self.answer_ends(module, cause, code, unstarted, out);
    }

    // --- The lists.

    /// Puts the request at `place` at the end of the list of the module at `module`.
    fn join(&mut self, place: u32, module: usize, kind: SwitchKind) {
        let Some(last) = self.modules.get(module).map(|it| it.last) else {
            return;
        };
        if let Some(decision) = self.place_mut(place) {
            decision.next = NO_PLACE;
        }
        if last == NO_PLACE {
            self.modules[module].first = place;
        } else if let Some(previous) = self.place_mut(last) {
            previous.next = place;
        }
        let it = &mut self.modules[module];
        it.last = place;
        if kind == SwitchKind::Enable {
            it.enables = it.enables.saturating_add(1);
        } else {
            it.disables = it.disables.saturating_add(1);
        }
        // The rule (v) of each sense undoes the other on the module it joins: a list holds the
        // requests of one sense, so the lists hold half the places of the commands at most.
        debug_assert!(
            it.enables == 0 || it.disables == 0,
            "a list holds one sense"
        );
    }

    /// Empties the list of the module at `module`.
    fn empty_list(&mut self, module: usize) {
        if let Some(it) = self.modules.get_mut(module) {
            it.first = NO_PLACE;
            it.last = NO_PLACE;
            it.enables = 0;
            it.disables = 0;
        }
    }

    /// Answers the requests of the sense of `kind` waiting on the module at `module`, failed
    /// with `code`, and takes them out of its list; the others stay, in their order.
    fn undo(&mut self, module: usize, kind: SwitchKind, code: u64, out: &mut Effects) {
        let sense = kind.sense();
        let mut at = self.modules.get(module).map_or(NO_PLACE, |it| it.first);
        let mut kept_last = NO_PLACE;
        let mut kept_first = NO_PLACE;
        let (mut enables, mut disables) = (0_u32, 0_u32);
        while at != NO_PLACE {
            let Some(decision) = self.place(at) else {
                break;
            };
            let (its, next) = (decision.kind, decision.next);
            if its.sense() == sense {
                fault!(self, UndoneLeftUnanswered, (), {
                    let head = self.failed(its, code);
                    self.answer(at, head, out);
                });
            } else {
                if kept_last == NO_PLACE {
                    kept_first = at;
                } else if let Some(previous) = self.place_mut(kept_last) {
                    previous.next = at;
                }
                kept_last = at;
                if its == SwitchKind::Enable {
                    enables += 1;
                } else {
                    disables += 1;
                }
            }
            at = next;
        }
        if let Some(last) = self.place_mut(kept_last) {
            last.next = NO_PLACE;
        }
        if let Some(it) = self.modules.get_mut(module) {
            it.first = kept_first;
            it.last = kept_last;
            it.enables = enables;
            it.disables = disables;
        }
    }

    /// Answers each request waiting on the module at `module`: `decision` for all — done or
    /// unchanged — or, `None`, the switch-ons failed with `code`, the switch-offs left.
    fn answer_list(
        &mut self,
        module: usize,
        decision: Option<SwitchDecision>,
        cause: ChangeCause,
        code: u64,
        out: &mut Effects,
    ) {
        match decision {
            Some(_) => {
                let mut at = self.modules.get(module).map_or(NO_PLACE, |it| it.first);
                while at != NO_PLACE {
                    let Some(place) = self.place(at) else {
                        break;
                    };
                    let (kind, next) = (place.kind, place.next);
                    let head = self.done(kind, cause);
                    self.answer(at, head, out);
                    fault!(self, JoinedAnsweredOnce, break);
                    at = next;
                }
                self.empty_list(module);
            }
            None => self.undo(module, SwitchKind::Enable, code, out),
        }
    }

    // --- The answers.

    /// Names the module at `module` in the outcome of `place`.
    fn name(&mut self, place: u32, module: usize) {
        let (word, bit) = bit_place(module);
        if let Some(slot) = self
            .place_mut(place)
            .and_then(|decision| decision.named.get_mut(word))
        {
            *slot |= bit;
        }
    }

    /// The head of a request of `kind` applied, for `cause`.
    fn done(&self, kind: SwitchKind, cause: ChangeCause) -> OutcomeHead {
        OutcomeHead {
            kind,
            decision: SwitchDecision::Done,
            cause: kind_of(cause),
            unchanged: false,
            reason_not_kept: false,
            code: 0,
            capability: 0,
            reason: 0,
            // Written by the host with the answer, from the request of the place.
            module: 0,
        }
    }

    /// The head of a request of `kind` with nothing to do.
    fn unchanged(&self, kind: SwitchKind, cause: ChangeCause) -> OutcomeHead {
        OutcomeHead {
            decision: SwitchDecision::Unchanged,
            unchanged: true,
            ..self.done(kind, cause)
        }
    }

    /// The head of a request of `kind` refused or failed with the code of head `code`.
    fn failed(&self, kind: SwitchKind, code: u64) -> OutcomeHead {
        OutcomeHead {
            decision: SwitchDecision::Failed,
            code,
            ..self.done(kind, ChangeCause::Command { invocation: 0 })
        }
    }

    /// Refuses the request of `kind` at `place` with the code of head `code`, naming the module
    /// at `module`, the reason of the refusal.
    fn refuse(
        &mut self,
        place: u32,
        module: usize,
        kind: SwitchKind,
        code: u64,
        out: &mut Effects,
    ) {
        self.name(place, module);
        let head = self.failed(kind, code);
        self.answer(place, head, out);
    }

    /// Answers the request at `place` with `head`.
    fn answer(&mut self, place: u32, head: OutcomeHead, out: &mut Effects) {
        let invocation = self.place(place).map_or(0, |it| it.invocation);
        out.answers.push(Answered {
            place,
            invocation,
            head,
        });
    }

    /// The published state of the module at `module` is looked at, at the end of the entry.
    fn touch(&self, module: usize, out: &mut Effects) {
        if let Some(flag) = out.touched.get_mut(module)
            && !*flag
        {
            *flag = true;
            out.touched_list.push(module);
        }
    }

    /// The end of an entry: each module touched — those alone — whose published state changed
    /// is said changed; the invariant D is checked.
    fn settle(&mut self, out: &mut Effects) {
        for at in 0..out.touched_list.len() {
            let module = out.touched_list[at];
            #[cfg(test)]
            {
                self.settle_looks = self.settle_looks.saturating_add(1);
            }
            let now = self.published(module);
            if let Some(last) = self.published.get_mut(module)
                && *last != now
            {
                *last = now;
                fault!(
                    self,
                    StopNotPublished,
                    if !self.host_stopped {
                        out.changed.push(module);
                    },
                    out.changed.push(module)
                );
            }
        }
        debug_assert!(
            self.demands_hold(),
            "a module asked on has its requirements asked on"
        );
    }

    /// Whether every module asked on has its requirements asked on (the invariant D).
    pub(crate) fn demands_hold(&self) -> bool {
        self.modules
            .iter()
            .all(|it| !it.asked || it.requires.iter().all(|&required| self.asked(required)))
    }
}

/// How a module is started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Start {
    /// Post its preparation.
    Prepare,
    /// Install it.
    Install,
}

/// The kind of `cause`, as the head of an outcome carries it.
fn kind_of(cause: ChangeCause) -> u8 {
    t3dd_base::saturated_u8_of(cause.kind_number())
}

#[cfg(test)]
#[path = "switch_rules_reference.rs"]
mod reference;

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::reference::{CODES, Letter, TestHost};
    use super::{Act, Effects, Ending, HostEvent, RuleFault, RulePhase, SwitchRules};
    use crate::host::board::StateByte;
    use crate::host::history::ChangeCause;
    use crate::host::switch_outcomes::{Direction, SwitchDecision, SwitchKind, SwitchRequest};

    /// The bound of the requests of one sense per module in the batteries: the lowest of the
    /// setting, so that rule (iv) plays in the suites.
    const BOUND: u32 = 2;

    /// A request for the module at `module`.
    const fn ask(module: usize, kind: SwitchKind, admin: bool) -> Letter {
        Letter::Ask {
            module,
            kind,
            admin,
        }
    }

    /// Switch on, off, off with `cascade`, each with `admin`.
    const fn on(module: usize) -> Letter {
        ask(module, SwitchKind::Enable, true)
    }
    const fn off(module: usize) -> Letter {
        ask(module, SwitchKind::Disable, true)
    }
    const fn cascade(module: usize) -> Letter {
        ask(module, SwitchKind::DisableCascade, true)
    }

    /// (B1) Two modules, B (1) requiring A (0), A needing `admin`.
    fn two_modules(fault: Option<RuleFault>) -> TestHost {
        TestHost::new(&[vec![], vec![0]], &[true, false], BOUND, fault)
    }

    /// (B2) Three modules in a chain: C (2) requires B (1), which requires A (0).
    fn chain(fault: Option<RuleFault>) -> TestHost {
        TestHost::new(&[vec![], vec![0], vec![1]], &[false; 3], BOUND, fault)
    }

    /// (B3) Two modules, B (1) requiring A (0), B needing `admin`, A not.
    fn admin_dependent(fault: Option<RuleFault>) -> TestHost {
        TestHost::new(&[vec![], vec![0]], &[false, true], BOUND, fault)
    }

    /// `host` with the modules at `running` switched on, at rest.
    fn started(mut host: TestHost, running: &[usize]) -> TestHost {
        for &module in running {
            host.play(on(module));
        }
        host.rest_and_check();
        host
    }

    /// Every suite of `letters` of length 1 to `depth` from `start`, each followed to its rest
    /// and checked: their count.
    fn explore(start: &TestHost, letters: &[Letter], depth: usize) -> u64 {
        let mut count = 0;
        for &letter in letters {
            let mut next = start.clone();
            next.play(letter);
            let mut rest = next.clone();
            rest.rest_and_check();
            count += 1;
            if depth > 1 {
                count += explore(&next, letters, depth - 1);
            }
        }
        count
    }

    /// The letters of (B1).
    fn two_modules_letters() -> Vec<Letter> {
        vec![
            on(0),
            on(1),
            ask(1, SwitchKind::Enable, false),
            off(0),
            cascade(0),
            off(1),
            Letter::Pass,
            Letter::Prepared,
            Letter::Fell,
            Letter::Panic(0),
            Letter::HostStop,
            Letter::Drop,
        ]
    }

    /// The letters of (B2).
    fn chain_letters() -> Vec<Letter> {
        vec![
            on(0),
            on(1),
            on(2),
            off(0),
            off(1),
            off(2),
            cascade(0),
            cascade(1),
            Letter::Pass,
            Letter::Prepared,
            Letter::Fell,
            Letter::BlockedOutcome,
            Letter::Unblocked,
            Letter::Panic(0),
            Letter::Panic(1),
            Letter::HostStop,
        ]
    }

    /// The letters of (B3).
    fn admin_dependent_letters() -> Vec<Letter> {
        vec![
            on(0),
            on(1),
            off(0),
            cascade(0),
            ask(0, SwitchKind::DisableCascade, false),
            off(1),
            Letter::Pass,
            Letter::Prepared,
            Letter::Fell,
            Letter::HostStop,
        ]
    }

    /// Fixed (test): the suites of (B1), (B2) and (B3) from each of their starts, as the
    /// exhaustive test counts them.
    const TWO_MODULES_SUITES: u64 = 271_452;
    /// See `TWO_MODULES_SUITES`.
    const CHAIN_SUITES: u64 = 69_904;
    /// See `TWO_MODULES_SUITES`.
    const ADMIN_DEPENDENT_SUITES: u64 = 11_110;

    /// (B1): three starts, every suite of length at most 5.
    #[test]
    fn every_suite_of_two_modules_is_that_of_the_reference() {
        let began = Instant::now();
        let letters = two_modules_letters();
        let mut count = 0;
        for running in [&[][..], &[0], &[0, 1]] {
            let start = started(two_modules(None), running);
            let suites = explore(&start, &letters, 5);
            assert_eq!(suites, TWO_MODULES_SUITES);
            count += suites;
        }
        println!("B1: {count} suites in {:?}", began.elapsed());
    }

    /// (B2): four starts, every suite of length at most 4.
    #[test]
    fn every_suite_of_a_chain_is_that_of_the_reference() {
        let began = Instant::now();
        let letters = chain_letters();
        let mut count = 0;
        for running in [&[][..], &[0], &[0, 1], &[0, 1, 2]] {
            let start = started(chain(None), running);
            let suites = explore(&start, &letters, 4);
            assert_eq!(suites, CHAIN_SUITES);
            count += suites;
        }
        println!("B2: {count} suites in {:?}", began.elapsed());
    }

    /// (B3): three starts, every suite of length at most 4.
    #[test]
    fn every_suite_of_an_admin_dependent_is_that_of_the_reference() {
        let began = Instant::now();
        let letters = admin_dependent_letters();
        let mut count = 0;
        for running in [&[][..], &[0], &[0, 1]] {
            let start = started(admin_dependent(None), running);
            let suites = explore(&start, &letters, 4);
            assert_eq!(suites, ADMIN_DEPENDENT_SUITES);
            count += suites;
        }
        println!("B3: {count} suites in {:?}", began.elapsed());
    }

    /// A decider of one module, alone, and its buffers.
    fn one_module() -> (SwitchRules, Effects) {
        let places = 3;
        let rules = SwitchRules::new(&[(vec![], vec![])], &[false], places, BOUND, CODES);
        (rules, Effects::with_room(places, 1))
    }

    /// The word of a request of `kind` for the one module.
    fn word(kind: SwitchKind) -> u64 {
        word_for(0, kind)
    }

    /// A switch-on failed by the host while its preparation runs: its request is said failed at
    /// once, the module keeps the fall for its outcome and, no longer asked on, is shown
    /// stopping until the outcome comes, which ends it.
    #[test]
    fn a_failure_imposed_on_a_preparation_keeps_its_fall() {
        let (mut rules, mut out) = one_module();
        rules.apply(0, 1, word(SwitchKind::Enable), &mut out);
        assert!(out.answers.is_empty(), "the switch-on waits on its module");
        rules.event(HostEvent::PreparationPosted(0), &mut out);
        rules.event(
            HostEvent::StartFailed {
                module: 0,
                code: 42,
            },
            &mut out,
        );
        let answered: Vec<(u64, SwitchDecision, u64)> = out
            .answers
            .iter()
            .map(|it| (it.invocation, it.head.decision, it.head.code))
            .collect();
        assert_eq!(answered, [(1, SwitchDecision::Failed, 42)]);
        let fall = Ending {
            cause: ChangeCause::Failure,
            code: 42,
        };
        assert_eq!(rules.fall(0), Some(fall));
        assert_eq!(rules.published(0), StateByte::Stopping);
        rules.event(HostEvent::PreparationEnded(0), &mut out);
        assert_eq!(
            (rules.phase(0), rules.published(0)),
            (RulePhase::Off, StateByte::Off)
        );
    }

    /// A switch-off of a module that never ran is `unchanged` whenever it comes: on then off
    /// before the pass, by the rule (vi); on, a pass, then off while it prepares, at the end of
    /// its preparation — never `done`, which is only for a module that ran.
    #[test]
    fn a_switch_off_of_a_module_that_never_ran_is_unchanged_at_any_moment() {
        let switch_offs = |out: &Effects| -> Vec<(u64, SwitchDecision, bool)> {
            out.answers
                .iter()
                .filter(|it| it.head.kind.sense() == Direction::Off)
                .map(|it| (it.invocation, it.head.decision, it.head.unchanged))
                .collect()
        };
        let (mut rules, mut out) = one_module();
        rules.apply(0, 1, word(SwitchKind::Enable), &mut out);
        rules.apply(1, 2, word(SwitchKind::Disable), &mut out);
        assert_eq!(switch_offs(&out), [(2, SwitchDecision::Unchanged, true)]);
        rules.apply(0, 3, word(SwitchKind::Enable), &mut out);
        rules.event(HostEvent::PreparationPosted(0), &mut out);
        rules.apply(1, 4, word(SwitchKind::Disable), &mut out);
        rules.event(HostEvent::PreparationEnded(0), &mut out);
        assert_eq!(switch_offs(&out), [(4, SwitchDecision::Unchanged, true)]);
    }

    /// A decider of `count` modules in a chain, each requiring the one before it, and its
    /// buffers.
    fn chain_of(count: usize) -> (SwitchRules, Effects) {
        let links: Vec<(Vec<usize>, Vec<usize>)> = (0..count)
            .map(|at| {
                let requires = at.checked_sub(1).into_iter().collect();
                let required_by = (at + 1 < count).then_some(at + 1).into_iter().collect();
                (requires, required_by)
            })
            .collect();
        let places = 8;
        let rules = SwitchRules::new(&links, &vec![false; count], places, BOUND, CODES);
        (rules, Effects::with_room(places, count))
    }

    /// The word of a request of `kind` for the module at `module`.
    fn word_for(module: u32, kind: SwitchKind) -> u64 {
        SwitchRequest {
            module,
            kind,
            admin: true,
        }
        .word()
    }

    /// Runs the module at `module`, asked on, through its preparation and its installation.
    fn run(rules: &mut SwitchRules, out: &mut Effects, module: usize) {
        for event in [
            HostEvent::PreparationPosted(module),
            HostEvent::Prepared(module),
            HostEvent::Installed(module),
        ] {
            rules.event(event, out);
        }
    }

    /// Fixed (test): the modules of the tests that bound the cost of an entry and of a pass.
    const MANY: usize = 256;

    /// An event looks at the modules it touches only: 256 modules without links, launched
    /// whole — asked by the host, posted, prepared, installed, each —: the ends of the entries
    /// look at four modules a module at most, never at the 256 each time.
    #[test]
    fn an_event_looks_at_the_modules_it_touches_only() {
        let links = vec![(Vec::new(), Vec::new()); MANY];
        let mut rules = SwitchRules::new(&links, &[false; MANY], 1, BOUND, CODES);
        let mut out = Effects::with_room(1, MANY);
        for module in 0..MANY {
            for event in [
                HostEvent::AskedByHost(module),
                HostEvent::PreparationPosted(module),
                HostEvent::Prepared(module),
                HostEvent::Installed(module),
            ] {
                rules.event(event, &mut out);
            }
        }
        assert!((0..MANY).all(|module| rules.published(module) == StateByte::On));
        let most = u64::try_from(4 * MANY).unwrap_or(u64::MAX);
        assert!(
            rules.settle_looks <= most,
            "{} modules looked at, {most} at most",
            rules.settle_looks
        );
    }

    /// The stops due of a pass look at each module once: 256 modules, each requiring the one
    /// before it, all running; the cascade on the first withdraws them all; the loop of a pass
    /// asks the next stop below the module it has just stopped, each stop told back.
    #[test]
    fn the_due_stops_of_a_pass_look_at_each_module_once() {
        let (mut rules, mut out) = chain_of(MANY);
        rules.apply(0, 1, word_for(255, SwitchKind::Enable), &mut out);
        for module in 0..MANY {
            run(&mut rules, &mut out, module);
        }
        rules.apply(1, 2, word_for(0, SwitchKind::DisableCascade), &mut out);
        rules.stop_looks.set(0);
        let mut below = MANY;
        let mut stopped = 0;
        while let Some(module) = rules.next_stop(below) {
            below = module;
            stopped += 1;
            rules.event(HostEvent::Stopped(module), &mut out);
        }
        assert_eq!(stopped, MANY);
        let most = u64::try_from(2 * MANY).unwrap_or(u64::MAX);
        assert!(
            rules.stop_looks.get() <= most,
            "{} modules looked at, {most} at most",
            rules.stop_looks.get()
        );
    }

    /// A failure never rewrites the end of a module asked off: A runs, B requires it; B asked
    /// on (10) prepares, the cascade on A (11) withdraws both; A panics before its stop: B is
    /// still shown stopping, no switch-on of it is said failed, and the outcome of its
    /// preparation ends it for the command 11. Then B asked on again (12) falls on its own:
    /// the panic of A leaves that fall as it is.
    #[test]
    fn a_failure_never_rewrites_the_end_of_a_module_asked_off() {
        let (mut rules, mut out) = chain_of(2);
        rules.apply(0, 9, word_for(0, SwitchKind::Enable), &mut out);
        run(&mut rules, &mut out, 0);
        rules.apply(0, 10, word_for(1, SwitchKind::Enable), &mut out);
        rules.event(HostEvent::PreparationPosted(1), &mut out);
        rules.apply(1, 11, word_for(0, SwitchKind::DisableCascade), &mut out);
        assert_eq!(rules.published(1), StateByte::Stopping);
        rules.event(HostEvent::Panicked(0), &mut out);
        assert!(out.failed_starts.is_empty(), "{:?}", out.failed_starts);
        assert_eq!(rules.fall(1), None);
        assert_eq!(rules.published(1), StateByte::Stopping);
        assert_eq!(
            rules.cause_of_change(1),
            ChangeCause::Command { invocation: 11 }
        );
        rules.event(HostEvent::TornDown(0), &mut out);
        rules.event(HostEvent::PreparationEnded(1), &mut out);
        assert_eq!(rules.published(1), StateByte::Off);
        // B falls on its own first: its fall stays through the panic of A.
        rules.apply(0, 12, word_for(0, SwitchKind::Enable), &mut out);
        run(&mut rules, &mut out, 0);
        rules.apply(0, 13, word_for(1, SwitchKind::Enable), &mut out);
        rules.event(HostEvent::PreparationPosted(1), &mut out);
        rules.event(
            HostEvent::StartFailed {
                module: 1,
                code: 42,
            },
            &mut out,
        );
        let own = Ending {
            cause: ChangeCause::Failure,
            code: 42,
        };
        assert_eq!(rules.fall(1), Some(own));
        rules.event(HostEvent::Panicked(0), &mut out);
        assert_eq!(
            rules.fall(1),
            Some(own),
            "a second failure replaced the fall"
        );
    }

    /// C requires B, which requires A; C asked on (1), the three preparations posted.
    fn chain_preparing() -> (SwitchRules, Effects) {
        let (mut rules, mut out) = chain_of(3);
        rules.apply(0, 1, word_for(2, SwitchKind::Enable), &mut out);
        for module in 0..3 {
            rules.event(HostEvent::PreparationPosted(module), &mut out);
        }
        (rules, out)
    }

    /// The dependents of a failed start end in the reverse order, then the module: C requires
    /// B, which requires A; the three asked on, B and C prepared while A prepares; A falls: the
    /// acts end C then B, and the switch-ons the host says failed name C, B, then A.
    #[test]
    fn the_dependents_of_a_failed_start_end_in_the_reverse_order() {
        let (mut rules, mut out) = chain_preparing();
        rules.event(HostEvent::Prepared(1), &mut out);
        rules.event(HostEvent::Prepared(2), &mut out);
        rules.event(
            HostEvent::Fell {
                module: 0,
                code: 42,
            },
            &mut out,
        );
        assert_eq!(out.acts, [Act::EndUnstarted(2), Act::EndUnstarted(1)]);
        let failed: Vec<usize> = out.failed_starts.iter().map(|it| it.module).collect();
        assert_eq!(failed, [2, 1, 0]);
    }

    /// The fall of a requirement failed: B requires A; B asked on (1), both prepare; the
    /// preparation of A falls: B, keeping the fall, is shown stopping; asked on again (2), it
    /// is shown starting; the cascade on A (3) withdraws both, nothing waiting on B: it is
    /// shown stopping, its fall kept; its outcome ends it off.
    #[test]
    fn a_fall_kept_never_shows_a_module_not_asked_starting() {
        let (mut rules, mut out) = chain_of(2);
        rules.apply(0, 1, word_for(1, SwitchKind::Enable), &mut out);
        rules.event(HostEvent::PreparationPosted(0), &mut out);
        rules.event(HostEvent::PreparationPosted(1), &mut out);
        rules.event(
            HostEvent::Fell {
                module: 0,
                code: 42,
            },
            &mut out,
        );
        assert_eq!(rules.published(1), StateByte::Stopping);
        rules.apply(1, 2, word_for(1, SwitchKind::Enable), &mut out);
        assert_eq!(rules.published(1), StateByte::Starting);
        rules.apply(2, 3, word_for(0, SwitchKind::DisableCascade), &mut out);
        assert!(!rules.asked(1) && !rules.has_waiting(1));
        let fall = Ending {
            cause: ChangeCause::Failure,
            code: CODES.requirement_failed,
        };
        assert_eq!(rules.fall(1), Some(fall));
        assert_eq!(rules.published(1), StateByte::Stopping);
        rules.event(HostEvent::PreparationEnded(1), &mut out);
        assert_eq!(rules.published(1), StateByte::Off);
    }

    /// C requires B, which requires A; C asked on (1); A and C are posted, C prepared, B left
    /// off; the cascade on B (2) withdraws B and C; then the preparation of A falls, `fault`
    /// posed: the failure ends C now, behind B off, with the end of its withdrawal — the
    /// cascade, a switch-on cancelled —, and says only A failed; once its act is done, C is
    /// off.
    fn failure_behind_a_module_off(fault: Option<RuleFault>) {
        let (rules, mut out) = chain_of(3);
        let mut rules = match fault {
            Some(fault) => rules.with_fault(fault),
            None => rules,
        };
        rules.apply(0, 1, word_for(2, SwitchKind::Enable), &mut out);
        rules.event(HostEvent::PreparationPosted(0), &mut out);
        rules.event(HostEvent::PreparationPosted(2), &mut out);
        rules.event(HostEvent::Prepared(2), &mut out);
        rules.apply(1, 2, word_for(1, SwitchKind::DisableCascade), &mut out);
        assert!(!rules.asked(1) && !rules.asked(2));
        rules.event(
            HostEvent::Fell {
                module: 0,
                code: 42,
            },
            &mut out,
        );
        assert_eq!(
            out.acts,
            [Act::EndUnstarted(2)],
            "a failure ends a prepared dependent behind a module off"
        );
        let withdrawn = Ending {
            cause: ChangeCause::Command { invocation: 2 },
            code: CODES.start_cancelled,
        };
        assert_eq!(rules.ending(2), Some(withdrawn));
        let failed: Vec<usize> = out.failed_starts.iter().map(|it| it.module).collect();
        assert_eq!(failed, [0]);
        rules.event(HostEvent::EndedUnstarted(2), &mut out);
        assert_eq!(rules.published(2), StateByte::Off);
    }

    /// A failure takes its dependents through every link, behind a module off and not asked.
    #[test]
    fn a_failure_ends_a_prepared_dependent_behind_a_module_off() {
        failure_behind_a_module_off(None);
    }

    /// The walk of a failure that stops at a module off and not asked leaves C: no act. No
    /// suite of the batteries reaches the case — the host of the test posts every preparation
    /// due at once —: this case alone finds the fault.
    #[test]
    #[should_panic(expected = "a failure ends a prepared dependent behind a module off")]
    fn a_failure_stopping_at_a_module_off_is_found() {
        failure_behind_a_module_off(Some(RuleFault::FailureStopsAtOff));
    }

    /// The stop of the host leaves the preparations of the modules a fall took: C requires B,
    /// which requires A; C asked on, the three prepare; the preparation of A falls: B and C,
    /// keeping their fall, are shown stopping; the stop of the host leaves C then B, the end
    /// imposed on B its fall; B stays stopping after the act of C, and is off after its own.
    #[test]
    fn the_stop_of_the_host_shows_a_fallen_preparation_stopping() {
        let (mut rules, mut out) = chain_preparing();
        rules.event(
            HostEvent::Fell {
                module: 0,
                code: 42,
            },
            &mut out,
        );
        let shown = |rules: &SwitchRules| (rules.published(1), rules.published(2));
        assert_eq!(shown(&rules), (StateByte::Stopping, StateByte::Stopping));
        rules.event(HostEvent::HostStops(ChangeCause::HostStop), &mut out);
        assert_eq!(
            out.acts,
            [Act::LeavePreparation(2), Act::LeavePreparation(1)]
        );
        let fall = Ending {
            cause: ChangeCause::Failure,
            code: CODES.requirement_failed,
        };
        assert_eq!(rules.ending(1), Some(fall));
        assert_eq!(shown(&rules), (StateByte::Stopping, StateByte::Stopping));
        rules.event(HostEvent::PreparationLeft(2), &mut out);
        assert_eq!(shown(&rules), (StateByte::Stopping, StateByte::Off));
        rules.event(HostEvent::PreparationLeft(1), &mut out);
        assert_eq!(shown(&rules), (StateByte::Off, StateByte::Off));
    }

    /// The drop of the host after a stop put off: a module running, a switch-off in its list,
    /// its stop not done yet; the drop says the switch-off done, without « unchanged »: the
    /// module ran.
    #[test]
    fn a_drop_after_a_stop_put_off_says_the_module_stopped() {
        let (mut rules, mut out) = one_module();
        rules.apply(0, 1, word(SwitchKind::Enable), &mut out);
        run(&mut rules, &mut out, 0);
        rules.apply(0, 2, word(SwitchKind::Disable), &mut out);
        assert!(out.answers.is_empty(), "the switch-off waits on the stop");
        assert_eq!(rules.next_stop(1), Some(0), "the stop is due, and put off");
        rules.event(HostEvent::ModuleDropped(0), &mut out);
        let answered: Vec<(u64, SwitchDecision, bool)> = out
            .answers
            .iter()
            .map(|it| (it.invocation, it.head.decision, it.head.unchanged))
            .collect();
        assert_eq!(answered, [(2, SwitchDecision::Done, false)]);
    }

    /// The drop of the host answers the list of each module: a switch-on refused
    /// `module.host_stopped`; a request taken once the host stopped is refused alike.
    #[test]
    fn the_drop_of_the_host_answers_every_request() {
        let (mut rules, mut out) = one_module();
        rules.apply(0, 1, word(SwitchKind::Enable), &mut out);
        rules.event(HostEvent::ModuleDropped(0), &mut out);
        let codes: Vec<(u64, u64)> = out
            .answers
            .iter()
            .map(|it| (it.invocation, it.head.code))
            .collect();
        assert_eq!(codes, [(1, CODES.host_stopped)]);
        assert!(!rules.asked(0));
        assert_eq!(out.wanted, [0], "the demand that falls is said");
        rules.refuse_stopped(1, 2, word(SwitchKind::Disable), &mut out);
        let codes: Vec<(u64, u64)> = out
            .answers
            .iter()
            .map(|it| (it.invocation, it.head.code))
            .collect();
        assert_eq!(codes, [(2, CODES.host_stopped)]);
    }

    /// Fixed (test): the modules of the graph whose requirements are all written out.
    const WRITTEN_OUT: usize = 24;

    /// The links of `count` modules, each requiring every module before it: every requirement
    /// at any depth written out, as a project may declare them.
    fn written_out(count: usize) -> Vec<(Vec<usize>, Vec<usize>)> {
        (0..count)
            .map(|at| ((0..at).collect(), (at + 1..count).collect()))
            .collect()
    }

    /// Switch-ons on a graph whose requirements are all written out: each walk looks at each
    /// link once at most, and its stack keeps the room made at birth — first with every module
    /// off, then with all but the last asked already.
    #[test]
    fn a_walk_of_requirements_written_out_looks_at_each_link_once() {
        let count = WRITTEN_OUT;
        let links = written_out(count);
        let edges: u64 = links
            .iter()
            .map(|(requires, _)| requires.len() as u64)
            .sum();
        let places = 4;
        let mut rules = SwitchRules::new(&links, &[false; WRITTEN_OUT], places, BOUND, CODES);
        let mut out = Effects::with_room(places, count);
        let room = rules.stack.capacity();
        let request = |module: usize| {
            SwitchRequest {
                module: t3dd_base::saturated_u32(module),
                kind: SwitchKind::Enable,
                admin: true,
            }
            .word()
        };
        for (place, module) in [(0, count - 2), (1, count - 1)] {
            rules.links_looked = 0;
            rules.apply(place, u64::from(place) + 1, request(module), &mut out);
            assert!(
                rules.links_looked <= edges,
                "{} links looked at, {edges} declared",
                rules.links_looked
            );
            assert_eq!(rules.stack.capacity(), room, "the stack of the walk grew");
            assert!((0..=module).all(|at| rules.asked(at)));
        }
    }

    /// Plays `letters` from `host`, then its rest and the checks.
    fn suite(mut host: TestHost, letters: &[Letter]) {
        for &letter in letters {
            host.play(letter);
        }
        host.rest_and_check();
    }

    /// The request undone and left unanswered still waits, of the sense its module no longer
    /// has: S sees it at the step, before the rest would.
    #[test]
    #[should_panic(expected = "a list holds one sense, seen by the test")]
    fn an_undone_request_left_unanswered_is_found() {
        let host = two_modules(Some(RuleFault::UndoneLeftUnanswered));
        suite(host, &[on(0), off(0), on(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "a module asked on has its requirements asked on")]
    fn a_disable_under_an_asked_dependent_is_found() {
        let host = started(two_modules(Some(RuleFault::DisableUnderDependent)), &[0, 1]);
        suite(host, &[off(0), Letter::Pass]);
    }

    /// The stops searched in the order of the sort: the reference's stops due show it at the
    /// step of the cascade, before the stop of A under B would.
    #[test]
    #[should_panic(expected = "the stops due are those of the reference")]
    fn stops_in_the_start_order_are_found() {
        let host = started(two_modules(Some(RuleFault::StopsInStartOrder)), &[0, 1]);
        suite(host, &[cascade(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "a module asked on has its requirements asked on")]
    fn an_enable_without_its_requirements_is_found() {
        let host = two_modules(Some(RuleFault::EnableWithoutRequirements));
        suite(host, &[on(1), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "the state published is the state")]
    fn a_state_not_published_at_the_stop_of_the_host_is_found() {
        let host = started(two_modules(Some(RuleFault::StopNotPublished)), &[0]);
        suite(host, &[Letter::HostStop]);
    }

    #[test]
    #[should_panic(expected = "nothing waits for ever")]
    fn a_joined_enable_answered_once_is_found() {
        let host = two_modules(Some(RuleFault::JoinedAnsweredOnce));
        suite(host, &[on(0), on(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "nothing waits for ever")]
    fn an_enable_of_a_running_module_left_in_its_list_is_found() {
        let host = started(two_modules(Some(RuleFault::EnableOfRunningLeft)), &[0]);
        suite(host, &[off(0), on(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "nothing waits for ever")]
    fn a_disable_of_a_module_that_never_ran_left_in_its_list_is_found() {
        let host = two_modules(Some(RuleFault::DisableOfOffLeft));
        suite(host, &[on(0), off(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "the demands are those of the reference")]
    fn a_refusal_counting_running_dependents_is_found() {
        let host = started(two_modules(Some(RuleFault::RefusalCountsRunning)), &[0, 1]);
        suite(host, &[off(1), off(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "the demands are those of the reference")]
    fn an_admin_requirement_switched_without_admin_is_found() {
        let host = started(two_modules(Some(RuleFault::AdminRequirementSwitched)), &[0]);
        suite(
            host,
            &[off(0), ask(1, SwitchKind::Enable, false), Letter::Pass],
        );
    }

    #[test]
    #[should_panic(expected = "a module asked on has its requirements asked on")]
    fn requirements_asked_on_one_level_only_are_found() {
        let host = chain(Some(RuleFault::RequirementsOneLevel));
        suite(host, &[on(2), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "a module asked on has its requirements asked on")]
    fn a_cascade_on_one_level_only_is_found() {
        let host = started(chain(Some(RuleFault::CascadeOneLevel)), &[0, 1, 2]);
        suite(host, &[cascade(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "a module asked on has its requirements asked on")]
    fn a_failure_on_one_level_only_is_found() {
        let host = started(chain(Some(RuleFault::FailureOneLevel)), &[0, 1, 2]);
        suite(host, &[Letter::Panic(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "each answer is that of the reference")]
    fn an_enable_of_a_blocked_module_joined_is_found() {
        let host = chain(Some(RuleFault::BlockedJoined));
        suite(host, &[on(0), Letter::Pass, Letter::BlockedOutcome, on(0)]);
    }

    #[test]
    #[should_panic(expected = "the demands are those of the reference")]
    fn a_cascade_without_admin_over_an_admin_dependent_is_found() {
        let host = started(
            admin_dependent(Some(RuleFault::CascadeWithoutAdmin)),
            &[0, 1],
        );
        suite(
            host,
            &[ask(0, SwitchKind::DisableCascade, false), Letter::Pass],
        );
    }

    #[test]
    #[should_panic(expected = "the demands are those of the reference")]
    fn a_bound_counting_both_senses_is_found() {
        let host = two_modules(Some(RuleFault::BoundBothSenses));
        suite(host, &[on(0), Letter::Pass, off(0), off(0), on(0)]);
    }

    #[test]
    #[should_panic(expected = "a list holds one sense")]
    fn a_list_holding_both_senses_is_found() {
        let host = two_modules(Some(RuleFault::ListBothSenses));
        suite(host, &[on(0), off(0), Letter::Pass]);
    }

    #[test]
    #[should_panic(expected = "ends go in the reverse order")]
    fn ends_in_the_sort_order_are_found() {
        let host = chain(Some(RuleFault::EndsInSortOrder));
        suite(host, &[on(2), Letter::Pass, Letter::Fell]);
    }

    /// A runs; B asked on prepares; the cascade on A withdraws both; A panics before its stop:
    /// a fall posed on B, which the cascade had asked off, is recorded as its end when its
    /// preparation ends at the rest, where the reference records the cascade.
    #[test]
    #[should_panic(expected = "each end recorded is that of the reference")]
    fn a_fall_kept_on_a_module_asked_off_is_found() {
        let host = started(two_modules(Some(RuleFault::FallOnWithdrawn)), &[0]);
        suite(host, &[on(1), Letter::Pass, cascade(0), Letter::Panic(0)]);
    }

    /// B asked on; A and B prepare; the preparation of A falls: B, asked off by the failure,
    /// keeping its fall, shown starting where the reference shows it stopping, at the step of
    /// the outcome.
    #[test]
    #[should_panic(expected = "the state published is that of the reference")]
    fn a_module_not_asked_shown_starting_is_found() {
        let host = two_modules(Some(RuleFault::FallShownStarting));
        suite(host, &[on(1), Letter::Pass, Letter::Fell]);
    }

    /// The drop says unchanged the switch-off of A, which ran: seen at the answer, before the
    /// rest would compare it to the reference.
    #[test]
    #[should_panic(expected = "an answer says what the module did")]
    fn a_drop_saying_a_running_module_unchanged_is_found() {
        let host = started(
            two_modules(Some(RuleFault::DropSaysRunningUnchanged)),
            &[0, 1],
        );
        suite(host, &[cascade(0), Letter::Pass, Letter::Drop]);
    }

    /// A switch-off of A, which never ran, said done at the end of its preparation: seen at the
    /// answer, before the rest would compare it to the reference.
    #[test]
    #[should_panic(expected = "an answer says what the module did")]
    fn a_switch_off_of_a_module_that_never_ran_said_done_is_found() {
        let host = two_modules(Some(RuleFault::OffOfUnstartedSaidDone));
        suite(host, &[on(0), Letter::Pass, off(0)]);
    }
}
