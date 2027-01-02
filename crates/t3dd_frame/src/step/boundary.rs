//! Node 1 of the step, the boundary and the clock (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.8):
//! exclusive, the root of the graph. At the version of the boundary, out of a step: the buffers
//! of settings the mailbox received go to the dated queue, as many as it holds without growing,
//! dated at the step of this boundary at the earliest; for a track whose table of commands is
//! open, the budget and the bounds are read again when a copy of their settings moved, then (a)
//! the commands the systems sent at the step before are played; in a lot that opens the step,
//! (a′) the actions of a source the variant provides are applied; (b) the calls of the surfaces
//! are played after the commands of the systems, in one order of ranks, in a lot without a step
//! too, then, only in a lot that opens the step, the game actions dated for it, and the reads
//! ranged for node 2; the version of settings due at this step is applied to the world (step
//! 1c) and its buffer goes to the list of returns, and the settings of the clock of the track
//! are read again when that version moved one of their sets. Then, unless the lot has no step
//! left — a pause, or a lot that only applies settings — it opens the step one version past the
//! boundary (step (f)) and writes the clock of the step. A lot with no step ends here, the
//! world out of a step, once it played the reads that wait itself, since no node 2 runs: the
//! calls of the surfaces, their reads and the edits of the scene are played in a pause too.

use std::sync::Arc;

use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::{ResourceKey, World, WorldId};
use t3dd_settings::SettingsPublisher;
use t3dd_tasks::{ExclusiveOutcome, ExclusiveTask, RunInput, TaskContext, TaskFault};

use super::codes;
use super::on_world::lot_of;
use super::reads::ReadsKeys;
use super::state::{BoundaryCommands, TrackBoundary};
use super::variant::ActionSource;
use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{HeldEnd, HeldOutcome};
use t3dd_reflect::{Reflect, value_as_mut};

use crate::clock::{LotPlan, SimClock, SimStep};
use crate::commands::{
    ControlEnd, ControlFinish, IdleCheckResult, IdleRecord, IdleWriter, IdleWriterEntry,
    MemberStep, MemberSteps, PauseResult, ResumeResult, StepResult,
};
use crate::conductor::TrackLot;
use crate::family::FamilyReads;
use crate::history::StepHistory;
use crate::publish::PublishFeed;
use crate::ring::STATES_KEPT;
use crate::track::{DatedItem, ReplayedValues, StepValue};

/// Node 1 of the graph of a step of the world `world`, whose graph has `nodes` nodes.
pub(crate) struct BoundaryNode {
    pub(crate) world: WorldId,
    /// The registry of the commands and the reader of the settings of the boundary, when the
    /// template plays the commands of its tracks.
    pub(crate) commands: Option<BoundaryCommands>,
    pub(crate) actions: ActionSource,
    /// The keys of the table of the reads and of their deadline, when the graph holds node 2.
    pub(crate) reads: Option<ReadsKeys>,
    /// The key of the clock of the step in the frozen types of the world, found at the
    /// assembly; none for a world that does not declare it.
    pub(crate) clock: Option<ResourceKey>,
    /// The key of the values of steps a replay gives, found at the assembly; none for a world
    /// that does not declare it.
    pub(crate) replayed: Option<ResourceKey>,
    /// What node 1 reads of the settings of the families, when the graph holds a system of a
    /// family: node 1 opens their step.
    pub(crate) families: Option<FamilyReads>,
    /// What node 1 hands the publication, for a world that publishes.
    pub(crate) publication: Option<Arc<PublishFeed>>,
    pub(crate) nodes: u32,
}

/// The earliest value of steps a replay gave `world`, if it holds any.
#[inline]
fn replayed_front(world: &World, key: ResourceKey) -> Option<(TickIndex, StepValue)> {
    world.resource_at::<ReplayedValues>(key).ok()?.front()
}

/// The fault of an error of the world.
#[inline]
pub(crate) fn fault(error: t3dd_ecs::EcsError) -> TaskFault {
    use t3dd_base::HasErrorCode;
    TaskFault { code: error.code() }
}

impl BoundaryNode {
    /// What changed in the structure of the world since it was last said, at the end of the
    /// boundary (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.3):
    /// a step says it once open, a lot without a step after its calls. Three reads when nothing
    /// moved.
    #[inline]
    fn tell_structure(&self, world: &mut World, track: TrackId, tick: TickIndex) {
        if let Some(on) = &self.commands {
            let _told = world.tell_structure(&on.registry, track, tick);
        }
    }
}

impl ExclusiveTask for BoundaryNode {
    fn run(
        &self,
        ctx: &TaskContext<'_>,
        input: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        let lot = lot_of(input)?;
        if lot.world.id() != self.world {
            return Err(TaskFault {
                code: t3dd_ecs::codes::RUN_WRONG_WORLD,
            });
        }
        // The step of this boundary: the plan of the lot counts its steps down as they close.
        let tick = lot.plan.first;
        // First of all, the inputs sampled into the game actions of the step, which step (b)
        // plays: only in a lot that opens the step, never for a step whose actions a source of
        // the variant gives.
        if lot.plan.ticks > 0 && matches!(self.actions, ActionSource::Surfaces) {
            let track = lot.track();
            lot.boundary.sample_inputs(track, tick);
        }
        // The buffers delivered while the track was home, at this step at the earliest: the
        // first step of the lot, since nothing fills the mailbox while the lot is out. As many
        // as the dated queue holds without growing; the rest wait in the mailbox for the next
        // lot, dated at its first step. An empty mailbox costs the room
        // of the queue and the read of its own length.
        while lot.queue.free() > 0
            && let Some((delta, at)) = lot.mailbox.pop()
        {
            let version = delta.version();
            let at = lot.queue.push_settings(delta, at.max(tick));
            lot.boundary.note_version_applied(lot.track(), version, at);
        }
        let track = lot.track();
        // The budget and the bounds follow the copies of their settings, then step (a): the
        // commands of the systems take the first ranks of the boundary.
        let opens_step = lot.plan.ticks > 0;
        // The part of the memory of the windows a track that predicts holds to: one test of an
        // `Option` for any other.
        #[cfg(feature = "rollback")]
        let predicting = lot.control.view().predicting;
        #[cfg(feature = "rollback")]
        if let Some(rewind) = lot.control.rewind.as_deref_mut() {
            crate::effects::judge(&mut lot.world, lot.plan.anchor.rate).map_err(fault)?;
            rewind
                .follow_share(&mut lot.world, predicting)
                .map_err(fault)?;
            if let Some(journal) = lot.boundary.journal.as_deref_mut() {
                rewind.follow_journal(journal, lot.world.rollback_status().floor);
            }
            if opens_step {
                let (played_again, owed) = rewind.settle(tick);
                if let Some(last) = played_again {
                    lot.world.replay_ends(crate::step::STEP_GRAPH, last);
                }
                if owed && let Some(journal) = lot.boundary.journal.as_deref_mut() {
                    journal.play_again(&mut lot.world, tick);
                }
            }
        }
        // The history notes the hour the step opens, when it notes hours.
        if opens_step && let Some(history) = lot.history.as_mut() {
            history.open_step();
        }
        // Whether this boundary plays a command, which keeps the track awake at the end of the
        // step: those the systems sent, then those of the surfaces.
        let mut played = false;
        if let Some(on) = &self.commands {
            lot.boundary
                .follow_settings(&lot.world, &on.reader, lot.plan.anchor.rate, opens_step);
            played = lot
                .boundary
                .play_sent(
                    &on.registry,
                    &mut lot.world,
                    (tick, track),
                    &mut lot.control,
                )
                .map_err(fault)?;
        }
        // Step (a′): the actions of a source the variant provides, only in a lot that opens
        // the step: a lot with no step feeds nothing from it. The game actions dated for the
        // step, which the calls of the surfaces bring, are played by step (b) of the lot that
        // opens their step, never by a lot without a step.
        if opens_step && let ActionSource::Provided(feed) = &self.actions {
            feed.feed(&mut lot.world, tick)?;
        }
        // The ends of the calls of control the conductor posted, given back in a lot without a
        // step only, at the rank of an end of work applied at the boundary, in the order they
        // were posted (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
        // A17.156 (c)): a lot that opens a step tests nothing more.
        if !opens_step && self.commands.is_some() {
            give_ends(lot);
        }
        // Step (b): the calls of the surfaces, after the commands of the systems in the same
        // order of ranks; a lot without a step gives the step still to open, so that the ranks
        // go on into the lot that opens it. Global commands accepted ask for the service lot of
        // the track.
        let mut reads_here = None;
        // Whether a game action was applied at this boundary.
        #[cfg(feature = "rollback")]
        let mut acted = false;
        if let Some(on) = &self.commands
            && let Some(report) = lot.boundary.play_surfaces(
                &on.registry,
                &mut lot.world,
                (tick, opens_step, track),
                &mut lot.control,
            )
        {
            if report.global > 0 {
                lot.wants_service = true;
            }
            played = played || report.applied > 0 || report.play_applied > 0;
            #[cfg(feature = "rollback")]
            {
                acted = report.play_applied > 0;
            }
            // The end of the budget of this boundary, for the reads node 2 plays; a lot without
            // a step runs no node 2, nor a lot cut below: either plays them itself once its
            // settings are applied.
            if let Some(keys) = self.reads
                && lot.boundary.hand_deadline(&mut lot.world, keys, &report)
            {
                reads_here = Some((keys, report.reads_deadline));
            }
        }
        // The first boundary of a track: the main one may keep its steps from now on.
        #[cfg(feature = "rollback")]
        if !core::mem::replace(&mut lot.control.start_read, true) {
            played |= crate::resim::commands::keep_from_start(lot);
        }
        // An order of control left at this boundary cuts the lot at its step, whatever the
        // order (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
        // `002-architecture-conducteur-et-lots.md` A17.150): tested only when the boundary played a command, on the flag the
        // sleep reads already.
        let cut = played && lot.control.cut_here(tick);
        // A turn cuts it too: what it does in this lot ends here.
        #[cfg(feature = "rollback")]
        if cut && lot.control.turn().is_some() {
            crate::resim::settle_turn(lot, acted).map_err(fault)?;
        }
        lot.boundary.note_played(played);
        // Step 1c: what is due at this step, in the order it was dated, the values of steps a
        // replay gave the world taken among the entries of the dated queue by their step (an
        // entry of the queue first at the same step); each buffer applied goes back with the
        // lot. The list of returns holds twice the mailbox, so it has room: a full one is a
        // fault, never a version put off in silence. A version applied here changes copies at
        // the version the boundary compared them at: the next boundary compares them again.
        let mut applied = false;
        let mut clock_moved = false;
        // Whether the step of this boundary plays: the duration of a variable step applies only
        // then, and waits otherwise for the lot that opens its step.
        let plays_step = opens_step && !cut;
        let mut value = self
            .replayed
            .and_then(|key| replayed_front(&lot.world, key));
        loop {
            let queue_at = lot.queue.next_at().filter(|at| *at <= tick);
            let value_due = value.filter(|(at, _)| *at <= tick);
            let from_queue = match (queue_at, value_due) {
                (None, None) => break,
                (Some(queue_at), Some((value_at, _))) => queue_at <= value_at,
                (Some(_), None) => true,
                (None, Some(_)) => false,
            };
            if from_queue {
                if lot.returns.free() == 0 {
                    return Err(TaskFault {
                        code: codes::RETURNS_FULL,
                    });
                }
                let Some(entry) = lot.queue.pop_due(tick) else {
                    break;
                };
                let DatedItem::Settings(mut delta) = entry.item;
                lot.world.apply_delta(&mut delta);
                // The copies mark what this version changed: a set of the clock moved?
                clock_moved = clock_moved || super::clock::clock_moved(&lot.world);
                // A free place was read just above: the push holds.
                let _ = lot.returns.push(delta);
                applied = true;
                continue;
            }
            let (Some(key), Some((at, given))) = (self.replayed, value_due) else {
                break;
            };
            match given {
                // The quota of a family, kept until another value of it: late, it still holds
                // from the first step it can.
                StepValue::Quota { family, quota } => {
                    if let Some(families) = &self.families {
                        families.impose(&mut lot.world, usize::from(family), quota);
                    }
                }
                // The duration of a variable step, which the plan of the lot carries back to
                // the clock of the track: only for its own step, once that step plays. A step
                // that does not play here keeps it, and the values after it, for the lot that
                // opens it; a value dated at a step already played is dropped, never given to
                // another step.
                StepValue::Duration(duration) => {
                    if at == tick && !plays_step {
                        value = None;
                        continue;
                    }
                    if at == tick && lot.plan.variable_ns.is_some() {
                        lot.plan.variable_ns = Some(duration);
                        lot.plan.step = SimStep::of_duration(duration);
                    }
                }
            }
            if let Ok(mut values) = lot.world.resource_mut_at::<ReplayedValues>(key) {
                values.drop_front();
            }
            value = replayed_front(&lot.world, key);
        }
        if applied {
            lot.boundary.note_settings_applied();
            if let Some(history) = lot.history.as_mut() {
                history.note_settings();
            }
            if opens_step {
                lot.boundary.note_applied(lot.world.version());
            }
        }
        // The nine settings of the clock, read again only when a version moved one of their
        // sets, in a lot without a step too: the conductor takes them when the lot is back.
        if clock_moved {
            lot.boundary.read_clock(&lot.world);
        }
        // The settings of the history, read again only when a version was applied, in a lot
        // without a step too: a track that plays no step still says the limits of the reads.
        // A ring of fingerprints too short for the interval asks the lot of service of the
        // track, which reserves it anew off the steps.
        if applied
            && let Some(history) = lot.history.as_mut()
            && history.follow(&lot.world)
        {
            lot.wants_service = true;
        }
        // The history of the step: the calls its boundaries applied, and the step a pause cut,
        // written here since no node 10 closes it.
        if opens_step && let Some(history) = lot.history.as_mut() {
            history.note_boundary(lot.boundary.ranked_at(tick));
            if cut {
                history.close_step(tick, false, true, 0);
            }
        }
        // The pause is decided before the step opens: no step is left to play, the world
        // stays out of a step and the run ends, once the reads that wait are played. A lot
        // without a step publishes nothing: the settings of the publication wait for a step.
        if !opens_step || cut {
            self.tell_structure(&mut lot.world, track, tick);
            if let (Some(on), Some((keys, deadline))) = (&self.commands, reads_here) {
                lot.boundary
                    .play_reads(&on.registry, &lot.world, keys, deadline);
            }
            return Ok(ExclusiveOutcome::EndRun);
        }
        // Where the publication starts from, when it does not go on from its cursor: an
        // ordinary lot reads one empty field (S10). A world that publishes nothing has no run to
        // resume, nor to rejoin.
        if lot.publishes_from() {
            // A view is late: the last step but one says again what waits for it, then the last
            // one only what it changed.
            let rejoin_due = usize::try_from(lot.plan.ticks).is_ok_and(|left| left <= STATES_KEPT);
            let (resume, rejoin) = lot.take_publish_from(rejoin_due);
            if let Some(publication) = &self.publication {
                // The resume of a run of publications broken, at the first step of the lot that
                // carries it
                // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
                // A21.4 (d)).
                if let Some(resume) = resume {
                    publication.resume(resume);
                    // The slot of the lot says it holds every change since the resume
                    // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
                    // A38.2 (b)).
                    if let Some(slot) = lot.slot.as_mut() {
                        slot.note_resumed(resume);
                    }
                }
                if let Some(since) = rejoin {
                    publication.rejoin(since, &mut lot.reserves);
                }
            }
        }
        // The settings of the publication of this step, read again only when the copies moved.
        if let Some(publication) = &self.publication {
            publication.follow(&lot.world, lot.plan.ticks, lot.slot.is_some())?;
        }
        // The version of the world at this boundary, after step 1c: what the families compare
        // their copies at.
        let boundary = lot.world.version();
        // Step (f): one version past the boundary, which no step holds, up to the last node.
        let version = ctx.version();
        let step = VersionRange {
            start: WorldVersion(version.saturating_add(1)),
            end: WorldVersion(version.saturating_add(u64::from(self.nodes))),
        };
        let time = t3dd_ecs::StepTime {
            tick,
            anchor: lot.plan.anchor,
            variable_step: lot.plan.variable_ns.is_some(),
        };
        lot.world.open_step(step, time).map_err(fault)?;
        // A step after another closed in the slot (of this lot, or of the lot before whose slot
        // this one continues): when the clock in the world is the previous step's, only its end
        // is computed (one division per step, `LotPlan::clock_after`).
        let later = lot
            .slot
            .as_ref()
            .is_some_and(|slot| !slot.step_index().is_empty());
        let clock = write_clock(&mut lot.world, self.clock, &lot.plan, later);
        // Handed to node 10 in the lot: the one writer of the clock of the step is this node.
        lot.step_clock = clock;
        // A track that predicts keeps where each step began, to open it there again.
        #[cfg(feature = "rollback")]
        if let Some(rewind) = lot.control.rewind.as_deref_mut() {
            rewind.note_step(crate::resim::Opened {
                clock,
                time,
                step_ns: lot.plan.step.duration_ns,
            });
            crate::effects::opened(&mut lot.world, tick, false);
        }
        if let Some(families) = &self.families {
            // The quota of each family, written in the history only when it changes.
            families.open(
                &mut lot.world,
                (clock, lot.plan.step.duration_ns),
                boundary,
                lot.history.as_mut().and_then(StepHistory::quotas_mut),
            );
        }
        self.tell_structure(&mut lot.world, track, tick);
        Ok(ExclusiveOutcome::Continue)
    }
}

/// The steps of the tracks of a group, as an answer says them.
fn member_steps(steps: &MemberSteps) -> Vec<MemberStep> {
    steps
        .iter()
        .map(|(track, tick)| MemberStep {
            track: u32::from(track.to_raw()),
            tick: tick.0,
        })
        .collect()
}

/// What a `frame.idle.check` found, as its answer says it.
fn idle_writers(found: &[(IdleWriter, TickIndex)]) -> Vec<IdleWriterEntry> {
    found
        .iter()
        .map(|(writer, tick)| {
            let (system, cause) = match writer {
                IdleWriter::System(name) => (Some((*name).to_owned()), "system"),
                IdleWriter::Structure => (None, "structure"),
                IdleWriter::Event => (None, "event"),
                IdleWriter::ExclusiveResource => (None, "exclusive_resource"),
            };
            IdleWriterEntry {
                system,
                cause: cause.to_owned(),
                tick: tick.0,
            }
        })
        .collect()
}

/// Gives back the ends of the calls of control the conductor posted in the cell of `lot`, in
/// their order, at the step still to open: by node 1 of a lot without a step, or by a lot of
/// service, the one lot a track whose slot of steps is empty plays. One test without any.
pub(crate) fn give_ends(lot: &mut TrackLot) {
    if !lot.control.has_finish() {
        return;
    }
    let tick = lot.plan.first;
    for finish in lot.control.take_finish().as_mut_slice() {
        give_end(&mut lot.boundary, &lot.control.idle, tick, finish);
    }
}

/// A lot of service of a track whose slot of steps is empty: the calls that wait for the track,
/// played as node 1 of a lot without a step plays them, since none can leave. The commands
/// of the systems first, then the ends the conductor posted, the calls of the surfaces, and the
/// reads, which no node 2 plays here. The budget is the one node 1 last read: the versions of
/// settings wait in the mailbox for a lot of steps, so no copy moved since.
pub(crate) fn play_calls(lot: &mut TrackLot) -> Result<(), TaskFault> {
    let Some(registry) = lot.boundary.registry() else {
        return Ok(());
    };
    let (tick, track) = (lot.plan.first, lot.track());
    lot.boundary
        .play_sent(&registry, &mut lot.world, (tick, track), &mut lot.control)
        .map_err(fault)?;
    give_ends(lot);
    let Some(report) = lot.boundary.play_surfaces(
        &registry,
        &mut lot.world,
        (tick, false, track),
        &mut lot.control,
    ) else {
        return Ok(());
    };
    #[cfg(feature = "rollback")]
    if lot.control.turn().is_some() {
        crate::resim::settle_turn(lot, false).map_err(fault)?;
    }
    if report.global > 0 {
        lot.wants_service = true;
    }
    if let Some(keys) = ReadsKeys::of(lot.world.types())
        && lot.boundary.hand_deadline(&mut lot.world, keys, &report)
    {
        lot.boundary
            .play_reads(&registry, &lot.world, keys, report.reads_deadline);
    }
    Ok(())
}

/// Gives back the end of a call of control `finish`, at the boundary of `tick`: its values
/// written into the result its handler left, or its error; what a `frame.idle.check` found is
/// read from `idle`.
fn give_end(
    boundary: &mut TrackBoundary,
    idle: &IdleRecord,
    tick: TickIndex,
    finish: &mut ControlFinish,
) {
    let held = finish.held;
    let outcome = match &finish.end {
        ControlEnd::Paused {
            unchanged: true, ..
        }
        | ControlEnd::Resumed {
            unchanged: true, ..
        } => HeldOutcome::Unchanged,
        ControlEnd::Failed(error) => HeldOutcome::Failed(error.clone()),
        // Its text and its details built here, on a worker, in a lot without a step
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/014-decoupage-en-lots.md` A69.14 (c)).
        ControlEnd::FailedWith(failure) => HeldOutcome::Failed(failure.error()),
        _ => HeldOutcome::Done,
    };
    // Called for an end done or unchanged only, on a worker: the lists of a group are the one
    // allocation of the answer, never in a step.
    let end = &finish.end;
    let mut write = |out: &mut dyn Reflect| match end {
        ControlEnd::Stepped {
            steps_played,
            last_tick,
            cut_short,
            realigned_from,
        } => {
            if let Some(result) = value_as_mut::<StepResult>(out) {
                result.steps_played = *steps_played;
                result.last_tick = last_tick.map(|tick| tick.0);
                result.cut_short = *cut_short;
                result.realigned_from = member_steps(realigned_from);
            }
        }
        ControlEnd::Paused {
            paused_at,
            group,
            members,
            ..
        } => {
            if let Some(result) = value_as_mut::<PauseResult>(out) {
                result.paused_at = paused_at.0;
                result.group = Some(u32::from(group.to_raw()));
                result.members = member_steps(members);
                result.aligned = members.iter().all(|(_, at)| at == paused_at);
            }
        }
        ControlEnd::Resumed {
            resumed_at,
            realigned_from,
            ..
        } => {
            if let Some(result) = value_as_mut::<ResumeResult>(out) {
                result.resumed_at = resumed_at.0;
                result.realigned_from = member_steps(realigned_from);
            }
        }
        ControlEnd::IdleChecked {
            ticks_played,
            cut_short,
        } => {
            if let Some(result) = value_as_mut::<IdleCheckResult>(out) {
                let (would_sleep_from, writers) = idle.found();
                result.ticks_played = *ticks_played;
                result.would_sleep_from = would_sleep_from.map(|tick| tick.0);
                result.writers = idle_writers(writers);
                result.cut_short = *cut_short;
            }
        }
        #[cfg(feature = "rollback")]
        ControlEnd::PlayedAgain(steps) => crate::resim::commands::write_played_again(steps, out),
        ControlEnd::Failed(_) | ControlEnd::FailedWith(_) => {}
    };
    #[cfg(feature = "rollback")]
    if let (ControlEnd::PlayedAgain(steps), Some(registry)) = (end, boundary.registry()) {
        crate::resim::commands::tell_played_again(steps, &registry, tick, held.call());
    }
    boundary.answer_held(
        tick,
        held,
        HeldEnd {
            outcome,
            write: &mut write,
        },
    );
}

/// Writes the clock of the step, in a world that holds it (`STEP_RESOURCES`), by its key found
/// at the assembly: after the clock of the previous step when `later` says it is one of this
/// lot, from the plan otherwise.
#[inline]
fn write_clock(
    world: &mut World,
    key: Option<ResourceKey>,
    plan: &LotPlan,
    later: bool,
) -> SimClock {
    let Some(Ok(mut held)) = key.map(|key| world.resource_mut_at::<SimClock>(key)) else {
        return plan.clock(0);
    };
    let previous = *held;
    let clock = if later && previous.tick.0.checked_add(1) == Some(plan.first.0) {
        plan.clock_after(previous)
    } else {
        plan.clock(0)
    };
    *held = clock;
    clock
}
