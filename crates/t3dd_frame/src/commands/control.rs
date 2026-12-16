//! The cell of control of a track (`docs/design/frame.md` amendment 14 point 121, amendment 17
//! points 149 to 156): what the conductor tells the handlers of `frame.pause`, `frame.step` and
//! `frame.resume` of the track, and what they leave it. It lives in the lot of the track
//! (`TrackLot::control`), moved with it; node 1 lends it to the handlers of its boundary
//! (`BoundaryInput::owner_state`), which find it by its type. Nothing in the world: the
//! fingerprint a pair compares and what a predicting track copies never see it.
//!
//! A step that plays no command pays one test of a flag already in a register (`played`, which
//! node 1 computes for the sleep); a step that plays one, one more test of the `Option` of the
//! order. The conductor reads the cell only from a lot that ended by `Ended`, which it already
//! tells from a lot that ran out; it writes the view only when it changes.

use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::InlineVec;
use t3dd_command::{CommandError, HeldCall, InvocationId};

use crate::track::{GROUP_TRACKS, GroupId};

/// Fixed (structure): the answers of `frame.*` a track holds at once (`frame.md` amendment 17
/// point 156 (a)): a control under way, and the pause or the resume that stops it. The table of
/// decisions never admits a third: a third call is refused `frame.control_in_progress`. The
/// loop opens the table of the commands of each track with this many places held.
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
/// what depends on the track alone (amendment 17 point 149).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ControlView {
    /// Whether it plays, pauses or plays the steps of a `frame.step`.
    pub state: ControlState,
    /// Whether it is in a group: a group is judged by the conductor, never by a handler.
    pub grouped: bool,
    /// Whether the steps it plays are those of a `frame.idle.check`: node 10 watches them as
    /// `frame.idle.verify` does, and notes what it finds in the cell.
    pub idle_check: bool,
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
    /// whoever paused the track (`frame.md` amendment 17 point 161 (b)).
    pub by: InvocationId,
}

/// The step each track of a group is paused at, or played from, in the order of the group: a
/// fixed table, never allocated.
pub(crate) type MemberSteps = InlineVec<(TrackId, TickIndex), GROUP_TRACKS>;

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
        /// when they were aligned (`frame.md` amendment 19 point 177).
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
    /// A `frame.resume` of a track of a group ended: the group plays.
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
    /// The control failed: its error.
    Failed(CommandError),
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
    fn clear(&mut self) {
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
        self.order.is_some()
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
        if self.order.is_some() {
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

/// The hold of a track alone that plays the steps of a `frame.step` (`frame.md` amendment 14
/// point 124): kept by the conductor beside the track, never in a step.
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
    /// Since when the track waits for what will not come (`frame.md` amendment 19 point 175);
    /// none while it advances.
    pub(crate) quiet_since: Option<t3dd_base::Nanos>,
}

impl StepHold {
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
    fn end(&self, next: TickIndex, cut_short: bool) -> Option<ControlFinish> {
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

    /// The end of steps of `track` that waited `frame.command.hold_stall_ms` for what will not
    /// come: the call fails `frame.control_stalled`.
    pub(crate) fn stalled(&self, track: t3dd_base::TrackId) -> Option<ControlFinish> {
        Some(ControlFinish {
            held: self.held?,
            end: ControlEnd::Failed(errors::stalled(track, self.stall_after_ms)),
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
    (order, failed): (Option<ControlOrder>, bool),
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
        let receipts = [
            hold.take().and_then(|ended| ended.held),
            order.and_then(|order| order.held),
        ];
        for held in receipts.into_iter().flatten() {
            let error = errors::lot_failed(track, sim.clock.next_tick());
            post(
                control,
                Some(ControlFinish {
                    held,
                    end: ControlEnd::Failed(error),
                }),
            );
        }
        return posted;
    }
    if let Some(order) = order {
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
        idle_check: hold.is_some_and(|stepping| stepping.check),
    }
}

/// The codes of the commands of control.
pub mod codes {
    t3dd_base::error_codes! {
        /// `frame.step` on a track that is not paused.
        pub NOT_PAUSED = "frame.not_paused";
        /// A control already holds the track, or this boundary already applied an order.
        pub CONTROL_IN_PROGRESS = "frame.control_in_progress";
        /// A lot of a track under a control failed: the control ends, the track paused.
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
    use t3dd_base::{TickIndex, TrackId};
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

    /// A control already holds the track: worth retrying after `retry_after_ms`.
    pub(crate) fn in_progress(track: TrackId, retry_after_ms: u64) -> CommandError {
        CommandError::new(
            codes::CONTROL_IN_PROGRESS,
            t3dd_base::message!(
                "a control already holds the track {track}; retry in {retry_after_ms} ms",
                track = track,
                retry_after_ms = retry_after_ms
            ),
        )
        .worth_retrying()
    }

    /// A lot of the track under a control failed at `tick`.
    pub(crate) fn lot_failed(track: TrackId, tick: TickIndex) -> CommandError {
        CommandError::new(
            codes::CONTROL_LOT_FAILED,
            t3dd_base::message!(
                "a lot of the track {track} failed at step {tick}: the track is paused there",
                track = track,
                tick = tick.0
            ),
        )
    }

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

    /// `frame.idle.check` on a track of a group: not checked yet by the hold of a group.
    pub(crate) fn idle_check_grouped(track: TrackId) -> CommandError {
        CommandError::new(
            t3dd_command::codes::UNAVAILABLE,
            t3dd_base::message!(
                "the track {track} is in a group: frame.idle.check checks a track alone",
                track = track;
                hint = "take the track out of its group, or check it with frame.idle.verify"
            ),
        )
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

    /// A pause that came during the check of the group of `track` kept it paused.
    pub(crate) fn superseded(track: TrackId) -> CommandError {
        CommandError::new(
            codes::CONTROL_SUPERSEDED,
            t3dd_base::message!(
                "a pause came during the check of the group of the track {track}: the group stays paused",
                track = track
            ),
        )
    }

    /// The control of `track` waited `stall_after_ms` for what will not come.
    pub(crate) fn stalled(track: TrackId, stall_after_ms: u64) -> CommandError {
        CommandError::new(
            codes::CONTROL_STALLED,
            t3dd_base::message!(
                "the control of the track {track} waited {stall_after_ms} ms for an image, a beat or a place that does not come: its tracks are paused where they are",
                track = track,
                stall_after_ms = stall_after_ms;
                hint = "show a stage, give back the source, or raise the setting";
                hint_command = crate::commands::FrameStatusCommand::NAME
            ),
        )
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
