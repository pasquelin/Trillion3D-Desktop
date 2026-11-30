//! The reference of the decider, for its exhaustive test: the rules of the switches written
//! again from their text, without the mechanics of the host and without the decider — no
//! lists, no counts, no walk of a reserved stack: every set is a closure computed to its fixed
//! point, every request waiting is found by a scan of those waiting, in the order they came,
//! and the end of each module is kept by the reference itself: the fall it keeps while it
//! prepares, and the end imposed on it until its act is told back. No function and no
//! predicate of the decider is called here, so that a fault cannot be in both. The decider's
//! demands are compared to its own (I4), and the decider's answers to its own (I5).
//!
//! And the host of the test: it keeps the phase each module is really in, the queue, the
//! preparations in flight, and plays the passes of the host on the decider, one act a pass,
//! telling each act back, as the host does.

use std::collections::{BTreeMap, VecDeque};

use super::{
    Act, BlockedBy, Effects, HostEvent, RuleCodes, RuleFault, RulePhase, Start, SwitchRules,
};
use crate::host::board::StateByte;
use crate::host::history::ChangeCause;
use crate::host::switch_outcomes::{
    Direction, OutcomeHead, SwitchDecision, SwitchKind, SwitchRequest,
};

/// The codes of the test: their heads, distinct.
pub(super) const CODES: RuleCodes = RuleCodes {
    start_cancelled: 1,
    stop_cancelled: 2,
    required: 3,
    permission_denied: 4,
    switches_busy: 5,
    host_stopped: 6,
    blocked: 7,
    requirement_failed: 8,
    panicked: 9,
    unavailable: 10,
};

/// The code of a preparation that falls, in the test.
const FELL: u64 = 11;
/// The capability a preparation that blocks misses, in the test.
const MISSED: u64 = 12;
/// The reason it gives, by its rank plus one.
const REASON: u64 = 1;

/// An answer, as both the decider and the reference say it, compared (I5): the exact kind of
/// the request, the decision, the code, the bit « unchanged », the modules named, the
/// capability and the reason of a block (its rank, and whether it was not kept). The cause of
/// the head is not compared: no reader reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Said {
    kind: SwitchKind,
    decision: SwitchDecision,
    code: u64,
    unchanged: bool,
    named: Vec<usize>,
    capability: u64,
    reason: (u64, bool),
}

/// A request waiting, in the reference.
#[derive(Clone, Debug)]
struct Waiting {
    invocation: u64,
    kind: SwitchKind,
    target: usize,
    named: Vec<usize>,
}

/// An end the reference imposed on a module, whose act is not told back yet.
#[derive(Clone, Copy, Debug)]
struct Imposed {
    /// The code its act says to the switch-ons waiting on the module.
    enables: u64,
}

/// The reference.
#[derive(Clone, Debug)]
struct Reference {
    requires: Vec<Vec<usize>>,
    needs_admin: Vec<bool>,
    bound: usize,
    demand: Vec<bool>,
    /// The fall a module asked on keeps when a failure takes it while it prepares: its cause
    /// and its code, the end its outcome records; gone once the module ends or its outcome
    /// comes asked on.
    fall: Vec<Option<(ChangeCause, u64)>>,
    /// The end imposed on each module, until its act is told back.
    imposed: Vec<Option<Imposed>>,
    blocked: Vec<u64>,
    waiting: Vec<Waiting>,
    answers: BTreeMap<u64, Said>,
    /// The acts the entry being told decides, in their order: taken by the host of the test
    /// once the entry is told to both.
    acts: Vec<Act>,
}

impl Reference {
    /// The modules that require `module`.
    fn dependents_of(&self, module: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.requires.len()).filter(move |&at| self.requires[at].contains(&module))
    }

    /// Rule 1: the closure of `start` by `next`, kept when `keep` says so — to its fixed point.
    fn closure(
        &self,
        start: usize,
        next: &dyn Fn(&Self, usize) -> Vec<usize>,
        keep: &dyn Fn(&Self, usize) -> bool,
    ) -> Vec<bool> {
        let mut set = vec![false; self.requires.len()];
        set[start] = true;
        loop {
            let mut grew = false;
            for at in 0..set.len() {
                if !set[at] {
                    continue;
                }
                for other in next(self, at) {
                    if !set[other] && keep(self, other) {
                        set[other] = true;
                        grew = true;
                    }
                }
            }
            if !grew {
                return set;
            }
        }
    }

    /// Rule 2: an answer, said once.
    fn say(
        &mut self,
        invocation: u64,
        kind: SwitchKind,
        head: (SwitchDecision, u64, bool),
        named: Vec<usize>,
        capability: u64,
    ) {
        let (decision, code, unchanged) = head;
        // A refusal of a module blocked carries the reason its preparation gave, kept.
        let reason = if code == CODES.blocked {
            (REASON, false)
        } else {
            (0, false)
        };
        self.answers.insert(
            invocation,
            Said {
                kind,
                decision,
                code,
                unchanged,
                named,
                capability,
                reason,
            },
        );
    }

    /// Rule 3: the requests of `sense` waiting on `module` are answered by `head`, and leave.
    fn answer_waiting(
        &mut self,
        module: usize,
        sense: Direction,
        head: (SwitchDecision, u64, bool),
    ) {
        let (gone, kept): (Vec<Waiting>, Vec<Waiting>) = self
            .waiting
            .drain(..)
            .partition(|it| it.target == module && it.kind.sense() == sense);
        self.waiting = kept;
        for it in gone {
            self.say(it.invocation, it.kind, head, it.named, 0);
        }
    }

    /// Rule 4: switch `x` on.
    fn enable(&mut self, invocation: u64, x: usize, admin: bool, phases: &[RulePhase]) {
        let kind = SwitchKind::Enable;
        if self.demand[x] && phases[x] == RulePhase::On {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Unchanged, 0, true),
                Vec::new(),
                0,
            );
        }
        if self.demand[x] && phases[x] == RulePhase::Blocked {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.blocked, false),
                vec![x],
                self.blocked[x],
            );
        }
        let all = self.closure(x, &|me, at| me.requires[at].clone(), &|_, _| true);
        let r: Vec<usize> = (0..all.len())
            .filter(|&at| all[at] && !self.demand[at])
            .collect();
        if !admin && let Some(&first) = r.iter().find(|&&at| self.needs_admin[at]) {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.permission_denied, false),
                vec![first],
                0,
            );
        }
        let enables = self
            .waiting
            .iter()
            .filter(|it| it.target == x && it.kind == kind)
            .count();
        if phases[x] != RulePhase::On && enables >= self.bound {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.switches_busy, false),
                vec![x],
                0,
            );
        }
        for &at in &r {
            self.demand[at] = true;
            self.answer_waiting(
                at,
                Direction::Off,
                (SwitchDecision::Failed, CODES.stop_cancelled, false),
            );
        }
        let named: Vec<usize> = r
            .iter()
            .copied()
            .filter(|&at| phases[at] != RulePhase::On)
            .collect();
        if phases[x] == RulePhase::On {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Unchanged, 0, true),
                named,
                0,
            );
        }
        self.waiting.push(Waiting {
            invocation,
            kind,
            target: x,
            named,
        });
    }

    /// Rule 5: switch `x` off.
    fn disable(
        &mut self,
        invocation: u64,
        x: usize,
        kind: SwitchKind,
        admin: bool,
        phases: &[RulePhase],
    ) {
        if !self.demand[x] && phases[x] == RulePhase::Off {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Unchanged, 0, true),
                Vec::new(),
                0,
            );
        }
        let set = self.closure(x, &|me, at| me.dependents_of(at).collect(), &|me, at| {
            me.demand[at]
        });
        let d: Vec<usize> = (0..set.len()).filter(|&at| at != x && set[at]).collect();
        let cascade = kind == SwitchKind::DisableCascade;
        if !d.is_empty() && !cascade {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.required, false),
                d,
                0,
            );
        }
        let mut taken: Vec<usize> = if cascade { d } else { Vec::new() };
        taken.push(x);
        taken.sort_unstable();
        let mut changing = taken
            .iter()
            .copied()
            .filter(|&at| at != x || self.demand[x]);
        if !admin && let Some(first) = changing.find(|&at| self.needs_admin[at]) {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.permission_denied, false),
                vec![first],
                0,
            );
        }
        let disables = self
            .waiting
            .iter()
            .filter(|it| it.target == x && it.kind.sense() == Direction::Off)
            .count();
        if phases[x] != RulePhase::Off && disables >= self.bound {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Failed, CODES.switches_busy, false),
                vec![x],
                0,
            );
        }
        for &at in taken.iter().rev() {
            self.demand[at] = false;
            self.answer_waiting(
                at,
                Direction::On,
                (SwitchDecision::Failed, CODES.start_cancelled, false),
            );
        }
        let named: Vec<usize> = taken
            .iter()
            .copied()
            .filter(|&at| phases[at] != RulePhase::Off)
            .collect();
        if phases[x] == RulePhase::Off {
            return self.say(
                invocation,
                kind,
                (SwitchDecision::Unchanged, 0, true),
                named,
                0,
            );
        }
        self.waiting.push(Waiting {
            invocation,
            kind,
            target: x,
            named,
        });
    }

    /// Rule 6: `module` ends — it `ran` and stopped, or it ends without having run: the
    /// switch-offs waiting on it are said `module.stopped`, done when it ran, unchanged when it
    /// never did, whatever the moment; the switch-ons waiting on it are said failed with
    /// `code`. Its fall and the end imposed on it go.
    fn end(&mut self, module: usize, ran: bool, code: u64) {
        let off = if ran {
            (SwitchDecision::Done, 0, false)
        } else {
            (SwitchDecision::Unchanged, 0, true)
        };
        self.answer_waiting(module, Direction::Off, off);
        self.answer_waiting(module, Direction::On, (SwitchDecision::Failed, code, false));
        self.fall[module] = None;
        self.imposed[module] = None;
    }

    /// Rule 7: `module` installed: every switch-on waiting on it is done.
    fn installed(&mut self, module: usize) {
        self.answer_waiting(module, Direction::On, (SwitchDecision::Done, 0, false));
    }

    /// Rule 8: the dependents a failure of `module` takes: every module that requires it, at
    /// any depth, whatever its demand and its phase — a closure on the links, to its fixed
    /// point; in the order of the sort.
    fn taken_by_failure(&self, module: usize) -> Vec<usize> {
        let set = self.closure(module, &|me, at| me.dependents_of(at).collect(), &|_, _| {
            true
        });
        (0..set.len())
            .filter(|&at| at != module && set[at])
            .collect()
    }

    /// The end of `module` imposed now, by `act`, decided in the entry after those decided
    /// before it: its switch-ons waiting are said failed with `enables` by its act.
    fn impose(&mut self, module: usize, act: Act, enables: u64) {
        self.imposed[module] = Some(Imposed { enables });
        self.acts.push(act);
    }

    /// The act that ends `module` now, by its phase: running, a stop; prepared or blocked, an
    /// end without having run; preparing, its preparation left. Off, none.
    fn act_ending(module: usize, phase: RulePhase) -> Option<Act> {
        match phase {
            RulePhase::On => Some(Act::Stop(module)),
            RulePhase::Prepared | RulePhase::Blocked => Some(Act::EndUnstarted(module)),
            RulePhase::Preparing => Some(Act::LeavePreparation(module)),
            RulePhase::Off => None,
        }
    }

    /// Rule 9: `module`, still asked on, fails with `code`: its demand withdrawn. Off, it ends
    /// now, its switch-ons said failed with `code`. Preparing, it keeps a fall until its
    /// outcome — the first fall stays, never replaced by a second failure — and its switch-ons
    /// are said failed now with `code`, its own. Prepared or blocked, it ends now without
    /// having run, by its act; running, it stops now, by its act: each act says its
    /// switch-ons failed with `code`.
    fn fail(&mut self, module: usize, code: u64, phases: &[RulePhase]) {
        self.demand[module] = false;
        match phases[module] {
            RulePhase::Off => self.end(module, false, code),
            RulePhase::Preparing => {
                self.fall[module].get_or_insert((ChangeCause::Failure, code));
                self.answer_waiting(module, Direction::On, (SwitchDecision::Failed, code, false));
            }
            RulePhase::Prepared | RulePhase::Blocked => {
                self.impose(module, Act::EndUnstarted(module), code);
            }
            RulePhase::On => self.impose(module, Act::Stop(module), code),
        }
    }

    /// Rule 9′: `module`, whose demand was withdrawn before the failure that takes it, keeps the
    /// end of that withdrawal: prepared or blocked, it ends now without having run, by its act;
    /// running, it stops now, by its act; preparing or off, nothing — its outcome, or nothing,
    /// ends it. Nothing is said failed for it: it was not asked on.
    fn end_withdrawn(&mut self, module: usize, phases: &[RulePhase]) {
        if phases[module] != RulePhase::Preparing
            && let Some(act) = Self::act_ending(module, phases[module])
        {
            self.impose(module, act, CODES.start_cancelled);
        }
    }

    /// The dependents a failure of `module` takes, by decreasing rank: one asked on fails
    /// with `module.requirement_failed`, one withdrawn keeps its end.
    fn fail_dependents(&mut self, module: usize, phases: &[RulePhase]) {
        for at in self.taken_by_failure(module).into_iter().rev() {
            if self.demand[at] {
                self.fail(at, CODES.requirement_failed, phases);
            } else {
                self.end_withdrawn(at, phases);
            }
        }
    }

    /// Rule 10: the switch-on of `module`, asked on and not running, failed with `code`: its
    /// dependents first, by decreasing rank, then the module itself, which fails with its own
    /// code.
    fn start_failed(&mut self, module: usize, code: u64, phases: &[RulePhase]) {
        self.fail_dependents(module, phases);
        self.fail(module, code, phases);
    }

    /// Rule 11: the code of `module`, running, panicked: its dependents first, by decreasing
    /// rank — one asked on fails, one withdrawn keeps its end —, then the module, its demand
    /// withdrawn, torn down by its act, which says its switch-offs done.
    fn panicked(&mut self, module: usize, phases: &[RulePhase]) {
        self.fail_dependents(module, phases);
        self.demand[module] = false;
        self.impose(module, Act::TearDown(module), CODES.panicked);
    }

    /// Rule 12: the host stops, every request deposited applied: module by module, by
    /// decreasing rank, the demand withdrawn; running, it stops by its act; prepared or
    /// blocked, it ends without having run by its act; preparing, its preparation is left by
    /// its act; each act says the switch-ons waiting cancelled, the switch-offs stopped. Off,
    /// what waits on it is answered now: a switch-on cancelled, a switch-off unchanged.
    fn host_stops(&mut self, phases: &[RulePhase]) {
        for module in (0..self.demand.len()).rev() {
            self.demand[module] = false;
            match Self::act_ending(module, phases[module]) {
                Some(act) => self.impose(module, act, CODES.start_cancelled),
                None => self.end(module, false, CODES.start_cancelled),
            }
        }
    }

    /// Rule 14: the outcome of the preparation of `module`, no longer asked on, came and
    /// dropped: it ends without having run, the switch-ons said cancelled.
    fn preparation_ended(&mut self, module: usize) {
        self.end(module, false, CODES.start_cancelled);
    }

    /// The act that ends `module` is told back — or, imposed on nothing, the stop due of a
    /// module asked off: it ends, having `ran` or not, its switch-ons said failed with the code
    /// of the end imposed, or cancelled.
    fn act_done(&mut self, module: usize, ran: bool) {
        let code = self.imposed[module].map_or(CODES.start_cancelled, |it| it.enables);
        self.end(module, ran, code);
    }

    /// Rule 16: the host is dropped without its stop, `module` dropped, having `ran` or not:
    /// its demand withdrawn, its end imposed forgotten; the switch-ons waiting refused
    /// `module.host_stopped`; the switch-offs said `module.stopped`, done when it ran,
    /// unchanged when it never did.
    fn dropped(&mut self, module: usize, ran: bool) {
        self.demand[module] = false;
        self.fall[module] = None;
        self.imposed[module] = None;
        self.answer_waiting(
            module,
            Direction::On,
            (SwitchDecision::Failed, CODES.host_stopped, false),
        );
        let off = if ran {
            (SwitchDecision::Done, 0, false)
        } else {
            (SwitchDecision::Unchanged, 0, true)
        };
        self.answer_waiting(module, Direction::Off, off);
    }

    /// Rule 17: the stops due, by decreasing rank: a module asked off that runs, is prepared or
    /// is blocked, with no end imposed on it in flight. One that prepares is not due: its
    /// outcome is awaited.
    fn stops_due(&self, phases: &[RulePhase]) -> Vec<usize> {
        (0..self.demand.len())
            .rev()
            .filter(|&at| {
                !self.demand[at]
                    && self.imposed[at].is_none()
                    && matches!(
                        phases[at],
                        RulePhase::On | RulePhase::Prepared | RulePhase::Blocked
                    )
            })
            .collect()
    }

    /// Rule 18: the starts due, in the order of the sort: a module asked on and off, to
    /// prepare; a module asked on and prepared whose requirements all run, to install.
    fn starts_due(&self, phases: &[RulePhase]) -> Vec<(usize, Start)> {
        (0..self.demand.len())
            .filter(|&at| self.demand[at])
            .filter_map(|at| match phases[at] {
                RulePhase::Off => Some((at, Start::Prepare)),
                RulePhase::Prepared
                    if self.requires[at]
                        .iter()
                        .all(|&required| phases[required] == RulePhase::On) =>
                {
                    Some((at, Start::Install))
                }
                _ => None,
            })
            .collect()
    }

    /// Rule 19: the state published for `module`, in `phase`. Asked on: on when it runs,
    /// blocked when it is, starting otherwise. Asked off: off when off; starting for a fall it
    /// keeps on which no switch-off waits; stopping otherwise.
    fn published(&self, module: usize, phase: RulePhase) -> StateByte {
        if self.demand[module] {
            return match phase {
                RulePhase::On => StateByte::On,
                RulePhase::Blocked => StateByte::Blocked,
                RulePhase::Off | RulePhase::Preparing | RulePhase::Prepared => StateByte::Starting,
            };
        }
        let switch_off_waits = self
            .waiting
            .iter()
            .any(|it| it.target == module && it.kind.sense() == Direction::Off);
        if phase == RulePhase::Off {
            StateByte::Off
        } else if self.fall[module].is_some() && !switch_off_waits {
            StateByte::Starting
        } else {
            StateByte::Stopping
        }
    }

    /// An event of the host told: what it means for the reference, the phases being those the
    /// host holds once the event happened. The drop of a module is told by the drop itself,
    /// which knows whether the module ran.
    fn event(&mut self, event: HostEvent, phases: &[RulePhase]) {
        match event {
            HostEvent::Installed(module) => self.installed(module),
            HostEvent::Stopped(module) | HostEvent::TornDown(module) => {
                self.act_done(module, true);
            }
            HostEvent::EndedUnstarted(module) | HostEvent::PreparationLeft(module) => {
                self.act_done(module, false);
            }
            HostEvent::PreparationEnded(module) => self.preparation_ended(module),
            HostEvent::StartFailed { module, code } | HostEvent::Fell { module, code } => {
                self.start_failed(module, code, phases);
            }
            HostEvent::Panicked(module) => self.panicked(module, phases),
            HostEvent::HostStops(_) => self.host_stops(phases),
            // The outcome of a module asked on again since its fall: the switch-on is taken up
            // again with this preparation, and the fall forgotten.
            HostEvent::Blocked { module, by } => {
                self.blocked[module] = by.capability;
                self.fall[module] = None;
            }
            HostEvent::Prepared(module) => self.fall[module] = None,
            HostEvent::PreparationPosted(_)
            | HostEvent::Unblocked(_)
            | HostEvent::ModuleDropped(_) => {}
            HostEvent::AskedByHost(_) | HostEvent::LaunchCancelled(_) => {
                panic!("no battery plays the launch: {event:?}")
            }
        }
    }

    /// Rule 13: a request refused before it was deposited or applied, with `code`.
    fn refused(&mut self, invocation: u64, kind: SwitchKind, code: u64) {
        self.say(
            invocation,
            kind,
            (SwitchDecision::Failed, code, false),
            Vec::new(),
            0,
        );
    }

    /// Rule 15: a request applied.
    fn apply(&mut self, invocation: u64, request: SwitchRequest, phases: &[RulePhase]) {
        let x = usize::try_from(request.module).unwrap_or(usize::MAX);
        match request.kind {
            SwitchKind::Enable => self.enable(invocation, x, request.admin, phases),
            kind @ (SwitchKind::Disable | SwitchKind::DisableCascade) => {
                self.disable(invocation, x, kind, request.admin, phases);
            }
            SwitchKind::Reopen => self.refused(invocation, request.kind, CODES.unavailable),
        }
    }
}

/// A letter of a suite of the exhaustive test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Letter {
    /// A command deposits a request for the module at its place.
    Ask {
        module: usize,
        kind: SwitchKind,
        admin: bool,
    },
    /// The host plays a pass.
    Pass,
    /// The oldest preparation in flight comes: prepared, fallen or blocked; a pass follows.
    Prepared,
    Fell,
    BlockedOutcome,
    /// The first module blocked asks its service; a pass follows.
    Unblocked,
    /// The module at its place panics, if it runs, for the next pass.
    Panic(usize),
    /// The host stops.
    HostStop,
    /// The host is dropped without its stop.
    Drop,
}

/// A module of the test, as the host holds it: its phase and the number of its preparation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Held {
    phase: RulePhase,
    preparation: u32,
}

/// The host of the test.
#[derive(Clone)]
pub(super) struct TestHost {
    rules: SwitchRules,
    reference: Reference,
    held: Vec<Held>,
    requires: Vec<Vec<usize>>,
    /// The requests deposited and not taken: place, invocation, word.
    queue: VecDeque<(u32, u64, u64)>,
    free: Vec<u32>,
    in_flight: VecDeque<(usize, u32)>,
    service: Vec<bool>,
    panic: Vec<bool>,
    closed: bool,
    next_invocation: u64,
    /// The decider's answers, by invocation, and the targets of the requests not answered.
    said: BTreeMap<u64, Said>,
    asked: BTreeMap<u64, (usize, Direction)>,
    /// The published state, as the changes the decider gives say it (I2).
    table: Vec<StateByte>,
    /// Whether the demand of each module was last changed by a command that withdrew it.
    withdrawn_by_command: Vec<bool>,
    /// Whether an event withdrew the demand of each module while it prepared, its preparation
    /// not ended since: the fall it keeps from before a command.
    fell_preparing: Vec<bool>,
    out: Buffers,
    /// The letters played since the host was made, its start included: what a failed check
    /// says, so that the suite that found it reads at once.
    played: Vec<Letter>,
    /// The room of the buffers of `out` at birth (11).
    room: [usize; 6],
}

/// The buffers of the entries of the host of the test. A clone makes them again with their
/// room, as the host makes them once at its birth: the clone of a `Vec` keeps its length, not
/// its room, and what an entry left in them is never read by the next.
struct Buffers(Effects);

impl Clone for Buffers {
    fn clone(&self) -> Self {
        Self(Effects::with_room(
            self.0.answers.capacity(),
            self.0.touched.len(),
        ))
    }
}

impl core::ops::Deref for Buffers {
    type Target = Effects;

    fn deref(&self) -> &Effects {
        &self.0
    }
}

impl core::ops::DerefMut for Buffers {
    fn deref_mut(&mut self) -> &mut Effects {
        &mut self.0
    }
}

/// The room of each buffer of `out`.
fn room_of(out: &Effects) -> [usize; 6] {
    [
        out.answers.capacity(),
        out.failed_starts.capacity(),
        out.wanted.capacity(),
        out.acts.capacity(),
        out.changed.capacity(),
        out.touched_list.capacity(),
    ]
}

/// Fixed (test): the most passes and outcomes the rest takes before the test says it never
/// comes.
const REST_STEPS: usize = 256;

impl TestHost {
    /// A host of the modules linked by `requires`, each needing `admin` as `needs_admin`
    /// says, `bound` requests of one sense per module, `fault` posed in its decider.
    pub(super) fn new(
        requires: &[Vec<usize>],
        needs_admin: &[bool],
        bound: u32,
        fault: Option<RuleFault>,
    ) -> Self {
        let count = requires.len();
        let links: Vec<(Vec<usize>, Vec<usize>)> = (0..count)
            .map(|at| {
                let by = (0..count)
                    .filter(|&other| requires[other].contains(&at))
                    .collect();
                (requires[at].clone(), by)
            })
            .collect();
        // The commands take the first 2 × N × k places; the last N are kept for the reopening.
        let for_commands = 2 * count * usize::try_from(bound).unwrap_or(usize::MAX);
        let places = for_commands + count;
        let mut rules = SwitchRules::new(&links, needs_admin, places, bound, CODES);
        if let Some(fault) = fault {
            rules = rules.with_fault(fault);
        }
        let out = Buffers(Effects::with_room(places, count));
        let room = room_of(&out);
        Self {
            rules,
            reference: Reference {
                requires: requires.to_vec(),
                needs_admin: needs_admin.to_vec(),
                bound: usize::try_from(bound).unwrap_or(usize::MAX),
                demand: vec![false; count],
                fall: vec![None; count],
                imposed: vec![None; count],
                blocked: vec![0; count],
                waiting: Vec::new(),
                answers: BTreeMap::new(),
                acts: Vec::new(),
            },
            held: vec![
                Held {
                    phase: RulePhase::Off,
                    preparation: 0,
                };
                count
            ],
            requires: requires.to_vec(),
            queue: VecDeque::new(),
            free: (0..u32::try_from(for_commands).unwrap_or(u32::MAX))
                .rev()
                .collect(),
            in_flight: VecDeque::new(),
            service: vec![false; count],
            panic: vec![false; count],
            closed: false,
            next_invocation: 1,
            said: BTreeMap::new(),
            asked: BTreeMap::new(),
            table: vec![StateByte::Off; count],
            withdrawn_by_command: vec![false; count],
            fell_preparing: vec![false; count],
            out,
            played: Vec::new(),
            room,
        }
    }

    /// The phases the host holds.
    fn phases(&self) -> Vec<RulePhase> {
        self.held.iter().map(|held| held.phase).collect()
    }

    /// Plays `letter`.
    pub(super) fn play(&mut self, letter: Letter) {
        self.played.push(letter);
        match letter {
            Letter::Ask {
                module,
                kind,
                admin,
            } => self.ask(module, kind, admin),
            Letter::Pass => self.pass(),
            Letter::Prepared => self.outcome(Outcome::Prepared),
            Letter::Fell => self.outcome(Outcome::Fell),
            Letter::BlockedOutcome => self.outcome(Outcome::Blocked),
            Letter::Unblocked => {
                if let Some(module) =
                    (0..self.held.len()).find(|&at| self.held[at].phase == RulePhase::Blocked)
                {
                    self.service[module] = true;
                    self.pass();
                }
            }
            Letter::Panic(module) => {
                if self.held[module].phase == RulePhase::On {
                    self.panic[module] = true;
                }
            }
            Letter::HostStop => self.host_stop(),
            Letter::Drop => self.drop_host(),
        }
    }

    /// The host is dropped without its stop: its queue closed, each request deposited refused,
    /// then each module dropped, in the reverse order of the sort.
    fn drop_host(&mut self) {
        self.closed = true;
        while let Some((place, invocation, word)) = self.queue.pop_front() {
            let kind = SwitchRequest::of_word(word).kind;
            self.reference.refused(invocation, kind, CODES.host_stopped);
            self.rules
                .refuse_stopped(place, invocation, word, &mut self.out);
            self.carry_out();
        }
        for module in (0..self.held.len()).rev() {
            let ran = self.held[module].phase == RulePhase::On;
            self.held[module].phase = RulePhase::Off;
            self.reference.dropped(module, ran);
            self.tell(HostEvent::ModuleDropped(module));
        }
    }

    /// A command deposits its request; refused at once once the host is closed.
    fn ask(&mut self, module: usize, kind: SwitchKind, admin: bool) {
        let invocation = self.next_invocation;
        self.next_invocation += 1;
        if self.closed {
            self.refused_by_command(invocation, kind, CODES.host_stopped);
            return;
        }
        let Some(place) = self.free.pop() else {
            self.refused_by_command(invocation, kind, CODES.switches_busy);
            return;
        };
        let word = SwitchRequest {
            module: u32::try_from(module).unwrap_or(u32::MAX),
            kind,
            admin,
        }
        .word();
        self.queue.push_back((place, invocation, word));
        self.asked.insert(invocation, (module, kind.sense()));
    }

    /// A request refused by its command, before any deposit: both say it.
    fn refused_by_command(&mut self, invocation: u64, kind: SwitchKind, code: u64) {
        self.reference.refused(invocation, kind, code);
        let said = Said {
            kind,
            decision: SwitchDecision::Failed,
            code,
            unchanged: false,
            named: Vec::new(),
            capability: 0,
            reason: (0, false),
        };
        assert!(
            self.said.insert(invocation, said).is_none(),
            "a request is never answered twice: {invocation}, after {:?}",
            self.played
        );
    }

    /// Carries out what the decider gave: the acts compared to those the reference decided for
    /// the same entry (I12), the answers (I1 at each), the published state, the acts in order,
    /// each told back. Then the checks of a step.
    fn carry_out(&mut self) {
        self.check_order();
        let decided = core::mem::take(&mut self.reference.acts);
        assert_eq!(
            self.out.acts, decided,
            "the acts are those of the reference, after {:?}",
            self.played
        );
        let answers = core::mem::take(&mut self.out.answers);
        for answered in &answers {
            self.answered(answered.place, answered.invocation, answered.head);
        }
        self.out.answers = answers;
        for &module in &self.out.changed {
            self.table[module] = self.rules.published(module);
        }
        let acts: Vec<Act> = self.out.acts.clone();
        for act in acts {
            let event = match act {
                Act::Stop(module) => {
                    self.held[module].phase = RulePhase::Off;
                    HostEvent::Stopped(module)
                }
                Act::EndUnstarted(module) => {
                    self.held[module].phase = RulePhase::Off;
                    HostEvent::EndedUnstarted(module)
                }
                Act::LeavePreparation(module) => {
                    self.held[module].phase = RulePhase::Off;
                    self.held[module].preparation += 1;
                    HostEvent::PreparationLeft(module)
                }
                Act::TearDown(module) => {
                    self.held[module].phase = RulePhase::Off;
                    HostEvent::TornDown(module)
                }
            };
            self.tell(event);
        }
        self.check_steps();
    }

    /// Tells the decider `event`, and the reference what it means for it.
    fn tell(&mut self, event: HostEvent) {
        let phases = self.phases();
        self.reference.event(event, &phases);
        let before = self.demands();
        self.rules.event(event, &mut self.out);
        self.entered(&before, false);
        self.carry_out();
    }

    /// One answer of the decider: I1.
    fn answered(&mut self, place: u32, invocation: u64, head: OutcomeHead) {
        let bits = self.rules.named(place);
        let named = (0..self.held.len())
            .filter(|&at| {
                bits.get(at / 64)
                    .is_some_and(|word| word & (1 << (at % 64)) != 0)
            })
            .collect();
        let said = Said {
            kind: head.kind,
            decision: head.decision,
            code: head.code,
            unchanged: head.unchanged,
            named,
            capability: head.capability,
            reason: (head.reason, head.reason_not_kept),
        };
        assert!(
            self.said.insert(invocation, said).is_none(),
            "a request is never answered twice: {invocation}, after {:?}",
            self.played
        );
        self.asked.remove(&invocation);
        self.free.push(place);
    }

    /// The demand of each module, as the host reads it.
    fn demands(&self) -> Vec<bool> {
        (0..self.held.len())
            .map(|module| self.rules.asked(module))
            .collect()
    }

    /// After an entry, the demands of `before` read by the host before it, `by_command` when it
    /// applied a request: (9), every module whose demand changed is in the list the entry
    /// gives (`wanted`); and the host notes which modules a command asked off last, and which
    /// an event asked off while they prepared.
    fn entered(&mut self, before: &[bool], by_command: bool) {
        for (module, &was) in before.iter().enumerate() {
            let now = self.rules.asked(module);
            assert!(
                was == now || self.out.wanted.contains(&module),
                "every demand changed is said: {module}, after {:?}",
                self.played
            );
            let preparing = self.held[module].phase == RulePhase::Preparing;
            if was != now {
                self.withdrawn_by_command[module] = by_command && !now;
                if !by_command && !now && preparing {
                    self.fell_preparing[module] = true;
                }
            }
            if !preparing {
                self.fell_preparing[module] = false;
            }
        }
    }

    /// At each entry: its acts, and the switch-ons it ends that the host says, go by
    /// decreasing rank: a dependent ends before what it requires.
    fn check_order(&self) {
        let module_of = |act: &Act| match *act {
            Act::Stop(module)
            | Act::EndUnstarted(module)
            | Act::LeavePreparation(module)
            | Act::TearDown(module) => module,
        };
        let acts: Vec<usize> = self.out.acts.iter().map(module_of).collect();
        let failed: Vec<usize> = self.out.failed_starts.iter().map(|it| it.module).collect();
        for ranks in [&acts, &failed] {
            assert!(
                ranks.windows(2).all(|pair| pair[0] > pair[1]),
                "ends go in the reverse order: {ranks:?}, after {:?}",
                self.played
            );
        }
    }

    /// At each step: D — seen here when the decider's own assertion is not compiled —, then
    /// I6.
    fn check_steps(&self) {
        assert!(
            self.rules.demands_hold(),
            "a module asked on has its requirements asked on, seen by the test, after {:?}",
            self.played
        );
        for (at, held) in self.held.iter().enumerate() {
            if held.phase == RulePhase::On {
                assert!(
                    self.requires[at]
                        .iter()
                        .all(|&required| self.held[required].phase == RulePhase::On),
                    "no module runs without its requirements: {at}, after {:?}",
                    self.played
                );
            }
        }
        for module in 0..self.held.len() {
            // I4 at each step: the host chooses an outcome kept or dropped by the decider's
            // demand, which the reference must share for the outcome to mean the same to both.
            assert_eq!(
                self.rules.asked(module),
                self.reference.demand[module],
                "the demands are those of the reference, at a step: {module}, after {:?}",
                self.played
            );
            // (2) I2 at each step: the table the changes said keep is the state published.
            assert_eq!(
                self.table[module],
                self.rules.published(module),
                "the state published is the state, at a step: {module}, after {:?}",
                self.played
            );
            // (1) I2′: the state published is the one the reference computes from its own
            // state — save a module keeping a fall whose preparation the stop of the host
            // leaves, before its act: whether it shows the fall or the stop, the text does not
            // say. And, without the reference, a module a command asked off last is never
            // shown starting nor on — save for a fall it kept from before the command, which a
            // cascade from a requirement leaves shown, no switch-off waiting on it.
            let published = self.rules.published(module);
            if self.reference.imposed[module].is_none() || self.reference.fall[module].is_none() {
                assert_eq!(
                    published,
                    self.reference.published(module, self.held[module].phase),
                    "the state published is that of the reference: {module}, after {:?}",
                    self.played
                );
            }
            assert!(
                !self.withdrawn_by_command[module]
                    || self.fell_preparing[module]
                    || !matches!(published, StateByte::Starting | StateByte::On),
                "a module asked off by a command is never shown starting: {module}, after {:?}",
                self.played
            );
            // (7) The phase the decider keeps is the one the host holds.
            assert_eq!(
                self.rules.phase(module),
                self.held[module].phase,
                "the phases are the host's: {module}, after {:?}",
                self.played
            );
        }
        // I12: the stops and the starts due are those of the reference.
        let phases = self.phases();
        let mut stops = Vec::new();
        let mut below = self.held.len();
        while let Some(module) = self.rules.next_stop(below) {
            stops.push(module);
            below = module;
        }
        assert_eq!(
            stops,
            self.reference.stops_due(&phases),
            "the stops due are those of the reference, after {:?}",
            self.played
        );
        let mut starts = Vec::new();
        let mut from = 0;
        while let Some((module, start)) = self.rules.next_start(from) {
            starts.push((module, start));
            from = module + 1;
        }
        assert_eq!(
            starts,
            self.reference.starts_due(&phases),
            "the starts due are those of the reference, after {:?}",
            self.played
        );
        // (11) No buffer of an entry grows.
        assert_eq!(
            room_of(&self.out),
            self.room,
            "no buffer grows, after {:?}",
            self.played
        );
        // S: a request applied and not answered waits on its module, whose list holds the sense
        // of its demand alone — save a module whose imposed end waits for its act.
        for (&invocation, &(target, sense)) in &self.asked {
            let queued = self.queue.iter().any(|&(_, it, _)| it == invocation);
            if queued || self.rules.ending(target).is_some() {
                continue;
            }
            let demand = if self.rules.asked(target) {
                Direction::On
            } else {
                Direction::Off
            };
            assert!(
                sense == demand,
                "a list holds one sense, seen by the test: {invocation} on {target}, after {:?}",
                self.played
            );
        }
    }

    /// The requests deposited, applied in the order of the queue.
    fn take_queue(&mut self) {
        while let Some((place, invocation, word)) = self.queue.pop_front() {
            let phases = self.phases();
            self.reference
                .apply(invocation, SwitchRequest::of_word(word), &phases);
            let before = self.demands();
            self.rules.apply(place, invocation, word, &mut self.out);
            self.entered(&before, true);
            self.carry_out();
        }
    }

    /// One pass of the host, whose budget holds one act — a stop or an installation.
    fn pass(&mut self) {
        if self.closed {
            return;
        }
        self.take_queue();
        for module in 0..self.held.len() {
            if core::mem::take(&mut self.panic[module]) && self.held[module].phase == RulePhase::On
            {
                self.tell(HostEvent::Panicked(module));
            }
        }
        let mut budget = 1;
        let mut below = self.held.len();
        while let Some(module) = self.rules.next_stop(below) {
            below = module;
            match self.held[module].phase {
                RulePhase::On => {
                    if budget == 0 {
                        return;
                    }
                    budget -= 1;
                    self.held[module].phase = RulePhase::Off;
                    self.tell(HostEvent::Stopped(module));
                }
                _ => {
                    self.held[module].phase = RulePhase::Off;
                    self.tell(HostEvent::EndedUnstarted(module));
                }
            }
        }
        let mut from = 0;
        while let Some((module, start)) = self.rules.next_start(from) {
            from = module + 1;
            match start {
                Start::Prepare => {
                    self.post(module);
                    self.tell(HostEvent::PreparationPosted(module));
                }
                Start::Install => {
                    if budget == 0 {
                        return;
                    }
                    budget -= 1;
                    self.held[module].phase = RulePhase::On;
                    self.tell(HostEvent::Installed(module));
                }
            }
        }
        for module in 0..self.held.len() {
            if core::mem::take(&mut self.service[module])
                && self.held[module].phase == RulePhase::Blocked
                && self.rules.asked(module)
            {
                self.post(module);
                self.tell(HostEvent::Unblocked(module));
            }
        }
    }

    /// Posts the preparation of `module`.
    fn post(&mut self, module: usize) {
        self.held[module].phase = RulePhase::Preparing;
        self.held[module].preparation += 1;
        self.in_flight
            .push_back((module, self.held[module].preparation));
    }

    /// The outcome of the oldest preparation in flight comes, then a pass.
    fn outcome(&mut self, outcome: Outcome) {
        let Some((module, preparation)) = self.in_flight.pop_front() else {
            return;
        };
        let held = self.held[module];
        if held.phase != RulePhase::Preparing || held.preparation != preparation {
            // Left, or of a life that ended: it drops without a word.
            self.pass();
            return;
        }
        if !self.rules.asked(module) {
            self.held[module].phase = RulePhase::Off;
            self.tell(HostEvent::PreparationEnded(module));
        } else {
            match outcome {
                Outcome::Prepared => {
                    self.held[module].phase = RulePhase::Prepared;
                    self.tell(HostEvent::Prepared(module));
                }
                Outcome::Fell => {
                    self.held[module].phase = RulePhase::Off;
                    self.tell(HostEvent::Fell { module, code: FELL });
                }
                Outcome::Blocked => {
                    self.held[module].phase = RulePhase::Blocked;
                    let by = BlockedBy {
                        capability: MISSED,
                        reason: REASON,
                        not_kept: false,
                    };
                    self.tell(HostEvent::Blocked { module, by });
                }
            }
        }
        self.pass();
    }

    /// The host stops: the requests deposited applied, then every module ended.
    fn host_stop(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.take_queue();
        self.tell(HostEvent::HostStops(ChangeCause::HostStop));
    }

    /// Whether the host has work: a request, a panic, a stop or a start due, a service asked.
    fn has_work(&self) -> bool {
        !self.closed
            && (!self.queue.is_empty()
                || self.panic.iter().any(|&marked| marked)
                || self.rules.next_stop(self.held.len()).is_some()
                || self.rules.next_start(0).is_some()
                || self.service.iter().any(|&asked| asked))
    }

    /// Passes and prepared outcomes until the rest (a module blocked stays blocked), then I3,
    /// I2, I4, I5.
    pub(super) fn rest_and_check(&mut self) {
        let mut steps = 0;
        loop {
            steps += 1;
            assert!(
                steps < REST_STEPS,
                "nothing waits for ever: the rest never comes, after {:?}",
                self.played
            );
            if self.has_work() {
                self.pass();
            } else if !self.in_flight.is_empty() {
                self.outcome(Outcome::Prepared);
            } else {
                break;
            }
        }
        self.check_rest();
    }

    /// Whether `module` or a requirement of it at any depth is blocked.
    fn behind_blocked(&self, module: usize) -> bool {
        let mut stack = vec![module];
        while let Some(at) = stack.pop() {
            if self.held[at].phase == RulePhase::Blocked {
                return true;
            }
            stack.extend(self.requires[at].iter().copied());
        }
        false
    }

    /// At rest: I3, I2, I4, I5.
    fn check_rest(&self) {
        let played = &self.played;
        assert!(
            self.queue.is_empty(),
            "nothing waits for ever: a request is still queued, after {played:?}"
        );
        for (&invocation, &(target, _)) in &self.asked {
            assert!(
                !self.closed && self.behind_blocked(target),
                "nothing waits for ever: {invocation} has no answer, after {played:?}"
            );
        }
        for module in 0..self.held.len() {
            assert!(
                !self.rules.has_waiting(module) || self.behind_blocked(module),
                "nothing waits for ever: a list waits on {module}, after {played:?}"
            );
        }
        for module in 0..self.held.len() {
            assert_eq!(
                self.table[module],
                self.rules.published(module),
                "the state published is the state: {module}, after {played:?}"
            );
            // (1) At rest, save a module blocked or what waits behind it, a module is shown on
            // or off.
            assert!(
                self.behind_blocked(module)
                    || matches!(self.rules.published(module), StateByte::On | StateByte::Off),
                "at rest a module is shown on or off: {module}, after {played:?}"
            );
        }
        for module in 0..self.held.len() {
            assert_eq!(
                self.rules.asked(module),
                self.reference.demand[module],
                "the demands are those of the reference: {module}, after {played:?}"
            );
            // (8) At rest, a module the reference does not ask on is off at the host.
            assert!(
                self.reference.demand[module] || self.held[module].phase == RulePhase::Off,
                "at rest a module asked off is off: {module}, after {played:?}"
            );
        }
        assert_eq!(
            self.said, self.reference.answers,
            "each answer is that of the reference, after {played:?}"
        );
    }
}

/// An outcome of a preparation, in the test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Prepared,
    Fell,
    Blocked,
}
