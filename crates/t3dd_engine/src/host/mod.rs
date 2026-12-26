//! What a server of a host without a track receives, and the state of the host. The facade does not
//! link a server of MCP (a crate of a tool never enters a game): it gives the program of the host
//! what it serves with ([`ServedBy`]), and counts what its loop and its server do ([`HostState`],
//! read by the command `engine.host.status`). A program that holds the main track
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68) takes from it the opener of that track
//! ([`ProgramTrackOpener`]), and holds the track by its guard ([`ProgramTrack`]) on a thread of its
//! own, where it plays the boundary.

mod serve;
mod status;

use core::any::{Any, TypeId};
use core::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{EngineError, ModuleName, TickIndex, TrackId};
use t3dd_command::{
    AuthorKind, BoundaryBudget, BoundaryReads, CallOrigin, CallSource, Grants, PlayLimits,
    Registry, ServiceWaker, StepSink, TrackCommands, WorldAccess, WorldRead,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingSetDecl, SettingsRegistry};
use t3dd_tasks::{DedicatedSpec, DedicatedThread, Scheduler, TaskOpener};

pub use serve::Serve;
pub use status::{HOST_SET, HostStatus};

use crate::boot::error;
use crate::service_only::{LoopWaker, play_commands_boundary};

/// The counters a server of the host reads of itself: its gate and its router.
pub trait ServerCounters: Send + Sync {
    /// The envelopes no call waited for, left with the registry.
    fn unclaimed_envelopes(&self) -> u64;
    /// The rounds of the router.
    fn router_rounds(&self) -> u64;
    /// The times the router fell asleep.
    fn router_sleeps(&self) -> u64;
    /// The calls asleep until a place of the table is given back.
    fn calls_waiting_for_a_place(&self) -> u64;
}

/// What follows a set the program passed, or a set of a module it declares: called on the thread
/// of the facade, at the lot that changed the set, with its new values.
pub type SetFollower = Box<dyn Fn(&dyn Reflect) + Send + Sync>;

/// What a host that only declares the modules of its program keeps of them for that program
/// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 110): the modules present, the sets of settings and the lists
/// of error codes they declare. Empty for a host without declared modules.
#[derive(Default)]
pub(crate) struct DeclaredSettings {
    /// The modules present, in the order of the start.
    pub(crate) modules: Vec<ModuleName>,
    /// Their sets of settings, in the order of the start.
    pub(crate) sets: Vec<&'static SettingSetDecl>,
    /// The lists of error codes each declares, entered in the table of the codes of the host as
    /// those of a module it runs (`error.list` names them).
    pub(crate) codes: Vec<(ModuleName, Vec<&'static t3dd_base::CodeList>)>,
}

/// What a file of settings holds that the start refused, and went on without.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRefused {
    /// The file, `root:relative`.
    pub path: String,
    /// Why: the code, the place and the fault.
    pub why: String,
}

/// The state of the host, counted by its loop and read without a lock by `engine.host.status`;
/// published with the registry of commands. It holds nothing that holds the registry: the
/// counters of the server by a weak reference, the wakes by their counter alone.
pub struct HostState {
    /// The service lots run.
    pub(crate) lots: AtomicU64,
    /// The lots that applied a change of a set of settings.
    pub(crate) changed_lots: AtomicU64,
    /// The times the loop slept, counted once it woke to work: a return of its park that
    /// finds nothing to do is no sleep.
    pub(crate) sleeps: AtomicU64,
    /// The wakes given by the journal: a writer, the end of a thread or a request of the file
    /// that took the armed wake, a wake given again for a rest missed, one given before the loop
    /// first ran. Such a wake runs no lot and counts no sleep: the loop posts the drain where it
    /// decides to sleep. Shared with the waker of the journal, which holds nothing else of this
    /// state.
    pub(crate) journal_wakes: Arc<AtomicU64>,
    /// The wakes given by the boundary of a program that holds the main track, for a due of the
    /// stop the loop asleep could not know (`LoopWaker::look_again`): none of them runs a lot.
    /// Shared with the waker of the loop, which holds nothing else of this state.
    pub(crate) due_wakes: Arc<AtomicU64>,
    /// The drains of the journal the loop posted.
    pub(crate) drains_posted: AtomicU64,
    /// The wakes given by an emitter of events on another thread than the loop's, the first
    /// since the last pass of the sorter: none of them runs a lot. Shared with what wakes the
    /// loop, which holds nothing else of this state.
    pub(crate) event_wakes: Arc<AtomicU64>,
    /// The passes of the sorter the loop made at rest, without a lot, for events another thread
    /// emitted.
    pub(crate) event_sorts: AtomicU64,
    /// Whether the loop is parked, or about to be, nothing to do.
    pub(crate) asleep: AtomicBool,
    /// The times the registry called the wake of the loop, those that found it awake already
    /// included: shared with what wakes the loop, which holds nothing else of this state.
    pub(crate) wakes: Arc<AtomicU64>,
    /// Whether the server of the host serves.
    pub(crate) serving: AtomicBool,
    /// The counters of the server, once it gave them: a weak reference, the server holding
    /// them while it serves (they hold the registry, which holds this state).
    pub(crate) server: OnceLock<Weak<dyn ServerCounters>>,
    /// The followers of the sets the program passed, by their rank in the launch.
    pub(crate) followers: Box<[OnceLock<SetFollower>]>,
    /// What the start refused of the files of settings.
    pub(crate) files_refused: Box<[FileRefused]>,
}

impl HostState {
    /// A state for a host that passes `sets`, started without `files_refused`.
    pub(crate) fn new(sets: usize, files_refused: Box<[FileRefused]>) -> Self {
        Self {
            lots: AtomicU64::new(0),
            changed_lots: AtomicU64::new(0),
            sleeps: AtomicU64::new(0),
            journal_wakes: Arc::new(AtomicU64::new(0)),
            due_wakes: Arc::new(AtomicU64::new(0)),
            drains_posted: AtomicU64::new(0),
            event_wakes: Arc::new(AtomicU64::new(0)),
            event_sorts: AtomicU64::new(0),
            asleep: AtomicBool::new(false),
            wakes: Arc::new(AtomicU64::new(0)),
            serving: AtomicBool::new(false),
            server: OnceLock::new(),
            followers: (0..sets).map(|_| OnceLock::new()).collect(),
            files_refused,
        }
    }

    /// The service lots run so far.
    pub fn lots(&self) -> u64 {
        self.lots.load(Ordering::Acquire)
    }

    /// The times the loop slept so far, each counted once it woke to work.
    pub fn sleeps(&self) -> u64 {
        self.sleeps.load(Ordering::Acquire)
    }

    /// The wakes given for a due of the stop armed on the thread of a program so far: none of
    /// them ran a lot.
    pub fn due_wakes(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.due_wakes.load(Ordering::Relaxed)
    }

    /// The wakes given by the journal so far: none of them ran a lot.
    pub fn journal_wakes(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.journal_wakes.load(Ordering::Relaxed)
    }

    /// The drains of the journal the loop posted so far.
    pub fn drains_posted(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.drains_posted.load(Ordering::Relaxed)
    }

    /// The wakes given by emitters of events on other threads so far: none of them ran a lot.
    pub(crate) fn event_wakes(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.event_wakes.load(Ordering::Relaxed)
    }

    /// The passes of the sorter the loop made at rest so far, without a lot.
    pub(crate) fn event_sorts(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.event_sorts.load(Ordering::Relaxed)
    }

    /// Calls the follower of `set`, one of `sets` in the order of the launch, with its new values,
    /// when the program follows it.
    pub(crate) fn tell_follower(
        &self,
        sets: &[&'static SettingSetDecl],
        set: &SettingSetDecl,
        values: &dyn Reflect,
    ) {
        if let Some(rank) = rank_of(sets, set)
            && let Some(follower) = self.followers.get(rank).and_then(|slot| slot.get())
        {
            follower(values);
        }
    }

    /// Whether the loop is parked, or about to be, nothing to do.
    pub fn asleep(&self) -> bool {
        self.asleep.load(Ordering::Acquire)
    }
}

/// The state of the host, as the registry of commands holds it.
pub struct HostStateHandle(pub(crate) Arc<HostState>);

/// The scopes a launch grants (`--grant`), never `approve`: a set of scopes of the commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchGrants(Grants);

impl Default for LaunchGrants {
    fn default() -> Self {
        Self(Grants::NONE)
    }
}

impl LaunchGrants {
    /// These scopes and `scopes` read from the launch: classes of effect by their names, and
    /// `admin`, separated by commas; `approve` is refused, with every unknown name.
    pub(crate) fn read(self, scopes: &str) -> Result<Self, String> {
        let mut grants = self.0;
        for (scope, granted) in Grants::launch_scopes(scopes) {
            grants = match granted {
                Some(granted) => grants.with(granted),
                None => {
                    return Err(format!(
                        "`{scope}` is no scope a launch grants: the classes of effect and `{}`, never `approve`",
                        Grants::ADMIN_SCOPE
                    ));
                }
            };
        }
        Ok(Self(grants))
    }

    /// `base` with these scopes granted on top: a class granted here is out of confirmation.
    pub fn over(self, base: Grants) -> Grants {
        base.with(self.0).without_approve()
    }
}

/// The sets a program reads and follows, as the start resolved them.
pub(crate) struct SetsOfProgram {
    /// The sets the program passed, then those of the modules it declares or runs (amendment 110).
    pub(crate) sets: Arc<[&'static SettingSetDecl]>,
    /// Their values, by the same rank.
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    /// The modules of the program, each with whether it starts on.
    pub(crate) modules_on: Box<[(ModuleName, bool)]>,
}

impl SetsOfProgram {
    /// Those of a program that passes `passed`, its modules those of `declared`, as `registry`
    /// resolved them.
    pub(crate) fn read(
        passed: &[&'static SettingSetDecl],
        declared: &DeclaredSettings,
        registry: &SettingsRegistry,
    ) -> Self {
        let sets: Arc<[&'static SettingSetDecl]> =
            passed.iter().chain(&declared.sets).copied().collect();
        Self {
            resolved: sets
                .iter()
                .filter_map(|set| registry.current(set, None))
                .map(|values| {
                    let copy: Box<dyn Reflect> = values.clone_set();
                    copy
                })
                .collect(),
            modules_on: declared
                .modules
                .iter()
                .map(|module| (*module, crate::run::initially_on(registry, *module)))
                .collect(),
            sets,
        }
    }
}

/// What a server of the host, or a program beside a conductor ([`crate::Engine::served`]),
/// receives: the frozen registry, the source of calls of an agent, dedicated threads, the resolved
/// values of the sets the program passed and of those of the modules it declares, and whether each
/// of these modules starts on.
pub struct ServedBy {
    pub(crate) commands: Arc<Registry>,
    /// The track the program holds, the main one or that beside it; none when the facade holds
    /// the main track alone (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68).
    pub(crate) program_track: Option<TrackId>,
    /// Whether the opener of the track of the program was given already.
    pub(crate) opener_closed: AtomicBool,
    /// Whether the program opened its track once: a track not ready since is closed.
    pub(crate) track_opened: Arc<AtomicBool>,
    /// What wakes the service loop of the host, which the track of a program wakes to read the
    /// due of a stop its boundary armed; none with a conductor, whose loop plays the main track
    /// itself.
    pub(crate) loop_waker: Option<Arc<LoopWaker>>,
    /// The number of the source of calls of the agent, taken from the registry after its freeze.
    pub(crate) agent: u32,
    pub(crate) scheduler: Weak<Scheduler>,
    pub(crate) grants: LaunchGrants,
    /// The sets the program passed, then those of the modules it declares: the ranks of
    /// `resolved` and of the followers of the state.
    pub(crate) sets: Arc<[&'static SettingSetDecl]>,
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    /// The modules the program declares, each with `module.<name>.initial_state` as the start
    /// resolved it.
    pub(crate) modules_on: Box<[(ModuleName, bool)]>,
    pub(crate) state: Arc<HostState>,
    pub(crate) threads: Arc<Mutex<Vec<DedicatedThread>>>,
}

impl ServedBy {
    /// The registry of commands, frozen.
    pub fn commands(&self) -> Arc<Registry> {
        Arc::clone(&self.commands)
    }

    /// The source of calls of an agent: of the origin `link`, made by an agent, with the
    /// scopes `settings` gives (`mcp.grants` and `mcp.confirm_classes`) and those of `--grant`
    /// on top; never `approve`.
    pub fn agent_source(&self, settings: Grants) -> CallSource {
        CallSource::new(
            self.agent,
            CallOrigin::Link,
            self.grants.over(settings),
            (AuthorKind::Agent, self.agent),
            false,
        )
    }

    /// The scopes the launch grants (`--grant`), to lay over the scopes a surface reads from its
    /// settings when it opens a source of its own ([`LaunchGrants::over`]): what
    /// [`ServedBy::agent_source`] lays, for a source the program opens later.
    pub fn launch_grants(&self) -> LaunchGrants {
        self.grants
    }

    /// What opens the track of the program — the main one, or that beside it —, given once, to
    /// send to the thread that will hold it (amendment 68 point 6 (i)).
    ///
    /// # Errors
    ///
    /// `engine.main_track_held`: the program holds no track (`MainTrackHolder::Facade`), or
    /// the opener was given already; nothing is opened.
    pub fn program_track_opener(&self) -> Result<ProgramTrackOpener, EngineError> {
        let Some(track) = self
            .program_track
            .filter(|_| !self.opener_closed.swap(true, Ordering::AcqRel))
        else {
            return Err(error::main_track_held());
        };
        Ok(ProgramTrackOpener {
            commands: Arc::clone(&self.commands),
            track,
            service: self.loop_waker.clone(),
            opened: Arc::clone(&self.track_opened),
        })
    }

    /// Runs `body` on a dedicated thread of the scheduler, of the role `Service`: its class is
    /// `task.dedicated_class.link`, its stack `task.stack_bytes.dedicated.link`. Returns once it
    /// started. In a host whose program holds a track, no server starts before that track
    /// is open with its waker (`Registry::track_ready`): its first call finds it open.
    ///
    /// # Errors
    ///
    /// `engine.main_track_not_open`: the program holds a track and has not opened it with
    /// its waker yet, or has closed it since — the message says which. `engine.part_refused`: the
    /// thread did not start, or the scheduler stops, the cause in the message.
    pub fn spawn_dedicated(
        &self,
        name: &'static str,
        body: Box<dyn FnOnce() + Send>,
    ) -> Result<(), EngineError> {
        // Whether it was opened, read before whether it is ready: a track opened between the two
        // reads is never told closed.
        let opened = self.track_opened.load(Ordering::Acquire);
        if self
            .program_track
            .is_some_and(|track| !self.commands.track_ready(track))
        {
            return Err(if opened {
                error::main_track_closed()
            } else {
                error::main_track_not_open()
            });
        }
        let scheduler = self
            .scheduler
            .upgrade()
            .ok_or_else(|| error::part(DEDICATED_THREAD, &"the scheduler stopped"))?;
        let thread = scheduler
            .spawn_dedicated(
                DedicatedSpec::sleeping_service(name),
                Box::new(move |_context| body()),
            )
            .map_err(|refused| error::part(DEDICATED_THREAD, &refused))?;
        self.threads.locked().push(thread);
        Ok(())
    }

    /// What opens tasks of the scheduler of the host, for the works of the program off its own loop;
    /// none once the scheduler stopped.
    pub fn task_opener(&self) -> Option<TaskOpener> {
        Some(self.scheduler.upgrade()?.task_opener())
    }

    /// The resolved values of `set`, one of the sets the program passed or one a module it
    /// declares declares (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 110), as the start resolved them; `None`
    /// for another set. A read, no allocation.
    pub fn resolved(&self, set: &'static SettingSetDecl) -> Option<&dyn Reflect> {
        rank_of(&self.sets, set)
            .and_then(|rank| self.resolved.get(rank))
            .map(|values| &**values)
    }

    /// Follows `set`, one of the sets the program passed or one a module it declares declares:
    /// `follower` is called with its new values at each lot that changes it. Once per set; `false`
    /// for another set, or when it is followed already.
    pub fn follow(&self, set: &'static SettingSetDecl, follower: SetFollower) -> bool {
        rank_of(&self.sets, set)
            .and_then(|rank| self.state.followers.get(rank))
            .is_some_and(|slot| slot.set(follower).is_ok())
    }

    /// What the start refused of the files of settings, and went on without: what it says on the
    /// standard error, for a program that shows it.
    pub fn files_refused(&self) -> &[FileRefused] {
        &self.state.files_refused
    }

    /// Whether `module`, one the program declares, starts on: `module.<name>.initial_state` as the
    /// start resolved it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 110). `false` for a module the program
    /// does not declare: it is not in the host. A read, no allocation.
    pub fn module_initially_on(&self, module: ModuleName) -> bool {
        self.modules_on
            .iter()
            .find(|(name, _)| *name == module)
            .is_some_and(|(_, on)| *on)
    }

    /// Gives the host the counters of its server, which `engine.host.status` reads while the
    /// server holds them: the host keeps a weak reference, never the counters themselves. Once.
    pub fn count_server(&self, counters: &Arc<dyn ServerCounters>) -> bool {
        self.state.server.set(Arc::downgrade(counters)).is_ok()
    }
}

/// What a refusal of a dedicated thread names.
const DEDICATED_THREAD: &str = "a dedicated thread of the server";

/// Opens the track the program holds — the main one, or that beside it —, its waker set, the
/// calling thread becoming its holder (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68 point 6 (i); `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`
/// §3.5.1). Given once by [`ServedBy::program_track_opener`], sent to the thread
/// that will hold the track, consumed by [`ProgramTrackOpener::open`].
pub struct ProgramTrackOpener {
    commands: Arc<Registry>,
    /// The track it opens.
    track: TrackId,
    /// What wakes the service loop of the host, for the due of a stop the main track holds; none
    /// in a host with a conductor, whose loop plays the main track itself.
    service: Option<Arc<LoopWaker>>,
    /// Raised once the track is open: what `ServedBy::spawn_dedicated` reads to tell a track
    /// closed from a track never opened.
    opened: Arc<AtomicBool>,
}

/// An opening of the track of a program refused: why, and the opener given back, to open again
/// (with other bounds, a new wake).
pub struct ProgramTrackRefused {
    /// Why the opening is refused.
    pub error: EngineError,
    /// The opener, given back.
    pub opener: ProgramTrackOpener,
}

impl ProgramTrackOpener {
    /// Opens the track with the bounds of play of the program, `limits`, and sets `waker`, its
    /// own wake, from the calling thread, which becomes its holder: what reaches the track from
    /// another thread wakes it, nothing of its own does. Done before any server starts.
    ///
    /// # Errors
    ///
    /// The refusal gives the opener back ([`ProgramTrackRefused`], boxed: off the way of an opening
    /// that holds), `waker` let go:
    /// `engine.part_refused`, the registry refuses the opening (bounds out of their range, no
    /// identifier left), its cause in the message; `engine.main_track_held`, the track has an own
    /// wake already, and the track this call opened is closed again, every call answered: the
    /// opener given back then opens nothing more, the own wake being set once for the life of the
    /// registry.
    pub fn open(
        self,
        limits: &PlayLimits,
        waker: Box<dyn ServiceWaker>,
    ) -> Result<ProgramTrack, Box<ProgramTrackRefused>> {
        let commands = match self.commands.open_track(self.track, limits) {
            Ok(commands) => commands,
            Err(refused) => {
                return Err(Box::new(ProgramTrackRefused {
                    error: error::part("the track of the program", &refused),
                    opener: self,
                }));
            }
        };
        let reads = BoundaryReads::new(&commands);
        if !self.commands.set_track_waker(self.track, waker) {
            self.commands.close_track_for_good(commands, Some(&reads));
            return Err(Box::new(ProgramTrackRefused {
                error: error::main_track_held(),
                opener: self,
            }));
        }
        self.opened.store(true, Ordering::Release);
        Ok(ProgramTrack {
            commands: Some(commands),
            reads,
            registry: self.commands,
            track: self.track,
            service: self.service,
            not_sent: PhantomData,
        })
    }
}

/// The guard of the track a program holds, the main one or that beside it (amendment 68 point 6
/// (ii) and (iv)): what its boundary holds and its table of reads, which the world of the program
/// reads through it. Closed for good by [`ProgramTrack::close`], or by its `Drop` — the end of its thread, a panic that
/// unwinds —: every call it holds is answered, those of the queue `command.unavailable`, those of
/// its tables and the reads waiting `command.not_found`; then, for the main track, the service is
/// woken, which releases a stop held.
///
/// It stays on the thread that opened the track, its holder (it is not `Send`, as a guard of a
/// lock): the registry knows the holder by its thread, which alone wakes nothing by its own
/// deposits and alone opens the track again.
pub struct ProgramTrack {
    /// What the boundary holds; taken once, by the closing.
    commands: Option<TrackCommands>,
    /// The reads of node 2, owned here and lent to the world of the program at each boundary.
    reads: BoundaryReads,
    registry: Arc<Registry>,
    /// The track it guards.
    track: TrackId,
    /// What wakes the service loop of the host: to read the due of a stop the boundary armed.
    /// None in a host with a conductor: the stop waits for no boundary of this track.
    service: Option<Arc<LoopWaker>>,
    /// Kept on the thread of its holder.
    not_sent: PhantomData<std::sync::MutexGuard<'static, ()>>,
}

/// One boundary of a track of commands: the history its documents write in, the step it opens, the
/// budget of its boundary and its bounds of play; whoever holds the track, the program on its own
/// thread (`ProgramTrack::play`) or the facade at each lot of its loop.
pub struct ProgramStep<'a> {
    /// The history of the documents of the program.
    pub steps: &'a mut dyn StepSink,
    /// The step this boundary opens.
    pub tick: TickIndex,
    /// The budget of the boundary.
    pub budget: BoundaryBudget,
    /// The bounds of node 1.
    pub limits: PlayLimits,
}

/// What a boundary of the track of a program did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgramBoundaryReport {
    /// The calls the boundary applied.
    pub applied: u32,
    /// The global calls it handed to node S2, whose service it woke.
    pub global: u32,
    /// Whether it left work for the next turn of the program: what the boundary would wake its
    /// track for (`BoundaryReport::goes_on`: calls cut by the budget or run again, ends applied
    /// in slices, the stop that waits for reads, a read of the queue bounded by the tables, room
    /// come for its answers), or what node 2 would wake it for (`ReadReport::goes_on`: reads not
    /// begun at the end of the budget, room come for the answers it set aside). The holder never
    /// wakes itself (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.1): it plays again at its next
    /// turn.
    pub goes_on: bool,
}

impl ProgramTrack {
    /// The boundary and node 2 of the track: lends `world` a view that answers the table of
    /// reads itself and passes every other resource to `world` (its table of players among them),
    /// applies the calls of the surfaces, then plays the reads within what the budget of the
    /// boundary leaves. A boundary that finds the stop of the host held behind stuck calls arms
    /// its due on this thread, or a new one when they moved: the service loop, asleep without it,
    /// is woken to read it — no lot, no sleep counted —, so that the due wakes this track when it
    /// comes. Nothing allocates when nothing comes.
    pub fn play(
        &mut self,
        world: &mut dyn WorldAccess,
        step: ProgramStep<'_>,
    ) -> ProgramBoundaryReport {
        // Taken only by the closing, which consumes the guard: always here.
        let Some(commands) = self.commands.as_mut() else {
            return ProgramBoundaryReport::default();
        };
        // One atomic read: the due of the stop followed before this boundary, if any.
        let due_before = self.service.as_ref().and_then(|_| self.registry.stop_due());
        let mut view = ProgramWorld {
            reads: &mut self.reads,
            world,
        };
        let (boundary, reads) =
            play_commands_boundary(&self.registry, self.track, &mut view, commands, step, None);
        // A due this boundary armed, or armed again because the calls before the stop moved,
        // that the loop asleep cannot know: there was none before, or the one before has passed —
        // the loop, woken by it, woke this track and sleeps without a due —, or the new one comes
        // before it (`command.stop_wait_max_ms` lowered meanwhile). A due still ahead before and
        // not later than the new needs nothing: the loop wakes at it and reads the new one; so a
        // slow reader that moves the calls before a held stop at each image wakes the loop once
        // per due, never once per image (DEC-080). The clock is read only when the due changed.
        let due_after = self.service.as_ref().and_then(|_| self.registry.stop_due());
        if let Some(service) = &self.service
            && due_after.is_some()
            && due_after != due_before
            && (due_before.is_none_or(|before| before <= self.registry.clock().now())
                || due_after < due_before)
        {
            service.look_again();
        }
        ProgramBoundaryReport {
            applied: boundary.applied,
            global: boundary.global,
            goes_on: boundary.goes_on || reads.goes_on,
        }
    }

    /// Closes the track for good: every call it holds answered; for the main track, the service
    /// is woken then, which releases a stop held at its next lot.
    pub fn close(mut self) {
        self.close_for_good();
    }

    /// The closing, once: `close` or the `Drop`.
    fn close_for_good(&mut self) {
        if let Some(commands) = self.commands.take() {
            self.registry
                .close_track_for_good(commands, Some(&self.reads));
        }
    }
}

impl Drop for ProgramTrack {
    fn drop(&mut self) {
        self.close_for_good();
    }
}

/// The world of a program as its boundary sees it: the table of reads the guard owns, then every
/// other resource of the world of the program.
struct ProgramWorld<'a> {
    reads: &'a mut BoundaryReads,
    world: &'a mut dyn WorldAccess,
}

impl WorldRead for ProgramWorld<'_> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id == TypeId::of::<BoundaryReads>() {
            f(&*self.reads);
            return true;
        }
        self.world.with_resource(id, f)
    }
    fn as_any(&self) -> &dyn Any {
        self.world.as_any()
    }
}

impl WorldAccess for ProgramWorld<'_> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id == TypeId::of::<BoundaryReads>() {
            f(&mut *self.reads);
            return true;
        }
        self.world.with_resource_mut(id, f)
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self.world.as_any_mut()
    }
}

/// The rank of `set` among `sets`, the sets the program passed: by its declaration, not its
/// name.
pub(crate) fn rank_of(sets: &[&'static SettingSetDecl], set: &SettingSetDecl) -> Option<usize> {
    sets.iter().position(|held| core::ptr::eq(*held, set))
}
