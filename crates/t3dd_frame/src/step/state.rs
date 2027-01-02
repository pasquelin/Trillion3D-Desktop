//! The state of the boundary of a track, which travels with its lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md`
//! §3.7): the table of the commands of the track
//! (`Registry::open_track`), the history of its documents, the hook of its boundary, and the
//! budget and the bounds of node 1 with the version of the world it compared them at. Never in
//! the world (a double borrow) nor in a task (a lock): in the lot, where node 1 reaches it in
//! `&mut`. A lot moves its box; a track without a table pays one test of an `Option` per step.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::{
    ActionSources, BoundaryBudget, BoundaryHook, BoundaryInput, BoundaryReads, BoundaryReport,
    HeldCall, HeldEnd, NoDocuments, PlayLimits, PlayerTable, Registry, StepSink, TrackCommands,
    apply_surface_writes, play_boundary_reads,
};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::{EcsError, World};
use t3dd_settings::SettingSetDecl;

use super::clock::read_clock;
use super::errors;
use super::reads::{BoundaryDeadline, ReadsKeys};
use crate::commands::{LOOP_HELD_PLACES, TrackControl};
use crate::conductor::{FrameConductor, TrackClockSettings};
use crate::input::{BoundaryAt, BoundarySampler, SampleReport, Sampling};
use crate::track::FrameError;

/// How node 1 reads the budget of the boundary and the bounds of the game actions in the copies
/// of the settings of the world of its track: the two sets that hold them, and the function that
/// reads them, the declared defaults where the world has no copy. Given by the facade, which
/// declares the sets (`command.boundary_budget_permille`, `command.busy_retry_permille`,
/// `command.undo_wait_permille`, `command.play.*`), to the template of the step and to that of
/// the service, for the tracks being born.
#[derive(Clone, Copy)]
pub struct BoundarySettingsReader {
    /// The set of the budget of the boundary.
    pub budget_set: &'static SettingSetDecl,
    /// The set of the bounds of the game actions.
    pub limits_set: &'static SettingSetDecl,
    /// The budget and the bounds in the copies of `world`, for a track of `rate`.
    pub read: fn(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits),
}

impl core::fmt::Debug for BoundarySettingsReader {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BoundarySettingsReader")
            .field("budget_set", &self.budget_set.type_name)
            .field("limits_set", &self.limits_set.type_name)
            .finish_non_exhaustive()
    }
}

/// What a template that plays the commands of its tracks holds: the registry of the commands,
/// which node 1 and node 2 play the calls with, and the reader of the settings of node 1. The
/// binding of its graph places a copy in the world of the track (`STEP_RESOURCES`), where the
/// opening of the boundary takes it: one source for the table and for the nodes. Never read in
/// a step.
pub struct BoundaryCommands {
    pub(crate) registry: Arc<Registry>,
    pub(crate) reader: BoundarySettingsReader,
}

impl BoundaryCommands {
    /// A copy: the registry shared, the reader copied. Off the frame.
    pub(crate) fn share(&self) -> Self {
        Self {
            registry: Arc::clone(&self.registry),
            reader: self.reader,
        }
    }
}

/// The state of the boundary of a track, in its lot.
pub struct TrackBoundary {
    /// The table of the commands of the track, once opened, with what node 1 read.
    open: Option<OpenBoundary>,
    /// The settings of the clock of the track, as node 1 last read them in its copies.
    clock: TrackClockSettings,
    /// Whether node 1 read them again since the conductor last took them.
    clock_read: bool,
    /// The times node 1 read them, since the boundary was made: what `clock_reads` gives, which
    /// the tests of the boundary read to see they are read again only when a set of the clock
    /// moved.
    clock_reads: u64,
    /// The keys of the table of the reads and of their deadline, when node 1 wrote a deadline
    /// since it last saw that table empty: reads that deadline left may still wait.
    reads_left: Option<ReadsKeys>,
    /// Whether step 1c of node 1 applied a version since node S1 last read the budget of a
    /// lot of service in the copies, in a lot of steps or of no step: true at first, so that the
    /// first lot reads it.
    budget_moved: bool,
    /// Whether step 1c applied a version since the conductor last read the global settings it
    /// follows in the copies of the main track (`frame.run.*`, `frame.output.phase_master`): true
    /// at first, so that the first lot back reads them.
    globals_moved: bool,
    /// Whether the boundary of the last step node 1 opened played a command, of a system or of
    /// a surface: what keeps the track awake at the node that closes that step.
    played: bool,
    /// The history of the documents of the track: `NoDocuments` until a module of documents
    /// gives its own; a box of a type of no size, made without allocation.
    pub steps: Box<dyn StepSink>,
    /// The hook called around each game action and before each change of the players of the
    /// world; none for a track alone.
    pub hook: Option<Box<dyn BoundaryHook>>,
    /// The journal of the game actions, of a track that predicts: it stands where a hook would,
    /// since no track of a pair predicts.
    #[cfg(feature = "rollback")]
    pub(crate) journal: Option<Box<crate::resim::ActionJournal>>,
    /// The sampler of the inputs, on the track of the inputs only; none without their module.
    sampling: Option<Box<Sampling>>,
}

/// An open table and what node 1 read for it.
struct OpenBoundary {
    commands: TrackCommands,
    /// The registry the table was opened in: what says whether calls wait for the track.
    registry: Arc<Registry>,
    budget: BoundaryBudget,
    play_limits: PlayLimits,
    /// What node 1 last compared the copies with: the version of the world at the boundary of
    /// the last lot that opened a step. A copy changed later is changed at a version past it,
    /// but by step 1c of that boundary, which works at that version (`applied`).
    compared_at: WorldVersion,
    /// Whether step 1c applied a version at the boundary where the copies were last compared:
    /// a copy it changed has the version of that comparison.
    applied: bool,
    /// The rate of the track they were read for: the budget is a part of its step.
    rate: Rate,
}

impl OpenBoundary {
    /// Makes what the sampler of the inputs writes in: the places of its sources and the reserve
    /// of its actions. Off the frame.
    fn ready_sampling(&mut self, sampling: &mut Sampling) {
        sampling.sources.follow(&self.play_limits);
        self.commands.reserve_actions(&self.registry);
    }

    /// Whether a copy changed at `version` changed after the last comparison: past its version,
    /// or at it by step 1c.
    #[inline]
    fn after_comparison(&self, version: WorldVersion) -> bool {
        version > self.compared_at || (self.applied && version == self.compared_at)
    }
}

impl TrackBoundary {
    /// Step 1c of node 1 applied a version at the boundary of `version`, in a lot that opens a
    /// step: the next boundary compares the copies changed at that version. Nothing changed
    /// between the last comparison and this boundary that this one did not compare, so the
    /// comparison moves to it.
    #[inline]
    pub(super) fn note_applied(&mut self, version: WorldVersion) {
        if let Some(open) = self.open.as_mut() {
            open.compared_at = version;
            open.applied = true;
        }
    }

    /// A boundary not opened: no table, no history, no hook; the settings of the clock of the
    /// track `clock`. No allocation.
    pub(crate) fn new(clock: TrackClockSettings) -> Self {
        Self {
            open: None,
            clock,
            clock_read: false,
            clock_reads: 0,
            reads_left: None,
            budget_moved: true,
            globals_moved: true,
            played: false,
            steps: Box::new(NoDocuments),
            hook: None,
            #[cfg(feature = "rollback")]
            journal: None,
            sampling: None,
        }
    }

    /// Places the sampler of the inputs on this track, the track of the inputs, or takes it
    /// away; gives back the one placed before. Its sources start anew: each is bound to its
    /// player again (`action_sources`). Off the frame, the lot at home: it makes the reserve of
    /// the actions sampled, here or when the table of the commands opens.
    pub fn set_sampler(
        &mut self,
        sampler: Option<Box<dyn BoundarySampler>>,
    ) -> Option<Box<dyn BoundarySampler>> {
        let mut sampling = sampler.map(|sampler| {
            Box::new(Sampling {
                sampler,
                sources: ActionSources::new(),
                last: SampleReport::default(),
            })
        });
        if let (Some(sampling), Some(open)) = (sampling.as_deref_mut(), self.open.as_mut()) {
            open.ready_sampling(sampling);
        }
        core::mem::replace(&mut self.sampling, sampling).map(|before| before.sampler)
    }

    /// The sources of the actions sampled, to bind each to its player; none without a sampler.
    pub fn action_sources(&mut self) -> Option<&mut ActionSources> {
        self.sampling
            .as_deref_mut()
            .map(|sampling| &mut sampling.sources)
    }

    /// What the last sampling of the inputs did; none without a sampler.
    pub fn last_sample(&self) -> Option<SampleReport> {
        self.sampling.as_deref().map(|sampling| sampling.last)
    }

    /// Whether the boundaries of the steps of this track sample the inputs.
    #[inline]
    pub(crate) fn samples(&self) -> bool {
        self.sampling.is_some() && self.open.is_some()
    }

    /// Node 1, first of all, in a lot that opens the step `tick`: the inputs sampled into the
    /// game actions of the step. One test without a sampler. The instant is read on the clock of
    /// the registry, the clock of the host.
    #[inline]
    pub(super) fn sample_inputs(&mut self, track: TrackId, tick: TickIndex) {
        let Some(sampling) = self.sampling.as_deref_mut() else {
            return;
        };
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let now = open.registry.clock().now();
        let Some(mut sink) = open.commands.action_sink(tick, &mut sampling.sources) else {
            return;
        };
        let at = BoundaryAt { track, tick, now };
        sampling.last = sampling.sampler.sample(at, &mut sink);
    }

    /// Node 1, once step 1c applied a version that changed a set of the clock: the nine
    /// settings read again in the copies of `world`, kept for the conductor, which takes them
    /// when the lot comes back.
    pub(super) fn read_clock(&mut self, world: &World) {
        self.clock = read_clock(world, self.clock);
        self.clock_read = true;
        self.clock_reads = self.clock_reads.saturating_add(1);
    }

    /// Step 1c of node 1 applied a version: the copies the budget of a lot of service is read
    /// in may have changed.
    #[inline]
    pub(super) fn note_settings_applied(&mut self) {
        self.budget_moved = true;
        self.globals_moved = true;
    }

    /// Whether a version was applied since the budget of a lot of service was last read, which
    /// node S1 reads again then: one test of a flag per lot of service.
    #[inline]
    pub(crate) fn take_budget_moved(&mut self) -> bool {
        core::mem::take(&mut self.budget_moved)
    }

    /// Whether a version was applied since the conductor last read the global settings it
    /// follows in the copies of the main track: one test of a flag per lot of steps of the main
    /// track.
    #[inline]
    pub(crate) fn take_globals_moved(&mut self) -> bool {
        core::mem::take(&mut self.globals_moved)
    }

    /// The settings of the clock node 1 read since they were last taken; `None` when it read
    /// none: one test of a flag on the return of a lot.
    pub(crate) fn take_clock(&mut self) -> Option<TrackClockSettings> {
        core::mem::take(&mut self.clock_read).then_some(self.clock)
    }

    /// The settings of the clock of the track, as node 1 last read them.
    pub fn clock_settings(&self) -> TrackClockSettings {
        self.clock
    }

    /// The times node 1 read the settings of the clock in the copies of the world, since the
    /// boundary was made.
    pub fn clock_reads(&self) -> u64 {
        self.clock_reads
    }

    /// Opens the table of the commands of `track`, whose world is `world`, at `rate`, in the
    /// registry the graph of steps bound to the world plays (`StepTemplate::with_commands`):
    /// the budget and the bounds read in its copies by the reader of that graph, the table
    /// opened with those bounds (`Registry::open_track`), and the table of its reads, made from
    /// that table, placed in the world with their deadline. Off the frame, the world out of a
    /// step. A table opened again replaces the one before, whose calls left answer that the
    /// track closed.
    ///
    /// # Errors
    ///
    /// `frame.track_without_commands` for a world whose graph of steps plays no command; the
    /// registry refused the table (bounds out of their range, no identifiers left); the world
    /// refused the table of its reads (a step open, a borrow).
    pub fn open(
        &mut self,
        track: TrackId,
        world: &mut World,
        rate: Rate,
    ) -> Result<(), FrameError> {
        let Ok(source) = world.resource::<BoundaryCommands>() else {
            return Err(errors::track_without_commands(track));
        };
        let (registry, reader) = (Arc::clone(&source.registry), source.reader);
        drop(source);
        let compared_at = world.version();
        let (budget, play_limits) = (reader.read)(world, rate);
        // Refused, the registry changed nothing (`Registry::open_track_holding` refuses before
        // the place opens): the table before, if any, stays open. Two answers held by the
        // commands of control of the loop
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A17.156 (a)).
        let commands = registry
            .open_track_holding(track, &play_limits, LOOP_HELD_PLACES)
            .map_err(|error| error.0)?;
        // A boundary opened again: its table before is closed for good now, its calls and the
        // reads still pending in the world answered, before the new table of reads takes their
        // place. In a generation past, it touches nothing of the new table.
        self.close_for_good(world);
        if let Err(error) = world
            .insert_resource(BoundaryReads::new(&commands))
            .and_then(|()| world.insert_resource(BoundaryDeadline::default()))
        {
            // The table opened at the registry closes with the refusal: no call waits for a
            // boundary that will never read it.
            registry.close_track_for_good(commands, None);
            return Err(errors::of_code(
                error.code(),
                "the table of the reads of the boundary",
            ));
        }
        self.reads_left = None;
        let mut open = OpenBoundary {
            commands,
            registry,
            budget,
            play_limits,
            compared_at,
            // The version of the world does not move until its first step: copies placed at
            // home after the opening are past it.
            applied: true,
            rate,
        };
        if let Some(sampling) = self.sampling.as_deref_mut() {
            open.ready_sampling(sampling);
        }
        self.open = Some(open);
        Ok(())
    }

    /// Gives `world` its table of players with player 0, local, at the bounds the table of the
    /// commands read (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md` §3.16): what every track that plays commands
    /// holds from its opening, before its step 0, whether it is born in a lot of service or
    /// added by the host. The one writing of it, for the birth of a track and for the opening of
    /// the boundary of a track the host added
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md`
    /// A72). A table already in the world is kept as it is, its players and their numbers
    /// never handed out again: a boundary opened again, or a world its host gave its players.
    /// Nothing for a boundary not opened, a graph of steps that plays no command. Off the frame: it
    /// allocates.
    ///
    /// # Errors
    ///
    /// `play.too_many_players` when the table has no place for player 0; the refusals of the
    /// world, by their code and their text.
    pub(crate) fn seat_players(&self, world: &mut World) -> Result<(), FrameError> {
        let Some(limits) = self.play_limits() else {
            return Ok(());
        };
        match world.resource::<PlayerTable>() {
            Ok(_) => return Ok(()),
            Err(EcsError::NoComponent) => {}
            Err(error) => return Err(errors::of_world(&error)),
        }
        let mut players = PlayerTable::new(&limits).map_err(|error| error.0)?;
        // Player 0, local: a table without its place is refused, never a track without its
        // first player.
        if players.add(true).is_none() {
            return Err(errors::no_player_zero());
        }
        world
            .insert_resource(players)
            .map_err(|error| errors::of_world(&error))
    }

    /// The calls the boundaries of step `tick` ranked so far, which the history of the step
    /// counts: zero for a table not opened.
    #[inline]
    pub(super) fn ranked_at(&self, tick: TickIndex) -> u32 {
        self.open
            .as_ref()
            .map_or(0, |open| open.commands.ranked_at(tick))
    }

    /// Node 1: whether the boundary of the step it opens played a command.
    #[inline]
    pub(super) fn note_played(&mut self, played: bool) {
        self.played = played;
    }

    /// Whether commands keep the track of this boundary awake at the node that closes a step
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10): its boundary played one, a system sent one that the next
    /// boundary plays, calls wait in its queue, or its table holds work a later boundary plays.
    /// Read once a lot, at its last step, and only when the track would fall asleep.
    #[inline]
    pub(crate) fn commands_keep_awake(&self, world: &World, track: TrackId) -> bool {
        self.played
            || world.sent_commands_pending()
            || self.calls_waiting(track)
            || self.work_left(world)
    }

    /// Whether the table of the track holds work a later boundary plays and whose step it cannot
    /// sleep until: a game action dated by an instant, whose step only its time base says, or a
    /// read the deadline of the reads left, whose table is looked at by its key, only when a
    /// deadline was written since it was last seen empty. Actions all dated by a step keep it
    /// awake no more: it sleeps until the nearest (`next_dated_step`,
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A63.5). An answer that waits only for its place in the outbound queue is no
    /// work: the take of an envelope that frees a place wakes the track
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md`
    /// A43.3).
    fn work_left(&self, world: &World) -> bool {
        let Some(open) = self.open.as_ref() else {
            return false;
        };
        (open.commands.dated() > 0 && open.commands.next_dated_step().is_none())
            || self.reads_left.is_some_and(|keys| keys.waiting(world) > 0)
    }

    /// The step of the nearest game action of the table of the track, when every action waiting
    /// is dated by a step: a step its sleep ends at, as the deadline of a system does
    /// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1). None without a table, or when no action waits
    /// or one is dated by an instant. One comparison, no walk.
    #[inline]
    pub(crate) fn next_dated_step(&self) -> Option<TickIndex> {
        self.open.as_ref()?.commands.next_dated_step()
    }

    /// Refuses every call to `track` from now on, its removal under way
    /// (`Registry::close_track_of`, in the generation of its table): one exchange and one fence,
    /// nothing answered nor allocated, so that the thread of the conductor may do it; the calls it
    /// holds are answered later, off it (`close_for_good`). Whether its table was open in its
    /// generation and is closed now; false for a track whose graph of steps plays no command.
    pub(crate) fn refuse_calls(&self, track: TrackId) -> bool {
        self.open.as_ref().is_some_and(|open| {
            open.registry
                .close_track_of(track, open.commands.generation())
        })
    }

    /// Closes the table of the commands of the track for good, its track removed
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A46.8): every call it holds, every call still in its inbound queue and every
    /// read of `world` still pending answers that its track closed (`command.unavailable`), the
    /// reads finished go out (`Registry::close_track_for_good`). Nothing for a track whose graph of
    /// steps plays no command. Off the frame and off the thread of the conductor: it allocates a
    /// message per call answered.
    pub(crate) fn close_for_good(&mut self, world: &World) {
        if let Some(open) = self.open.take() {
            let reads = world.resource::<BoundaryReads>().ok();
            open.registry
                .close_track_for_good(open.commands, reads.as_deref());
        }
    }

    /// The registry the table of the commands of the track was opened in, shared; none for a table
    /// not opened.
    pub(crate) fn registry(&self) -> Option<Arc<Registry>> {
        self.open.as_ref().map(|open| Arc::clone(&open.registry))
    }

    /// Whether the table of the commands of the track is open.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Whether calls wait for the boundary of `track` (`Registry::calls_waiting`): what the
    /// conductor reads for a track whose steps wait, never for one that plays. Three atomic reads at
    /// most; `false` for a table not opened.
    #[inline]
    pub(crate) fn calls_waiting(&self, track: TrackId) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.registry.calls_waiting(track))
    }

    /// A lot of `ticks` steps of `track` from `first` is about to leave: the step a replay holds
    /// the track at when it cuts that lot (`Registry::plan_steps`); none when the lot goes whole,
    /// or for a table not opened. One store and one load.
    #[inline]
    pub(crate) fn replay_cut(
        &self,
        track: TrackId,
        first: TickIndex,
        ticks: u32,
    ) -> Option<TickIndex> {
        self.open
            .as_ref()
            .and_then(|open| open.registry.plan_steps(track, first, ticks))
    }

    /// The lot of `track` plans the steps before `end` alone (`Registry::planned_up_to`): cut by
    /// a replay, or back with steps it did not play. Nothing for a table not opened.
    #[inline]
    pub(crate) fn planned_up_to(&self, track: TrackId, end: TickIndex) {
        if let Some(open) = self.open.as_ref() {
            open.registry.planned_up_to(track, end);
        }
    }

    /// The track `track` applies the version `version` of the settings at its step `at`
    /// (`Registry::note_version_applied`). Nothing for a table not opened.
    pub(super) fn note_version_applied(&self, track: TrackId, version: u64, at: TickIndex) {
        if let Some(open) = self.open.as_ref() {
            open.registry.note_version_applied(track, version, at);
        }
    }

    /// The longest a track waits for the line a replay holds it for (`script.hold_max_ms`), in
    /// nanoseconds; 0 for a table not opened, whose track never waits.
    #[inline]
    pub(crate) fn replay_hold_max_ns(&self) -> u64 {
        self.open
            .as_ref()
            .map_or(0, |open| open.registry.replay_hold_max_ns())
    }

    /// Whether global work waits for node S2 of the service lot of `track`, the main one
    /// (`Registry::global_wake_taken`): the mark of the global work read once, `global_work`
    /// only when it is raised, and the mark lowered when it is raised without work. Read by the
    /// conductor for the main track at home; `false` for a table not opened.
    #[inline]
    pub(crate) fn global_wake_taken(&self) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.registry.global_wake_taken())
    }

    /// The due of the stop of the host held back by calls stuck before it, asked by its mark
    /// once past (`Registry::stop_due_or_wake`): what the conductor sleeps until at the latest.
    /// One atomic read when no stop waits so; `None` for a table not opened.
    #[inline]
    pub(crate) fn stop_due_or_wake(&self) -> Option<Nanos> {
        self.open
            .as_ref()
            .and_then(|open| open.registry.stop_due_or_wake())
    }

    /// The table of the commands of the track, once opened.
    pub fn commands(&self) -> Option<&TrackCommands> {
        self.open.as_ref().map(|open| &open.commands)
    }

    /// The budget of the boundary node 1 holds, once the table is opened.
    pub fn budget(&self) -> Option<BoundaryBudget> {
        self.open.as_ref().map(|open| open.budget)
    }

    /// The settings of the clock of its track.
    #[cfg(feature = "paired-tracks")]
    pub(crate) fn clock(&self) -> &TrackClockSettings {
        &self.clock
    }

    /// The game actions a track that predicts keeps; none for any other.
    #[cfg(feature = "rollback")]
    pub fn play_log(&self) -> Option<&t3dd_command::PlayLog> {
        self.journal
            .as_deref()
            .map(crate::resim::ActionJournal::log)
    }

    /// The bounds of the game actions node 1 holds, once the table is opened.
    pub fn play_limits(&self) -> Option<PlayLimits> {
        self.open.as_ref().map(|open| open.play_limits)
    }

    /// Node 1, at the start of its boundary: the budget and the bounds are read again by
    /// `reader` only when a copy of the settings of the world changed since they were last
    /// compared (one atomic read and one comparison per step) and one of the two sets moved, or
    /// when the rate of the track did. Nothing on a step where nothing changes. A lot that opens
    /// no step keeps the version of its world for the next lots: what changes at home after it
    /// is still past the comparison.
    #[inline]
    pub(super) fn follow_settings(
        &mut self,
        world: &World,
        reader: &BoundarySettingsReader,
        rate: Rate,
        opens_step: bool,
    ) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if !open.after_comparison(world.settings_changed_at()) && rate == open.rate {
            return;
        }
        let moved = [reader.budget_set, reader.limits_set]
            .into_iter()
            .any(|set| {
                world
                    .settings_version(set)
                    .ok()
                    .flatten()
                    .is_some_and(|version| open.after_comparison(version))
            });
        if opens_step {
            open.compared_at = world.version();
            open.applied = false;
        }
        if !moved && rate == open.rate {
            return;
        }
        open.rate = rate;
        let (budget, play_limits) = (reader.read)(world, rate);
        open.budget = budget;
        open.play_limits = play_limits;
    }

    /// Step (a) of node 1: the commands the systems of the track sent during the step before,
    /// all of them, in the order of their key, which take the first ranks of the boundary of
    /// `tick` (`World::drain_sent_commands`); whether it played one. Nothing for a table not
    /// opened.
    #[inline]
    pub(super) fn play_sent(
        &mut self,
        registry: &Registry,
        world: &mut World,
        (tick, track): (TickIndex, TrackId),
        control: &mut TrackControl,
    ) -> Result<bool, EcsError> {
        let Self { open, steps, .. } = self;
        let Some(open) = open.as_mut() else {
            return Ok(false);
        };
        #[cfg(feature = "rollback")]
        control.lead.note(open.play_limits.max_lead_ms, open.rate);
        // The cell of control lent: a menu of pause of the game sends `frame.pause` too.
        world.drain_sent_commands(&mut open.commands.sent_calls(
            registry,
            tick,
            track,
            &mut **steps,
            Some(control),
        ))
    }

    /// Node 1 of a step played again: the commands the systems `predicted` sent at the step before,
    /// then the game actions the journal kept for the step `tick`. Nothing is said nor recorded.
    #[cfg(feature = "rollback")]
    pub(crate) fn play_again(
        &mut self,
        registry: &Registry,
        world: &mut World,
        (tick, track): (TickIndex, TrackId),
    ) -> Result<(), EcsError> {
        if let Some(open) = self.open.as_mut() {
            world.drain_sent_commands(&mut open.commands.replayed_calls(
                registry,
                tick,
                track,
                &mut NoDocuments,
            ))?;
        }
        if let Some(journal) = self.journal.as_deref_mut() {
            journal.play_again(world, tick);
        }
        Ok(())
    }

    /// Node 1 of a lot without a step, or node S6: the end of a call of control the conductor
    /// posted, given back at the rank of an end of work applied at the boundary (`TrackCommands::answer_held`).
    /// A receipt its table no longer holds (the table opened again, which answered it) is
    /// refused there; nothing else to do with it.
    pub(super) fn answer_held(&mut self, tick: TickIndex, held: HeldCall, end: HeldEnd<'_>) {
        if let Some(open) = self.open.as_mut() {
            let _answered = open.commands.answer_held(&open.registry, tick, held, end);
        }
    }

    /// Step (b) of node 1: the envelopes left waiting, the game actions of the step and the
    /// calls of the surfaces under the budget, after the commands of the systems in the same
    /// order of ranks, then the reads of the step ranged for node 2
    /// (`t3dd_command::apply_surface_writes`); the hook of the track is lent for it. A lot that
    /// does not open the step `tick` (`opens_step` false) plays no game action and carries in
    /// `tick` the step still to open. `None` for a table not opened.
    #[inline]
    pub(super) fn play_surfaces(
        &mut self,
        registry: &Registry,
        world: &mut World,
        (tick, opens_step, track): (TickIndex, bool, TrackId),
        control: &mut TrackControl,
    ) -> Option<BoundaryReport> {
        #[cfg(feature = "rollback")]
        let Self {
            open,
            steps,
            hook,
            journal,
            ..
        } = self;
        #[cfg(not(feature = "rollback"))]
        let Self {
            open, steps, hook, ..
        } = self;
        let open = open.as_mut()?;
        let hook: Option<&mut dyn BoundaryHook> = match hook {
            Some(hook) => Some(&mut **hook),
            #[cfg(feature = "rollback")]
            None => journal.as_deref_mut().map(|journal| journal.at(tick)),
            #[cfg(not(feature = "rollback"))]
            None => None,
        };
        Some(apply_surface_writes(
            registry,
            BoundaryInput {
                world,
                steps: &mut **steps,
                tick,
                opens_step,
                track,
                budget: open.budget,
                play_limits: open.play_limits,
                commands: &mut open.commands,
                hook,
                owner_state: Some(control),
            },
        ))
    }

    /// Node 1, after step (b): the deadline of the reads written for node 2
    /// (`BoundaryReport::reads_deadline`) when step (b) ranged reads, or when reads a deadline
    /// before left in the table still wait; whether reads wait. A lot without a step writes it
    /// too, and plays those reads itself by the deadline of its report. A step without reads
    /// writes nothing: one test of a flag, and one read of the length of the table on the step
    /// after one that wrote it.
    #[inline]
    pub(super) fn hand_deadline(
        &mut self,
        world: &mut World,
        keys: ReadsKeys,
        report: &BoundaryReport,
    ) -> bool {
        if report.reads == 0 {
            if self.reads_left.is_none() {
                return false;
            }
            if keys.waiting(world) == 0 {
                self.reads_left = None;
                return false;
            }
        }
        if let Ok(mut held) = world.resource_mut_at::<BoundaryDeadline>(keys.deadline) {
            held.at = report.reads_deadline;
            self.reads_left = Some(keys);
        }
        true
    }

    /// Node 1 of a lot without a step, which runs no node 2: the reads that wait in the table
    /// played here, before the lot ends, each seeing the state after the writes of node 1, up
    /// to `deadline` (`t3dd_command::play_boundary_reads`). A read not begun then waits, and
    /// asks for the service of the track again: the next lot of no step plays it.
    pub(super) fn play_reads(
        &mut self,
        registry: &Registry,
        world: &World,
        keys: ReadsKeys,
        deadline: Nanos,
    ) {
        let report = play_boundary_reads(registry, world, 0..keys.waiting(world), deadline);
        self.reads_left = (report.left > 0).then_some(keys);
    }
}

impl FrameConductor {
    /// Opens the boundary of `track`, added by the host, at home: the table of its commands in
    /// the registry its graph of steps plays, the budget and the bounds of its node 1 read by
    /// the reader of that graph in the copies of its world (`TrackBoundary::open`); its history
    /// reads those copies too, born before them (`StepHistory::follow`); then its
    /// table of players with player 0, as a track born has it, unless its world holds one
    /// already (`TrackBoundary::seat_players`). Off the frame, before its first lot or between
    /// two; a track born in a lot of service is opened there, before its step 0.
    ///
    /// # Errors
    ///
    /// `frame.unknown_track` for a track the table does not hold; `frame.track_lot_out` for one
    /// whose lot is out, tried again once it is back; `frame.track_without_commands` for one
    /// whose graph of steps plays no command; the refusals of `TrackBoundary::open`; those of
    /// `TrackBoundary::seat_players`, the boundary left open and the world without players.
    pub fn open_boundary(&mut self, track: TrackId) -> Result<(), FrameError> {
        self.tracks().find(track)?;
        // Opening a boundary touches no list of returns: no recount of them follows.
        let lot = self
            .lot_home(track)
            .ok_or_else(|| errors::lot_not_home(track))?;
        let rate = lot.plan.anchor.rate;
        let crate::conductor::TrackLot {
            world,
            boundary,
            control,
            history,
            ..
        } = lot;
        boundary.open(track, world, rate)?;
        // Its history, reserved at its birth before the host gave its world its copies, reads
        // them now; a ring of fingerprints too short for their interval is reserved anew here,
        // off the frame, never by a lot of service its first version would ask.
        if let Some(history) = history.as_mut() {
            history.follow(world);
            history.reserve_short();
        }
        // The table before, closed, answered the calls it held: no end of theirs is given back.
        control.forget_receipts();
        // Its players, as a track born has them: player 0 plays from its first step.
        let seated = boundary.seat_players(world);
        let registry = boundary.registry();
        self.say_pauses_of(track, registry);
        seated
    }
}
