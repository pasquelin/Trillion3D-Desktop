//! What the facade hands over for the service point of a track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8):
//! the conductor only reads whether something waits — a few atomic loads — and, if so,
//! launches the track's service lot with what the facade lends it.

use core::any::Any;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{ErrorCode, Nanos, TrackId};
use t3dd_ecs::AuthorityCheck;
use t3dd_ecs::spatial::PropagationCosts;
use t3dd_settings::SettingsEntry;
use t3dd_tasks::RunOutcome;

use super::{OutputId, WaitChange};
use crate::service::{CompiledTrackGraphs, TrackBirth};
use crate::track::FrameError;

/// Whose lot came back from a run that failed: a track's (its steps, its service), or the
/// image of an output stage, whose graph has nodes of the template too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RunOwner {
    /// A lot of steps or of service of the track.
    Track(TrackId),
    /// The lot of an image of the stage.
    Output(OutputId),
}

t3dd_base::define_flags! {
    /// What waits for the service point of a track: a set of reasons, read by the conductor at
    /// each cycle where the track is home.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct ServiceDemand(u32) {
        /// A module to start, stop or install, or a set of its settings changed.
        MODULES,
        /// Caches to trim: the number of the trim moved, or memory is short.
        TRIM,
        /// A graph compiled for the track waits to be bound.
        GRAPHS,
        /// The ring of slots or the history asks to be resized.
        RESIZE,
        /// New facts, or entries for the settings service, wait.
        FACTS,
        /// The scene has work for the track.
        SCENE,
        /// Global work waits for node S2 (an end of a global job, room made, a pass cut by its
        /// budget): read by the conductor for the main track, through the mark of the global
        /// work (`Registry::global_wake_taken`), never asked by the facade.
        COMMANDS,
        /// Tracks to be born or removed wait for the lot of service of the main track
        /// (`ServiceBundle::births`, `ServiceBundle::removals`).
        TRACKS,
        /// The group of the track, its first, checks its worlds before it resumes or plays
        /// steps: node S0 runs the check in this lot
        /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
        /// A17.153); set by the conductor only, never by the facade.
        GROUP_CHECK,
    }
}

/// A trim asked of a service lot, answered by what node S5 and the trim of the modules write in
/// it (`docs/specs/P1-coeur-du-moteur/189-socle-commandes-de-memoire/001-socle-commandes-de-memoire.md`).
/// Only what was asked is written here: a trim after a peak of publication, which nobody asked,
/// stays in the journal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LotTrim {
    /// What to give back.
    scope: TrimScope,
    /// What each owner gave back in this lot.
    report: TrimReport,
    /// Node S5 ran: the stores, the world, the free slots and the joins gave back what they
    /// keep. False when the lot failed or was refused before it.
    track_done: bool,
    /// The trim of the modules ran, and whether it reached the last one: it stops between two
    /// modules at the end of the budget of the lot, and goes on at the next lot.
    modules: Option<bool>,
}

impl LotTrim {
    /// A trim of `scope`, nothing done yet.
    pub fn new(scope: TrimScope) -> Self {
        Self {
            scope,
            report: TrimReport::new(),
            track_done: false,
            modules: None,
        }
    }

    /// What to give back.
    pub fn scope(&self) -> TrimScope {
        self.scope
    }

    /// What each owner gave back in this lot.
    pub fn report(&self) -> &TrimReport {
        &self.report
    }

    /// Whether both parts of the trim ran in this lot, finished or not.
    pub fn served(&self) -> bool {
        self.track_done && self.modules.is_some()
    }

    /// Whether the lot reached the end of every part of the trim.
    pub fn finished(&self) -> bool {
        self.track_done && self.modules == Some(true)
    }

    /// Node S5 ran: what the owners of the track gave back.
    pub(crate) fn track_ran(&mut self, given: &TrimReport) {
        self.report.add_given_back(given);
        self.track_done = true;
    }

    /// The trim of the modules ran: what they gave back in this lot, and whether it reached the
    /// last one.
    pub fn modules_ran(&mut self, given: &TrimReport, finished: bool) {
        self.report.add_given_back(given);
        self.modules = Some(finished);
    }
}

/// What the facade lends a service lot: its track, why it runs, the graphs compiled for the
/// track and the tracks to be born (the typed part), and the facade's
/// own load (the running modules to serve), which only the nodes of the service lot read.
/// Given back on the lot's return, the refusals of the births, the graphs a binding refused and
/// the refusal of the scheduler to install the graph of steps in it.
pub struct ServiceBundle {
    /// The track served.
    pub track: TrackId,
    /// Why the lot runs.
    pub demand: ServiceDemand,
    /// The graph of steps and the graph of service compiled for the track served: node S6
    /// binds them, the conductor installs them on the return of the lot.
    pub graphs: Option<Box<CompiledTrackGraphs>>,
    /// The tracks to be born at node S2, in this order: only in the lot of the main track.
    pub births: Vec<TrackBirth>,
    /// The tracks asked to be removed: only in the lot of the main track, where the conductor
    /// accepts or refuses each as the lot leaves
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
    /// A46.2).
    pub removals: Vec<TrackRemoval>,
    /// The facade's load: its modules live in a crate above this one, so the lot carries
    /// them without naming their type.
    pub load: Option<Box<dyn Any + Send>>,
    /// Why the scheduler refused to install the graph of steps the lot bound, written on the
    /// lot's return. For graphs of a mode of authority, whose slot
    /// was emptied, the conductor keeps the graph bound, pauses the track and tries again at
    /// its next lot of service; otherwise the graph before stays.
    pub step_graph_refused: Option<FrameError>,
    /// Why the reload of the types its world waits for was refused. Written by the facade when it
    /// could not build the graphs of the track for the new types: node S6 then ends the reload by
    /// that refusal and takes it, so that one still there on the return was not said. Written by
    /// node S6 when a graph is missing or the world refuses the new keys:
    /// the graphs brought are gone, those before stay.
    pub types_refused: Option<ErrorCode>,
    /// The trim the demand of the lot carries (`ServiceDemand::TRIM`), when it was asked with a
    /// scope and waits for an answer; none otherwise, and the lot then trims everything and
    /// answers nobody. Boxed: a lot without a trim carries one empty word.
    pub trim: Option<Box<LotTrim>>,
}

impl ServiceBundle {
    /// A bundle of `track` for `demand`, with no graph, no birth and no load of the facade.
    pub fn new(track: TrackId, demand: ServiceDemand) -> Self {
        Self {
            track,
            demand,
            graphs: None,
            births: Vec::new(),
            removals: Vec::new(),
            load: None,
            step_graph_refused: None,
            types_refused: None,
            trim: None,
        }
    }
}

impl core::fmt::Debug for ServiceBundle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ServiceBundle")
            .field("track", &self.track)
            .field("demand", &self.demand)
            .field("graphs", &self.graphs.is_some())
            .field("births", &self.births.len())
            .field("removals", &self.removals.len())
            .field("load", &self.load.is_some())
            .field("step_graph_refused", &self.step_graph_refused.is_some())
            .field("types_refused", &self.types_refused)
            .field("trim", &self.trim)
            .finish()
    }
}

/// A track asked to be removed, as the facade hands it to the lot of service of the main track
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A46.2): the conductor accepts it as the lot leaves — no lot of the track leaves
/// any more, and the track is removed once its lot and its slots are home, which
/// `ServiceSource::track_removed` says — or writes why it refused it. A removal handed to another
/// lot is neither accepted nor refused: it goes back as it came.
#[derive(Debug)]
pub struct TrackRemoval {
    /// The track to remove.
    pub track: TrackId,
    /// Whether the conductor accepted it.
    pub accepted: bool,
    /// Why it was refused: the main track, or a track the table does not hold.
    pub refused: Option<FrameError>,
}

impl TrackRemoval {
    /// The removal of `track`, asked.
    pub fn new(track: TrackId) -> Self {
        Self {
            track,
            accepted: false,
            refused: None,
        }
    }
}

/// The facade's side of the service point.
pub trait ServiceSource {
    /// What waits for the service point of `track`: a few atomic loads.
    fn pending(&self, track: TrackId) -> ServiceDemand;
    /// What the service lot of `track` carries for `demand`: the modules move out.
    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle;
    /// What the lot lent comes back.
    fn give_back(&mut self, bundle: ServiceBundle);

    /// The entries of the settings service that come from no command — new facts — for the lot
    /// of service of `track`, the main one, appended to `entries`: node S1 pushes them, and an
    /// entry the full queue of the service refuses waits there for the next lot. None by
    /// default.
    fn settings_entries(&mut self, track: TrackId, entries: &mut Vec<SettingsEntry>) {
        let _ = (track, entries);
    }

    /// The world of `track` waits for the mode of authority `mode`:
    /// the graphs compiled for it are asked, which a later bundle of the track brings
    /// (`ServiceBundle::graphs`, `CompiledTrackGraphs::authority`). Told once for a mode, again
    /// only when the mode the world waits for changes. Nothing by default.
    fn authority_waits(&mut self, track: TrackId, mode: AuthorityCheck) {
        let _ = (track, mode);
    }

    /// The world of `track` waits for the new keys of a reload of the types
    /// (`world.types.reload`): whether the facade builds the graphs of the track for the types
    /// published now, which a later bundle of the track brings (`CompiledTrackGraphs::types`), or
    /// says why it cannot (`ServiceBundle::types_refused`). Told once per reload; another asked
    /// meanwhile takes its place. `false` by default, which refuses the reload.
    fn types_wait(&mut self, track: TrackId) -> bool {
        let _ = track;
        false
    }

    /// A graph of steps of `track` was installed: one a lot carried, installed on its return,
    /// or one kept for a mode of authority, installed again. One call per installation; nothing
    /// by default.
    fn step_graph_installed(&mut self, track: TrackId) {
        let _ = track;
    }

    /// The track `track` was removed
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md`
    /// A46.5): its place is free at once, for a track born after; its world is let
    /// go, and the calls it held answered, on a worker of the background, in the generation of its
    /// table only. Once per track removed, at the cycle that removes it; nothing by default.
    fn track_removed(&mut self, track: TrackId) {
        let _ = track;
    }

    /// A lot of `owner` — a track, or the image of an output stage — came back from a run that
    /// failed (`RunOutcome::Failed`, its node, the origin of the node and the code): the owner
    /// of the run is told, a panic of a node of the template, or of a system under
    /// `task.panic.on_system = stop`, stops the engine; a panic of the image is never swallowed.
    /// Once per lot that failed; nothing by default.
    fn run_failed(&mut self, owner: RunOwner, outcome: RunOutcome) {
        let _ = (owner, outcome);
    }

    /// The wait the conductor makes at this boundary, once `frame.wait.method` or
    /// `frame.wait.spin_margin_us` changed: asked when a lot of service of the main track comes
    /// back, which put the new values in force; each change given once. None by default and
    /// while nothing changes: one call, nothing made.
    fn wait_change(&mut self) -> Option<WaitChange> {
        None
    }

    /// The conductor refused the wait `wait_change` gave last (a method the system does not
    /// carry, a helper refused a thread): it keeps the wait in force, and says so in the
    /// journal. Called once per refusal, off the steady state; nothing by default.
    fn wait_refused(&mut self) {}

    /// `frame.tracks.limit` was reloaded while the loop runs: the table of the tracks holds at
    /// most `limit` tracks from now on, and the facade sizes by it what it sizes by the limit
    /// (the births that may wait, the places a removal may name). Called on the conductor's
    /// thread, once per reload, before the reload is said done; it allocates nothing there.
    /// Nothing by default.
    fn tracks_limit(&mut self, _limit: usize) {}

    /// A new measure of the costs of the propagation of the placement on this machine, taken
    /// off the frame (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): asked when a lot of service of the main
    /// track comes back, then given to the conductor as `FrameConductor::set_propagation_costs`
    /// gives it; each measure given once. None by default and while no measure is new: one call.
    fn propagation_costs(&mut self) -> Option<PropagationCosts> {
        None
    }

    /// The end of each cycle, on the conductor's thread, `now` the instant the cycle read: the
    /// facade does there what asks no lot — the events another thread emitted, sorted by the one
    /// sorter of the host at most once an interval (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) — and
    /// gives the instant by which it wants the next cycle, which the deadline of the cycle takes
    /// when it is nearer; `None` when it wants none. Nothing by default: one call.
    ///
    /// A conductor a host drives (`run_one_image`) calls it too, `now` the host's time, whose
    /// origin is the host's: the instant it gives is then neither on the facade's clock nor
    /// returned, and the host's loop, which calls at its next image, is what brings the next
    /// pass. A facade that sorts at rest serves a conductor that owns its loop.
    fn at_cycle_end(&mut self, now: Nanos) -> Option<Nanos> {
        let _ = now;
        None
    }

    /// The conductor is about to wait, on its thread, until `until` (`None`: until a wake), every
    /// other look made; `a_return_wakes`: a lot in flight wakes it at its return. The facade says
    /// the wait to who may wake the conductor, then looks at its own work once more and gives the
    /// instant by which it wants the next cycle — at or before now, the conductor does not wait
    /// —; `None` when it wants none. Each call is followed by `after_wait`. Nothing by default:
    /// one call.
    fn before_wait(&mut self, until: Option<Nanos>, a_return_wakes: bool) -> Option<Nanos> {
        let _ = (until, a_return_wakes);
        None
    }

    /// The wait `before_wait` was told of ended, or was skipped. Nothing by default.
    fn after_wait(&mut self) {}
}

/// A facade with nothing to serve: a host without modules, the tests.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct NoServices;

impl ServiceSource for NoServices {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}
}
