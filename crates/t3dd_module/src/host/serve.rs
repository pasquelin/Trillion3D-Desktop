//! The steps of the modules of a host: the preparations of the start, rank by rank; node S3 of
//! the service lot (stops, the recipe of the graphs, installations, settings, facts, services,
//! the threads still watched); the generations of the graphs the facade says in force or
//! refused; the trim of the modules; the stop of the host.
//!
//! Every call of the code of a module at node S3 and at the trim is caught
//! (`catch_unwind`, the safe interface of the standard library): a panic turns that module
//! off — and, first, the modules that require it — never the engine. Without a panic, a call
//! costs a call.

use core::sync::atomic::{AtomicBool, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ErrorCode, ModuleName, MonotonicClock, NanoDuration, Nanos};
use t3dd_command::JobPriority;
use t3dd_ecs::RoomToFree;
use t3dd_frame::conductor::LotBudget;
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, FactSet, FieldBits, Lookup, SettingValue, SettingsRegistry};
use t3dd_tasks::{JobSpawner, JobTraits, OwnedReport, TaskOpener, TaskOwner};

use super::board::{HostCounts, ModuleBoard};
use super::history::{ChangeCause, ModuleChange, RecordedState};
use super::prepare_job::{Launching, Outcome, PrepareJob, missing_need};
use super::recipe::{GraphRecipe, RecipeId};
use super::switch_outcomes::{Direction, OutcomeHead, SwitchDecision, SwitchRequest};
use super::switch_queue::{PlaceUse, Taken};
use super::switch_rules::{Act, Answered, BlockedBy, HostEvent, Start};
use super::waiting::{Waiting, sweep};
use super::{ModuleHost, Phase, SetOwner, SupplierOffer, TakenPlace, step_failed};
use crate::background::{BackgroundEnd, TakenEnd};
use crate::codes;
use crate::commands::ChangeSaid;
use crate::commands::Ends;
use crate::contract::{RunningModule, ServiceContext};
use crate::declarations::ModuleDeclarations;
use crate::depot::{DEFAULT_LOADING_DEPOT_SLOTS, DEFAULT_LOADING_DEPOT_SLOTS_NZ};
use crate::loading::{LoadingHeld, names as loading_names};
use crate::offer::OfferPlace;
use crate::opener::ModuleOpener;
use crate::output::{LeftOver, StartOutput, StopContext};
use crate::prepare::{OfferToTake, PrepareInputs};
use crate::settings::ModuleStateSettings;
use t3dd_collections::name_head;

/// What node S3 did in one service lot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ServeReport {
    /// The modules installed.
    pub installed: u32,
    /// The modules stopped.
    pub stopped: u32,
    /// The steps of modules that failed.
    pub failed: u32,
    /// The calls of `settings_changed` for a set that changed.
    pub settings_told: u32,
    /// The calls of `facts_changed` for facts read that changed.
    pub facts_told: u32,
    /// The calls of `settings_waiting` for a value that waits for the reload of a target of a
    /// module, or waits no more (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/219-reglages-decision-040-qui-dit-rechargees-les-cibles-dun-module.md`).
    pub waits_told: u32,
    /// The targets the modules said reloaded, pushed to the settings.
    pub reloads_said: u32,
    /// The calls of `serve` for a service asked.
    pub served: u32,
    /// The steps that lasted past the share of the lot.
    pub overran: u32,
    /// Whether a recipe of graphs was built.
    pub recipe_built: bool,
    /// The recipes of the graph of steps of a world other than the main one built.
    pub world_recipes_built: u32,
    /// The requests deposited that the decider applied.
    pub applied: u32,
    /// The outcomes of preparations taken.
    pub outcomes: u32,
    /// The preparations posted.
    pub posted: u32,
    /// What the modules stopped left, which the host removed itself.
    pub left_over: LeftOver,
    /// Whether the share of the lot ran out with work left, which the next service takes.
    pub unfinished: bool,
}

impl ServeReport {
    /// What the pass did, each count added once: zero, it did nothing
    /// (`ServiceLoad::progress`). `overran`, `left_over` and `unfinished` say how, not what.
    pub(crate) fn work(&self) -> u32 {
        [
            self.installed,
            self.stopped,
            self.failed,
            self.settings_told,
            self.facts_told,
            self.waits_told,
            self.reloads_said,
            self.served,
            self.applied,
            self.outcomes,
            self.posted,
            u32::from(self.recipe_built),
            self.world_recipes_built,
        ]
        .into_iter()
        .fold(0_u32, u32::saturating_add)
    }
}

/// What the hand of the ends of a module's works of the background left to its service, with
/// whether an end was handed — which its `serve` follows, in this lot or the next.
enum EndsLeft {
    /// Every end waiting taken: its `serve` may come.
    Taken { handed: bool },
    /// The lock of a case was held: the rest waits for the next lot.
    Retry { handed: bool },
    /// The share of the lot is spent: the rest waits for the next lot, the pass stops.
    ShareSpent { handed: bool },
    /// `background_done` panicked: it goes off.
    Panicked,
}

/// Measures a unit begun at `began`, of the step `step` of `who`, by one reading of `clock`, where
/// the next unit begins: past the share of one unit, it is said and counted in `counts`.
fn unit_measured(
    (clock, counts): (&MonotonicClock, &HostCounts),
    began: Nanos,
    (who, step): (&str, &str),
    share: &mut Share,
) -> bool {
    share.done_one = true;
    let ended = clock.now();
    share.last = ended;
    share.stale = false;
    let took = ended.saturating_since(began);
    let over = share.unit.is_some_and(|unit| took > unit);
    if over {
        counts.overran.fetch_add(1, Ordering::Relaxed);
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            code = codes::SERVICE_OVERRAN,
            "the {} of {} took {} ns at node S3, past the share of the lot",
            step,
            who,
            took.0
        );
    }
    over
}

/// Hands `running`, the module at `place` on `board` whose living life is `living`, the ends of
/// its works of the background, one by one, before its `serve`: an end of another life, or let go,
/// gives its case back without a word, as work the units do not measure; an end of its life gives
/// its case back, then is handed (`background_done`), under the guard of its other steps, one unit
/// of the share each — one at least per pass. The lock of a case held, the end goes back to its
/// queue for the next lot; the share spent with ends left, likewise. The pass of the launch, which
/// no share stops, takes the ends that waited as it came: one pushed since asks the next lot
/// itself, so that a module that posts a work at each end never holds the pass. Nothing allocated:
/// the box changes hands.
fn take_ends(
    running: &mut dyn RunningModule,
    (board, place, living): (&Arc<ModuleBoard>, usize, u32),
    clock: &MonotonicClock,
    (ctx, share, report): (&mut ServiceContext<'_>, &mut Share, &mut ServeReport),
) -> EndsLeft {
    // A module that never posted, or whose works have not ended, pays a few loads.
    let Some((entry, shelf)) = board.shelf(place).filter(|(_, shelf)| shelf.ends_waiting()) else {
        return EndsLeft::Taken { handed: false };
    };
    let mut handed = false;
    let mut launch_ends = share.launch.then(|| shelf.ends_count());
    loop {
        if let Some(left) = &mut launch_ends {
            let Some(fewer) = left.checked_sub(1) else {
                return EndsLeft::Taken { handed };
            };
            *left = fewer;
        }
        let began = share.unit_start(clock);
        if !share.may_go(began) {
            return EndsLeft::ShareSpent { handed };
        }
        let done = match shelf.take_end(living) {
            TakenEnd::Empty => return EndsLeft::Taken { handed },
            TakenEnd::Retry => {
                board
                    .counts
                    .background_retried
                    .fetch_add(1, Ordering::Relaxed);
                return EndsLeft::Retry { handed };
            }
            TakenEnd::Dropped(ended) => {
                board.drop_end(entry.name, ended);
                share.moved_on();
                continue;
            }
            TakenEnd::Handed(done) => done,
        };
        if matches!(done.end, BackgroundEnd::Interrupted) {
            board
                .counts
                .background_interrupted
                .fetch_add(1, Ordering::Relaxed);
        }
        handed = true;
        let panicked = caught(|| running.background_done(done, ctx)).is_none();
        // Measured, a panic included: the time it took is the share's.
        if unit_measured(
            (clock, &board.counts),
            began,
            (entry.name.0, "background_done"),
            share,
        ) {
            report.overran += 1;
        }
        if panicked {
            return EndsLeft::Panicked;
        }
    }
}

/// What node S3 is lent besides the world: in the lot of the main track, the settings service
/// (the sets that changed, the facts, the registry the modules are switched in) and the budget
/// of the lot.
pub struct ServeLent<'a> {
    /// The settings service, in the lot of the main track.
    pub settings: Option<&'a mut SettingsService>,
    /// When the lot began and how long it may last; `None`: no bound.
    pub budget: Option<LotBudget>,
}

/// The share of the lot node S3 takes: counted from its entry, read only when it has work.
struct Share {
    /// Past it, node S3 stops between two units.
    deadline: Option<Nanos>,
    /// What one unit may last.
    unit: Option<NanoDuration>,
    /// Whether a unit was done: at least one is, at each pass.
    done_one: bool,
    /// Whether the pass switches the modules of the launch: no unit waits for another lot, which
    /// would leave after a lot of steps played without the systems of the modules left, or before
    /// the services they asked.
    launch: bool,
    /// The last instant read: the entry of the pass, then the end of each unit.
    last: Nanos,
    /// Whether work the units do not measure ran since `last`.
    stale: bool,
}

impl Share {
    /// The share of a lot of `budget` entered at `now`: the smaller of `fraction` of the
    /// budget from now and the end of the budget.
    fn begin(now: Nanos, budget: Option<LotBudget>, fraction: f64) -> Self {
        let Some(budget) = budget else {
            return Self {
                deadline: None,
                unit: None,
                done_one: false,
                launch: false,
                last: now,
                stale: false,
            };
        };
        let part = t3dd_base::noise::whole_of(t3dd_base::noise::real(budget.duration.0) * fraction);
        let own = now.saturating_add(NanoDuration(part));
        Self {
            deadline: Some(own.min(budget.end())),
            unit: Some(NanoDuration(part)),
            done_one: false,
            launch: false,
            last: now,
            stale: false,
        }
    }

    /// Whether one more unit may start at `now`.
    fn may_go(&self, now: Nanos) -> bool {
        self.launch || !self.done_one || self.deadline.is_none_or(|deadline| now <= deadline)
    }

    /// The instant the next unit begins at: the end of the unit before, or the entry of the
    /// pass, without a reading of the clock; read again only after work the units do not
    /// measure.
    fn unit_start(&mut self, clock: &MonotonicClock) -> Nanos {
        if core::mem::take(&mut self.stale) {
            self.last = clock.now();
        }
        self.last
    }

    /// Work the units do not measure ran — a module told, a value dropped, a preparation
    /// posted —: the next unit reads the clock as it begins.
    fn moved_on(&mut self) {
        self.stale = true;
    }
}

/// What a preparation waits for among the offers its module takes.
enum OfferWait {
    /// Nothing: every module that makes one is prepared, every value home.
    Nothing,
    /// A module that makes one is not prepared yet.
    Supplier,
    /// A lease of an earlier life still holds a value.
    Lease,
}

/// Calls `call`, catching a panic: `None` when it panicked. Without a panic, a call.
pub(super) fn caught<R>(call: impl FnOnce() -> R) -> Option<R> {
    catch_unwind(AssertUnwindSafe(call)).ok()
}

/// Drops `value`, which holds what the code of the module `module` made, catching a panic of
/// its drop: a drop that panics leaves nothing to undo. A panic caught is counted in `counts`
/// (`module.status`, `drop_panicked`) and said in the journal (`module.drop_panicked`); without
/// a panic, a call.
pub(crate) fn drop_caught<T>(counts: &HostCounts, module: ModuleName, value: T) {
    if panicked_as_dropped(counts, value) {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            code = codes::DROP_PANICKED,
            "a value the module {} made panicked as the host dropped it (panicked: yes): the panic is caught, the host goes on",
            module.0
        );
    }
}

/// Drops a value the program of the host offered its modules (`ModuleHost::host_offer`),
/// caught: a panic is counted and said, the host going on.
pub(super) fn drop_host_offer<T>(counts: &HostCounts, value: T) {
    if panicked_as_dropped(counts, value) {
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            code = codes::DROP_PANICKED,
            "a value the program of the host offered its modules panicked as the host dropped it (panicked: yes): the panic is caught, the host goes on"
        );
    }
}

/// Drops `value`, caught: whether it panicked, the panic counted in `counts`.
fn panicked_as_dropped<T>(counts: &HostCounts, value: T) -> bool {
    let panicked = caught(move || drop(value)).is_none();
    if panicked {
        counts.drop_panicked.fetch_add(1, Ordering::Relaxed);
    }
    panicked
}

/// Empties the places of the offers of the module `module`, each dropped caught, a panic counted
/// in `counts`: the last hold on a place drops the value the module made. Nothing allocated.
pub(super) fn drop_offers(
    counts: &HostCounts,
    module: ModuleName,
    offered: &mut [Option<Arc<OfferPlace>>],
) {
    for slot in offered {
        if let Some(place) = slot.take() {
            drop_caught(counts, module, place);
        }
    }
}

impl ModuleHost {
    /// Prepares, rank by rank, the modules `initially_on` says to start, with what they
    /// require: the modules of a rank at once, as jobs of the background, each with the inputs
    /// `inputs` gives it as it is posted; while the rank is not prepared, the calling thread
    /// waits cooperatively (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7): it calls `help`, which plays a part of the work of
    /// the background it may take — a preparation not yet taken by a worker among it — and says
    /// whether it played any; when `help` played nothing, the thread sleeps until the next
    /// outcome wakes it. A wait that never hangs on a worker of the service the system keeps off
    /// the cores for its class, under a load of other programs. A preparation may thus be played
    /// on the calling thread — the thread of the conductor, for the engine —: it must never wait
    /// for that thread. Between two ranks,
    /// `between_ranks` is called with the board: the facade takes there the facts the rank
    /// published, so that the next rank reads them. The switch-ons of the launch are marked
    /// generation 1: node S3 installs them once the graphs of that generation are in force.
    /// Once, at the start of the program, before the first service lot; the spawner and the
    /// opener are kept for the preparations asked later.
    ///
    /// # Errors
    ///
    /// A preparation failed or could not be posted (`module.step_failed`, the module and its
    /// code named): every prepared value is dropped, nothing is installed.
    pub fn prepare_all(
        &mut self,
        spawner: &JobSpawner,
        opener: &TaskOpener,
        initially_on: &dyn Fn(ModuleName) -> bool,
        inputs: &mut dyn FnMut(ModuleName) -> PrepareInputs,
        between_ranks: &mut dyn FnMut(&ModuleBoard),
        help: &mut dyn FnMut() -> bool,
    ) -> Result<(), EngineError> {
        self.spawner = Some(spawner.clone());
        self.opener = Some(opener.clone());
        // The commands of the works of the background read the jobs through it; given once.
        let _ = self.board.tasks.set(opener.clone());
        // This thread is woken by each outcome while the launch lasts; a host prepares once at
        // its start. The flag goes up before the thread is set and before any preparation is
        // posted, and down at each end of the launch, an early end on an error included.
        let _launching = Launching::begin(Arc::clone(&self.outcomes));
        let _ = self.outcomes.waiter.set(std::thread::current());
        let wanted = self.with_requirements(initially_on);
        let generation = if wanted.contains(&true) {
            self.board.raise_wanted()
        } else {
            self.board.wanted_generation()
        };
        let ranks = self.board.entries.iter().map(|entry| entry.rank).max();
        for rank in 0..=ranks.unwrap_or(0) {
            let mut posted = 0_usize;
            let mut failure = None;
            for place in 0..self.modules.len() {
                let in_rank = self
                    .board
                    .entries
                    .get(place)
                    .is_some_and(|entry| entry.rank == rank);
                if !in_rank || !wanted.get(place).copied().unwrap_or(false) {
                    continue;
                }
                let name = self.modules[place].present.name;
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_mark(generation);
                }
                self.tell(HostEvent::AskedByHost(place), None, None, None);
                if let Err(error) = self.post(place, inputs(name), false) {
                    // Refused, it goes back off with the code of the refusal, said failed; those
                    // of its rank posted are awaited first.
                    self.fail_start(place, error.code, None, None);
                    failure = Some(step_failed("prepare", name, &error));
                    break;
                }
                self.tell(HostEvent::PreparationPosted(place), None, None, None);
                posted += 1;
            }
            // Only the outcome of a preparation under way counts: the « interrupted » a job
            // the scheduler refused gives as it drops is not one.
            while posted > 0 {
                let Some(outcome) = self.outcomes.results.pop() else {
                    // An outcome a preparation played here gave is taken at the next turn; a
                    // wake it posed on this thread only ends one park early.
                    if !help() {
                        std::thread::park();
                    }
                    continue;
                };
                match self.take_outcome(outcome, None, None) {
                    Ok(false) => {}
                    Ok(true) => posted -= 1,
                    Err(error) => {
                        posted -= 1;
                        failure.get_or_insert(error);
                    }
                }
            }
            if let Some(error) = failure {
                self.drop_prepared();
                return Err(error);
            }
            between_ranks(&self.board);
        }
        Ok(())
    }

    /// The recipe of the graphs of the launch, generation 1, for the owned target `target`
    /// (the main world, its frozen types, its mode of authority at the start, the counts of
    /// passes read in the registry): built by the same function as node S3, in the first of
    /// the two recipes the host makes now; the target is kept for every later recipe. The
    /// room of the ranks of the sets a pass changes, and the table of the module that declares
    /// each, are reserved here for the `set_count` sets of the registry of the settings, so
    /// that no service lot allocates them. Called by the facade after `prepare_all` and the
    /// freeze of the settings, before any lot, the host not lent; the recipe comes back by
    /// `ModuleBoard::give_recipe_back`.
    ///
    /// # Errors
    ///
    /// `module.launch_recipe_late`: the host was lent to a lot already; every later recipe
    /// comes from node S3.
    pub fn launch_recipe(
        &mut self,
        target: OwnedStepTarget,
        set_count: usize,
    ) -> Result<GraphRecipe, EngineError> {
        if self.lent_once {
            return Err(EngineError::new(
                codes::LAUNCH_RECIPE_LATE,
                t3dd_base::message!(
                    "the recipe of the launch is asked once the host of the modules was lent to a lot"
                ),
            ));
        }
        // Every rank a pass may give has its room, and its owner a place: a set changed
        // allocates nothing.
        self.ranks
            .reserve(set_count.saturating_sub(self.ranks.len()));
        self.set_owner.clear();
        self.set_owner.resize(set_count, SetOwner::Unread);
        // Room for one count per system declared in passes, those every world brings itself
        // among them: filling never allocates.
        let passes = OwnedStepSettings::passes_room(
            &mut self
                .parts
                .iter()
                .flat_map(|part| part.systems.iter().map(|system| system.decl)),
        );
        let mut base = target;
        base.settings
            .counts
            .reserve(passes.saturating_sub(base.settings.counts.len()));
        let make = || {
            GraphRecipe::new(
                Arc::clone(&self.parts),
                base.clone(),
                Arc::clone(&self.board),
                self.clock,
            )
        };
        let mut first = make();
        let mut second = make();
        for recipe in [&mut first, &mut second] {
            let counts = &mut recipe.target.settings.counts;
            counts.reserve(passes.saturating_sub(counts.len()));
        }
        self.spare = Some(second);
        // The main world, first of the worlds held.
        self.worlds.retain(|world| world.track.is_some());
        self.worlds
            .insert(0, super::worlds::HeldWorld::new(None, base, 0));
        self.fill(&mut first, 0, None);
        Ok(first)
    }

    /// The graph of steps of generation `generation` is installed on the main track: the
    /// generation in force rises to it, never lower, and node S3 is told when a module prepared
    /// whose switch is marked at most `generation` waits for it — one still in its preparation
    /// is woken by its outcome. When they were built for a mode of authority waited, that mode
    /// is no longer waited. Called by the facade when
    /// the conductor says a graph of steps installed (`ServiceSource::step_graph_installed`),
    /// or when the main track is born with these graphs bound, through `recipe_in_force`
    /// when it knows their recipe; alone, it says no value reloaded, and takes them for the
    /// graphs of the last recipe built when `generation` is its own.
    pub fn graphs_in_force(&mut self, generation: u64) {
        self.graphs_of_recipe_in_force(generation, None);
    }

    /// `graphs_in_force`, of the recipe `recipe` when the facade knows it: the graphs of the
    /// generation of the last recipe built make its set the set in force — every recipe of a
    /// generation holds the same set of modules —; the main world runs the mode of authority
    /// their recipe was built for (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Without the
    /// recipe, the graphs of the generation of the last recipe built are taken for its graphs.
    pub(super) fn graphs_of_recipe_in_force(&mut self, generation: u64, recipe: Option<RecipeId>) {
        let before = self.board.raise_in_force(generation);
        let landed = self.landed_recipe(generation, recipe);
        self.land(landed);
        if generation == self.built {
            self.in_force_set.copy_from_slice(&self.built_set);
        }
        // The main world runs the mode of authority those graphs were built for, known by the
        // identity of their recipe: a mode waited is reached by any graphs built for it, the
        // recipes that follow carry it no more and are built for it.
        self.world_takes_mode(landed);
        if generation <= before {
            return;
        }
        let installable = (0..self.modules.len()).any(|place| {
            matches!(self.modules[place].phase, Phase::Prepared(_))
                && self.waits_for_graphs(place, generation)
        });
        if installable {
            self.board.wake();
        }
    }

    /// The graphs of `recipe` came in force, were refused or were dropped: the recipe in flight,
    /// when it is that one or an older one, is in flight no more.
    pub(super) fn land(&mut self, recipe: RecipeId) {
        if self.in_flight.is_some_and(|flying| flying <= recipe) {
            self.in_flight = None;
        }
    }

    /// The recipe whose graphs of `generation` landed: `recipe` when the facade says it;
    /// otherwise the last recipe built when `generation` is at least its own, none before.
    fn landed_recipe(&self, generation: u64, recipe: Option<RecipeId>) -> RecipeId {
        recipe.unwrap_or(if generation >= self.built {
            self.built_id
        } else {
            RecipeId::default()
        })
    }

    /// Whether the module at `place` is asked on, not running, and marked at most
    /// `generation`: its switch-on waits for the graphs of that generation.
    fn waits_for_graphs(&self, place: usize, generation: u64) -> bool {
        self.board
            .entries
            .get(place)
            .is_some_and(|entry| entry.asked_on() && entry.mark() <= generation)
            && !matches!(self.modules[place].phase, Phase::On(_))
    }

    /// The graphs of generation `generation` were refused with `code` — their compilation
    /// failed, their binding was refused twice, their installation was refused: each switch-on
    /// marked above the generation in force and at most `generation`, which waits for graphs,
    /// fails (`module.start_failed`, code
    /// `module.graphs_refused`), and the generation wanted rises, since those modules leave the
    /// set wanted. With no switch-on to fail, the refusal is said once for the recipe and
    /// kept for `module.status`; the graphs in force stay.
    pub fn graphs_refused(&mut self, generation: u64, code: ErrorCode) {
        self.graphs_of_recipe_refused(generation, None, code);
    }

    /// `graphs_refused`, of the recipe `recipe` when the facade knows it: the refusal of the
    /// graphs of an older recipe of the same generation as the last built changes nothing but
    /// its flight — the last recipe, which holds the same set, is still to come
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`); that of a recipe of a lower generation fails the
    /// switch-ons that wait for it, as before, the mode of authority waited aside (the last
    /// recipe carries it). Without the recipe, the refusal is that of the graphs of
    /// `generation`.
    pub(super) fn graphs_of_recipe_refused(
        &mut self,
        generation: u64,
        recipe: Option<RecipeId>,
        code: ErrorCode,
    ) {
        let landed = self.landed_recipe(generation, recipe);
        self.land(landed);
        let older = recipe.is_some_and(|id| id != self.built_id);
        if older && generation == self.built {
            return;
        }
        let counts = &self.board.counts;
        counts.write_refusal(generation, name_head(code.as_str()));
        if !older && self.board.authority_waited().is_some() {
            counts.authority_refused.store(true, Ordering::Release);
        }
        // Only a switch-on that waits for graphs fails: one whose graphs are in force already
        // goes on, the refusal of the graphs of another set changes nothing for it.
        let in_force = self.board.generation_in_force();
        let mut failed = false;
        for place in 0..self.modules.len() {
            let above = self
                .board
                .entries
                .get(place)
                .is_some_and(|entry| entry.mark() > in_force);
            if above && self.waits_for_graphs(place, generation) {
                failed = true;
                self.fail_start(place, codes::GRAPHS_REFUSED, None, None);
            }
        }
        if failed {
            self.want_another_set();
        } else if self.failed_said != Some(landed) {
            self.failed_said = Some(landed);
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                code = codes::GRAPHS_FAILED_WITHOUT_MODULE,
                "the graphs of the generation {} were refused ({}) with no module to fail; the graphs in force stay, and no recipe is made due for them: the next one built, for another change, tries again",
                generation,
                code.as_str()
            );
        }
    }

    /// Node S3 of the service lot. At rest — nothing asked, no set changed, no fact moved, no
    /// thread watched, no due held — it pays the load of the word of demand, the look at the
    /// sets changed, one comparison of the generation of the facts, the load of the flag of the
    /// waits missed, the two reads of the waits for a new graph of steps and the test of whether
    /// its reload is owed (`graph_reload`), the test of an empty list and the test of an
    /// `Option`: no clock, no allocation, no lock; a due held, one reading of the clock. A due
    /// passed makes the pass serve the flags of service raised — each module whose due passed
    /// has its due cleared and its flag raised —, and nothing else the word of demand plays.
    /// With work: the requests deposited, each decided whole; the
    /// modules whose trim panicked torn down; the outcomes of the preparations; the stops the
    /// decider says due, in the reverse order of the sort; the recipe of the graphs of a new set is
    /// built; the modules asked on are prepared in the background, and installed once prepared,
    /// once what they require runs and once the graphs in force reach their generation; then
    /// the core and each module running are told of the sets of settings that changed, each
    /// module of the facts it reads that changed, and each module whose service was asked is
    /// served, its due read after its `serve`. One unit — a stop, a recipe, an installation, a
    /// service — is done at each pass; past the share of the lot, the rest waits for the next
    /// lot. The first pass, before any step, puts off no stop, recipe, installation nor service
    /// asked by then: every step runs with the systems of every module of the launch prepared by
    /// then and installed, and after the services they asked. At
    /// the end of a pass that worked, the nearest due is made again when one changed.
    pub fn serve(&mut self, ctx: &mut ServiceContext<'_>, lent: ServeLent<'_>) -> ServeReport {
        let mut report = ServeReport::default();
        let launch = !core::mem::replace(&mut self.lent_once, true);
        self.main_track = Some(ctx.track);
        let ServeLent {
            mut settings,
            budget,
        } = lent;
        let had_work = self.board.pending() && self.board.take_waiting();
        let missed =
            settings.is_some() && self.board.counts.settings_missed.load(Ordering::Acquire);
        let mut sets_changed = missed;
        let mut facts_moved = false;
        let mut generation_moved = false;
        let mut graph_waits = false;
        let mut module_waits = false;
        let mut module_waits_missed = false;
        let mut needs_met = false;
        if let Some(service) = settings.as_deref_mut() {
            let ranks = service.take_changed_sets();
            if !ranks.is_empty() {
                self.ranks.clear();
                self.ranks.extend_from_slice(ranks);
                sets_changed = true;
            }
            (generation_moved, facts_moved) =
                self.reads.moved(service.registry().facts_generation());
            if generation_moved && self.any_needs {
                needs_met = self.ask_needs_met(service.registry().facts());
            }
            // The values that wait for a new graph of steps (`graph_reload`), with those of the
            // lots that came without the host.
            let waits_missed = take_flag(&self.board.counts.graph_waits_missed);
            graph_waits = self.take_graph_waits(service, ctx.track, waits_missed);
            self.say_graph_reloaded(service, ctx.track);
            // The targets of the modules said reloaded, and the values that wait for them
            // (`module_reload`), with those of the lots that came without the host.
            report.reloads_said = self.say_module_reloads(service);
            module_waits = self.board.module_waits_moved(service);
            let missed = &self.board.counts.module_waits_missed;
            module_waits_missed =
                missed.load(Ordering::Relaxed) && missed.swap(false, Ordering::AcqRel);
        }
        let threads_wait = !self.waiting.is_empty();
        // A due held, or a look at a switch-on that waits: the clock is read once, here, and
        // that reading is the instant of the pass; none held, no clock is read at rest.
        let entered = self.service_due().map(|_| self.clock.now());
        let due_passed = self
            .nearest_due
            .zip(entered)
            .is_some_and(|(due, now)| due <= now);
        // The look at a switch-on that waits is due: the starts are looked at again, as the
        // word of demand asks them.
        let look_due = self
            .wait_due
            .zip(entered)
            .is_some_and(|(due, now)| due <= now);
        if look_due {
            self.wait_due = None;
        }
        // The window of loading open past its delay: said once, at this pass.
        let late_due = self
            .loading
            .late_due
            .zip(entered)
            .is_some_and(|(due, now)| due <= now);
        let had_work = had_work || look_due || graph_waits || needs_met;
        // The core is told the facts moved, before the modules and whether a module reads one.
        if generation_moved
            && let (Some(sink), Some(service)) = (&mut self.sink, settings.as_deref())
        {
            sink.facts_moved(service.registry());
        }
        let waits_moved = module_waits || module_waits_missed;
        if !(had_work
            || sets_changed
            || facts_moved
            || waits_moved
            || threads_wait
            || due_passed
            || late_due)
        {
            return report;
        }
        // The reading of the clock at the entry of a pass that has something to do: the share
        // counts from it, the first unit begins at it, the watch of the threads and the waits
        // judge by it. Each unit then reads the clock once, as it ends.
        let now = entered.unwrap_or_else(|| self.clock.now());
        let mut share = Share::begin(now, budget, self.values.install_budget_fraction);
        share.launch = launch;
        self.keep_room();
        if due_passed {
            self.raise_passed_dues(now);
        }
        if late_due {
            self.say_loading_late();
        }
        if had_work {
            self.end_lives_left();
            // The requests deposited first, in the order of the queue, each applied whole by
            // the decider; one deposited from here waits for the next pass, which its wake
            // plays.
            report.applied = self.apply_deposited();
            for place in 0..self.modules.len() {
                if core::mem::take(&mut self.modules[place].trim_panicked) {
                    let registry = settings.as_deref().map(SettingsService::registry);
                    report.failed += self.fail_running(place, ctx, registry, "trim");
                    share.moved_on();
                }
            }
            while let Some(outcome) = self.outcomes.results.pop() {
                let facts = facts_of(settings.as_deref());
                report.outcomes += 1;
                if self.take_outcome(outcome, Some(&mut *ctx), facts).is_err() {
                    report.failed += 1;
                }
                share.moved_on();
            }
            if !self.stop_due(ctx, &mut settings, &mut share, &mut report)
                || !self.build_recipe(settings.as_deref(), &mut share, &mut report)
                || !self.start_due(ctx, &mut settings, &mut share, &mut report)
            {
                report.unfinished = true;
                self.board.wake();
            }
            // The graphs of steps of the other worlds held, by the same circuit, after the
            // recipe of the main world: copies into the room of the recipes, never a unit of
            // the share.
            // Without the settings service, a world due stays due for the next pass that has it.
            if let Some(service) = settings.as_deref() {
                report.world_recipes_built += self.build_world_recipes(service.registry());
            }
        }
        if sets_changed && let Some(service) = settings.as_deref_mut() {
            self.tell_sets(ctx, service.registry(), missed, &mut report);
            share.moved_on();
        }
        if waits_moved && let Some(service) = settings.as_deref() {
            if module_waits_missed {
                self.tell_every_wait(ctx, service.registry(), &mut report);
            } else {
                self.tell_module_waits(ctx, service, &mut report);
            }
            share.moved_on();
        }
        if facts_moved && let Some(service) = settings.as_deref() {
            self.tell_facts(ctx, service.registry(), &mut report);
            share.moved_on();
        }
        let registry = settings.as_deref().map(SettingsService::registry);
        // A due passed serves the flags raised, as the word of demand does; what the share
        // leaves waits for the next lot, which the word raised here asks.
        if (had_work || due_passed)
            && !report.unfinished
            && !self.serve_asked(ctx, registry, &mut share, &mut report)
        {
            report.unfinished = true;
            self.board.wake();
        }
        // The window of loading, once the starts and the services of the pass are done: the
        // first window opened once every module asked on runs or failed, then the holds read
        // when something moved — a `done` said at a service of this pass included —, and the
        // window closed when they all said it done.
        self.serve_loading(registry, now);
        if self.settings_owed
            && let Some(service) = settings
        {
            self.settle_modules_off(service.registry_mut());
        }
        if threads_wait {
            self.sweep_threads(now);
        }
        self.renew_nearest_due();
        // Judged on the end of the lot, not on the share: a pass cut before that end, by its share
        // or by mistake, is not counted late.
        if report.unfinished && budget.is_some_and(|budget| share.last > budget.end()) {
            self.board.counts.late.fetch_add(1, Ordering::Relaxed);
        }
        report
    }

    /// Asks again the preparation of each module asked on that waits blocked for a fact it
    /// needs, once `facts` gives every fact it needs: its flag of service raised, as a thread of
    /// its own asks it. Whether one was. At a change of the facts only, when a module present
    /// needs one: a walk of the modules present.
    fn ask_needs_met(&self, facts: &FactSet) -> bool {
        let mut asked = false;
        for place in 0..self.modules.len() {
            asked |= self.ask_if_need_met(place, facts);
        }
        asked
    }

    /// Raises the flag of service of the module at `place` when it waits blocked for a fact it
    /// needs, asked on, and `facts` gives every fact it needs. Whether it was raised.
    fn ask_if_need_met(&self, place: usize, facts: &FactSet) -> bool {
        let Some(module) = self.modules.get(place) else {
            return false;
        };
        if !module.blocked_on_need
            || !matches!(module.phase, Phase::Blocked(_))
            || !self.rules.asked(place)
            || missing_need(module.present, facts).is_some()
        {
            return false;
        }
        self.board.entries.get(place).is_some_and(|entry| {
            entry.raise_service();
            true
        })
    }

    /// Each module running whose due passed at `now` has its due cleared, then its flag of
    /// service raised, without the word of demand nor a wake: the pass serves it. A walk of the
    /// modules present; only a module running holds a due.
    fn raise_passed_dues(&mut self, now: Nanos) {
        for place in 0..self.modules.len() {
            if !self.modules[place].due.is_some_and(|due| due <= now) {
                continue;
            }
            self.set_due(place, None);
            if let Some(entry) = self.board.entries.get(place) {
                entry.raise_service();
            }
        }
    }

    /// Switches off, in the registry of the settings, every module not running: those that
    /// went off where the registry was not lent. Off the steady state: after a panic or a stop
    /// of the host only.
    fn settle_modules_off(&mut self, registry: &mut SettingsRegistry) {
        self.settings_owed = false;
        for module in &self.modules {
            if !matches!(module.phase, Phase::On(_)) {
                registry.set_module_on(module.present.name, false);
            }
        }
    }

    /// Grows the room of the threads watched when `task.max_dedicated_threads` rose: at node
    /// S3, at that change only.
    fn keep_room(&mut self) {
        let most = self.values.max_dedicated_threads;
        if self.waiting.capacity() < most {
            self.waiting.reserve(most - self.waiting.len());
        }
        if self.still_running.capacity() < most {
            self.still_running.reserve(most - self.still_running.len());
        }
    }

    /// `unit_measured` on its clock and its counts.
    fn unit_done(&self, began: Nanos, who: &str, step: &str, share: &mut Share) -> bool {
        unit_measured((&self.clock, &self.board.counts), began, (who, step), share)
    }

    /// The stops the decider says due, in the reverse order of the sort: a module running
    /// stops, one prepared or blocked ends without having run. Whether the pass may go on.
    fn stop_due(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        settings: &mut Option<&mut SettingsService>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        // A cursor that goes down from the top: an end makes no module of a higher rank due.
        // It always passes the module it has just looked at, whether `stop_one` gives a stop
        // or nothing: nothing is only for a module the host does not hold running, which the
        // phase read below excludes; were it ever given, the stop would stay due and the next
        // pass with work would take it up — never a loop.
        let mut below = self.modules.len();
        while let Some(place) = self.rules.next_stop(below) {
            below = place;
            let cause = self.rules.cause_of_change(place);
            if matches!(self.modules[place].phase, Phase::On(_)) {
                let began = share.unit_start(&self.clock);
                if !share.may_go(began) {
                    return false;
                }
                if let Some((left, said)) =
                    self.stop_one(place, ctx, settings.as_deref_mut(), (cause, 0))
                {
                    report.stopped += 1;
                    report.left_over = report.left_over.with(left);
                    let facts = facts_of(settings.as_deref());
                    self.tell(
                        HostEvent::Stopped(place),
                        Some(&mut *ctx),
                        facts,
                        Some(said),
                    );
                }
                let who = self.modules[place].present.name.0;
                if self.unit_done(began, who, "stop", share) {
                    report.overran += 1;
                }
            } else {
                if let Some(service) = settings.as_deref() {
                    self.read_grace(service.registry());
                }
                let facts = facts_of(settings.as_deref());
                let ending = (cause, self.heads.start_cancelled);
                self.end_unstarted(place, ending, Some(&mut *ctx), facts);
                share.moved_on();
            }
        }
        true
    }

    /// The starts the decider says due, in the order of the sort: a module asked on that is off
    /// is prepared, one prepared whose requirements run is installed once the graphs in force
    /// reach its generation; then a module blocked whose service was asked is prepared again.
    /// Whether the pass may go on.
    fn start_due(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        settings: &mut Option<&mut SettingsService>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        let in_force = self.board.generation_in_force();
        // The nearest instant a switch-on that waits passes its time: a thread of an earlier
        // life or an offer held. Some while one waits so.
        let mut wait_until: Option<Nanos> = None;
        let mut from = 0;
        while let Some((place, start)) = self.rules.next_start(from) {
            from = place.saturating_add(1);
            match start {
                Start::Prepare => {
                    let facts = facts_of(settings.as_deref());
                    match self.waits_to_start(place, share.last) {
                        Some(Ok(until)) => {
                            if let Some(until) = until {
                                wait_until = Some(wait_until.map_or(until, |at| at.min(until)));
                            }
                        }
                        Some(Err(code)) => {
                            self.fail_start(place, code, Some(&mut *ctx), facts);
                            self.want_another_set();
                            report.failed += 1;
                            share.moved_on();
                        }
                        None => {
                            share.moved_on();
                            // A refusal fails the switch-on with its own code, as at the
                            // launch: the job refused, the lives exhausted, no registry.
                            let posted = self
                                .inputs_now(place, ctx, facts)
                                .and_then(|inputs| self.post(place, inputs, false));
                            match posted {
                                Ok(()) => {
                                    report.posted += 1;
                                    let event = HostEvent::PreparationPosted(place);
                                    self.tell(event, Some(&mut *ctx), facts, None);
                                }
                                Err(error) => {
                                    t3dd_journal::journal!(
                                        warn,
                                        crate::CHANNEL,
                                        "the module {} could not be prepared ({}): it stays off",
                                        self.modules[place].present.name.0,
                                        error.code.as_str()
                                    );
                                    self.fail_start(place, error.code, Some(&mut *ctx), facts);
                                    self.want_another_set();
                                    report.failed += 1;
                                }
                            }
                        }
                    }
                }
                Start::Install => {
                    let mark = self
                        .board
                        .entries
                        .get(place)
                        .map_or(0, |entry| entry.mark());
                    if in_force < mark {
                        continue;
                    }
                    let began = share.unit_start(&self.clock);
                    if !share.may_go(began) {
                        return false;
                    }
                    match self.install_one(place, ctx, settings.as_deref_mut(), report) {
                        Ok(()) => report.installed += 1,
                        Err(_) => report.failed += 1,
                    }
                    let who = self.modules[place].present.name.0;
                    if self.unit_done(began, who, "install", share) {
                        report.overran += 1;
                    }
                }
            }
        }
        for place in 0..self.modules.len() {
            if !matches!(self.modules[place].phase, Phase::Blocked(_))
                || !self.rules.asked(place)
                || !self.take_service(place)
            {
                continue;
            }
            share.moved_on();
            let facts = facts_of(settings.as_deref());
            match self.prepare_again(place, ctx, facts) {
                Ok(()) => {
                    report.posted += 1;
                    self.tell(HostEvent::Unblocked(place), Some(&mut *ctx), facts, None);
                }
                Err(error) => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "the blocked module {} could not be prepared again ({}): it goes off",
                        self.modules[place].present.name.0,
                        error.code.as_str()
                    );
                    self.fail_start(place, error.code, Some(&mut *ctx), facts);
                    self.want_another_set();
                    report.failed += 1;
                }
            }
        }
        // A switch-on waits for a thread of an earlier life, whose end wakes nobody, or for a
        // lease that may never come back: never the word of demand, which would bring a lot at
        // each cycle of the conductor; a due of the host, the nearer of the instant the wait
        // passes its time and one look later (`module.start_wait_look_us`), which the conductor
        // sleeps until.
        self.wait_due = wait_until.map(|until| {
            let look = self.gap_or_step(self.wait_look);
            until.min(share.last.saturating_add(look))
        });
        true
    }

    /// Whether the preparation of the module at `place`, asked on again, waits: for a thread
    /// of an earlier life, or for a lease of an earlier life of an offer it takes —
    /// `Some(Ok)` while within the time its stop gives them, with whether node S3 stays at
    /// work for it; `Some(Err)` with the code of its failure past that time; `None` when
    /// nothing holds it. A wait for the outcome of the module that makes an offer keeps
    /// nothing at work: that outcome, its unblocking or its failure wakes node S3. A wait for
    /// a thread does, since its end wakes nobody; so does a wait for a lease, the one that
    /// never comes back — a lease forgotten — failing past its time. Judged at `now`, an
    /// instant of this pass: no reading of the clock. One atomic load per thread or lease
    /// watched.
    fn waits_to_start(
        &mut self,
        place: usize,
        now: Nanos,
    ) -> Option<Result<Option<Nanos>, ErrorCode>> {
        let mut thread_alive = false;
        let mut past = false;
        let mut first_past: Option<Nanos> = None;
        for waiting in self.waiting.iter().filter(|waiting| waiting.place == place) {
            if waiting.watch.is_finished() {
                continue;
            }
            thread_alive = true;
            past |= waiting.outlived(now);
            let outlives = waiting.outlived_from();
            first_past = Some(first_past.map_or(outlives, |at| at.min(outlives)));
        }
        if thread_alive {
            return Some(if past {
                Err(codes::EARLIER_THREAD_ALIVE)
            } else {
                Ok(first_past)
            });
        }
        match self.offer_wait(place) {
            OfferWait::Nothing => {
                self.modules[place].held_since = None;
                return None;
            }
            // The module that makes an offer it takes is not prepared yet: the outcome of its
            // preparation wakes node S3.
            OfferWait::Supplier => return Some(Ok(None)),
            OfferWait::Lease => {}
        }
        let module = &mut self.modules[place];
        let since = *module.held_since.get_or_insert(now);
        let limit = since
            .saturating_add(module.stop_wait)
            .saturating_add(self.grace);
        Some(if now > limit {
            module.held_since = None;
            Err(codes::OFFER_HELD)
        } else {
            Ok(Some(limit.saturating_add(NanoDuration(1))))
        })
    }

    /// Calls `serve` on each module running whose service was asked, its flag cleared just
    /// before, after handing it the ends of its works of the background one by one
    /// (`take_ends`): each end handed and each call one unit of the share of the lot. Whether the
    /// pass may go on.
    fn serve_asked(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: Option<&SettingsRegistry>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        for place in 0..self.modules.len() {
            if !matches!(self.modules[place].phase, Phase::On(_)) {
                continue;
            }
            // The entry looked up once: its flags read, then taken.
            let Some(entry) = self.board.entries.get(place) else {
                continue;
            };
            if !entry.service_asked() && !entry.ends_asked() {
                continue;
            }
            let began = share.unit_start(&self.clock);
            if !share.may_go(began) {
                return false;
            }
            // Both flags taken: the service a request asked, and the ends a work that ended asked.
            let service = entry.take_service();
            let ends = entry.take_ends_asked();
            if !service && !ends {
                continue;
            }
            let living = self.modules[place].instance;
            let clock = self.clock;
            let Phase::On(running) = &mut self.modules[place].phase else {
                continue;
            };
            let taken = take_ends(
                running.as_mut(),
                (&self.board, place, living),
                &clock,
                (ctx, share, report),
            );
            let handed = match taken {
                EndsLeft::Taken { handed } => handed,
                // A case held by a post: its ends at the next lot, and its `serve` with them when
                // it was asked or an end was handed in this one.
                EndsLeft::Retry { handed } => {
                    self.ask_again(place, (service || handed, true));
                    continue;
                }
                // The share spent: the same, and the pass stops.
                EndsLeft::ShareSpent { handed } => {
                    self.ask_again(place, (service || handed, true));
                    return false;
                }
                EndsLeft::Panicked => {
                    report.failed += self.fail_running(place, ctx, registry, "background_done");
                    continue;
                }
            };
            // Asked for its ends alone, none handed: nothing for its `serve`.
            if !service && !handed {
                continue;
            }
            // Its `serve` begins where its ends left the share: the clock read again only after
            // work the units did not measure.
            let began = share.unit_start(&self.clock);
            if !share.may_go(began) {
                // Every end taken: its `serve` alone waits for the next lot.
                self.ask_again(place, (true, false));
                return false;
            }
            let Phase::On(running) = &mut self.modules[place].phase else {
                continue;
            };
            // Its due is read in the guard of its `serve`: a panic there is one of `serve`.
            let served = caught(|| {
                running.serve(ctx);
                running.service_due()
            });
            let due = match served {
                Some(due) => {
                    report.served += 1;
                    Some(due)
                }
                None => {
                    report.failed += self.fail_running(place, ctx, registry, "serve");
                    None
                }
            };
            let who = self.modules[place].present.name.0;
            if self.unit_done(began, who, "serve", share) {
                report.overran += 1;
            }
            if let Some(due) = due {
                // The end of the service: the reading `unit_done` made.
                self.keep_due(place, due, share.last);
            }
        }
        true
    }

    /// Tries again the end of the works of the lives that ended, for each module whose end of a
    /// life left a case a list or a cancel held (`end_lives`): a walk of the modules present, in a
    /// pass with work only; the next lot asked while one is still left.
    fn end_lives_left(&mut self) {
        for place in 0..self.modules.len() {
            if !self.modules[place].works_left {
                continue;
            }
            let left = self.board.end_life_works(place, self.opener.as_ref());
            self.modules[place].works_left = left;
            if left {
                self.board.wake();
            }
        }
    }

    /// Asks again the next lot for the module at `place`, a pass leaving it work: its service
    /// and its ends, as `flags` says — the conductor woken once.
    fn ask_again(&self, place: usize, flags: (bool, bool)) {
        if let Some(module) = self.modules.get(place) {
            self.board.request_flags(place, module.instance, flags);
        }
    }

    /// Keeps `due`, the due the module at `place` gave at the end of its service, `ended`: a due
    /// after that end as it is; one at that end or before it, never a lot at each cycle, but
    /// `module.service_min_gap_us` after the end (one nominal step of the main track by
    /// default), counted in `dues_in_past` and said once in the life of the module. One
    /// comparison for a due to come.
    fn keep_due(&mut self, place: usize, due: Option<Nanos>, ended: Nanos) {
        let due = match due {
            Some(at) if at <= ended => {
                let gap = self.gap_or_step(self.min_gap);
                self.past_due(place, ended.saturating_since(at));
                Some(ended.saturating_add(gap))
            }
            due => due,
        };
        self.set_due(place, due);
    }

    /// The module at `place` gave a due `early` before the end of its service: counted, and
    /// said in the journal once in its life.
    fn past_due(&mut self, place: usize, early: NanoDuration) {
        if let Some(entry) = self.board.entries.get(place) {
            entry.count_due_in_past();
        }
        let module = &mut self.modules[place];
        if module.past_due_said == module.instance {
            return;
        }
        module.past_due_said = module.instance;
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                "the module {} gave a due of service {} ns before the end of its service: it is served once per gap (",
                ModuleStateSettings::SERVICE_MIN_GAP_US_NAME,
                "), counted in dues_in_past of module.status"
            ),
            module.present.name.0,
            early.0
        );
    }

    /// Tells the core, then each module running, of the sets of the ranks a pass changed:
    /// with `missed`, of every set, every field marked, for the passes a lot without the host
    /// took. Not cut by the share: bounded by the number of modules, no file read.
    fn tell_sets(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        missed: bool,
        report: &mut ServeReport,
    ) {
        let mut ranks = core::mem::take(&mut self.ranks);
        if missed {
            ranks.clear();
            ranks.reserve(registry.set_count());
            ranks.extend(0..registry.set_count());
        }
        if let Some(sink) = &mut self.sink {
            sink.sets_changed(&ranks, registry);
        }
        if missed {
            self.board
                .counts
                .settings_missed
                .store(false, Ordering::Release);
            self.read_grace(registry);
            self.tell_every_set(ctx, registry, report);
        } else {
            for &rank in &ranks {
                if let Some((set, changed, values)) = registry.changed_set(rank) {
                    let owner = self.owner_of(rank, set);
                    self.tell_set(ctx, registry, (set, changed, values), owner, report);
                }
            }
        }
        self.check_passes(registry);
        self.ranks = ranks;
    }

    /// Tells each module running of each of its sets, every field marked.
    fn tell_every_set(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        report: &mut ServeReport,
    ) {
        for place in 0..self.modules.len() {
            if !matches!(self.modules[place].phase, Phase::On(_)) {
                continue;
            }
            for set_at in 0..self.modules[place].declarations.setting_sets().len() {
                let set = self.modules[place].declarations.setting_sets()[set_at];
                let Some(values) = registry.current(set, None) else {
                    continue;
                };
                // Taken out of the module for the notice, which borrows the host, then put
                // back: an empty one in its place, nothing allocated.
                let every = core::mem::take(&mut self.modules[place].every_field[set_at]);
                self.tell_set(ctx, registry, (set, &every, values), Some(place), report);
                self.modules[place].every_field[set_at] = every;
            }
        }
    }

    /// The place of the module that declares `set`, the set of `rank` in the registry: read in
    /// the table of the ranks, or looked for among the declarations at the first change of that
    /// rank and kept there — a walk of the sets declared, at a change only, nothing allocated.
    fn owner_of(
        &mut self,
        rank: usize,
        set: &'static t3dd_settings::SettingSetDecl,
    ) -> Option<usize> {
        match self.set_owner.get(rank) {
            Some(SetOwner::Module(place)) => return Some(*place),
            Some(SetOwner::Nobody) => return None,
            Some(SetOwner::Unread) | None => {}
        }
        let found = self.owner_of_set(set);
        if let Some(owner) = self.set_owner.get_mut(rank) {
            *owner = found.map_or(SetOwner::Nobody, SetOwner::Module);
        }
        found
    }

    /// Tells the module at `owner`, which declares `set`, of its change, when it runs; reads
    /// again the margin of the threads, and the time of its threads it names.
    fn tell_set(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        changed: (
            &'static t3dd_settings::SettingSetDecl,
            &FieldBits,
            &dyn t3dd_settings::SettingSetValue,
        ),
        owner: Option<usize>,
        report: &mut ServeReport,
    ) {
        let (set, fields, values) = changed;
        if core::ptr::eq(set, ModuleStateSettings::DECL) {
            self.take_grace(values);
        }
        let Some(place) = owner else {
            return;
        };
        let Phase::On(running) = &mut self.modules[place].phase else {
            return;
        };
        if caught(|| running.settings_changed(set, fields, values, ctx)).is_none() {
            report.failed += self.fail_running(place, ctx, Some(registry), "settings_changed");
            return;
        }
        report.settings_told += 1;
        self.read_stop_wait(place, registry);
    }

    /// A recipe of a world is due when a count of passes its last recipe was built with moved,
    /// for every world held.
    fn check_passes(&mut self, registry: &SettingsRegistry) {
        let mut moved = false;
        for world in &mut self.worlds {
            if !world.due && world.counts_moved(registry) {
                world.due = true;
                moved = true;
            }
        }
        if moved {
            self.board.wake();
        }
    }

    /// Tells each module running of the facts it reads that changed since it was last told.
    fn tell_facts(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        registry: &SettingsRegistry,
        report: &mut ServeReport,
    ) {
        let facts = registry.facts();
        for place in 0..self.modules.len() {
            let Phase::On(running) = &mut self.modules[place].phase else {
                continue;
            };
            let changed = self.reads.changed(place, facts);
            if changed.is_empty() {
                continue;
            }
            if caught(|| running.facts_changed(changed, facts, ctx)).is_none() {
                report.failed += self.fail_running(place, ctx, Some(registry), "facts_changed");
            } else {
                report.facts_told += 1;
            }
        }
    }

    /// Reads each watch of a thread of a module stopped, at `now`: an end leaves without a
    /// word, a thread past its time is counted once and said (`module.stop_left_over`, kind
    /// `thread_outlived_stop`).
    fn sweep_threads(&mut self, now: Nanos) {
        let commands = self.commands.as_deref();
        sweep(&mut self.waiting, now, &mut |waiting| {
            if let Some(commands) = commands {
                let left = LeftOver {
                    threads_outlived_stop: 1,
                    ..LeftOver::default()
                };
                crate::commands::say_left_over(commands, waiting.place, waiting.module, left);
            }
        });
        self.count_waiting();
    }

    /// Node S5: each module running whose flag says present gives back what it keeps beyond
    /// `scope`, module after module, from where the last trim stopped; past `end`, read after
    /// each module trimmed, it stops between two modules, keeps its place and says the trim
    /// left unfinished
    /// (`ModuleDemand::TRIM_LEFT`), which the next lot takes. A module stopped by node S3 of
    /// the same lot is skipped. What the modules give up goes into `gone`, freed by whoever
    /// holds it, never here: node S5 hands it to a worker of the background
    /// (`ServiceLoad::free_apart`); what a module that panicked left there goes too. Whether
    /// every module was trimmed.
    pub fn trim(
        &mut self,
        scope: TrimScope,
        report: &mut TrimReport,
        gone: &mut RoomToFree,
        end: Option<Nanos>,
    ) -> bool {
        self.board.take(super::ModuleDemand::TRIM_LEFT);
        let start = self.trim_cursor.min(self.modules.len());
        // The clock is read after a module trimmed only: a module off or absent costs a look.
        let mut trimmed = false;
        for place in start..self.modules.len() {
            if core::mem::take(&mut trimmed) && end.is_some_and(|end| self.clock.now() > end) {
                self.trim_cursor = place;
                self.board.raise(super::ModuleDemand::TRIM_LEFT);
                return false;
            }
            let module = &mut self.modules[place];
            if let Phase::On(running) = &mut module.phase
                && module.presence.is_present()
            {
                trimmed = true;
                if caught(|| running.trim(scope, report, gone)).is_none() {
                    // Absent at once, so that its systems no longer play on what the panic
                    // left; torn down at the next pass of node S3, which has the world.
                    module.presence.set_absent();
                    module.trim_panicked = true;
                    self.board.wake();
                }
            }
        }
        self.trim_cursor = 0;
        true
    }

    /// The stop of the host, in the world of `ctx`: (1) the queue of the switches closes; (2)
    /// each request deposited is applied, in order, as by a pass; (3) every module ends, in the
    /// reverse order of the sort — running, it stops; prepared or blocked, what it holds drops;
    /// preparing, its life ends and its outcome drops when it comes, a fall kept being the end
    /// recorded —, each list answered by its act: a switch-off waiting gives the cause of the
    /// end, `cause` otherwise, a switch-on waiting is said cancelled; (4) a request deposited
    /// during the stop is refused `module.host_stopped`. Gives back what the modules stopped
    /// left, which the host removed itself.
    pub fn stop_all(&mut self, ctx: &mut ServiceContext<'_>, cause: ChangeCause) -> LeftOver {
        self.left_by_acts = LeftOver::default();
        // (1) The queue closes, then the fence: a command that deposits after reads it closed.
        if let Some(switches) = &self.board.switches {
            switches.close();
        }
        // (2) Each request deposited is applied, in order, as by a pass.
        self.apply_deposited();
        // (3) Every module ends, in the reverse order of the sort, each list answered by its
        // act.
        self.tell(HostEvent::HostStops(cause), Some(&mut *ctx), None, None);
        // (4) A request deposited during the stop is refused; one its command refused itself is
        // given back without an answer.
        self.refuse_deposited();
        // Every due fell with its life: the nearest is made again.
        self.renew_nearest_due();
        // The capabilities in force once every module is off: those of the kind of host.
        self.publish_capabilities();
        // The values the program offered drop with the stop, caught, their takers all stopped.
        self.drop_host_offers();
        core::mem::take(&mut self.left_by_acts)
    }

    /// The modules `wanted` says to start, with every module they require.
    fn with_requirements(&self, wanted: &dyn Fn(ModuleName) -> bool) -> Vec<bool> {
        let mut on: Vec<bool> = self
            .modules
            .iter()
            .map(|module| wanted(module.present.name))
            .collect();
        // The order of the sort puts what a module requires before it: one pass from the end
        // reaches every requirement.
        for place in (0..on.len()).rev() {
            if on[place]
                && let Some(entry) = self.board.entries.get(place)
            {
                for &required in &entry.requires {
                    if let Some(flag) = on.get_mut(required) {
                        *flag = true;
                    }
                }
            }
        }
        on
    }

    /// The inputs of a preparation asked while the host runs: the registry of the commands
    /// attached, the facts of the registry of the settings, and a copy of each set of settings
    /// of the module the world of `ctx` reads.
    fn inputs_now(
        &self,
        place: usize,
        ctx: &ServiceContext<'_>,
        facts: Option<&FactSet>,
    ) -> Result<PrepareInputs, EngineError> {
        let module = &self.modules[place];
        let Some(commands) = &self.commands else {
            return Err(EngineError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "no registry of commands is attached to the host of the modules: the module {module} is not prepared",
                    module = module.present.name.0
                ),
            ));
        };
        let mut inputs = PrepareInputs::new(
            Arc::clone(commands),
            facts.cloned().unwrap_or_default(),
            self.clock,
        );
        for set in module.declarations.setting_sets() {
            if let Ok(Some(copy)) = copy_of(ctx, set) {
                inputs = inputs.with_settings(copy);
            }
        }
        Ok(inputs)
    }

    /// Takes the flag of service of the module at `place`: whether it was asked.
    fn take_service(&self, place: usize) -> bool {
        self.board
            .entries
            .get(place)
            .is_some_and(|entry| entry.take_service())
    }

    /// Posts again the preparation of the module at `place`, blocked, for the same life: with
    /// fresh copies of the facts and the settings, and what it kept. A refusal is the error
    /// with its own code.
    fn prepare_again(
        &mut self,
        place: usize,
        ctx: &ServiceContext<'_>,
        facts: Option<&FactSet>,
    ) -> Result<(), EngineError> {
        // What it kept is taken out before the phase changes: no other phase is ever replaced,
        // and so dropped, here.
        let Phase::Blocked(kept) = &mut self.modules[place].phase else {
            return Ok(());
        };
        let kept = kept.take();
        self.modules[place].phase = Phase::Off;
        let mut inputs = match self.inputs_now(place, ctx, facts) {
            Ok(inputs) => inputs,
            Err(error) => {
                drop_caught(&self.board.counts, self.modules[place].present.name, kept);
                return Err(error);
            }
        };
        inputs.kept = kept;
        self.post(place, inputs, true)
    }

    /// Posts the preparation of the module at `place`, with `inputs`, for a new life, or `again`
    /// for its living one, blocked. A person waits for every preparation — the launch, a module
    /// switched on in play, a life prepared again —: it is posted `Interactive`, played by the
    /// waited workers of the service at their class (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` and `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    /// What it reads of the facts is noted as seen. A refusal is the error with its own code —
    /// the code of the scheduler for a job refused —: at the launch as while the host runs, the
    /// switch-on fails with it, whatever the length of its message.
    fn post(
        &mut self,
        place: usize,
        inputs: PrepareInputs,
        again: bool,
    ) -> Result<(), EngineError> {
        let name = self.modules[place].present.name;
        if !again {
            // A new life of the module: its handles carry its number, never given before.
            let Some(next) = next_life(self.lives) else {
                drop_caught(&self.board.counts, name, inputs);
                return Err(lives_exhausted(name));
            };
            self.lives = next;
            self.modules[place].instance = next;
        }
        let instance = self.modules[place].instance;
        let (Some(spawner), Some(opener)) = (&self.spawner, &self.opener) else {
            // What a blocked life kept drops here, caught.
            drop_caught(&self.board.counts, name, inputs);
            return Err(EngineError::new(
                t3dd_tasks::codes::STOPPING,
                t3dd_base::message!("no scheduler is given to the host of the modules"),
            ));
        };
        if !again && let Some(entry) = self.board.entries.get(place) {
            entry.begin_life(instance);
        }
        self.reads.note(place, inputs.facts());
        let to_take = self.offers_to_take(place);
        let inputs = self.lend_offers(place, inputs, to_take);
        let job = PrepareJob::new(
            (place, instance),
            self.modules[place].present,
            inputs,
            (
                ModuleOpener::new(
                    opener.clone(),
                    TaskOwner {
                        module: name,
                        instance,
                    },
                    Arc::clone(&self.board),
                    place,
                ),
                self.board.outbox(place, name, instance),
            ),
            (Arc::clone(&self.outcomes), self.clock),
        );
        // A preparation may read its files: it blocks in the system; never on the thread that
        // plays the images.
        let traits = JobTraits {
            priority: JobPriority::Interactive,
            blocking: true,
            indivisible: false,
            preparation: false,
        };
        let spawned = spawner.spawn_job(Box::new(job), traits);
        if spawned.is_err() && !again {
            // The absences an earlier life left in the box are said again by the end.
            self.end_life(place, None);
        }
        spawned.map_err(|error| {
            EngineError::new(
                t3dd_base::HasErrorCode::code(&error),
                t3dd_base::message!(
                    "the job of the preparation of the module {module} was refused",
                    module = name.0
                ),
            )
        })?;
        self.modules[place].phase = Phase::Preparing;
        Ok(())
    }

    /// Takes the outcome of a preparation: the prepared value kept for the installation, a slow
    /// preparation said, a failure said and recorded; the outcome of a module asked off since
    /// is dropped, its switch-on said cancelled. An outcome that is not the one of the
    /// preparation under way — a job the scheduler refused, which gives « interrupted » as it
    /// drops, or one of a life that ended — drops without a word: one comparison. Whether it
    /// was the outcome of the preparation under way; a failure of that preparation is the
    /// error.
    fn take_outcome(
        &mut self,
        outcome: Outcome,
        mut ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
    ) -> Result<bool, EngineError> {
        let Outcome {
            place,
            instance,
            prepared,
            took,
            offered,
            blocked,
        } = outcome;
        let Some(module) = self.modules.get_mut(place) else {
            return Ok(false);
        };
        if !matches!(module.phase, Phase::Preparing) || module.instance != instance {
            drop_caught(
                &self.board.counts,
                module.present.name,
                (prepared, offered, blocked),
            );
            return Ok(false);
        }
        let name = module.present.name;
        if took > self.values.prepare_warn {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the preparation of the module {} took {} ns",
                name.0,
                took.0
            );
        }
        if !self.rules.asked(place) {
            // Asked off while it was prepared, or failed by the host meanwhile: what it
            // prepared, offered or kept drops here, and that end is said and recorded — a fall
            // kept is the end recorded.
            drop_caught(&self.board.counts, name, (prepared, offered, blocked));
            module.phase = Phase::Off;
            self.end_life_if_living(place, facts);
            let ending = self.rules.fall(place).map_or_else(
                || {
                    (
                        self.rules.cause_of_change(place),
                        self.heads.start_cancelled,
                    )
                },
                |fall| (fall.cause, fall.code),
            );
            let said = self.record_unstarted(place, ending);
            self.tell(HostEvent::PreparationEnded(place), ctx, facts, Some(said));
            return Ok(true);
        }
        // Asked on again since a fall of this preparation: the decider takes its switch-on up
        // again, and forgets the fall.
        match prepared {
            Ok(prepared) => {
                module.phase = Phase::Prepared(prepared);
                // Each place at the rank of its offer among those the module declares: a search
                // of the names, once per preparation.
                drop_offers(&self.board.counts, name, &mut module.offered);
                for (name, value) in offered {
                    let rank = module
                        .declarations
                        .offered()
                        .iter()
                        .position(|declared| *declared == name);
                    if let Some(slot) = rank.and_then(|rank| module.offered.get_mut(rank)) {
                        *slot = Some(value);
                    }
                }
                let unblocked = core::mem::take(&mut module.was_blocked);
                self.tell(HostEvent::Prepared(place), ctx, facts, None);
                if unblocked && let Some(commands) = &self.commands {
                    crate::commands::say_unblocked(commands, place);
                }
                Ok(true)
            }
            Err(_) if let Some(blocked) = blocked => {
                drop_caught(&self.board.counts, name, offered);
                // Its life stays: its handles, its outbox and its threads live on.
                module.blocked_on_need = module.present.needs.contains(&blocked.capability);
                module.phase = Phase::Blocked(blocked.keep);
                module.was_blocked = true;
                // What it misses is written before its state says blocked; the reason is kept
                // whole, once per distinct reason: a rare event, already in the journal.
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_blocked(blocked.name, blocked.head);
                }
                let kept = self.board.reasons.keep(&blocked.reason);
                self.board
                    .reasons
                    .keep_capability(blocked.head, blocked.capability);
                let by = BlockedBy {
                    capability: blocked.head,
                    reason: kept.unwrap_or(0),
                    not_kept: kept.is_none(),
                };
                let invocation = match self.rules.cause_of_change(place) {
                    ChangeCause::Command { invocation } => invocation,
                    ChangeCause::HostStart | ChangeCause::Failure | ChangeCause::HostStop => 0,
                };
                let reason = blocked.reason.to_string();
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    code = codes::BLOCKED,
                    "the module {} waits, blocked: it misses {} ({}); asked on by the invocation {}",
                    name.0,
                    blocked.capability,
                    reason.as_str(),
                    invocation
                );
                self.tell(
                    HostEvent::Blocked { module: place, by },
                    ctx.as_deref_mut(),
                    facts,
                    None,
                );
                if let Some(commands) = &self.commands {
                    crate::commands::say_blocked(commands, place, blocked.head);
                }
                // Blocked on a fact, then looked at again on the facts of now: one that came
                // during its preparation, or earlier in this pass, moved no generation the host
                // still has to see, and would wake it never.
                if facts.is_some_and(|facts| self.ask_if_need_met(place, facts)) {
                    self.board.wake();
                }
                Ok(true)
            }
            Err(error) => {
                drop_caught(&self.board.counts, name, (offered, blocked));
                module.phase = Phase::Off;
                let failed = step_failed("prepare", name, &error);
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the preparation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                self.end_life_if_living(place, facts);
                let code = name_head(error.code.as_str());
                self.tell(
                    HostEvent::Fell {
                        module: place,
                        code,
                    },
                    ctx,
                    facts,
                    None,
                );
                Err(failed)
            }
        }
    }

    /// Drops what the module at `place` holds in its phase — prepared, running or kept —,
    /// caught, and leaves it off.
    fn drop_phase(&mut self, place: usize) {
        let module = &mut self.modules[place];
        drop_caught(
            &self.board.counts,
            module.present.name,
            core::mem::replace(&mut module.phase, Phase::Off),
        );
    }

    /// Ends the living life of the module at `place`, when it has one: its handles refuse,
    /// what it opened is closed, its facts go absent.
    fn end_life_if_living(&mut self, place: usize, facts: Option<&FactSet>) {
        let alive = self
            .board
            .entries
            .get(place)
            .is_some_and(|entry| entry.lives(self.modules[place].instance));
        if alive {
            self.end_life(place, facts);
        }
    }

    /// Records the end of the switch-on of the module at `place`, which never ran, for the
    /// cause and the code of head `ending`: off, the state unchanged.
    fn record_unstarted(&mut self, place: usize, ending: (ChangeCause, u64)) -> Said {
        let (cause, code) = ending;
        let said = ChangeSaid {
            unchanged: true,
            code,
        };
        self.record_change(place, RecordedState::Off, cause, said)
    }

    /// Ends the module at `place`, prepared or blocked, which never ran, for the cause and the
    /// code of head `ending`: what it prepared or kept drops, its life ends, the end is
    /// recorded, and the decider told.
    fn end_unstarted(
        &mut self,
        place: usize,
        ending: (ChangeCause, u64),
        ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
    ) {
        self.drop_phase(place);
        self.end_life_if_living(place, facts);
        let said = self.record_unstarted(place, ending);
        self.tell(HostEvent::EndedUnstarted(place), ctx, facts, Some(said));
    }

    /// The switch-on of the module at `place`, not running, fails with `code`: what it prepared
    /// or kept drops, its life ends — its handles refuse, what it opened is closed, its facts go
    /// absent —; a preparation running keeps the fall for its outcome. The decider is told: it
    /// withdraws the demand of the module and of its dependents, says each switch-on failed
    /// (`module.start_failed`, `module.requirement_failed` for the dependents) and asks the
    /// acts that end those prepared or blocked.
    pub(super) fn fail_start(
        &mut self,
        place: usize,
        code: ErrorCode,
        ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
    ) {
        if !matches!(self.modules[place].phase, Phase::Preparing) {
            // What it prepared or kept drops before its life ends; a preparation running keeps
            // the fall, which its outcome records.
            self.drop_phase(place);
            self.end_life_if_living(place, facts);
        }
        let event = HostEvent::StartFailed {
            module: place,
            code: name_head(code.as_str()),
        };
        self.tell(event, ctx, facts, None);
    }

    /// The code of a module running at `place` panicked in `step`: the modules running that
    /// require it stop first, in the reverse order of the sort (`module.requirement_failed`),
    /// those that wait for it fail; then it is dropped without its `stop` — its fields drop: a
    /// lease gives its offer back, a thread kept is asked by the close —, its resources are
    /// removed, its life ends, its facts go absent, and its stop is said with the cause
    /// `failure`. A module that requires it and whose own trim panicked is not stopped: it is
    /// torn down for its panic the same way. What it wrote in the world before it panicked
    /// stays. The engine goes on. The panics torn down: it, and those dependents.
    pub(super) fn fail_running(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        registry: Option<&SettingsRegistry>,
        step: &str,
    ) -> u32 {
        if !matches!(self.modules[place].phase, Phase::On(_)) {
            // Stopped already, with a module it requires that panicked in the same pass.
            return 0;
        }
        let facts = registry.map(SettingsRegistry::facts);
        if let Some(registry) = registry {
            // The margin in force, for its threads and those of the modules stopped with it.
            self.read_grace(registry);
        }
        let name = self.modules[place].present.name;
        t3dd_journal::journal!(
            error,
            crate::CHANNEL,
            code = codes::PANICKED,
            "the {} of the module {} panicked: it goes off, with the modules that require it",
            step,
            name.0
        );
        self.torn_by_acts = 0;
        // The decider withdraws every dependent first, then asks the acts in the reverse order
        // of the sort: the dependents running stopped, those prepared or blocked ended, then the
        // module torn down.
        self.tell(HostEvent::Panicked(place), Some(ctx), facts, None);
        core::mem::take(&mut self.torn_by_acts)
    }

    /// Drops the module running at `place`, whose code panicked, without its `stop`: its fields
    /// drop — a lease gives its offer back, a thread kept is asked by the close —, its
    /// resources are removed, its life ends, its facts go absent, and its stop is recorded with
    /// the cause `failure` and the code of a panic.
    fn drop_panicked(
        &mut self,
        place: usize,
        ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
    ) -> Said {
        let module = &mut self.modules[place];
        module.presence.set_absent();
        module.trim_panicked = false;
        // Its fields drop here, caught as well; its due falls with them.
        self.drop_phase(place);
        self.set_due(place, None);
        if let Some(ctx) = ctx {
            let _ = self.modules[place].record.clear_left_over(ctx.world);
        }
        self.end_life(place, facts);
        self.gate_says(self.modules[place].present.name, false);
        // Switched off in the registry of the settings by the end of this pass.
        self.settings_owed = true;
        self.want_another_set();
        self.torn_by_acts = self.torn_by_acts.saturating_add(1);
        let said = ChangeSaid {
            unchanged: false,
            code: self.heads.panicked,
        };
        self.record_change(place, RecordedState::Off, ChangeCause::Failure, said)
    }

    /// Raises or lowers the flag the gate of the commands reads for the module `name`, when the
    /// registry of the commands is attached: one atomic store, at an installation or a stop
    /// only. Raised once its installation put its state in the world, lowered once its stop
    /// and the removal of what it left took that state out: a command never passes the gate
    /// before the state it reads exists, nor after it is gone. The capabilities in force follow
    /// (`publish_capabilities`): what the module gives comes and goes with it.
    pub(super) fn gate_says(&self, name: ModuleName, on: bool) {
        // Switched on, what it gives is in force before its commands pass; switched off, its
        // commands stop before what it gave goes.
        if on {
            self.publish_capabilities();
        }
        if let Some(commands) = &self.commands {
            commands.set_module_on(name.0, on);
        }
        if !on {
            self.publish_capabilities();
        }
    }

    /// A failure took modules out of the set wanted: the generation wanted rises, and node S3
    /// is woken, so that the recipe of the set left is built at its next pass even when this
    /// one built its recipe already.
    pub(super) fn want_another_set(&self) {
        self.board.raise_wanted();
        self.board.wake();
    }

    /// Cancels every switch-on the failed launch began, in the reverse order of the sort, as
    /// stops go: each module prepared and not installed, or blocked, says its own cancellation
    /// (`module.start_failed`, `module.start_cancelled`, the cause « start of the host »), what
    /// it prepared or kept drops caught, its life ends; never a requirement that fell before it.
    fn drop_prepared(&mut self) {
        for place in (0..self.modules.len()).rev() {
            if !matches!(
                self.modules[place].phase,
                Phase::Prepared(_) | Phase::Blocked(_)
            ) {
                continue;
            }
            self.drop_phase(place);
            self.end_life_if_living(place, None);
            self.tell(HostEvent::LaunchCancelled(place), None, None, None);
        }
    }

    /// Installs the module at `place`, prepared, in the world of `ctx`: what it registers is
    /// kept; it is told of each of its sets with every field marked — the common values the
    /// registry of `settings` holds, the copy of the world when it is not lent —, and of the
    /// facts it reads that changed since its preparation was posted; its
    /// flag set present, it is switched on in the registry of the settings.
    fn install_one(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        mut settings: Option<&mut SettingsService>,
        report: &mut ServeReport,
    ) -> Result<(), EngineError> {
        let module = &mut self.modules[place];
        let Phase::Prepared(prepared) = core::mem::replace(&mut module.phase, Phase::Off) else {
            return Ok(());
        };
        let name = module.present.name;
        let mut output = StartOutput::new();
        // Its resources of the simulation first, as at the birth of a world: one switched on again
        // starts from them again. What it installs may read them.
        let made = ctx
            .world
            .make_resources_of(name.0)
            .map_err(|error| resources_not_made(name, &error));
        let installed = match made {
            Err(error) => Some(Err(error)),
            Ok(()) => caught(|| prepared.install(ctx, &mut output)),
        };
        let installed = match installed {
            Some(installed) => installed.and_then(|running| {
                match undeclared_withheld(&module.declarations, &output) {
                    // Never stopped: it has done nothing yet but its installation, which the
                    // host undoes.
                    Some(capability) => {
                        drop_caught(&self.board.counts, name, running);
                        Err(capability_unknown(name, capability))
                    }
                    None => Ok(running),
                }
            }),
            None => Err(panicked(name)),
        };
        let running = match installed {
            Ok(running) => running,
            Err(error) => {
                let facts = facts_of(settings.as_deref());
                let _ = output.clear_left_over(ctx.world);
                let failed = step_failed("install", name, &error);
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the installation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                // The prepared value is gone; its life ends with the failure.
                self.fail_start(place, error.code, Some(&mut *ctx), facts);
                self.want_another_set();
                return Err(failed);
            }
        };
        let module = &mut self.modules[place];
        module.record = output;
        module.presence.set_present();
        module.phase = Phase::On(running);
        if let Some(service) = settings.as_deref_mut() {
            service.registry_mut().set_module_on(name, true);
        }
        // Its state is in the world: its commands pass the gate from now on, with what it gives.
        self.gate_says(name, true);
        let cause = self.rules.cause_of_change(place);
        let said = self.record_change(place, RecordedState::On, cause, ChangeSaid::default());
        let facts = facts_of(settings.as_deref());
        self.tell(
            HostEvent::Installed(place),
            Some(&mut *ctx),
            facts,
            Some(said),
        );
        if let Some(service) = settings.as_deref() {
            self.read_stop_wait(place, service.registry());
        }
        let registry = settings.as_deref().map(SettingsService::registry);
        // The depots it takes from, made for this life with the places the settings give.
        self.start_taking(place, registry);
        let facts = registry.map(SettingsRegistry::facts);
        let sets = self.modules[place].declarations.setting_sets().len();
        for set_at in 0..sets {
            let set = self.modules[place].declarations.setting_sets()[set_at];
            // The values the registry holds, common to every world, as every other notice says
            // them: a pass may have changed them since the world copied them, and no pass tells
            // them again. The copy of the world only when the registry is not lent, or does not
            // hold the set.
            let copy;
            let values = match registry.and_then(|registry| registry.current(set, None)) {
                Some(values) => values,
                None => {
                    let Ok(Some(held)) = copy_of(ctx, set) else {
                        continue;
                    };
                    copy = held;
                    &*copy
                }
            };
            let hosted = &mut self.modules[place];
            let every = &hosted.every_field[set_at];
            let Phase::On(running) = &mut hosted.phase else {
                return Ok(());
            };
            if caught(|| running.settings_changed(set, every, values, ctx)).is_none() {
                self.fail_running(place, ctx, registry, "settings_changed");
                return Err(step_failed("settings_changed", name, &panicked(name)));
            }
        }
        // The values of its settings that wait for the reload of one of its targets: a module
        // switched on while a value waits makes its resource with it; counted with the waits of
        // the pass. A panic is the failure of the installation, counted once by its caller.
        if let Some(registry) = registry {
            let mut told = ServeReport::default();
            self.tell_waits_of(place, ctx, registry, false, &mut told);
            report.waits_told += told.waits_told;
            if !matches!(self.modules[place].phase, Phase::On(_)) {
                return Err(step_failed("settings_waiting", name, &panicked(name)));
            }
        }
        if let Some(facts) = facts {
            let changed = self.reads.changed(place, facts);
            if !changed.is_empty()
                && let Phase::On(running) = &mut self.modules[place].phase
                && caught(|| running.facts_changed(changed, facts, ctx)).is_none()
            {
                self.fail_running(place, ctx, registry, "facts_changed");
                return Err(step_failed("facts_changed", name, &panicked(name)));
            }
        }
        Ok(())
    }

    /// Reads `module.thread_stop_grace_ms` in force in `registry`, before a life ends: the
    /// value the launch gave counts as one a pass changed since, which `tell_set` reads too.
    /// At a stop only, never at rest.
    fn read_grace(&mut self, registry: &SettingsRegistry) {
        if let Some(values) = registry.current(ModuleStateSettings::DECL, None) {
            self.take_grace(values);
        }
    }

    /// Takes `module.thread_stop_grace_ms`, `module.service_min_gap_us` and
    /// `module.start_wait_look_us` from `values`, the set of the settings of the host.
    fn take_grace(&mut self, values: &dyn t3dd_settings::SettingSetValue) {
        if let Some(own) = t3dd_reflect::value_as::<ModuleStateSettings>(values) {
            self.grace = NanoDuration::from_millis(u64::from(own.thread_stop_grace_ms));
            self.min_gap = own.service_min_gap_us.map(NanoDuration::from_micros);
            self.wait_look = own.start_wait_look_us.map(NanoDuration::from_micros);
        }
    }

    /// Reads, in `registry`, the time the threads of the module at `place` may take to end
    /// after its stop: the setting it names by `stop_wait`, in milliseconds, its key found once.
    fn read_stop_wait(&mut self, place: usize, registry: &SettingsRegistry) {
        let module = &mut self.modules[place];
        let Some(name) = module.declarations.stop_wait_setting() else {
            return;
        };
        if module.stop_wait_key.is_none()
            && let Lookup::Found { key, .. } = registry.decl_index().lookup(name)
        {
            module.stop_wait_key = Some(key);
        }
        if let Some(key) = module.stop_wait_key
            && let Some(SettingValue::Unsigned(ms)) = registry.effective(key, Address::Common)
        {
            module.stop_wait = NanoDuration::from_millis(*ms);
        }
    }

    /// Stops the module at `place`, for `cause` and the code of the stop, when it has one: its
    /// flag set absent first, then its `stop`, then what it left removed by the host and said,
    /// its life ended and its threads still running watched. What a running module left,
    /// `None` for a module that was not running.
    fn stop_one(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        settings: Option<&mut SettingsService>,
        (cause, code): (ChangeCause, u64),
    ) -> Option<(LeftOver, Said)> {
        let module = &mut self.modules[place];
        let name = module.present.name;
        module.presence.set_absent();
        // Stopped, it is not torn down for a panic of its trim as well.
        module.trim_panicked = false;
        let Phase::On(running) = core::mem::replace(&mut module.phase, Phase::Off) else {
            return None;
        };
        // Its due falls with the value of its life running.
        self.set_due(place, None);
        let module = &mut self.modules[place];
        let panicked = {
            let mut stop = StopContext::new(ctx.track, ctx.world, &mut module.record);
            caught(|| running.stop(&mut stop)).is_none()
        };
        if panicked {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                code = codes::PANICKED,
                "the stop of the module {} panicked: it counts as stopped",
                name.0
            );
        }
        let mut left = self.modules[place].record.clear_left_over(ctx.world);
        match settings.as_deref() {
            Some(service) => self.read_grace(service.registry()),
            None => self.settings_owed = true,
        }
        let facts = facts_of(settings.as_deref());
        let closed = self.end_life(place, facts);
        left.timers = left
            .timers
            .saturating_add(usize::try_from(closed.timers_disarmed).unwrap_or(usize::MAX));
        if let Some(service) = settings {
            service.registry_mut().set_module_on(name, false);
        }
        // Its state is out of the world: its commands stop at the gate from now on, and what
        // it gave goes with it.
        self.gate_says(name, false);
        say_left_over(name, left);
        if let Some(commands) = &self.commands {
            crate::commands::say_left_over(commands, place, name, left);
        }
        let (cause, code) = if panicked {
            (ChangeCause::Failure, self.heads.panicked)
        } else {
            (cause, code)
        };
        let said = ChangeSaid {
            unchanged: false,
            code,
        };
        let said = self.record_change(place, RecordedState::Off, cause, said);
        Some((left, said))
    }
}

impl ModuleHost {
    /// Whether the module at `place` is in the set wanted and shapes the graphs.
    pub(super) fn in_set(&self, place: usize) -> bool {
        self.rules.asked(place)
            && self
                .parts
                .get(place)
                .is_some_and(super::recipe::RecipePart::shapes_graphs)
    }

    /// Builds the recipe of the graphs of the set wanted when one is due — the generation
    /// wanted beyond the last built, a mode of authority waited, a count of passes moved, the
    /// types of the main world changed — and a recipe is home; when the set wanted is the set
    /// in force (a switch undone) and no recipe is in flight, raises the generation in force
    /// instead. A unit of the share.
    /// Whether the pass may go on.
    fn build_recipe(
        &mut self,
        settings: Option<&SettingsService>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        let Some(main) = self.main_world() else {
            return true;
        };
        let due = main.due;
        let wanted = self.board.wanted_generation();
        let authority = self.board.authority_waited();
        if !(wanted > self.built || authority != self.built_authority || due) {
            return true;
        }
        // A recipe still in flight — built, neither in force nor refused yet — may carry another
        // set: the graphs it brings would come in force after the shortcut, so the shortcut
        // waits.
        let nothing_in_flight = self.in_flight.is_none();
        let same =
            (0..self.modules.len()).all(|place| self.in_set(place) == self.in_force_set[place]);
        if nothing_in_flight && same && !due && authority == self.built_authority {
            // Nothing the graphs hold changes: the graphs in force are those of this set. It
            // counts as a recipe built, for this generation.
            self.built = wanted;
            self.board
                .counts
                .recipe_generation
                .store(wanted, Ordering::Release);
            // No wake: `switch_on`, next in this pass, reads the generation in force raised
            // here; a module still preparing is woken by its outcome.
            self.board.raise_in_force(wanted);
            return true;
        }
        let began = share.unit_start(&self.clock);
        if !share.may_go(began) {
            return false;
        }
        let Some(mut recipe) = self.recipe_home(None) else {
            // Both recipes are out, or the place holds the recipe of another world: the one
            // given back, or the facade that takes it, wakes node S3.
            return true;
        };
        self.fill(&mut recipe, 0, settings.map(SettingsService::registry));
        self.post_recipe(recipe);
        report.recipe_built = true;
        if self.unit_done(began, "the modules", "recipe", share) {
            report.overran += 1;
        }
        true
    }

    /// The offers the module at `place` takes, each with the place of its value when the
    /// living life of the module that makes it offered it.
    fn offers_to_take(&self, place: usize) -> Vec<OfferToTake> {
        let module = &self.modules[place];
        let of_modules = module
            .declarations
            .taken()
            .iter()
            .zip(&module.suppliers)
            .map(|(&(from, name), &offer)| OfferToTake {
                from,
                name,
                place: self.offer_place(offer).cloned(),
            });
        // The values of the host, each in the place the launch gave it; none for a value the
        // program did not give.
        let of_host = module
            .declarations
            .taken_from_host()
            .iter()
            .map(|&name| OfferToTake {
                from: crate::prepare::OFFERED_BY_HOST,
                name,
                place: self
                    .host_offers
                    .iter()
                    .find(|(offered, _)| *offered == name)
                    .map(|(_, place)| Arc::clone(place)),
            });
        of_modules.chain(of_host).collect()
    }

    /// The place of the offer `offer` — the module that makes it, and its rank among the offers
    /// that module declares —, when its living life made it: two indexings.
    fn offer_place(&self, (supplier, rank): SupplierOffer) -> Option<&Arc<OfferPlace>> {
        self.modules.get(supplier)?.offered.get(rank)?.as_ref()
    }

    /// What the preparation of the module at `place` waits for among the offers it takes, in
    /// one walk: a lease of an earlier life that still holds a value, or else a module that
    /// makes one and is not prepared yet. Two indexings and an atomic load per offer.
    fn offer_wait(&self, place: usize) -> OfferWait {
        let mut wait = OfferWait::Nothing;
        for &offer in &self.modules[place].suppliers {
            if self
                .offer_place(offer)
                .is_some_and(|value| !value.is_home())
            {
                return OfferWait::Lease;
            }
            let ready = self.modules.get(offer.0).is_some_and(|supplier| {
                matches!(supplier.phase, Phase::Prepared(_) | Phase::On(_))
            });
            if !ready {
                wait = OfferWait::Supplier;
            }
        }
        wait
    }

    /// Ends the life of the module at `place`, after its stop or when its prepared value is
    /// dropped, in this order: its handles refuse; the box of its facts is emptied under its
    /// lock; what the life still holds of the scheduler is closed — its timers disarmed, its
    /// threads not asked to stop asked —, and a watch of each thread still running waits in
    /// the list of the host, which allocates nothing while the room suffices; its facts go
    /// absent, from `facts` for the members of a family it gives. What was closed is given
    /// back.
    fn end_life(&mut self, place: usize, facts: Option<&FactSet>) -> OwnedReport {
        // The threads of earlier stops that ended leave the list first, so that the watches of
        // this one go in the room they held: an atomic load per watch, no allocation.
        self.waiting.retain(|waiting| !waiting.watch.is_finished());
        let mut report = OwnedReport {
            still_running: core::mem::take(&mut self.still_running),
            ..OwnedReport::default()
        };
        report.still_running.clear();
        if let Some(entry) = self.board.entries.get(place) {
            entry.end_life();
        }
        // It holds and watches the window no more, takes from no depot: the host reads the window
        // again.
        let instance = self.modules.get(place).map_or(0, |module| module.instance);
        self.board.loading_life_ended(place, instance);
        // Its works of the background, after the revocation and the box of its facts emptied: each
        // cancelled, the ends waiting dropped, their cases given back. Never a wait: what a list or
        // a cancel held is tried again at the next pass. Every life left before is tried with it:
        // none is ever overwritten.
        let left = self.board.end_life_works(place, self.opener.as_ref());
        if let Some(module) = self.modules.get_mut(place) {
            module.works_left = left;
        }
        if left {
            self.board.wake();
        }
        // The places of its offers go: a lease still out keeps its own, until it drops. The next
        // life starts as never blocked.
        if let Some(module) = self.modules.get_mut(place) {
            drop_offers(&self.board.counts, module.present.name, &mut module.offered);
            module.was_blocked = false;
        }
        if let (Some(opener), Some(module)) = (&self.opener, self.modules.get(place)) {
            let life = TaskOwner {
                module: module.present.name,
                instance: module.instance,
            };
            opener.close_owned(life, &mut report);
        }
        if !report.still_running.is_empty() {
            let module = &self.modules[place];
            let asked_at = self.clock.now();
            let deadline = Nanos(
                asked_at
                    .0
                    .saturating_add(module.stop_wait.0)
                    .saturating_add(self.grace.0),
            );
            for watch in report.still_running.drain(..) {
                self.waiting.push(Waiting {
                    place,
                    module: module.present.name,
                    watch,
                    asked_at,
                    deadline,
                });
            }
        }
        self.count_waiting();
        self.still_running = core::mem::take(&mut report.still_running);
        // Its facts go absent: each fact it declared, each name its life published, and each
        // member `facts` holds of a family it declared, through its box.
        self.board.publish_absent(place, facts);
        report
    }

    /// Says in `module.status` how many threads of stopped modules are still watched.
    fn count_waiting(&self) {
        self.board.counts.waiting_threads.store(
            t3dd_base::saturated_u32(self.waiting.len()),
            Ordering::Release,
        );
    }
}

/// A change of state the host recorded, which its event says: by itself, or by the answer of
/// the request that caused it, which then carries it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Said {
    pub(crate) change: ModuleChange,
    pub(crate) said: ChangeSaid,
}

impl ModuleHost {
    /// Applies each request deposited, in the order of the queue: the decider decides it whole,
    /// and what it gives is carried out. A change of the demand raises the generation wanted
    /// once, and marks each module whose demand changed with it.
    pub(super) fn apply_deposited(&mut self) -> u32 {
        let mut applied = 0_u32;
        while let Some(taken) = self.take_deposited() {
            applied = applied.saturating_add(1);
            self.rules.apply(
                taken.place.rank,
                taken.invocation,
                taken.request,
                &mut self.effects,
            );
            if !self.effects.wanted.is_empty() {
                let generation = self.board.raise_wanted();
                for &module in &self.effects.wanted {
                    if let Some(entry) = self.board.entries.get(module) {
                        entry.set_mark(generation);
                    }
                }
            }
            self.carry_out(None, None, None);
        }
        applied
    }

    /// Refuses each request deposited, the host stopped or dropped: answered
    /// `module.host_stopped`, nothing applied; a place its command refused itself is given back
    /// without an answer. A refusal asks no act: no world is needed.
    pub(super) fn refuse_deposited(&mut self) {
        while let Some(taken) = self.take_deposited() {
            self.rules.refuse_stopped(
                taken.place.rank,
                taken.invocation,
                taken.request,
                &mut self.effects,
            );
            self.carry_out(None, None, None);
        }
    }

    /// Takes the next request deposited, its use and its word kept for its place, which the
    /// answer reads: `None` once the queue is empty.
    fn take_deposited(&mut self) -> Option<Taken> {
        let taken = self.board.switches.as_ref()?.take_request()?;
        if let Some(slot) = usize::try_from(taken.place.rank)
            .ok()
            .and_then(|at| self.taken.get_mut(at))
        {
            *slot = TakenPlace {
                count: taken.place.count,
                request: taken.request,
                source: taken.source,
            };
        }
        Some(taken)
    }

    /// Tells the decider `event`, then carries out what it gives; `said` is the change the
    /// host recorded for that event, which its event says.
    pub(super) fn tell(
        &mut self,
        event: HostEvent,
        ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
        said: Option<Said>,
    ) {
        self.rules.event(event, &mut self.effects);
        self.carry_out(ctx, facts, said);
    }

    /// Carries out what one entry of the decider gave, in this order: the demands and the
    /// states it changed are published; each switch-on ended without a request to answer it is
    /// said; the change `said` is said, by the answer of the request that caused it when the
    /// entry answers that request, by itself otherwise; each answer is written in its place,
    /// copied in the ring, its place marked answered, then said; then the acts, each done and
    /// told back. Nothing allocated: the buffers were made at birth.
    fn carry_out(
        &mut self,
        mut ctx: Option<&mut ServiceContext<'_>>,
        facts: Option<&FactSet>,
        said: Option<Said>,
    ) {
        for &module in &self.effects.wanted {
            if let Some(entry) = self.board.entries.get(module) {
                entry.ask(self.rules.asked(module));
            }
        }
        for &module in &self.effects.changed {
            if let Some(entry) = self.board.entries.get(module) {
                let published = self.rules.published(module);
                entry.publish(published);
                // A module starting or blocked is not off at the gate: it says so.
                if let Some(commands) = &self.commands {
                    entry.tell_gate(commands, published);
                }
            }
        }
        let failed_starts = self.effects.failed_starts.len();
        for at in 0..failed_starts {
            let Some(&failed) = self.effects.failed_starts.get(at) else {
                break;
            };
            if !failed.answered {
                self.say_failed_start(failed.module, failed.invocation, (failed.code, 0));
            }
            // A switch-on that never posted its preparation, failed by an error or cancelled by
            // the launch, is recorded; one cancelled by a command or by the stop changed nothing.
            let recorded = matches!(failed.cause, ChangeCause::Failure | ChangeCause::HostStart)
                && matches!(self.modules[failed.module].phase, Phase::Off);
            if recorded {
                let said = self.record_unstarted(failed.module, (failed.cause, failed.code));
                let invocation = crate::commands::change_invocation(&said.change);
                self.say_change(&said, (invocation, Ends::Nothing));
            }
        }
        let carried = said.and_then(|said| self.answer_carrying(&said));
        if carried.is_none()
            && let Some(said) = &said
        {
            let invocation = crate::commands::change_invocation(&said.change);
            self.say_change(said, (invocation, Ends::Nothing));
        }
        let answers = self.effects.answers.len();
        for at in 0..answers {
            let Some(&answered) = self.effects.answers.get(at) else {
                break;
            };
            self.write_answer(answered);
            match (carried, said) {
                (Some(carrier), Some(said)) if carrier == at => {
                    let ends = self.ends_of(answered.place);
                    self.say_change(&said, (answered.invocation, ends));
                }
                _ => self.say_answer(answered, said.as_ref()),
            }
        }
        // An entry played by an act — the acts of the entry around it taken, their room with
        // them — gives no act: the copy below never grows a buffer during a pass.
        debug_assert!(
            self.acts.capacity() > 0 || self.effects.acts.is_empty(),
            "an entry played by an act gives no act"
        );
        let mut acts = core::mem::take(&mut self.acts);
        acts.clear();
        acts.extend_from_slice(&self.effects.acts);
        for &act in &acts {
            self.act(act, ctx.as_deref_mut(), facts);
        }
        self.acts = acts;
    }

    /// The rank, among the answers of the entry, of the one that carries the change `said`: the
    /// answer of a request on the same module, of the same sense and the same end, and of the
    /// invocation that caused the change.
    fn answer_carrying(&self, said: &Said) -> Option<usize> {
        let ChangeCause::Command { invocation } = said.change.cause else {
            return None;
        };
        let module = said.change.place;
        let sense = match said.change.state {
            RecordedState::On => Direction::On,
            RecordedState::Off => Direction::Off,
        };
        self.effects.answers.iter().position(|answered| {
            answered.invocation == invocation
                && answered.head.kind.sense() == sense
                && answered.head.decision != SwitchDecision::Failed
                && self.module_of(answered.place) == module
        })
    }

    /// The module the request at `place` names, by its place in the order of the start.
    fn module_of(&self, place: u32) -> u32 {
        self.taken_at(place).map_or(u32::MAX, |taken| {
            SwitchRequest::of_word(taken.request).module
        })
    }

    /// What the host took of the request at `place`, `None` past the reserve.
    fn taken_at(&self, place: u32) -> Option<&TakenPlace> {
        usize::try_from(place)
            .ok()
            .and_then(|at| self.taken.get(at))
    }

    /// What the events of the answer of the request at `place` say of its end: the request of
    /// its invocation, from its source, its turn of replay included.
    fn ends_of(&self, place: u32) -> Ends {
        let source = self.taken_at(place).map_or(0, |taken| taken.source);
        Ends::Request(t3dd_command::SourceId::from_word(source))
    }

    /// Writes the outcome of `answered` in its place, then its copy in the ring of the
    /// outcomes, then marks the place answered by a sequentially consistent exchange — the
    /// place given back when the wait of its command ended already. The event that follows
    /// passes the fence of its emission (`Registry::emit_after_outcome`), so that a wait that
    /// counted itself before sees the place answered, or that event sees the wait counted.
    fn write_answer(&mut self, answered: Answered) {
        let Some(switches) = &self.board.switches else {
            return;
        };
        let count = self.taken_at(answered.place).map_or(0, |taken| taken.count);
        let used = PlaceUse {
            rank: answered.place,
            count,
        };
        let head = OutcomeHead {
            module: self.module_of(answered.place),
            ..answered.head
        };
        let held = head.held();
        let named = self.rules.named(answered.place);
        switches.write_outcome(used, held, named);
        self.ring
            .copy(answered.invocation, held, named, self.modules.len());
        switches.answer(used);
    }

    /// Says `answered` by the event of its end: `module.started` or `module.stopped` for a
    /// switch done or with nothing to do, `module.start_failed` or `module.stop_cancelled` for
    /// one refused, failed or undone.
    fn say_answer(&self, answered: Answered, said: Option<&Said>) {
        let module = self.module_of(answered.place);
        let place = usize::try_from(module).unwrap_or(usize::MAX);
        let (Some(commands), Some(hosted)) = (&self.commands, self.modules.get(place)) else {
            return;
        };
        let name = hosted.present.name;
        let head = answered.head;
        let invocation = answered.invocation;
        let ends = self.ends_of(answered.place);
        match (head.kind.sense(), head.decision) {
            (Direction::On, SwitchDecision::Failed) => crate::commands::say_start_failed(
                commands,
                (place, name),
                (invocation, ends),
                (head.code, head.capability),
            ),
            (Direction::Off, SwitchDecision::Failed) => crate::commands::say_stop_cancelled(
                commands,
                (place, name),
                (invocation, ends),
                head.code,
            ),
            (sense, SwitchDecision::Done | SwitchDecision::Unchanged) => {
                let state = match sense {
                    Direction::On => RecordedState::On,
                    Direction::Off => RecordedState::Off,
                };
                // The same change of the same module said in the same entry: its instant.
                let at = said
                    .filter(|said| said.change.place == module && said.change.state == state)
                    .map_or_else(|| self.clock.now(), |said| said.change.at);
                let change = ModuleChange {
                    place: module,
                    state,
                    // The answer of a command says its own command: the cause of the end
                    // that answered it is the change's, said by the change.
                    cause: match answered.invocation {
                        0 => ChangeCause::HostStart,
                        invocation => ChangeCause::Command { invocation },
                    },
                    at,
                };
                let said = ChangeSaid {
                    unchanged: head.unchanged,
                    code: 0,
                };
                crate::commands::say_change(commands, name, &change, (invocation, ends), said);
            }
        }
    }

    /// Says the change `said` with `invocation`, for what `ends` says: `module.started` or
    /// `module.stopped`.
    fn say_change(&self, said: &Said, invocation: (u64, Ends)) {
        let place = usize::try_from(said.change.place).unwrap_or(usize::MAX);
        if let (Some(commands), Some(module)) = (&self.commands, self.modules.get(place)) {
            crate::commands::say_change(
                commands,
                module.present.name,
                &said.change,
                invocation,
                said.said,
            );
        }
    }

    /// Says the switch-on of the module at `place`, by `invocation`, failed with the code and
    /// the capability of heads `heads`: `module.start_failed`.
    fn say_failed_start(&self, place: usize, invocation: u64, heads: (u64, u64)) {
        if let (Some(commands), Some(module)) = (&self.commands, self.modules.get(place)) {
            crate::commands::say_start_failed(
                commands,
                (place, module.present.name),
                (invocation, Ends::Nothing),
                heads,
            );
        }
    }

    /// Does `act`, which the decider asked, and tells it back: a module running stopped (torn
    /// down when its own trim panicked), one prepared or blocked ended, a preparation left, a
    /// module whose code panicked torn down. What a stop left is added to `left_by_acts`.
    fn act(&mut self, act: Act, ctx: Option<&mut ServiceContext<'_>>, facts: Option<&FactSet>) {
        match act {
            Act::Stop(place) => {
                let Some(ctx) = ctx else {
                    // A stop is asked only where the world is lent: a panic, the stop of the
                    // host. Without it the module is torn down.
                    let said = self.drop_panicked(place, None, facts);
                    self.tell(HostEvent::TornDown(place), None, facts, Some(said));
                    return;
                };
                if core::mem::take(&mut self.modules[place].trim_panicked) {
                    // Its trim panicked in the same trim: never stopped on what the panic left.
                    t3dd_journal::journal!(
                        error,
                        crate::CHANNEL,
                        code = codes::PANICKED,
                        "the trim of the module {} panicked: it goes off, its requirement failed too",
                        self.modules[place].present.name.0
                    );
                    let said = self.drop_panicked(place, Some(&mut *ctx), facts);
                    self.tell(HostEvent::TornDown(place), Some(ctx), facts, Some(said));
                    return;
                }
                let ending = self.rules.ending(place);
                let cause = ending.map_or(ChangeCause::HostStop, |end| end.cause);
                // A stop imposed by a failure says its code; one of the stop of the host does not.
                let code = ending
                    .filter(|end| end.cause == ChangeCause::Failure)
                    .map_or(0, |end| end.code);
                if code == self.heads.requirement_failed {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        code = codes::REQUIREMENT_FAILED,
                        "the module {} stops, a module it requires failed",
                        self.modules[place].present.name.0
                    );
                }
                let said = self
                    .stop_one(place, ctx, None, (cause, code))
                    .map(|(left, said)| {
                        self.left_by_acts = self.left_by_acts.with(left);
                        said
                    });
                self.tell(HostEvent::Stopped(place), Some(ctx), facts, said);
            }
            Act::EndUnstarted(place) => {
                let ending = self.unstarted_ending(place);
                self.end_unstarted(place, ending, ctx, facts);
            }
            Act::LeavePreparation(place) => {
                let ending = self.unstarted_ending(place);
                // No longer the preparation under way: its outcome drops when it comes.
                self.modules[place].phase = Phase::Off;
                self.end_life_if_living(place, facts);
                let said = self.record_unstarted(place, ending);
                self.tell(HostEvent::PreparationLeft(place), ctx, facts, Some(said));
            }
            Act::TearDown(place) => {
                let said = self.drop_panicked(place, ctx.map(|ctx| &mut *ctx), facts);
                self.tell(HostEvent::TornDown(place), None, facts, Some(said));
            }
        }
    }

    /// The cause and the code of head of the end the decider imposed on the module at `place`,
    /// which never ran: a switch-on cancelled by the stop of the host when none is kept.
    fn unstarted_ending(&self, place: usize) -> (ChangeCause, u64) {
        self.rules
            .ending(place)
            .map_or((ChangeCause::HostStop, self.heads.start_cancelled), |end| {
                (end.cause, end.code)
            })
    }

    /// The drop of the host without its stop, in one order: the queue closes and each request
    /// deposited is refused, nothing applied; then, module by module in the reverse order of
    /// the sort, what it made drops caught, its state is published off and its list answered.
    pub(super) fn drop_all(&mut self) {
        if let Some(switches) = &self.board.switches {
            switches.close();
        }
        // No end of a work of the background is handed any more: those waiting drop caught, as
        // those that come later.
        self.board.close_background();
        self.refuse_deposited();
        for place in (0..self.modules.len()).rev() {
            // What it placed in the world stays there: the gate keeps its flag up, its
            // commands reading that state.
            self.drop_phase(place);
            let module = &mut self.modules[place];
            drop_offers(&self.board.counts, module.present.name, &mut module.offered);
            // The value the module kept for the host drops with it, after what its life made.
            self.outcomes.drop_kept_at(place);
            self.tell(HostEvent::ModuleDropped(place), None, None, None);
        }
        // The values the program offered drop with the host, caught, after every module.
        self.drop_host_offers();
        // The values left in the depots of loading, caught.
        self.board.drop_depot_values();
    }

    /// Drops the values the program of the host offered its modules, each caught.
    fn drop_host_offers(&mut self) {
        for (_, place) in core::mem::take(&mut self.host_offers) {
            drop_host_offer(&self.board.counts, place);
        }
    }
}

impl ModuleHost {
    /// The window of loading at a pass that worked, at `now`
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/328-socle-porte-de-chargement/001-socle-porte-de-chargement.md`):
    /// the first window opened once every module asked on runs, or failed and is asked no more — a
    /// module that prepares, waits for its installation, waits to start or waits blocked keeps it
    /// shut —; then, when something moved, the window open said to the relay once, its holds read —
    /// two words per module, no lock — and the window closed once each living hold said it done,
    /// and each taker of a depot after every poster of it; a taker that said it too early is asked
    /// again. At the closing, the relay is told and every module that watches or holds is woken. At
    /// rest, the load of one flag; nothing allocated.
    fn serve_loading(&mut self, registry: Option<&SettingsRegistry>, now: Nanos) {
        // Every module asked on is running, or failed and is asked no more: a module asked on
        // that prepares, waits for its installation, waits to start or waits blocked keeps the
        // first window shut, until it runs or fails.
        if self.loading.first_armed
            && !(0..self.modules.len()).any(|place| self.keeps_first_shut(place))
        {
            self.loading.first_armed = false;
            // A window opened meanwhile, by a command or a module, stands for the first: the
            // opening below is then refused, and nothing more is needed. This pass says it open
            // just below: its opening asks no other pass.
            if self.board.loading.never_opened() {
                let _first = self.board.open_loading_without_service_wake(
                    "the start of the engine",
                    t3dd_tasks::WindowKind::LoadingScreen,
                );
            }
        }
        if !self.board.loading.take_moved() {
            return;
        }
        // A start of a taker owed for a take of an earlier life that ended, or a value a post left
        // as the life of its taker ended: that take, or that post, asked this service point.
        self.board.finish_owed_starts();
        let Some((epoch, open_rank)) = self.board.loading.open() else {
            return;
        };
        let kind = self.board.loading.kind();
        let opened_at = self.board.loading.changed_at();
        if self.loading.said_open < epoch {
            self.loading.said_open = epoch;
            if let Some(relay) = &mut self.loading.relay {
                let after = relay.opened(epoch, kind, registry);
                self.loading.late_due = Some(opened_at.saturating_add(after));
            }
        }
        if !self.loading_may_close(open_rank) || !self.board.loading.close(epoch, now) {
            return;
        }
        self.loading.late_due = None;
        if let Some(relay) = &mut self.loading.relay {
            relay.closed(epoch, kind, now.saturating_since(opened_at));
        }
        self.board.wake_loading_followers();
    }

    /// Whether the window whose opening drew `open_rank` may close: each living hold said it
    /// done, and the taker of each depot after every poster of it that holds. A taker that said
    /// it before one of its posters is asked again, by its service.
    fn loading_may_close(&self, open_rank: u64) -> bool {
        let entries = &self.board.entries;
        if entries
            .iter()
            .any(|entry| entry.holds_loading() && entry.loading.done_rank(open_rank).is_none())
        {
            return false;
        }
        if let Some((taker, living)) = self.takers_too_early(open_rank).next() {
            self.board.request_service(taker, living);
            return false;
        }
        true
    }

    /// The takers of the depots, each with its living life, that hold the window and said it
    /// done before one of their posters that holds it, for the window whose opening drew
    /// `open_rank`. A walk of the depots, nothing allocated.
    fn takers_too_early(&self, open_rank: u64) -> impl Iterator<Item = (usize, u32)> + '_ {
        let entries = &self.board.entries;
        self.board.depots.iter().filter_map(move |depot| {
            let taker = depot.taker?;
            let entry = entries.get(taker)?;
            let living = entry.living();
            if !entry.loading.holds(living) {
                return None;
            }
            let taker_rank = entry.loading.done_rank(open_rank)?;
            depot
                .posters
                .iter()
                .any(|&poster| {
                    entries.get(poster).is_some_and(|poster| {
                        poster.holds_loading()
                            && poster
                                .loading
                                .done_rank(open_rank)
                                .is_none_or(|rank| rank >= taker_rank)
                    })
                })
                .then_some((taker, living))
        })
    }

    /// The window open lasts past its delay: the relay told once, with each module that holds it
    /// and has not said it done, or said it before a poster of its depot, in two lists the host
    /// reserved at its birth — nothing allocated here. Before the first window, armed and still
    /// shut past the same delay: each module asked on that does not run yet said once in the
    /// journal, with its code (`engine.loading_first_waits`).
    fn say_loading_late(&mut self) {
        self.loading.late_due = None;
        let Some((epoch, open_rank)) = self.board.loading.open() else {
            if self.loading.first_armed {
                self.say_first_waits();
            }
            return;
        };
        // The lists reserved at the birth of the host for every module present: filled here
        // without an allocation.
        let mut early = core::mem::take(&mut self.loading.early);
        let mut held = core::mem::take(&mut self.loading.held);
        early.clear();
        held.clear();
        // One mark per module present: a taker of several depots marked once.
        early.resize(self.board.entries.len(), false);
        for (taker, _) in self.takers_too_early(open_rank) {
            if let Some(mark) = early.get_mut(taker) {
                *mark = true;
            }
        }
        held.extend(
            self.board
                .entries
                .iter()
                .enumerate()
                .filter(|(place, entry)| {
                    entry.holds_loading()
                        && (entry.loading.done_rank(open_rank).is_none()
                            || early.get(*place).copied().unwrap_or(false))
                })
                .map(|(_, entry)| LoadingHeld {
                    module: entry.name,
                    pending: entry.loading.pending(),
                }),
        );
        if let Some(relay) = &mut self.loading.relay {
            relay.late(epoch, &held);
        }
        self.loading.early = early;
        self.loading.held = held;
    }

    /// The first window is still shut past its delay: each module asked on that does not run yet
    /// — it prepares, waits for its installation or to start, or waits blocked — is named once in
    /// the journal, with the code `engine.loading_first_waits`. One line per module, nothing
    /// allocated.
    fn say_first_waits(&self) {
        for (place, module) in self.modules.iter().enumerate() {
            if self.keeps_first_shut(place) {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "the first window of loading waits for the module {}, asked on and not running yet ({})",
                    module.present.name.0,
                    crate::codes::loading::LOADING_FIRST_WAITS.as_str()
                );
            }
        }
    }

    /// Whether the module at `place` keeps the first window shut: asked on, and not running yet.
    fn keeps_first_shut(&self, place: usize) -> bool {
        self.rules.asked(place)
            && self
                .modules
                .get(place)
                .is_some_and(|module| !matches!(module.phase, Phase::On(_)))
    }

    /// The life of the module at `place`, just installed, starts taking from each depot it takes
    /// from, each of `module.loading_depot_slots` places, read in `registry` when the host is lent
    /// it, its declared default otherwise.
    fn start_taking(&mut self, place: usize, registry: Option<&SettingsRegistry>) {
        let Some(module) = self.modules.get(place) else {
            return;
        };
        if module.declarations.depots_taken().is_empty() {
            return;
        }
        let instance = module.instance;
        let mut slots = u64::from(DEFAULT_LOADING_DEPOT_SLOTS);
        if let Some(registry) = registry {
            if self.loading.slots_key.is_none()
                && let Lookup::Found { key, .. } = registry
                    .decl_index()
                    .lookup(loading_names::LOADING_DEPOT_SLOTS)
            {
                self.loading.slots_key = Some(key);
            }
            if let Some(key) = self.loading.slots_key
                && let Some(SettingValue::Unsigned(value)) =
                    registry.effective(key, Address::Common)
            {
                slots = *value;
            }
        }
        let slots = usize::try_from(slots)
            .ok()
            .and_then(core::num::NonZeroUsize::new)
            .unwrap_or(DEFAULT_LOADING_DEPOT_SLOTS_NZ);
        self.board.start_taking(place, instance, slots);
    }
}

/// Takes a flag of the board: whether it was up. A store only when it was: none at rest.
fn take_flag(flag: &AtomicBool) -> bool {
    let up = flag.load(Ordering::Acquire);
    if up {
        flag.store(false, Ordering::Release);
    }
    up
}

/// The facts of the registry of `settings`, when it is lent.
fn facts_of(settings: Option<&SettingsService>) -> Option<&FactSet> {
    settings.map(|service| service.registry().facts())
}

/// The first capability `output` withholds that `declared` does not give.
fn undeclared_withheld(
    declared: &ModuleDeclarations,
    output: &StartOutput,
) -> Option<&'static str> {
    output
        .withheld()
        .iter()
        .copied()
        .find(|withheld| !declared.capabilities().contains(withheld))
}

/// The error of an installation of `module` that withholds `capability`, which it does not
/// give.
fn capability_unknown(module: ModuleName, capability: &str) -> EngineError {
    EngineError::new(
        crate::codes::CAPABILITY_UNKNOWN,
        t3dd_base::message!(
            "the module {module} withholds the capability {capability}, which it does not declare it gives",
            module = module.0,
            capability = capability;
            hint = "declare the capability with ModuleDeclarations::capability"
        ),
    )
}

/// The world refused to make the resources of `module`.
fn resources_not_made(module: ModuleName, error: &t3dd_ecs::EcsError) -> EngineError {
    EngineError::new(
        t3dd_base::HasErrorCode::code(error),
        t3dd_base::message!(
            "the resources of the module {module} could not be made: {reason}",
            module = module.0,
            reason = error.to_string().as_str()
        ),
    )
}

/// The error of a step of `module` that panicked at its installation: its installation, or what
/// it was told there.
fn panicked(module: ModuleName) -> EngineError {
    EngineError::new(
        codes::PANICKED,
        t3dd_base::message!(
            "the installation of the module {module} panicked",
            module = module.0
        ),
    )
}

/// A copy of the values of `set` in the world of `ctx`; `None` when the world does not read it.
fn copy_of(
    ctx: &ServiceContext<'_>,
    set: &'static t3dd_settings::SettingSetDecl,
) -> Result<Option<Box<dyn t3dd_settings::SettingSetValue>>, t3dd_ecs::EcsError> {
    let mut copy = None;
    ctx.world
        .with_settings(set, &mut |values, _| copy = Some(values.clone_set()))?;
    Ok(copy)
}

/// Says in the journal what a module left after its stop, kind by kind.
fn say_left_over(module: ModuleName, left: LeftOver) {
    for (kind, count) in left.kinds() {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_base::joined_text!(
                crate::commands::STOP_LEFT_OVER_TOPIC,
                ": the module {} left {} {} after its stop; the host removed them"
            ),
            module.0,
            count,
            kind
        );
    }
}

/// The number of the life after `last`: `None` once it would reach `u32::MAX`, so that no
/// number is ever given twice and a handle revoked never lives again. One comparison.
fn next_life(last: u32) -> Option<u32> {
    last.checked_add(1).filter(|&next| next < u32::MAX)
}

/// The error of a switch-on of `module` past the last number of a life.
fn lives_exhausted(module: ModuleName) -> EngineError {
    EngineError::new(
        crate::codes::LIVES_EXHAUSTED,
        t3dd_base::message!(
            "the module {module} is not switched on: the host gave every number of a life it has",
            module = module.0;
            hint = "start the program again"
        ),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;

    use super::next_life;

    /// Each life takes the number after the last, rising; the one that would reach the last
    /// number a life may have is refused, and stays refused: no number is given twice.
    #[test]
    fn a_life_number_is_never_reused() {
        assert_eq!(next_life(0), Some(1));
        assert_eq!(next_life(1), Some(2));
        let last = u32::MAX - 1;
        assert_eq!(next_life(last - 1), Some(last));
        assert_eq!(next_life(last), None);
        assert_eq!(next_life(u32::MAX), None);
    }

    /// The facts the core sink is told moved: node S3 calls `facts_moved` once when the facts of
    /// the registry moved, never when they did not.
    #[test]
    fn facts_moved_reaches_the_core_sink() -> Outcome {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};

        use t3dd_base::{HostKind, HostProfile, ModuleName};
        use t3dd_settings::{FactSet, FactValue, SettingsEntry};

        use crate::host::test_kit::{empty_commands, host_values, test_world};

        /// Counts the calls of `facts_moved`.
        struct Counted(Arc<AtomicU32>);

        impl crate::host::CoreSettingsSink for Counted {
            fn sets_changed(
                &mut self,
                _sets: &[usize],
                _registry: &t3dd_settings::SettingsRegistry,
            ) {
            }

            fn facts_moved(&mut self, _registry: &t3dd_settings::SettingsRegistry) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }

        let commands = empty_commands()?;
        let mut builder =
            t3dd_settings::SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        builder.declare_keys("modules", &[]);
        builder.add_set(
            ModuleName("module"),
            crate::settings::ModuleStateSettings::DECL,
        )?;
        let (registry, _) = builder.freeze()?;
        let mut service = t3dd_settings::test_support::test_settings_service(registry, 1);
        let mut host = crate::host::ModuleHost::declare(
            &[],
            &[],
            host_values(),
            t3dd_base::MonotonicClock::start(),
        )?;
        let moved = Arc::new(AtomicU32::new(0));
        host.set_core_settings(Box::new(Counted(Arc::clone(&moved))));
        let mut world = test_world()?;
        let mut serve =
            |host: &mut crate::host::ModuleHost,
             service: &mut t3dd_settings::commands::SettingsService| {
                let mut ctx = crate::contract::ServiceContext::main(&mut world);
                host.serve(
                    &mut ctx,
                    crate::host::ServeLent {
                        settings: Some(service),
                        budget: None,
                    },
                );
            };
        serve(&mut host, &mut service);
        let first = moved.load(Ordering::Relaxed);
        serve(&mut host, &mut service);
        assert_eq!(
            moved.load(Ordering::Relaxed),
            first,
            "no fact moved: not told"
        );
        let facts = FactSet::new().with(
            t3dd_settings::fact_names::POWER_LOW_POWER_MODE,
            FactValue::Bool(true),
        );
        service.apply(1, SettingsEntry::Facts(facts));
        service.close_pass(&commands);
        serve(&mut host, &mut service);
        assert_eq!(
            moved.load(Ordering::Relaxed),
            first + 1,
            "a fact moved: told once"
        );
        Ok(())
    }
}
