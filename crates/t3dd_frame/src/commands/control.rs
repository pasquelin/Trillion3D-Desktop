//! The cell of control of a track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` and
//! `006-multijoueur-par-defaut.md` `003-graphe-d-un-pas.md` A14.121, `003-graphe-d-un-pas.md` A17.149 to 156): what
//! the conductor tells the handlers of `frame.pause`, `frame.step` and `frame.resume` of the track,
//! and what they leave it. It lives in the lot of the track (`TrackLot::control`), moved with it;
//! node 1 lends it to the handlers of its boundary (`BoundaryInput::owner_state`), which find it by
//! its type. Nothing in the world: the fingerprint a pair compares and what a predicting track
//! copies never see it.
//!
//! A step that plays no command pays one test of a flag already in a register (`played`, which
//! node 1 computes for the sleep); a step that plays one, one more test of the `Option` of the
//! order. The conductor reads the cell only from a lot that ended by `Ended`, which it already
//! tells from a lot that ran out; it writes the view only when it changes.

use t3dd_base::{ErrorCode, TickIndex, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::{CommandError, HeldCall, InvocationId};

use crate::track::{GROUP_TRACKS, GroupId, PerMember};

/// Fixed (structure): the answers of `frame.*` a track holds at once
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A17.156 (a)):
/// a control under way, and the pause or the resume that stops it. The table of decisions
/// never admits a third: a third call is refused `frame.control_in_progress`. The loop opens the
/// table of the commands of each track with this many places held.
pub const LOOP_HELD_PLACES: usize = 2;

/// What the conductor knows of a track that a handler of its boundary judges on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ControlState {
    /// It plays its steps when they are due, or sleeps: a call wakes it first.
    #[default]
    Playing,
    /// It plays no step; it has played up to `at − 1` and has not opened `at`.
    Paused {
        /// The first step it has not played.
        at: TickIndex,
    },
    /// It plays the steps a `frame.step` asked, up to `until − 1`, and pauses at `until`.
    Stepping {
        /// The step it pauses at.
        until: TickIndex,
    },
}

/// What the conductor writes in the cell for the handlers, only when it changes: exact for
/// what depends on the track alone (`003-graphe-d-un-pas.md` A17.149).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ControlView {
    /// Whether it plays, pauses or plays the steps of a `frame.step`.
    pub state: ControlState,
    /// Whether it is in a group: a group is judged by the conductor, never by a handler.
    pub grouped: bool,
    /// Whether the steps it plays are those of a `frame.idle.check`: node 10 watches them as
    /// `frame.idle.verify` does, and notes what it finds in the cell.
    pub idle_check: bool,
    /// The code of the refusal of its graph of steps, its slot empty: the track, paused, cannot
    /// play until the scheduler takes a graph, and a call that asks it to play says so.
    pub refused: Option<ErrorCode>,
    /// Whether the lot of service that plays its calls, its slot of steps empty, brings a graph of
    /// steps, or follows one that failed: a resume holds its answer, which the conductor gives
    /// once that lot is back, the graph installed or refused, the lot failed or not.
    pub served: bool,
    /// The tracks that predict (`frame.resim.enable`), this one among them when it does: what
    /// shares the bound of the memory of their windows.
    #[cfg(feature = "rollback")]
    pub predicting: u32,
}

/// What a command asks of the track.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ControlAsk {
    /// Stop at the step of this boundary.
    Pause,
    /// Play this many steps from the pause, then pause again.
    Step {
        /// The steps to play.
        steps: u64,
    },
    /// Play again from the pause, or stop the steps of a `frame.step`.
    Resume,
    /// Play this many steps from the pause, watching each one the sleep would skip, then
    /// pause again (`frame.idle.check`).
    IdleCheck {
        /// The steps to play.
        ticks: u64,
    },
}

/// The order a handler leaves in the cell, with the receipt of the call whose answer it holds,
/// if it holds one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ControlOrder {
    /// What it asks.
    pub ask: ControlAsk,
    /// The receipt of the answer held, to be given back by node 1 once the order ends.
    pub held: Option<HeldCall>,
    /// What a refusal for a control already under way advises to wait, read at the boundary
    /// (`command.busy_retry_permille`): the conductor, which judges a group, has no registry.
    pub retry_after_ms: u64,
    /// `frame.command.hold_stall_ms` as the boundary read it: how long a control this order
    /// begins may wait for what will not come before it ends `frame.control_stalled`.
    pub stall_after_ms: u64,
    /// The call that asked it, the null invocation for none: what `frame.paused` says of
    /// whoever paused the track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A17.161 (b)).
    pub by: InvocationId,
}

/// The step each track of a group is paused at, or played from, in the order of the group: a
/// fixed table, never allocated.
pub(crate) type MemberSteps = PerMember<(TrackId, TickIndex)>;

/// How a control the conductor ended answers: the end node 1 gives back.
#[derive(Clone, Debug)]
pub enum ControlEnd {
    /// A `frame.step` ended: its steps played, the last of them, and whether a pause or a
    /// resume stopped it before its last step.
    Stepped {
        /// The steps it played.
        steps_played: u64,
        /// The last step it played; none when it played none.
        last_tick: Option<TickIndex>,
        /// Whether a pause or a resume stopped it first.
        cut_short: bool,
        /// The steps the tracks of a group were paused at before they were realigned; empty
        /// when they were aligned
        /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md`
        /// A19.177).
        realigned_from: MemberSteps,
    },
    /// A `frame.pause` of a track of a group ended: the group is paused.
    Paused {
        /// The step the track that received the call is paused at.
        paused_at: TickIndex,
        /// Whether the group was paused already.
        unchanged: bool,
        /// The group.
        group: GroupId,
        /// The step each track of the group is paused at.
        members: MemberSteps,
    },
    /// A `frame.resume` of a track of a group, or judged on the return of its lot
    /// (`ControlView::served`), ended: the group or the track plays.
    Resumed {
        /// The step the track that received the call plays again from.
        resumed_at: TickIndex,
        /// Whether the group played already.
        unchanged: bool,
        /// As for `Stepped`.
        realigned_from: MemberSteps,
    },
    /// A `frame.idle.check` ended: its steps played, and whether a pause or a resume stopped it
    /// before its last step. What it found is in the cell (`IdleRecord`).
    IdleChecked {
        /// The steps it played.
        ticks_played: u64,
        /// Whether a pause or a resume stopped it first.
        cut_short: bool,
    },
    /// A `frame.resim.run` or a `frame.rollback.replay` ended: the steps it played again.
    #[cfg(feature = "rollback")]
    PlayedAgain(crate::resim::PlayedAgain),
    /// The control failed: its error.
    Failed(CommandError),
    /// The control failed, with what node 1 says in the details of its error, built there, on
    /// a worker, in the lot without a step
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A69.14 (c),
    /// `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`
    /// §3.5.3): the conductor posts the facts, never a text.
    FailedWith(ControlFailure),
}

/// What a track of a group waited for when its control stalled
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` A17.155 (c)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Waited {
    /// Nothing: it was paused already.
    Paused,
    /// A place in its ring.
    Place,
    /// A beat of the external source.
    Beat,
    /// An image of the phase master.
    Image,
    /// Its graph of steps, its slot empty while its mode of authority changes.
    Graph,
}

impl Waited {
    /// The text form.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Paused => "paused",
            Self::Place => "place",
            Self::Beat => "beat",
            Self::Image => "image",
            Self::Graph => "graph",
        }
    }
}

/// A track of a control that failed: the step it is paused at, and, for a stall, what it
/// waited for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct MemberFact {
    /// The track.
    pub track: TrackId,
    /// The step it is paused at.
    pub paused_at: TickIndex,
    /// What it waited for, for a stall.
    pub waited: Option<Waited>,
}

/// The tracks of a control that failed, in the order of the group: a fixed table.
pub(crate) type MemberFacts = PerMember<MemberFact>;

/// The facts of a control of one track: `member` alone.
pub(crate) fn alone(member: MemberFact) -> MemberFacts {
    let mut members = MemberFacts::default();
    // One track: always room.
    let _ = members.push(member);
    members
}

/// What stopped a track under a control, with the code its answer gives in `fault`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Fault {
    /// One of its lots failed.
    Lot(ErrorCode),
    /// The scheduler refused the graph of steps of its new mode of authority.
    Graph(ErrorCode),
}

/// Why a control failed, with every value its error gives in its details: posted by the
/// conductor without a text nor an allocation, made an error by node 1 (`error`).
#[derive(Clone, Debug)]
pub(crate) enum ControlFailure {
    /// A lot of `track` failed at `tick`, or the scheduler refused its graph of steps
    /// (`frame.control_lot_failed`).
    LotFailed {
        /// The track stopped.
        track: TrackId,
        /// The step of the fault.
        tick: TickIndex,
        /// The code of the fault; none for a lot ended inside a step without one.
        fault: Option<Fault>,
        /// The step each track is paused at.
        members: MemberFacts,
        /// For a `frame.step` or a `frame.idle.check`, the steps it played.
        steps_played: Option<u64>,
    },
    /// The control of `track` waited `stall_after_ms` for what will not come
    /// (`frame.control_stalled`).
    Stalled {
        /// The track that received the call.
        track: TrackId,
        /// `frame.command.hold_stall_ms` as the control read it.
        stall_after_ms: u64,
        /// The step each track is paused at, and what it waited for.
        members: MemberFacts,
        /// For a `frame.step` or a `frame.idle.check`, the steps it played.
        steps_played: Option<u64>,
    },
    /// A pause, the call `by`, kept the group of `track` paused (`frame.control_superseded`).
    Superseded {
        /// The track that received the call superseded.
        track: TrackId,
        /// The pause that superseded it.
        by: InvocationId,
    },
}

/// Fixed (format): the names of the details of each track of a group, at its rank: its number,
/// its step of pause, what it waited for. As many as a group has tracks.
const MEMBER_DETAILS: [(&str, &str, &str); GROUP_TRACKS] = [
    ("member_0_track", "member_0_paused_at", "member_0_waited"),
    ("member_1_track", "member_1_paused_at", "member_1_waited"),
];

/// Fixed (format): the most details a failure gives: four of its own (the track, the step or
/// the wait, the fault, the steps played) and three for each track of its group.
const FAILURE_DETAILS_MOST: usize = 4 + 3 * GROUP_TRACKS;

impl ControlFailure {
    /// The error of the failure, its text and its details built: called by node 1, on a worker,
    /// in a lot without a step, where the lists of the answers of a group are already written
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` A66.10);
    /// never in a step nor on the thread of the conductor.
    pub(crate) fn error(&self) -> CommandError {
        use t3dd_base::BuiltDetail::{Text, Unsigned};
        let mut details = Vec::with_capacity(FAILURE_DETAILS_MOST);
        let (code, template, text) = match self {
            Self::LotFailed {
                track,
                tick,
                fault,
                members,
                steps_played,
            } => {
                details.push(("track", Unsigned(u64::from(track.to_raw()))));
                details.push(("tick", Unsigned(tick.0)));
                if let Some(Fault::Lot(code) | Fault::Graph(code)) = fault {
                    details.push(("fault", Text(code.as_str().to_owned())));
                }
                push_members(&mut details, members, *steps_played);
                (
                    codes::CONTROL_LOT_FAILED,
                    &errors::BUILT_TEXT,
                    match fault {
                        Some(Fault::Graph(_)) => format!(
                            "the scheduler refused the graph of steps of the new mode of authority of the \
                             track {}: the track is paused at step {} until a graph is in place",
                            track.to_raw(),
                            tick.0
                        ),
                        Some(Fault::Lot(_)) | None => format!(
                            "a lot of the track {} failed at step {}: the track is paused there",
                            track.to_raw(),
                            tick.0
                        ),
                    },
                )
            }
            Self::Stalled {
                track,
                stall_after_ms,
                members,
                steps_played,
            } => {
                details.push(("track", Unsigned(u64::from(track.to_raw()))));
                details.push(("stall_after_ms", Unsigned(*stall_after_ms)));
                push_members(&mut details, members, *steps_played);
                (
                    codes::CONTROL_STALLED,
                    &errors::STALLED,
                    format!(
                        "the control of the track {} waited {stall_after_ms} ms for an image, a beat, a place or a graph of steps that does not come: its tracks are paused where they are",
                        track.to_raw()
                    ),
                )
            }
            Self::Superseded { track, by } => {
                details.push(("track", Unsigned(u64::from(track.to_raw()))));
                details.push(("superseded_by", Text(by.to_string())));
                (
                    codes::CONTROL_SUPERSEDED,
                    &errors::BUILT_TEXT,
                    format!(
                        "the pause {by} came during the control of the track {}: the group stays paused",
                        track.to_raw()
                    ),
                )
            }
        };
        CommandError::built(code, template, text, details)
    }
}

/// The details of each track of `members`, at its rank, then the steps played, if any.
fn push_members(
    details: &mut Vec<(&'static str, t3dd_base::BuiltDetail)>,
    members: &MemberFacts,
    steps_played: Option<u64>,
) {
    use t3dd_base::BuiltDetail::{Text, Unsigned};
    for (member, (track, paused_at, waited)) in members.iter().zip(MEMBER_DETAILS) {
        details.push((track, Unsigned(u64::from(member.track.to_raw()))));
        details.push((paused_at, Unsigned(member.paused_at.0)));
        if let Some(what) = member.waited {
            details.push((waited, Text(what.as_str().to_owned())));
        }
    }
    if let Some(steps) = steps_played {
        details.push(("steps_played", Unsigned(steps)));
    }
}

/// What wrote in a step the sleep would have skipped, as `frame.idle.check` says it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IdleWriter {
    /// A system, by its name.
    System(&'static str),
    /// No system: the structure changed (an entity made or removed, a component added or
    /// taken away).
    Structure,
    /// No system: an event was ranged.
    Event,
    /// No system: a resource of an exclusive node was written.
    ExclusiveResource,
}

/// Fixed (structure): the writers without a system `IdleWriter` names, beside the systems of a
/// graph, in the room of an `IdleRecord`.
pub(crate) const UNNAMED_WRITERS: u32 = 3;

/// What the steps of a `frame.idle.check` found, kept in the cell of the track: the first step
/// the sleep would have skipped, and each writer of a step it would have skipped, once, at its
/// first such step. Its room is reserved when a graph of steps is installed for the track, for
/// each node of the graph and each writer without a system: never grown during a step.
#[derive(Debug, Default)]
pub(crate) struct IdleRecord {
    /// The first step the sleep would have skipped.
    pub(crate) would_sleep_from: Option<TickIndex>,
    /// Each writer found, with the first step it wrote in that the sleep would have skipped.
    pub(crate) writers: Vec<(IdleWriter, TickIndex)>,
}

impl IdleRecord {
    /// Room for the writers of a graph of `nodes` nodes, taken off the steps.
    pub(crate) fn reserve(&mut self, nodes: u32) {
        let room = usize::try_from(nodes.saturating_add(UNNAMED_WRITERS)).unwrap_or(usize::MAX);
        self.writers
            .reserve(room.saturating_sub(self.writers.len()));
    }

    /// The step `tick` would have been skipped: kept if it is the first.
    #[inline]
    pub(crate) fn would_sleep_at(&mut self, tick: TickIndex) {
        self.would_sleep_from.get_or_insert(tick);
    }

    /// `writer` wrote in the step `tick`, which the sleep would have skipped: kept if it is its
    /// first, and while the room reserved holds it.
    pub(crate) fn wrote(&mut self, writer: IdleWriter, tick: TickIndex) {
        if self.writers.len() < self.writers.capacity()
            && !self.writers.iter().any(|(seen, _)| *seen == writer)
        {
            self.writers.push((writer, tick));
        }
    }

    /// What the steps found.
    #[inline]
    pub(crate) fn found(&self) -> (Option<TickIndex>, &[(IdleWriter, TickIndex)]) {
        (self.would_sleep_from, &self.writers)
    }

    /// A check begins: nothing found yet; the room stays.
    pub(crate) fn clear(&mut self) {
        self.would_sleep_from = None;
        self.writers.clear();
    }
}

/// An end the conductor posts for the call of `held`, which node 1 gives back.
#[derive(Clone, Debug)]
pub struct ControlFinish {
    /// The receipt of the call.
    pub held: HeldCall,
    /// Its end.
    pub end: ControlEnd,
}

/// The cell of control of a track, in its lot.
#[derive(Debug, Default)]
pub struct TrackControl {
    /// What the conductor knows of the track, as of the launch of the lot.
    view: ControlView,
    /// The order a handler left at this boundary; one per boundary.
    order: Option<ControlOrder>,
    /// The step where node 1 cut the lot for the order.
    cut: Option<TickIndex>,
    /// The ends to give back, in the order the conductor posted them: read by node 1 only in a
    /// lot that opens no step.
    finish: InlineVec<ControlFinish, LOOP_HELD_PLACES>,
    /// What the steps of a `frame.idle.check` found.
    pub(crate) idle: IdleRecord,
    /// Whether its first boundary read `frame.rewind.from_start`.
    #[cfg(feature = "rollback")]
    pub(crate) start_read: bool,
    /// What a track that predicts keeps beside its world to go back.
    #[cfg(feature = "rollback")]
    pub(crate) rewind: Option<Box<crate::resim::Rewind>>,
    /// The turn a handler left at this boundary; never beside an order.
    #[cfg(feature = "rollback")]
    turn: Option<crate::resim::Turn>,
    /// The graph that plays steps again a handler bound at this boundary, for the conductor to
    /// install.
    #[cfg(feature = "rollback")]
    pub(crate) replay_graph: crate::resim::BoundReplay,
    /// The steps an action may be dated ahead (`command.play.max_lead_ms`), as the last boundary
    /// of the track read them: the window of a track that predicts, by default.
    #[cfg(feature = "rollback")]
    pub(crate) lead: crate::resim::Lead,
    /// Under the tests: the reads of `order`, `finish` and of the cell by the conductor.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    reads: ControlReads,
}

/// What the tests count of the reads of the cell (`control_costs_nothing_without_a_call`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ControlReads {
    /// The times node 1 tested the order.
    pub order: u64,
    /// The times node 1 read the ends to give back.
    pub finish: u64,
    /// The times the conductor read the cell on the return of a lot.
    pub control: u64,
}

impl TrackControl {
    /// What the conductor knows of the track.
    #[inline]
    pub(crate) fn view(&self) -> ControlView {
        self.view
    }

    /// The conductor, at home: the view written only when it changed.
    #[inline]
    pub(crate) fn set_view(&mut self, view: ControlView) {
        if self.view != view {
            self.view = view;
        }
    }

    /// Whether an order already took this boundary.
    #[inline]
    pub(crate) fn ordered(&self) -> bool {
        #[cfg(feature = "rollback")]
        if self.turn.is_some() {
            return true;
        }
        self.order.is_some()
    }

    /// A handler leaves `turn` at this boundary.
    #[cfg(feature = "rollback")]
    pub(crate) fn place_turn(&mut self, turn: crate::resim::Turn) {
        self.turn = Some(turn);
    }

    /// The turn left at this boundary.
    #[cfg(feature = "rollback")]
    #[inline]
    pub(crate) fn turn(&self) -> Option<crate::resim::Turn> {
        self.turn
    }

    /// The conductor, on the return of a lot that may have left one: the turn, taken.
    #[cfg(feature = "rollback")]
    #[inline]
    pub(crate) fn take_turn(&mut self) -> Option<crate::resim::Turn> {
        self.turn.take()
    }

    /// A handler leaves `order` at this boundary.
    #[inline]
    pub(crate) fn place(&mut self, order: ControlOrder) {
        self.order = Some(order);
    }

    /// Node 1, after step (b) of a boundary that played a command: whether an order is there,
    /// cutting the lot at `tick` if so.
    #[inline]
    pub(crate) fn cut_here(&mut self, tick: TickIndex) -> bool {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            self.reads.order += 1;
        }
        if self.ordered() {
            self.cut = Some(tick);
            true
        } else {
            false
        }
    }

    /// The conductor, on the return of a lot that ended by `Ended`: the order, taken, and the
    /// cut forgotten (the step it cut at is the next step of the track once its plan is
    /// completed).
    #[inline]
    pub(crate) fn take_order(&mut self) -> Option<ControlOrder> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            self.reads.control += 1;
        }
        self.cut = None;
        self.order.take()
    }

    /// Whether node 1 cut the lot: what makes an `Ended` lot with steps left a pause, never a
    /// fault.
    #[inline]
    pub(crate) fn was_cut(&self) -> bool {
        self.cut.is_some()
    }

    /// The conductor posts an end; whether it had a place (always: the table of decisions never
    /// holds more than `LOOP_HELD_PLACES` answers on a track).
    #[inline]
    pub(crate) fn post(&mut self, finish: ControlFinish) -> bool {
        self.finish.push(finish).is_ok()
    }

    /// Whether ends wait to be given back.
    #[inline]
    pub(crate) fn has_finish(&self) -> bool {
        !self.finish.is_empty()
    }

    /// Node 1 of a lot without a step: the ends to give back, in their order, taken.
    #[inline]
    pub(crate) fn take_finish(&mut self) -> InlineVec<ControlFinish, LOOP_HELD_PLACES> {
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        {
            self.reads.finish += 1;
        }
        core::mem::take(&mut self.finish)
    }

    /// The table of the commands of the track opened again: the receipts it held are answered
    /// by its closing, none is given back here.
    pub(crate) fn forget_receipts(&mut self) {
        self.finish.clear();
        self.order = None;
        self.cut = None;
    }

    /// The reads of the cell counted under the tests.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn reads(&self) -> ControlReads {
        self.reads
    }
}

/// The hold of a track alone that plays the steps of a `frame.step`
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A14.124):
/// kept by the conductor beside the track, never in a step.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StepHold {
    /// The step it was paused at when the steps began.
    from: TickIndex,
    /// The step it pauses at again.
    pub(crate) until: TickIndex,
    /// The receipt of the call, whose end node 1 gives back.
    held: Option<HeldCall>,
    /// Whether the steps are those of a `frame.idle.check`.
    pub(crate) check: bool,
    /// `frame.command.hold_stall_ms` as the boundary of the call read it.
    pub(crate) stall_after_ms: u64,
    /// Since when the track waits for what will not come
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A19.175); none while it advances.
    pub(crate) quiet_since: Option<t3dd_base::Nanos>,
}

impl StepHold {
    /// The step it was paused at when the steps began.
    #[inline]
    pub(crate) fn began_at(&self) -> TickIndex {
        self.from
    }

    /// The call whose steps these are, the null invocation for a call no answer is held for.
    #[inline]
    pub(crate) fn by(&self) -> InvocationId {
        self.held.map_or(InvocationId::NONE, |held| held.call())
    }

    /// The steps a lot of the track may still plan from its next step `next`: its lots are
    /// capped there, so that the track pauses at `until`.
    #[inline]
    pub(crate) fn left(&self, next: TickIndex) -> u32 {
        t3dd_base::saturated_u32_of(self.until.0.saturating_sub(next.0))
    }

    /// Whether it holds the answer of its call.
    #[inline]
    pub(crate) fn holds_answer(&self) -> bool {
        self.held.is_some()
    }

    /// The end of the steps, the track's next step being `next`.
    pub(crate) fn end(&self, next: TickIndex, cut_short: bool) -> Option<ControlFinish> {
        let held = self.held?;
        let end = if self.check {
            ControlEnd::IdleChecked {
                ticks_played: next.0.saturating_sub(self.from.0),
                cut_short,
            }
        } else {
            stepped(self.from, next, cut_short, MemberSteps::default())
        };
        Some(ControlFinish { held, end })
    }

    /// The end of steps of a track that waited `frame.command.hold_stall_ms` for what will not
    /// come, `member` saying where it is paused and what it waited for: the call fails
    /// `frame.control_stalled`.
    pub(crate) fn stalled(&self, member: MemberFact) -> Option<ControlFinish> {
        Some(ControlFinish {
            held: self.held?,
            end: ControlEnd::FailedWith(ControlFailure::Stalled {
                track: member.track,
                stall_after_ms: self.stall_after_ms,
                members: alone(member),
                steps_played: Some(member.paused_at.0.saturating_sub(self.from.0)),
            }),
        })
    }
}

/// The end of the steps of a `frame.step` played from `from`, the next step being `next`.
pub(crate) fn stepped(
    from: TickIndex,
    next: TickIndex,
    cut_short: bool,
    realigned_from: MemberSteps,
) -> ControlEnd {
    let steps_played = next.0.saturating_sub(from.0);
    ControlEnd::Stepped {
        steps_played,
        last_tick: (steps_played > 0).then(|| TickIndex(next.0 - 1)),
        cut_short,
        realigned_from,
    }
}

/// What the conductor does with the cell of a track alone whose lot of steps came back, at real
/// instant `now`: the order a handler left (with the step its lot was cut at, already the next
/// step of the track), a fault that ended the lot, and the hold of a `frame.step` that reaches
/// its last step. The track is paused or resumed, the hold made or ended, and each end of a call
/// held posted in the cell for node 1 to give back. Whether it posted one: the conductor then
/// launches a lot without a step for the track before any lot of steps. No allocation.
pub(crate) fn apply_order(
    sim: &mut crate::track::SimTrack,
    hold: &mut Option<StepHold>,
    control: &mut TrackControl,
    (order, failed, fault): (Option<ControlOrder>, bool, Option<Fault>),
    (track, now): (t3dd_base::TrackId, t3dd_base::Nanos),
) -> bool {
    let mut posted = false;
    let mut post = |control: &mut TrackControl, finish: Option<ControlFinish>| {
        if let Some(finish) = finish {
            posted |= control.post(finish);
        }
    };
    if failed {
        // The track is paused at its fault: the steps of a `frame.step` end there, and a
        // `frame.step` the lot brought never begins; each answer it held says the fault.
        let tick = sim.clock.next_tick();
        let stepping = hold.take();
        let receipts = [
            stepping.and_then(|ended| ended.held.map(|held| (held, Some(ended.from)))),
            order.and_then(|order| {
                let steps = matches!(
                    order.ask,
                    ControlAsk::Step { .. } | ControlAsk::IdleCheck { .. }
                );
                order.held.map(|held| (held, steps.then_some(tick)))
            }),
        ];
        let members = alone(MemberFact {
            track,
            paused_at: tick,
            waited: None,
        });
        for (held, from) in receipts.into_iter().flatten() {
            let failure = ControlFailure::LotFailed {
                track,
                tick,
                fault,
                members,
                steps_played: from.map(|from| tick.0.saturating_sub(from.0)),
            };
            post(
                control,
                Some(ControlFinish {
                    held,
                    end: ControlEnd::FailedWith(failure),
                }),
            );
        }
        return posted;
    }
    if let Some(order) = order {
        // The answer of a resume judged on the return of the lot (`ControlView::served`).
        let resumed = order
            .held
            .filter(|_| order.ask == ControlAsk::Resume)
            .map(|held| ControlFinish {
                held,
                end: ControlEnd::Resumed {
                    resumed_at: sim.clock.next_tick(),
                    unchanged: false,
                    realigned_from: MemberSteps::default(),
                },
            });
        match order.ask {
            ControlAsk::Pause => {
                if let Some(ended) = hold.take() {
                    post(control, ended.end(sim.clock.next_tick(), true));
                }
                sim.pause(now);
            }
            ControlAsk::Resume => match hold.take() {
                // The steps of a `frame.step` stop; the track plays on from where it is, at its
                // time: no new anchor.
                Some(ended) => post(control, ended.end(sim.clock.next_tick(), true)),
                None => sim.resume(now),
            },
            ControlAsk::Step { steps: ticks } | ControlAsk::IdleCheck { ticks } => {
                let from = sim.clock.next_tick();
                let check = matches!(order.ask, ControlAsk::IdleCheck { .. });
                if check {
                    control.idle.clear();
                }
                *hold = Some(StepHold {
                    from,
                    until: TickIndex(from.0.saturating_add(ticks)),
                    held: order.held,
                    check,
                    stall_after_ms: order.stall_after_ms,
                    quiet_since: None,
                });
                sim.resume(now);
            }
        }
        post(control, resumed);
    }
    // The last step of a `frame.step` played: paused there, its end posted.
    if let Some(stepping) = *hold
        && sim.clock.next_tick() >= stepping.until
    {
        *hold = None;
        sim.pause(now);
        post(control, stepping.end(sim.clock.next_tick(), false));
    }
    posted
}

/// The view of a track alone the conductor writes in its cell at the launch of a lot.
#[inline]
pub(crate) fn view_of(sim: &crate::track::SimTrack, hold: Option<StepHold>) -> ControlView {
    let state = match (hold, sim.state) {
        (Some(stepping), _) => ControlState::Stepping {
            until: stepping.until,
        },
        (None, crate::track::TrackState::Paused { at }) => ControlState::Paused { at },
        (None, _) => ControlState::Playing,
    };
    ControlView {
        state,
        grouped: sim.group().is_some(),
        refused: None,
        served: false,
        idle_check: hold.is_some_and(|stepping| stepping.check),
        #[cfg(feature = "rollback")]
        predicting: sim.predicting,
    }
}

/// Fixed (format): what `frame.control_in_progress` says holds the track when this boundary
/// already applied an order.
pub(crate) const ORDER_AT_BOUNDARY: &str = "order_at_boundary";

/// The cell of control among what the loop lends a call, or why the call has none.
pub(crate) fn cell_in(
    state: Option<&mut (dyn core::any::Any + Send)>,
) -> Result<&mut TrackControl, CommandError> {
    state
        .and_then(|state| state.downcast_mut::<TrackControl>())
        .ok_or_else(errors::no_loop)
}

/// The codes of the commands of control.
pub mod codes {
    t3dd_base::error_codes! {
        /// `frame.step` on a track that is not paused.
        pub NOT_PAUSED = "frame.not_paused";
        /// A control already holds the track, or this boundary already applied an order.
        pub CONTROL_IN_PROGRESS = "frame.control_in_progress";
        /// A lot of a track under a control failed, or the scheduler refused its new graph of
        /// steps: the control ends, the track paused.
        pub CONTROL_LOT_FAILED = "frame.control_lot_failed";
        /// A pause that came during the check of a group kept the group paused: the resume or
        /// the steps it checked for do not happen.
        pub CONTROL_SUPERSEDED = "frame.control_superseded";
        /// The track left its group, or its group was undone, during the control.
        pub CONTROL_GROUP_CHANGED = "frame.control_group_changed";
        /// No track of the control advanced for `frame.command.hold_stall_ms`, each waiting
        /// for what will not come: the control ends, the tracks paused where they are.
        pub CONTROL_STALLED = "frame.control_stalled";
    }
}

/// The errors of the commands of control, made at the boundary without a built text.
pub(crate) mod errors {
    use t3dd_base::{MessageTemplate, TrackId};
    use t3dd_command::CommandError;

    use super::codes;

    /// `frame.step` on a track that plays.
    pub(crate) fn not_paused(track: TrackId) -> CommandError {
        CommandError::new(
            codes::NOT_PAUSED,
            t3dd_base::message!("the track {track} is not paused", track = track;
                                hint = "pause it first"; hint_command = crate::commands::FramePauseCommand::NAME),
        )
    }

    /// A control already holds the track, `hold` saying which (a word of `frame.status`, or
    /// `order_at_boundary`, `answers_full`): worth retrying after `retry_after_ms`.
    pub(crate) fn in_progress(
        track: TrackId,
        retry_after_ms: u64,
        hold: &'static str,
    ) -> CommandError {
        CommandError::new(
            codes::CONTROL_IN_PROGRESS,
            t3dd_base::message!(
                "a control already holds the track {track} ({hold}); retry in {retry_after_ms} ms",
                track = track,
                hold = hold,
                retry_after_ms = retry_after_ms
            ),
        )
        .worth_retrying()
    }

    /// The template of `frame.control_lot_failed` and `frame.control_superseded`, their text
    /// built by node 1.
    pub(crate) static BUILT_TEXT: MessageTemplate =
        MessageTemplate::checked("{what}", &["what"], None, None);

    /// The template of `frame.control_stalled`, its text built by node 1.
    pub(crate) static STALLED: MessageTemplate = MessageTemplate::checked(
        "{what}",
        &["what"],
        Some("show a stage, give back the source, or raise the setting"),
        Some(crate::commands::FrameStatusCommand::NAME),
    );

    /// `ticks` of `frame.idle.check` out of 1 to `max_ticks`.
    pub(crate) fn ticks_out_of_range(max_ticks: u64) -> CommandError {
        // Fixed (format): `ticks` is the first field of the arguments of `frame.idle.check`.
        let mut field = t3dd_base::FieldPath::EMPTY;
        // A rank of 0 takes one byte: it always fits.
        let _ = field.push(0);
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!("ticks must be from 1 to {max_ticks}", max_ticks = max_ticks;
                                hint = t3dd_base::joined_text!("raise ", crate::settings::FrameCommandSettings::IDLE_CHECK_MAX_TICKS_NAME);
                                hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
        )
        .at_field(field)
    }

    /// A call that asks `track`, paused at `tick`, to play while the scheduler refuses its graph
    /// of steps with the code `refusal`.
    pub(crate) fn steps_refused(
        track: TrackId,
        tick: t3dd_base::TickIndex,
        refusal: t3dd_base::ErrorCode,
    ) -> CommandError {
        super::ControlFailure::LotFailed {
            track,
            tick,
            fault: Some(super::Fault::Graph(refusal)),
            members: super::alone(super::MemberFact {
                track,
                paused_at: tick,
                waited: None,
            }),
            steps_played: None,
        }
        .error()
    }

    /// `steps` of `frame.step` out of 1 to `step_max`.
    pub(crate) fn steps_out_of_range(step_max: u64) -> CommandError {
        // Fixed (format): `steps` is the first field of the arguments of `frame.step`.
        let mut field = t3dd_base::FieldPath::EMPTY;
        // A rank of 0 takes one byte: it always fits.
        let _ = field.push(0);
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!("steps must be from 1 to {step_max}", step_max = step_max;
                                hint = t3dd_base::joined_text!("raise ", crate::settings::FrameCommandSettings::STEP_MAX_NAME);
                                hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
        )
        .at_field(field)
    }

    /// `track` left its group, or the group was undone, during the control.
    pub(crate) fn group_changed(track: TrackId) -> CommandError {
        CommandError::new(
            codes::CONTROL_GROUP_CHANGED,
            t3dd_base::message!(
                "the track {track} left its group during the control: it is paused at its next step",
                track = track
            ),
        )
    }

    /// The group of `track` has a check, and the graph of service of its first track no node to
    /// run it: the group cannot resume.
    pub(crate) fn check_missing(track: TrackId) -> CommandError {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!(
                "the group of the track {track} has a check, and the graph of service of its first track no node to run it",
                track = track;
                hint = "compile that graph with the variant of a checked group"
            ),
        )
    }

    /// No loop lends a cell to the call.
    pub(crate) fn no_loop() -> CommandError {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!("no loop plays this track"),
        )
    }
}
