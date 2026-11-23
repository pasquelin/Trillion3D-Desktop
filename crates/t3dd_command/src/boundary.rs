//! The boundary of a track (docs/design/commandes.md §5, §3.15, §3.16): the work of the two
//! nodes of the graph of a step, which `t3dd_frame` builds; this crate knows the world only
//! through `WorldAccess` and `WorldRead`. Node 1 ("boundary and clock", exclusive) gives back
//! the envelopes left waiting, takes the calls of the surfaces, applies the game actions of
//! the step in the order of their stamps (out of the budget), then the other calls in their
//! order of arrival under the budget, and ranges the reads of the step for node 2 ("boundary
//! reads", parallel). Nothing allocates and nothing waits: the boxes of the calls are moved,
//! the tables were reserved when the track was born, a full outbound queue keeps its
//! envelopes in the waiting table of the track.

use core::ops::Range;
use core::sync::atomic::Ordering;
use std::collections::VecDeque;

use t3dd_base::{IdSource, Nanos, PlayerId, TickIndex, TrackId};
use t3dd_collections::{BoundedQueue, SequencedRing};
use t3dd_reflect::{Reflect, Reflected};

use crate::codes;
use crate::context::{
    CallSite, ControlCtx, DestroyCtx, EditCtx, ExternalCtx, ObserveCtx, PlayCtx, WorldAccess,
    WorldRead,
};
use crate::decl::{CommandDecl, CommandId, Effect, Entry, PlayKind, Scope, TypedCommand};
use crate::envelope::{CallKind, Envelope, Status, Warnings};
use crate::error::CommandError;
use crate::gate::finish;
use crate::history::StepSink;
use crate::ids::{CallOrigin, DocumentId, GestureId, SourceId, StepGroup, StepScope};
use crate::play::{Admission, DateKind, PlayLimits, PlayStamp, PlayerTable, StampTarget};
use crate::record::CallRecordEntry;
use crate::registry::{Registry, TrackInbound, capacity};
use crate::settings::{BoundaryBudget, LiveSettings, NS_PER_MS};

/// The reads of a step, ranged by node 1 for node 2: a resource of the world of each track
/// (wrapped by the ECS in a resource of the foundation).
pub struct BoundaryReads {
    pending: BoundedQueue<Box<Envelope>>,
    finished: BoundedQueue<Box<Envelope>>,
}

impl BoundaryReads {
    /// The table of reads of a track, reserved when the track is born.
    pub fn new(inbound_capacity: u32) -> Self {
        Self {
            pending: BoundedQueue::new(capacity(inbound_capacity)),
            finished: BoundedQueue::new(capacity(inbound_capacity)),
        }
    }
}

/// The open gestures of a track: a gesture belongs to the source that opened it.
pub(crate) struct GestureTable {
    pub(crate) open: Vec<OpenGesture>,
    next: u64,
}

/// One open gesture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenGesture {
    pub(crate) id: GestureId,
    pub(crate) document: Option<DocumentId>,
    pub(crate) source: SourceId,
    pub(crate) label: &'static str,
    pub(crate) opened_ns: u64,
}

impl GestureTable {
    fn new(max_open: u32) -> Self {
        Self {
            open: Vec::with_capacity(usize::try_from(max_open).unwrap_or(0)),
            next: 1,
        }
    }

    /// Opens a gesture, at most `max_open`.
    pub(crate) fn open(
        &mut self,
        document: Option<DocumentId>,
        source: SourceId,
        label: &'static str,
        now_ns: u64,
        max_open: u32,
    ) -> Option<GestureId> {
        if self.open.len() >= usize::try_from(max_open).unwrap_or(0) {
            return None;
        }
        let id = GestureId(self.next);
        self.next += 1;
        self.open.push(OpenGesture {
            id,
            document,
            source,
            label,
            opened_ns: now_ns,
        });
        Some(id)
    }

    /// Closes a gesture.
    pub(crate) fn close(&mut self, id: GestureId) -> bool {
        let before = self.open.len();
        self.open.retain(|gesture| gesture.id != id);
        self.open.len() != before
    }

    /// The gesture of `source` on `document`.
    fn of(&self, source: SourceId, label: &'static str) -> Option<&OpenGesture> {
        self.open
            .iter()
            .find(|gesture| gesture.source == source && gesture.label == label)
    }

    /// Closes the gestures past their duration.
    fn expire(&mut self, now_ns: u64, max_ns: u64) -> usize {
        let before = self.open.len();
        self.open
            .retain(|gesture| now_ns.saturating_sub(gesture.opened_ns) < max_ns);
        before - self.open.len()
    }
}

/// What the boundary of a track holds of its own, reserved when the track is born, written
/// by its boundary only.
pub struct TrackCommands {
    waiting: VecDeque<Box<Envelope>>,
    deferred: VecDeque<Box<Envelope>>,
    /// Calls not over, run again first at the next boundary: a sliced undo, the end of a
    /// job applied in several slices.
    again: VecDeque<Box<Envelope>>,
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    dated: Vec<Box<Envelope>>,
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    order: Vec<Box<Envelope>>,
    capacity: usize,
    pub(crate) record: Option<SequencedRing<CallRecordEntry>>,
    pub(crate) ids: IdSource,
    pub(crate) gestures: GestureTable,
    rank: u32,
}

impl TrackCommands {
    /// The number of envelopes waiting for a place in the outbound queue.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// The number of calls accepted and not yet applied.
    pub fn deferred(&self) -> usize {
        self.deferred.len()
    }

    /// The number of game actions waiting for their date.
    pub fn dated(&self) -> usize {
        self.dated.len()
    }

    /// Installs the source of identities of a replayed script; gives back the one it
    /// replaces.
    pub fn install_ids(&mut self, ids: IdSource) -> IdSource {
        core::mem::replace(&mut self.ids, ids)
    }
}

/// What node 1 receives: the world of its track in exclusive, the history, the step, the
/// budget and the bounds of the game actions read in the version of settings applied to
/// this world, and what the boundary holds of its own.
pub struct BoundaryInput<'w> {
    /// The world of the track.
    pub world: &'w mut dyn WorldAccess,
    /// The history of the documents of the track.
    pub steps: &'w mut dyn StepSink,
    /// The step that begins.
    pub tick: TickIndex,
    /// The track.
    pub track: TrackId,
    /// The budget of the boundary.
    pub budget: BoundaryBudget,
    /// The bounds of node 1.
    pub play_limits: PlayLimits,
    /// What the boundary holds of its own.
    pub commands: &'w mut TrackCommands,
}

/// What a boundary did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BoundaryReport {
    /// Calls applied.
    pub applied: u32,
    /// Game actions applied.
    pub play_applied: u32,
    /// Game actions refused at node 1.
    pub play_refused: u32,
    /// Calls left for the next boundary by the budget.
    pub deferred_by_budget: u32,
    /// Reads ranged for node 2.
    pub reads: u32,
    /// Global commands handed to the service lot.
    pub global: u32,
    /// Commands that alone passed the budget.
    pub slow: u32,
    /// Whether the endpoint was woken.
    pub woke: bool,
}

/// What node 2 did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReadReport {
    /// Reads played.
    pub played: u32,
    /// Reads left for the next step: not begun at the deadline.
    pub left: u32,
}

impl Registry {
    /// Opens the commands of a track, when it is born: its inbound queue, its tables
    /// reserved now.
    pub fn open_track(&self, track: TrackId, limits: &PlayLimits) -> Option<TrackCommands> {
        let inbound = self.open_inbound(track, limits)?;
        inbound.next_tick.store(0, Ordering::Release);
        let capacity = usize::try_from(LiveSettings::get(&self.live.inbound_capacity)).ok()?;
        let pending = usize::try_from(limits.pending_capacity).ok()?;
        let per_step =
            usize::try_from(limits.max_per_tick.saturating_mul(limits.max_players)).ok()?;
        Some(TrackCommands {
            waiting: VecDeque::with_capacity(capacity + pending),
            deferred: VecDeque::with_capacity(capacity),
            again: VecDeque::with_capacity(capacity),
            dated: Vec::with_capacity(pending),
            order: Vec::with_capacity(per_step.min(pending).max(1)),
            capacity,
            record: None,
            ids: IdSource::new(self.host.session_seed, 0).ok()?,
            gestures: GestureTable::new(LiveSettings::get(&self.live.gesture_max_open)),
            rank: 0,
        })
    }

    /// Closes a track: its calls are refused afterwards.
    pub fn close_track(&self, track: TrackId) {
        if let Some(inbound) = self.tracks.get(usize::from(track.to_raw())) {
            inbound.open.store(false, Ordering::Release);
        }
    }
}

/// Puts an envelope out: the outbound queue, or the waiting table of the track when it is
/// full. Nothing is lost, nothing waits.
fn put_out(
    registry: &Registry,
    waiting: &mut VecDeque<Box<Envelope>>,
    envelope: Box<Envelope>,
    woke: &mut bool,
) {
    match registry.outbound.push(envelope) {
        Ok(()) => *woke = true,
        Err(envelope) => waiting.push_back(envelope),
    }
}

/// The work of node 1: envelopes left waiting, game actions of the step, surface writes
/// under the budget, then the reads of the step ranged for node 2.
pub fn apply_surface_writes(registry: &Registry, input: BoundaryInput<'_>) -> BoundaryReport {
    let BoundaryInput {
        world,
        steps,
        tick,
        track,
        budget,
        play_limits,
        commands,
    } = input;
    let mut report = BoundaryReport::default();
    let start = registry.clock.now().0;
    let mut woke = false;
    commands.rank = 0;
    let Some(inbound) = registry.track(track) else {
        return report;
    };
    inbound.next_tick.store(tick.0 + 1, Ordering::Release);
    if track == crate::gate::MAIN_TRACK && !registry.sleepers.is_empty() {
        registry.wake_sleepers(tick);
    }
    let gesture_max_ns =
        u64::from(LiveSettings::get(&registry.live.gesture_max_duration_ms)) * NS_PER_MS;
    commands.gestures.expire(start, gesture_max_ns);
    // 1. The envelopes left waiting, then the reads finished by node 2.
    while let Some(envelope) = commands.waiting.pop_front() {
        if let Err(envelope) = registry.outbound.push(envelope) {
            commands.waiting.push_front(envelope);
            break;
        }
        woke = true;
    }
    crate::context::with_resource::<BoundaryReads, _>(&*world, |reads| {
        while let Some(envelope) = reads.finished.pop() {
            put_out(registry, &mut commands.waiting, envelope, &mut woke);
        }
    })
    .ok();
    // 2. The calls not over at the last boundary first, then those of the surfaces: every
    // accepted call has a place for its envelope.
    while let Some(envelope) = commands.again.pop_back() {
        commands.deferred.push_front(envelope);
    }
    while commands.waiting.len() + commands.deferred.len() < commands.capacity {
        let Some(envelope) = inbound.inbound.pop() else {
            break;
        };
        if envelope.kind == CallKind::SourceEnded {
            let source = envelope.invocation.source;
            crate::context::with_resource_mut::<PlayerTable, _>(&mut *world, |table| {
                table.source_ended(source);
            })
            .ok();
            continue;
        }
        let is_play = envelope.stamp.is_some()
            && envelope
                .command
                .and_then(|id| registry.decl(id))
                .is_some_and(|decl| decl.play == PlayKind::Input);
        if is_play {
            if commands.dated.len() < commands.dated.capacity() {
                commands.dated.push(envelope);
            } else {
                let mut envelope = envelope;
                envelope.fail(play_error(Admission::TooManySources, true));
                put_out(registry, &mut commands.waiting, envelope, &mut woke);
            }
        } else {
            commands.deferred.push_back(envelope);
        }
    }
    // 3. (a′) The game actions of this step, in the order of their stamps, out of the budget.
    play_actions(
        registry,
        world,
        tick,
        track,
        budget,
        play_limits,
        commands,
        &mut report,
        &mut woke,
    );
    // 4. The other calls, in their order of arrival, under the budget.
    let budget_ns = budget.budget_ns();
    while let Some(mut envelope) = commands.deferred.pop_front() {
        let now = registry.clock.now().0;
        if let Some(budget_ns) = budget_ns
            && report.applied > 0
            && now.saturating_sub(start) >= budget_ns
        {
            commands.deferred.push_front(envelope);
            report.deferred_by_budget = u32::try_from(commands.deferred.len()).unwrap_or(u32::MAX);
            registry
                .counters
                .deferred_by_budget
                .fetch_add(u64::from(report.deferred_by_budget), Ordering::Relaxed);
            break;
        }
        let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
            envelope.fail(crate::gate::internal());
            put_out(registry, &mut commands.waiting, envelope, &mut woke);
            continue;
        };
        envelope.applied_at_tick = Some(tick);
        if envelope.kind == CallKind::JobEnd {
            let ran = apply_job_end(
                registry,
                &mut envelope,
                decl,
                world,
                steps,
                tick,
                track,
                &mut commands.ids,
            );
            if ran == Ran::Again {
                commands.again.push_back(envelope);
                continue;
            }
            registry.job_applied(&envelope);
            report.applied += 1;
            record_call(registry, commands, inbound, &envelope, tick);
            put_out(registry, &mut commands.waiting, envelope, &mut woke);
            continue;
        }
        if decl.scope == Scope::Global {
            match registry.global_queue.push(envelope) {
                Ok(()) => report.global += 1,
                Err(mut envelope) => {
                    envelope.fail(registry.busy());
                    put_out(registry, &mut commands.waiting, envelope, &mut woke);
                }
            }
            continue;
        }
        let node1_read = crate::commands::NODE1_READS.contains(&decl.name);
        if !node1_read && (envelope.dry_run || decl.effect() == Effect::Observe) {
            let mut refused = None;
            let ranged = crate::context::with_resource::<BoundaryReads, _>(&*world, |reads| {
                if let Err(back) = reads.pending.push(envelope) {
                    refused = Some(back);
                }
            });
            match (ranged, refused) {
                (Ok(()), None) => report.reads += 1,
                (_, Some(mut back)) => {
                    back.fail(registry.busy());
                    put_out(registry, &mut commands.waiting, back, &mut woke);
                }
                (Err(error), None) => {
                    // A world without a table of reads: the read never ranged; its envelope
                    // was consumed by the closure that did not run, which cannot happen.
                    let _ = error;
                }
            }
            continue;
        }
        let began = registry.clock.now().0;
        let ran = apply_one(
            registry,
            &mut envelope,
            decl,
            world,
            steps,
            tick,
            track,
            commands,
        );
        if ran == Ran::Again {
            commands.again.push_back(envelope);
            report.applied += 1;
            continue;
        }
        let took = registry.clock.now().0.saturating_sub(began);
        if budget_ns.is_some_and(|budget_ns| took > budget_ns) {
            report.slow += 1;
            registry
                .counters
                .slow_commands
                .fetch_add(1, Ordering::Relaxed);
            envelope.warnings.push(codes::SLOW_AT_BOUNDARY);
        }
        report.applied += 1;
        record_call(registry, commands, inbound, &envelope, tick);
        put_out(registry, &mut commands.waiting, envelope, &mut woke);
    }
    // The players changed only by an applied call: published then, for the bindings.
    if report.applied > 0 || report.play_applied > 0 || report.play_refused > 0 {
        crate::context::with_resource::<PlayerTable, _>(&*world, |table| {
            inbound.players.publish(table)
        })
        .ok();
    }
    if woke {
        registry.wake();
    }
    report.woke = woke;
    report
}

/// Applies the game actions due at `tick`: joined from the table of dated actions, sorted
/// in place by `(date, player, source, seq)`, admitted by the table of players (known,
/// duplicate, quota), then run.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn play_actions(
    registry: &Registry,
    world: &mut dyn WorldAccess,
    tick: TickIndex,
    track: TrackId,
    budget: BoundaryBudget,
    limits: PlayLimits,
    commands: &mut TrackCommands,
    report: &mut BoundaryReport,
    woke: &mut bool,
) {
    let lead = limits.max_lead_steps(budget.step_ns);
    let mut rank = 0;
    while rank < commands.dated.len() {
        let target = commands.dated[rank].stamp.map(|stamp| stamp.target);
        let due = target.is_some_and(|target| is_due(registry, &target, tick));
        let too_early = target
            .and_then(|target| target.as_tick())
            .is_some_and(|aimed| aimed.0 > tick.0 + lead);
        if too_early {
            let mut envelope = commands.dated.swap_remove(rank);
            envelope.fail(CommandError::new(
                codes::TOO_EARLY,
                t3dd_base::message!("the step aimed at is further than allowed ahead"),
            ));
            report.play_refused += 1;
            put_out(registry, &mut commands.waiting, envelope, woke);
            continue;
        }
        if due && commands.order.len() < commands.order.capacity() {
            commands.order.push(commands.dated.swap_remove(rank));
        } else {
            rank += 1;
        }
    }
    if commands.order.is_empty() {
        return;
    }
    commands
        .order
        .sort_unstable_by_key(|envelope| envelope.stamp.map(|stamp| stamp.order_key()));
    let steps_per_second = u64::from(registry.host.steps_per_second.max(1));
    let order = &mut commands.order;
    let admitted = crate::context::with_resource_mut::<PlayerTable, _>(&mut *world, |table| {
        for envelope in order.iter_mut() {
            let Some(stamp) = envelope.stamp else {
                continue;
            };
            let rate = envelope
                .command
                .and_then(|id| registry.decl(id))
                .map_or(0, |decl| decl.play_rate);
            let quota = if rate == 0 {
                limits.max_per_tick
            } else {
                u32::try_from(u64::from(rate).div_ceil(steps_per_second).max(1)).unwrap_or(u32::MAX)
            };
            let late = stamp.target.as_tick().is_some_and(|aimed| aimed < tick);
            match table.admit(&stamp, tick, quota, late) {
                Admission::Apply => {}
                Admission::Duplicate => {
                    envelope.status = Status::Unchanged;
                    envelope.warnings.push(codes::DUPLICATE);
                }
                refusal => envelope.fail(play_error(refusal, false)),
            }
        }
    });
    if admitted.is_err() {
        for envelope in order.iter_mut() {
            if envelope
                .stamp
                .is_some_and(|stamp| stamp.player != PlayerId::WORLD)
            {
                envelope.fail(play_error(Admission::UnknownPlayer, false));
            }
        }
    }
    let mut order = core::mem::take(&mut commands.order);
    for mut envelope in order.drain(..) {
        if envelope.status == Status::Pending {
            run_play(registry, &mut envelope, world);
            if envelope.status != Status::Failed {
                report.play_applied += 1;
            }
        } else if envelope.status == Status::Failed {
            report.play_refused += 1;
        }
        envelope.applied_at_tick = Some(tick);
        if let Some(aimed) = envelope.stamp.and_then(|stamp| stamp.target.as_tick()) {
            envelope.late_by = tick.0.saturating_sub(aimed.0);
        }
        if let Some(inbound) = registry.track(track) {
            record_call(registry, commands, inbound, &envelope, tick);
        }
        put_out(registry, &mut commands.waiting, envelope, woke);
    }
    commands.order = order;
}

/// Whether a stored date is due at `tick`.
fn is_due(registry: &Registry, target: &StampTarget, tick: TickIndex) -> bool {
    match target.kind {
        DateKind::Tick => target.as_tick().is_some_and(|aimed| aimed <= tick),
        _ => {
            let Some(base) = registry.time_bases.get(usize::from(target.base.0)) else {
                return true;
            };
            match base.span_of_step(tick) {
                Some((_, end)) => crate::gate::instant(target) < end,
                None => false,
            }
        }
    }
}

/// The error of a refusal of node 1.
fn play_error(admission: Admission, table_full: bool) -> CommandError {
    if table_full {
        return CommandError::new(
            codes::TOO_MANY_PENDING,
            t3dd_base::message!("the table of dated actions of the track is full"),
        )
        .worth_retrying();
    }
    match admission {
        Admission::UnknownPlayer => CommandError::new(
            codes::UNKNOWN_PLAYER,
            t3dd_base::message!("the player is unknown or removed in this world"; hint_command = "play.player.list"),
        ),
        Admission::RateLimited => CommandError::new(
            codes::RATE_LIMITED,
            t3dd_base::message!("the quota of the player for this step is spent"),
        )
        .worth_retrying(),
        Admission::TooManySources => CommandError::new(
            codes::TOO_MANY_SOURCES,
            t3dd_base::message!("more living sources for this player than its windows"),
        ),
        Admission::Apply | Admission::Duplicate => crate::gate::internal(),
    }
}

/// Runs a game action.
fn run_play(registry: &Registry, envelope: &mut Envelope, world: &mut dyn WorldAccess) {
    let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
        envelope.fail(crate::gate::internal());
        return;
    };
    let (Some(args), Some(mut result), Some(stamp)) =
        (envelope.args.take(), envelope.result.take(), envelope.stamp)
    else {
        envelope.fail(crate::gate::internal());
        return;
    };
    let outcome = match decl.entry {
        Entry::Play(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut PlayCtx {
                world,
                stamp: &stamp,
            },
        ),
        _ => Err(crate::gate::internal()),
    };
    envelope.args = Some(args);
    envelope.result = Some(result);
    finish(envelope, outcome);
}

/// Whether a call applied at a boundary is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ran {
    /// Over: its envelope goes out.
    Over,
    /// Not over: it runs again first at the next boundary.
    Again,
}

/// Applies the end of a job on the world of its track: an internal continuation, one slice
/// per boundary while it answers `Continue`, all under the scope of its call (one step).
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn apply_job_end(
    registry: &Registry,
    envelope: &mut Envelope,
    decl: &'static CommandDecl,
    world: &mut dyn WorldAccess,
    steps: &mut dyn StepSink,
    tick: TickIndex,
    track: TrackId,
    ids: &mut IdSource,
) -> Ran {
    let (Some(apply), Some(args), Some(mut result)) =
        (decl.apply, envelope.args.take(), envelope.result.take())
    else {
        envelope.fail(crate::gate::internal());
        return Ran::Over;
    };
    let mut warnings = core::mem::take(&mut envelope.warnings);
    let mut ctx = EditCtx {
        site: CallSite {
            registry,
            track,
            tick,
            warnings: &mut warnings,
            source: None,
            gestures: None,
            steps: None,
            files: None,
        },
        world,
        steps,
        ids,
        scope: StepScope {
            invocation: envelope.invocation,
            group: envelope.group,
            label: decl.name,
            author: envelope.author,
        },
        gesture: None,
        undo: None,
        again: false,
    };
    let outcome = apply(args.as_ref(), result.as_mut(), &mut ctx);
    let undo = ctx.undo;
    envelope.warnings = warnings;
    envelope.args = Some(args);
    envelope.result = Some(result);
    match outcome {
        Ok(crate::decl::JobStep::Continue) => Ran::Again,
        Ok(crate::decl::JobStep::Done) => {
            envelope.undo = undo;
            finish(envelope, Ok(crate::decl::Applied::Done));
            Ran::Over
        }
        Err(error) => {
            finish(envelope, Err(error));
            Ran::Over
        }
    }
}

/// Applies one call of a surface on the world of its track.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of node 1, each borrowed apart"
)]
fn apply_one(
    registry: &Registry,
    envelope: &mut Envelope,
    decl: &'static CommandDecl,
    world: &mut dyn WorldAccess,
    steps: &mut dyn StepSink,
    tick: TickIndex,
    track: TrackId,
    commands: &mut TrackCommands,
) -> Ran {
    let (Some(args), Some(mut result)) = (envelope.args.take(), envelope.result.take()) else {
        envelope.fail(crate::gate::internal());
        return Ran::Over;
    };
    let mut warnings = core::mem::take(&mut envelope.warnings);
    let mut undo = None;
    let mut again = false;
    let edit_group = match decl.entry {
        Entry::Edit(_) => Some(gesture_group(
            registry,
            envelope,
            decl,
            args.as_ref(),
            commands,
        )),
        _ => None,
    };
    let outcome = {
        let is_edit = edit_group.is_some();
        let is_read = matches!(decl.entry, Entry::Observe(_));
        let mut steps: Option<&mut dyn StepSink> = Some(&mut *steps);
        let site = CallSite {
            registry,
            track,
            tick,
            warnings: &mut warnings,
            source: None,
            gestures: if is_edit {
                None
            } else {
                Some(&mut commands.gestures)
            },
            steps: if is_read { steps.take() } else { None },
            files: None,
        };
        match decl.entry {
            Entry::Control(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ControlCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::Edit(handler) => match (edit_group, steps.take()) {
                (Some(Ok((group, gesture))), Some(steps)) => {
                    let mut ctx = EditCtx {
                        site,
                        world,
                        steps,
                        ids: &mut commands.ids,
                        scope: StepScope {
                            invocation: envelope.invocation,
                            group,
                            label: decl.name,
                            author: envelope.author,
                        },
                        gesture,
                        undo: None,
                        again: false,
                    };
                    let outcome = handler(args.as_ref(), result.as_mut(), &mut ctx);
                    undo = ctx.undo;
                    again = ctx.again;
                    outcome
                }
                (Some(Err(error)), _) => Err(error),
                _ => Err(crate::gate::internal()),
            },
            Entry::Destroy(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut DestroyCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::External(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ExternalCtx {
                    site,
                    world: Some(world),
                },
            ),
            Entry::Observe(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ObserveCtx {
                    site,
                    world: Some(&*world),
                },
            ),
            Entry::Play(_) | Entry::Persist(_) | Entry::Background { .. } => {
                Err(crate::gate::internal())
            }
        }
    };
    envelope.warnings = warnings;
    envelope.undo = undo;
    envelope.args = Some(args);
    if again && outcome.is_ok() {
        envelope.result = Some(result);
        return Ran::Again;
    }
    if is_files_in_job(&outcome) {
        registry.continue_as_job(envelope, decl);
        return Ran::Over;
    }
    envelope.result = Some(result);
    finish(envelope, outcome);
    Ran::Over
}

/// Whether a handler stopped because it reached files on a thread of a frame.
pub(crate) fn is_files_in_job(outcome: &crate::decl::HandlerResult) -> bool {
    outcome
        .as_ref()
        .is_err_and(|error| error.code() == codes::FILES_IN_JOB)
}

/// The group of the step of an `edit` call: a command of gesture opens, feeds and closes
/// its gesture by its argument `phase` (`begin`, `update`, `end`).
fn gesture_group(
    registry: &Registry,
    envelope: &Envelope,
    decl: &'static CommandDecl,
    args: &dyn Reflect,
    commands: &mut TrackCommands,
) -> Result<(StepGroup, Option<(DocumentId, GestureId)>), CommandError> {
    let Some(_kind) = decl.gesture else {
        let open = commands
            .gestures
            .open
            .iter()
            .find(|gesture| {
                gesture.source == envelope.invocation.source
                    && Some(gesture.id) == group_gesture(envelope.group)
            })
            .and_then(|gesture| gesture.document.map(|document| (document, gesture.id)));
        return Ok((envelope.group, open));
    };
    let phase = decl
        .args
        .field_rank("phase")
        .and_then(|rank| args.field(rank))
        .and_then(Reflect::variant_rank)
        .unwrap_or(GESTURE_UPDATE);
    let source = envelope.invocation.source;
    let now = registry.clock.now().0;
    let max_open = LiveSettings::get(&registry.live.gesture_max_open);
    let id = match (phase, commands.gestures.of(source, decl.name)) {
        (GESTURE_BEGIN, Some(open)) => open.id,
        (GESTURE_BEGIN, None) | (_, None) => commands
            .gestures
            .open(None, source, decl.name, now, max_open)
            .ok_or_else(|| {
                CommandError::new(
                    codes::LIMIT_EXCEEDED,
                    t3dd_base::message!("too many gestures are open on this track"; hint_command = "gesture.list"),
                )
            })?,
        (_, Some(open)) => open.id,
    };
    if phase == GESTURE_END {
        commands.gestures.close(id);
    }
    Ok((StepGroup::Gesture(id), None))
}

/// The gesture of a group, when it is one.
fn group_gesture(group: StepGroup) -> Option<GestureId> {
    match group {
        StepGroup::Gesture(id) => Some(id),
        _ => None,
    }
}

/// The ranks of the variants of the argument `phase` of a command of gesture.
const GESTURE_BEGIN: usize = 0;
const GESTURE_UPDATE: usize = 1;
const GESTURE_END: usize = 2;

/// Writes the fixed record of an applied call in the ring of its track.
fn record_call(
    registry: &Registry,
    commands: &mut TrackCommands,
    inbound: &TrackInbound,
    envelope: &Envelope,
    tick: TickIndex,
) {
    let rank = commands.rank;
    commands.rank += 1;
    let ring = commands.record.get_or_insert_with(|| {
        let ring = SequencedRing::new(capacity(LiveSettings::get(
            &registry.live.session_calls_capacity,
        )));
        let _ = inbound.record.set(ring.reader());
        ring
    });
    ring.push(CallRecordEntry::of(registry, envelope, tick, rank));
}

/// The number of reads ranged for node 2: zero, the node finishes in place without a task.
pub fn boundary_read_count(world: &dyn WorldRead) -> u32 {
    crate::context::with_resource::<BoundaryReads, _>(world, |reads| {
        u32::try_from(reads.pending.len()).unwrap_or(u32::MAX)
    })
    .unwrap_or(0)
}

/// The work of node 2: plays up to `range.len()` reads, each seeing the state after the
/// writes of node 1; a read not begun at `deadline` waits for the next step.
pub fn play_boundary_reads(
    registry: &Registry,
    world: &dyn WorldRead,
    range: Range<u32>,
    deadline: Nanos,
) -> ReadReport {
    let mut report = ReadReport::default();
    let wanted = range.end.saturating_sub(range.start);
    crate::context::with_resource::<BoundaryReads, _>(world, |reads| {
        for _ in 0..wanted {
            let Some(mut envelope) = reads.pending.pop() else {
                break;
            };
            if registry.clock.now() >= deadline {
                if let Err(back) = reads.pending.push(envelope) {
                    drop(back);
                }
                report.left += 1;
                continue;
            }
            play_read(registry, &mut envelope, world);
            report.played += 1;
            if let Err(envelope) = registry.outbound.push(envelope)
                && let Err(envelope) = reads.finished.push(envelope)
            {
                drop(envelope);
            }
        }
    })
    .ok();
    if report.played > 0 {
        registry.wake();
    }
    report
}

/// Plays one read.
fn play_read(registry: &Registry, envelope: &mut Envelope, world: &dyn WorldRead) {
    let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
        envelope.fail(crate::gate::internal());
        return;
    };
    if envelope.dry_run {
        registry.plan_now(envelope, decl, Some(world));
        return;
    }
    let (Some(args), Some(mut result)) = (envelope.args.take(), envelope.result.take()) else {
        envelope.fail(crate::gate::internal());
        return;
    };
    let mut warnings = Warnings::default();
    let outcome = match decl.entry {
        Entry::Observe(handler) => handler(
            args.as_ref(),
            result.as_mut(),
            &mut ObserveCtx {
                site: CallSite {
                    registry,
                    track: envelope.track,
                    tick: envelope.applied_at_tick.unwrap_or(TickIndex(0)),
                    warnings: &mut warnings,
                    source: None,
                    gestures: None,
                    steps: None,
                    files: None,
                },
                world: Some(world),
            },
        ),
        _ => Err(crate::gate::internal()),
    };
    envelope.warnings = warnings;
    envelope.args = Some(args);
    if is_files_in_job(&outcome) {
        registry.continue_as_job(envelope, decl);
        return;
    }
    envelope.result = Some(result);
    finish(envelope, outcome);
}

/// What node S2 of the service lot receives: what it lends, the history, the step.
pub struct GlobalInput<'w> {
    /// The modules and worlds the service lot lends, presented as resources.
    pub lent: &'w mut dyn WorldAccess,
    /// The history.
    pub steps: &'w mut dyn StepSink,
    /// The step of the main track that accepted them.
    pub tick: TickIndex,
    /// The envelopes left waiting by a full outbound queue.
    pub waiting: &'w mut VecDeque<Box<Envelope>>,
    /// The source of identities of the service lot: what the end of a global job creates.
    pub ids: &'w mut IdSource,
}

/// The work of node S2: the global commands accepted at the boundary of the main track,
/// run on a worker of the service lot, never in a boundary nor on the conductor.
pub fn apply_global_writes(registry: &Registry, input: GlobalInput<'_>) -> BoundaryReport {
    let GlobalInput {
        lent,
        steps,
        tick,
        waiting,
        ids,
    } = input;
    // The ends of global jobs not over at this pass go on at the next one: each envelope
    // of the queue is taken once per pass.
    let mut report = BoundaryReport::default();
    let mut woke = false;
    // The jobs whose operation of storage ended go on: a service of the lot, never a frame.
    registry.service_storage();
    while let Some(envelope) = waiting.pop_front() {
        if let Err(envelope) = registry.outbound.push(envelope) {
            waiting.push_front(envelope);
            break;
        }
        woke = true;
    }
    let mut left = registry.global_queue.len();
    while left > 0 {
        left -= 1;
        let Some(mut envelope) = registry.global_queue.pop() else {
            break;
        };
        let Some(decl) = envelope.command.and_then(|id| registry.decl(id)) else {
            continue;
        };
        if envelope.kind == CallKind::JobEnd {
            let ran = apply_job_end(
                registry,
                &mut envelope,
                decl,
                &mut *lent,
                &mut *steps,
                tick,
                crate::gate::MAIN_TRACK,
                &mut *ids,
            );
            if ran == Ran::Again {
                if let Err(mut envelope) = registry.global_queue.push(envelope) {
                    envelope.fail(registry.busy());
                    registry.job_applied(&envelope);
                    waiting.push_back(envelope);
                }
                continue;
            }
            registry.job_applied(&envelope);
            report.applied += 1;
            match registry.outbound.push(envelope) {
                Ok(()) => woke = true,
                Err(envelope) => waiting.push_back(envelope),
            }
            continue;
        }
        let (Some(args), Some(mut result)) = (envelope.args.take(), envelope.result.take()) else {
            continue;
        };
        let mut warnings = Warnings::default();
        let site = CallSite {
            registry,
            track: crate::gate::MAIN_TRACK,
            tick,
            warnings: &mut warnings,
            source: None,
            gestures: None,
            steps: None,
            files: None,
        };
        let _ = &steps;
        let outcome = match decl.entry {
            Entry::Control(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ControlCtx {
                    site,
                    world: Some(&mut *lent),
                },
            ),
            Entry::Destroy(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut DestroyCtx {
                    site,
                    world: Some(&mut *lent),
                },
            ),
            Entry::External(handler) => handler(
                args.as_ref(),
                result.as_mut(),
                &mut ExternalCtx {
                    site,
                    world: Some(&mut *lent),
                },
            ),
            _ => Err(crate::gate::internal()),
        };
        envelope.warnings = warnings;
        envelope.args = Some(args);
        if is_files_in_job(&outcome) {
            registry.continue_as_job(&mut envelope, decl);
        } else {
            envelope.result = Some(result);
            finish(&mut envelope, outcome);
        }
        report.applied += 1;
        match registry.outbound.push(envelope) {
            Ok(()) => woke = true,
            Err(envelope) => waiting.push_back(envelope),
        }
    }
    if woke {
        registry.wake();
    }
    report.woke = woke;
    report
}

/// What the drain of the commands sent by systems receives next to the world (ECS §3.8):
/// the registry, the step, the track, the history, the source of identities, and where the
/// outcome is recorded.
pub trait SentCommandSink {
    /// The registry.
    fn registry(&self) -> &Registry;
    /// The step being applied.
    fn tick(&self) -> TickIndex;
    /// The track.
    fn track(&self) -> TrackId;
    /// The history.
    fn steps(&mut self) -> &mut dyn StepSink;
    /// The source of identities of the track.
    fn ids(&mut self) -> &mut IdSource;
    /// The rank of the next command in the order of the key: the number of a game action.
    fn next_rank(&mut self) -> u32;
    /// Records the outcome of a command (counted for the diagnosis, not replayed).
    fn record(&mut self, command: CommandId, status: Status);
}

/// Runs a command sent by a system, on `&mut World`, without serialization: the drain
/// function monomorphized for `C`, which `World::drain_sent_commands` calls in the order of
/// the key. Its result lives on the stack: nothing allocates for a type whose starting value
/// is its `Default`.
#[inline]
pub fn run_sent<C: TypedCommand>(
    args: &C::Args,
    world: &mut dyn WorldAccess,
    sink: &mut dyn SentCommandSink,
) {
    match <C::Result as Reflected>::starting() {
        Some(mut result) => run_sent_erased(C::DECL, args, &mut result, world, sink),
        None => record_refusal(C::DECL, sink),
    }
}

/// The erased core of `run_sent`.
pub fn run_sent_erased(
    decl: &'static CommandDecl,
    args: &dyn Reflect,
    result: &mut dyn Reflect,
    world: &mut dyn WorldAccess,
    sink: &mut dyn SentCommandSink,
) {
    let Some(command) = sink.registry().find(decl.name) else {
        return;
    };
    if decl.scope != Scope::Track {
        sink.record(command, Status::Failed);
        return;
    }
    let tick = sink.tick();
    let track = sink.track();
    let mut warnings = Warnings::default();
    let outcome = match decl.entry {
        Entry::Play(handler) => {
            let stamp = PlayStamp {
                player: PlayerId::WORLD,
                source: SourceId::SYSTEM,
                seq: sink.next_rank(),
                target: StampTarget::tick(tick),
                origin: CallOrigin::System,
                sub_step: 0,
            };
            handler(
                args,
                result,
                &mut PlayCtx {
                    world,
                    stamp: &stamp,
                },
            )
        }
        Entry::Control(handler) => handler(
            args,
            result,
            &mut ControlCtx {
                site: CallSite {
                    registry: sink.registry(),
                    track,
                    tick,
                    warnings: &mut warnings,
                    source: None,
                    gestures: None,
                    steps: None,
                    files: None,
                },
                world: Some(world),
            },
        ),
        _ => Err(not_sendable(decl)),
    };
    sink.record(
        command,
        match outcome {
            Ok(crate::decl::Applied::Done) => Status::Done,
            Ok(crate::decl::Applied::Unchanged) => Status::Unchanged,
            Err(_) => Status::Failed,
        },
    );
}

fn record_refusal(decl: &'static CommandDecl, sink: &mut dyn SentCommandSink) {
    if let Some(command) = sink.registry().find(decl.name) {
        sink.record(command, Status::Failed);
    }
}

/// The refusal of a command a system may not send, on the paths where the type is not known
/// at compile time.
pub fn not_sendable(decl: &'static CommandDecl) -> CommandError {
    let _ = decl;
    CommandError::new(
        codes::NOT_SENDABLE_FROM_SYSTEM,
        t3dd_base::message!(
            "the settings are global and apply in the service lot; a system cannot write one; go through a data of the world"
        ),
    )
}

/// Marks the end of a source on `track`: node 1 frees its places in the windows of
/// duplicates at the step it reads the mark.
pub fn source_ended(registry: &Registry, source: SourceId, track: TrackId) -> bool {
    let Some(inbound) = registry.track(track) else {
        return false;
    };
    let mut mark = Box::new(Envelope::new(
        crate::ids::InvocationId { source, seq: 0 },
        track,
        CallOrigin::Local,
        crate::ids::Author {
            kind: crate::ids::AuthorKind::Person,
            id: crate::ids::AuthorId(0),
        },
    ));
    mark.kind = CallKind::SourceEnded;
    inbound.inbound.push(mark).is_ok()
}
