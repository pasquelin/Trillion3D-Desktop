//! The steps of the modules of a host: the preparations of the start, rank by rank; node S3 of
//! the service lot (stops, the recipe of the graphs, installations, settings, facts, services,
//! the threads still watched); the generations of the graphs the facade says in force or
//! refused; the trim of the modules; the stop of the host.
//!
//! Every call of the code of a module at node S3 and at the trim is caught
//! (`catch_unwind`, the safe interface of the standard library): a panic turns that module
//! off — and, first, the modules that require it — never the engine. Without a panic, a call
//! costs a call.

use core::sync::atomic::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, ErrorCode, ModuleName, MonotonicClock, NanoDuration, Nanos};
use t3dd_frame::conductor::LotBudget;
use t3dd_frame::step::OwnedStepTarget;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{Address, FactSet, FieldBits, Lookup, SettingValue, SettingsRegistry};
use t3dd_tasks::{JobSpawner, JobTraits, OwnedReport, TaskOpener, TaskOwner};

use super::board::{BoardEntry, HostCounts, ModuleBoard, StateByte};
use super::history::{ChangeCause, ModuleChange, RecordedState};
use super::prepare_job::{Outcome, PrepareJob};
use super::recipe::GraphRecipe;
use super::waiting::{Waiting, millis, sweep};
use super::{ModuleHost, Phase, SetOwner, SupplierOffer, step_failed};
use crate::codes;
use crate::commands::ChangeSaid;
use crate::contract::ServiceContext;
use crate::declarations::ModuleDeclarations;
use crate::offer::OfferPlace;
use crate::opener::ModuleOpener;
use crate::output::{LeftOver, StartOutput, StopContext};
use crate::prepare::{OfferToTake, PrepareInputs};
use crate::settings::ModuleStateSettings;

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
    /// The calls of `serve` for a service asked.
    pub served: u32,
    /// The steps that lasted past the share of the lot.
    pub overran: u32,
    /// Whether a recipe of graphs was built.
    pub recipe_built: bool,
    /// What the modules stopped left, which the host removed itself.
    pub left_over: LeftOver,
    /// Whether the share of the lot ran out with work left, which the next service takes.
    pub unfinished: bool,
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
                last: now,
                stale: false,
            };
        };
        let part = t3dd_base::noise::whole_of(t3dd_base::noise::real(budget.duration.0) * fraction);
        let own = Nanos(now.0.saturating_add(part));
        Self {
            deadline: Some(own.min(budget.end())),
            unit: Some(NanoDuration(part)),
            done_one: false,
            last: now,
            stale: false,
        }
    }

    /// Whether one more unit may start at `now`.
    fn may_go(&self, now: Nanos) -> bool {
        !self.done_one || self.deadline.is_none_or(|deadline| now <= deadline)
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
pub(super) fn drop_caught<T>(counts: &HostCounts, module: ModuleName, value: T) {
    if caught(move || drop(value)).is_none() {
        counts.drop_panicked.fetch_add(1, Ordering::Relaxed);
        t3dd_journal::journal!(
            error,
            "module",
            "module.drop_panicked: a value the module {} made panicked as the host dropped it (panicked: yes): the panic is caught, the host goes on",
            module.0
        );
    }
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
    /// `inputs` gives it as it is posted; the calling thread sleeps until the rank is prepared,
    /// woken by each outcome. Between two ranks, `between_ranks` is called with the board: the
    /// facade takes there the facts the rank published, so that the next rank reads them. The
    /// switch-ons of the launch are marked generation 1: node S3 installs them once the graphs
    /// of that generation are in force. Once, at the start of the program, before the first
    /// service lot; the spawner and the opener are kept for the preparations asked later.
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
    ) -> Result<(), EngineError> {
        self.spawner = Some(spawner.clone());
        self.opener = Some(opener.clone());
        // Whoever waits is woken by each outcome; a host prepares once at its start.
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
                self.ask(place, true);
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_mark(generation);
                }
                if let Err(error) = self.post(place, inputs(name), false) {
                    // Refused, it goes back off with the code of the refusal, said failed; those
                    // of its rank posted are awaited first.
                    self.fail_start(place, ChangeCause::Failure, error.code, None);
                    failure = Some(step_failed("prepare", name, &error));
                    break;
                }
                posted += 1;
            }
            // Only the outcome of a preparation under way counts: the « interrupted » a job
            // the scheduler refused gives as it drops is not one.
            while posted > 0 {
                let Some(outcome) = self.outcomes.results.pop() else {
                    std::thread::park();
                    continue;
                };
                match self.take_outcome(outcome, None) {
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
        // Room for one count per system declared in passes: filling never allocates.
        let passes = self
            .parts
            .iter()
            .flat_map(|part| part.systems.iter())
            .filter(|system| system.decl.passes.is_some())
            .count();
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
        self.base = Some(base);
        self.fill(&mut first, None);
        Ok(first)
    }

    /// The graph of steps of generation `generation` is installed on the main track: the
    /// generation in force rises to it, never lower, and node S3 is told when a module prepared
    /// whose switch is marked at most `generation` waits for it — one still in its preparation
    /// is woken by its outcome. When they are the graphs of the last recipe built,
    /// for a mode of authority waited, that mode is no longer waited. Called by the facade when
    /// the conductor says a graph of steps installed (`ServiceSource::step_graph_installed`),
    /// or when the main track is born with these graphs bound.
    pub fn graphs_in_force(&mut self, generation: u64) {
        let before = self.board.raise_in_force(generation);
        self.land(generation);
        if generation == self.built {
            self.in_force_set.copy_from_slice(&self.built_set);
            // The graphs built for the mode of authority waited are in force: the world has
            // it, and the recipes that follow no longer carry it.
            if self.built_authority.is_some()
                && self.built_authority == self.board.authority_waited()
            {
                self.board.authority_reached();
                self.built_authority = None;
            }
        }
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

    /// The graphs of `generation` came in force or were refused: the recipe in flight, when it
    /// is that one or an older one, is in flight no more.
    fn land(&mut self, generation: u64) {
        if self.in_flight.is_some_and(|flying| flying <= generation) {
            self.in_flight = None;
        }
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
    /// set wanted. With no switch-on to fail, the refusal is said once for the generation and
    /// kept for `module.status`; the graphs in force stay.
    pub fn graphs_refused(&mut self, generation: u64, code: ErrorCode) {
        self.land(generation);
        let counts = &self.board.counts;
        counts.write_refusal(generation, crate::commands::name_head(code.as_str()));
        if self.board.authority_waited().is_some() {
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
                self.fail_start(place, ChangeCause::Failure, codes::GRAPHS_REFUSED, None);
            }
        }
        if failed {
            self.want_another_set();
        } else if self.failed_said != generation {
            self.failed_said = generation;
            t3dd_journal::journal!(
                error,
                "module",
                "module.graphs_failed_without_module: the graphs of the generation {} were refused ({}) with no module to fail; the graphs in force stay, and the next recipe tries again",
                generation,
                code.as_str()
            );
        }
    }

    /// Node S3 of the service lot. At rest — nothing asked, no set changed, no fact moved, no
    /// thread watched — it pays the load of the word of demand, the look at the sets changed,
    /// one comparison of the generation of the facts and the test of an empty list: no clock,
    /// no allocation, no lock. With work: the outcomes of the preparations; the modules asked
    /// off stop, in the reverse order of the sort; the recipe of the graphs of a new set is
    /// built; the modules asked on are prepared in the background, and installed once prepared,
    /// once what they require runs and once the graphs in force reach their generation; then
    /// the core and each module running are told of the sets of settings that changed, each
    /// module of the facts it reads that changed, and each module whose service was asked is
    /// served. One unit — a stop, a recipe, an installation, a service — is done at each pass;
    /// past the share of the lot, the rest waits for the next lot.
    pub fn serve(&mut self, ctx: &mut ServiceContext<'_>, lent: ServeLent<'_>) -> ServeReport {
        let mut report = ServeReport::default();
        self.lent_once = true;
        let ServeLent {
            mut settings,
            budget,
        } = lent;
        let had_work = self.board.pending() && self.board.take_waiting();
        let missed =
            settings.is_some() && self.board.counts.settings_missed.load(Ordering::Acquire);
        let mut sets_changed = missed;
        let mut facts_moved = false;
        if let Some(service) = settings.as_deref_mut() {
            let ranks = service.take_changed_sets();
            if !ranks.is_empty() {
                self.ranks.clear();
                self.ranks.extend_from_slice(ranks);
                sets_changed = true;
            }
            facts_moved = self.reads.moved(service.registry().facts_generation());
        }
        let threads_wait = !self.waiting.is_empty();
        if !(had_work || sets_changed || facts_moved || threads_wait) {
            return report;
        }
        // The reading of the clock at the entry of a pass that has something to do: the share
        // counts from it, the first unit begins at it, the watch of the threads and the waits
        // judge by it. Each unit then reads the clock once, as it ends.
        let now = self.clock.now();
        let mut share = Share::begin(now, budget, self.values.install_budget_fraction);
        self.keep_room();
        if had_work {
            for place in 0..self.modules.len() {
                if core::mem::take(&mut self.modules[place].trim_panicked) {
                    let registry = settings.as_deref().map(SettingsService::registry);
                    report.failed += self.fail_running(place, ctx, registry, "trim");
                    share.moved_on();
                }
            }
            while let Some(outcome) = self.outcomes.results.pop() {
                let facts = facts_of(settings.as_deref());
                if self.take_outcome(outcome, facts).is_err() {
                    report.failed += 1;
                }
                share.moved_on();
            }
            if !self.switch_off(ctx, &mut settings, &mut share, &mut report)
                || !self.build_recipe(settings.as_deref(), &mut share, &mut report)
                || !self.switch_on(ctx, &mut settings, &mut share, &mut report)
            {
                report.unfinished = true;
                self.board.wake();
            }
        }
        if sets_changed && let Some(service) = settings.as_deref_mut() {
            self.tell_sets(ctx, service.registry(), missed, &mut report);
            share.moved_on();
        }
        if facts_moved && let Some(service) = settings.as_deref() {
            self.tell_facts(ctx, service.registry(), &mut report);
            share.moved_on();
        }
        let registry = settings.as_deref().map(SettingsService::registry);
        if had_work
            && !report.unfinished
            && !self.serve_asked(ctx, registry, &mut share, &mut report)
        {
            report.unfinished = true;
            self.board.wake();
        }
        if self.settings_owed
            && let Some(service) = settings
        {
            self.settle_modules_off(service.registry_mut());
        }
        if threads_wait {
            self.sweep_threads(now);
        }
        report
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

    /// Measures the unit begun at `began` of the module at `place`, by one reading of the
    /// clock, where the next unit begins: past the share of one unit, it is said and counted.
    fn unit_done(&self, began: Nanos, who: &str, step: &str, share: &mut Share) -> bool {
        share.done_one = true;
        let ended = self.clock.now();
        share.last = ended;
        share.stale = false;
        let took = ended.saturating_since(began);
        let over = share.unit.is_some_and(|unit| took > unit);
        if over {
            self.board.counts.overran.fetch_add(1, Ordering::Relaxed);
            t3dd_journal::journal!(
                warn,
                "module",
                "module.service_overran: the {} of {} took {} ns at node S3, past the share of the lot",
                step,
                who,
                took.0
            );
        }
        over
    }

    /// The modules asked off stop, in the reverse order of the sort; a switch undone before
    /// this pass is said undone. Whether the pass may go on.
    fn switch_off(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        settings: &mut Option<&mut SettingsService>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        for place in (0..self.modules.len()).rev() {
            let Some(entry) = self.board.entries.get(place) else {
                continue;
            };
            let asked_on = entry.asked_on();
            match self.modules[place].phase {
                Phase::On(_) if !asked_on => {
                    let began = share.unit_start(&self.clock);
                    if !share.may_go(began) {
                        return false;
                    }
                    let cause = cause_of(entry.take_stop());
                    if let Some(left) =
                        self.stop_one(place, ctx, settings.as_deref_mut(), (cause, None))
                    {
                        report.stopped += 1;
                        report.left_over = report.left_over.with(left);
                    }
                    let who = self.modules[place].present.name.0;
                    if self.unit_done(began, who, "stop", share) {
                        report.overran += 1;
                    }
                }
                Phase::Prepared(_) | Phase::Blocked(_) if !asked_on => {
                    let cause = cause_of(entry.take_stop());
                    if let Some(service) = settings.as_deref() {
                        self.read_grace(service.registry());
                    }
                    let facts = facts_of(settings.as_deref());
                    self.fail_start(place, cause, codes::START_CANCELLED, facts);
                    share.moved_on();
                }
                Phase::Off if !asked_on && (entry.start_pending() || entry.stop_pending()) => {
                    // Asked on, then off, before this pass.
                    self.answer_switches_of_off(place, cause_of(0));
                }
                Phase::On(_) if asked_on && entry.stop_pending() => {
                    // Asked off, then on, before this pass: the switch-off is said cancelled,
                    // the switch-on said done, the module ran on.
                    let stopped = entry.take_stop();
                    let started = entry.take_start();
                    entry.set_byte(StateByte::On);
                    self.say_stop_cancelled(place, stopped);
                    self.say_without_record(place, RecordedState::On, cause_of(started), None);
                }
                _ => {}
            }
        }
        true
    }

    /// The modules asked on are prepared, or installed in the order of the sort. Whether the
    /// pass may go on.
    fn switch_on(
        &mut self,
        ctx: &mut ServiceContext<'_>,
        settings: &mut Option<&mut SettingsService>,
        share: &mut Share,
        report: &mut ServeReport,
    ) -> bool {
        let in_force = self.board.generation_in_force();
        let mut keep_awake = false;
        for place in 0..self.modules.len() {
            let Some(entry) = self.board.entries.get(place) else {
                continue;
            };
            if !entry.asked_on() {
                continue;
            }
            let mark = entry.mark();
            match self.modules[place].phase {
                Phase::Off => {
                    let facts = facts_of(settings.as_deref());
                    match self.waits_to_start(place, share.last) {
                        Some(Ok(awake)) => keep_awake |= awake,
                        Some(Err(code)) => {
                            self.fail_start(place, ChangeCause::Failure, code, facts);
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
                            if let Err(error) = posted {
                                t3dd_journal::journal!(
                                    warn,
                                    "module",
                                    "the module {} could not be prepared ({}): it stays off",
                                    self.modules[place].present.name.0,
                                    error.code.as_str()
                                );
                                self.fail_start(place, ChangeCause::Failure, error.code, facts);
                                report.failed += 1;
                            }
                        }
                    }
                }
                Phase::Prepared(_) if self.requirements_run(place) && in_force >= mark => {
                    let began = share.unit_start(&self.clock);
                    if !share.may_go(began) {
                        return false;
                    }
                    match self.install_one(place, ctx, settings.as_deref_mut()) {
                        Ok(()) => report.installed += 1,
                        Err(_) => report.failed += 1,
                    }
                    let who = self.modules[place].present.name.0;
                    if self.unit_done(began, who, "install", share) {
                        report.overran += 1;
                    }
                }
                Phase::Blocked(_) if self.take_service(place) => {
                    share.moved_on();
                    let facts = facts_of(settings.as_deref());
                    if let Err(error) = self.prepare_again(place, ctx, facts) {
                        t3dd_journal::journal!(
                            warn,
                            "module",
                            "the blocked module {} could not be prepared again ({}): it goes off",
                            self.modules[place].present.name.0,
                            error.code.as_str()
                        );
                        self.fail_start(place, ChangeCause::Failure, error.code, facts);
                        report.failed += 1;
                    }
                }
                Phase::Prepared(_) | Phase::Preparing | Phase::On(_) | Phase::Blocked(_) => {}
            }
        }
        if keep_awake {
            // A switch-on waits for a thread of an earlier life, whose end wakes nobody, or for
            // a lease that may never come back: one lot per period, bounded by the time of the
            // stop.
            self.board.wake();
        }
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
    fn waits_to_start(&mut self, place: usize, now: Nanos) -> Option<Result<bool, ErrorCode>> {
        let mut thread_alive = false;
        let mut past = false;
        for waiting in self.waiting.iter().filter(|waiting| waiting.place == place) {
            if waiting.watch.is_finished() {
                continue;
            }
            thread_alive = true;
            past |= waiting.outlived(now);
        }
        if thread_alive {
            return Some(if past {
                Err(codes::EARLIER_THREAD_ALIVE)
            } else {
                Ok(true)
            });
        }
        match self.offer_wait(place) {
            OfferWait::Nothing => {
                self.modules[place].held_since = None;
                return None;
            }
            // The module that makes an offer it takes is not prepared yet: the outcome of its
            // preparation wakes node S3.
            OfferWait::Supplier => return Some(Ok(false)),
            OfferWait::Lease => {}
        }
        let module = &mut self.modules[place];
        let since = *module.held_since.get_or_insert(now);
        let limit = since
            .0
            .saturating_add(module.stop_wait.0)
            .saturating_add(self.grace.0);
        Some(if now.0 > limit {
            module.held_since = None;
            Err(codes::OFFER_HELD)
        } else {
            Ok(true)
        })
    }

    /// Calls `serve` on each module running whose service was asked, its flag cleared just
    /// before: each call one unit of the share of the lot. Whether the pass may go on.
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
            let asked = self
                .board
                .entries
                .get(place)
                .is_some_and(|entry| entry.service_asked());
            if !asked {
                continue;
            }
            let began = share.unit_start(&self.clock);
            if !share.may_go(began) {
                return false;
            }
            if !self.take_service(place) {
                continue;
            }
            let Phase::On(running) = &mut self.modules[place].phase else {
                continue;
            };
            if caught(|| running.serve(ctx)).is_none() {
                report.failed += self.fail_running(place, ctx, registry, "serve");
            } else {
                report.served += 1;
            }
            let who = self.modules[place].present.name.0;
            if self.unit_done(began, who, "serve", share) {
                report.overran += 1;
            }
        }
        true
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
                let every = FieldBits::all(set.settings.len());
                self.tell_set(ctx, registry, (set, &every, values), Some(place), report);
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
        let found = self.modules.iter().position(|module| {
            module
                .declarations
                .setting_sets()
                .iter()
                .any(|&declared| core::ptr::eq(declared, set))
        });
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

    /// A recipe is due when a count of passes the last recipe was built with moved.
    fn check_passes(&mut self, registry: &SettingsRegistry) {
        let Some(base) = &self.base else {
            return;
        };
        let moved = base
            .settings
            .counts
            .iter()
            .any(|&(key, count)| count_of(registry, key) != Some(count));
        if moved {
            self.recipe_due = true;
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
    /// the same lot is skipped. Whether every module was trimmed.
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport, end: Option<Nanos>) -> bool {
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
                if caught(|| running.trim(scope, report)).is_none() {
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

    /// Stops every module running, in the reverse order of the sort, in the world of `ctx`, and
    /// drops what was prepared and not installed: the stop of the host. Every switch a command
    /// asked and the host had not played yet gets its answer, once: a switch-off asked is the
    /// cause of the end it says, `cause` otherwise; a switch-on asked is said cancelled. A
    /// module whose preparation runs ends as its outcome would have ended it, its life ended:
    /// its handles refuse, what it opened is closed and its threads still running are watched;
    /// the outcome of its preparation drops when it comes. Gives back what they left, which the
    /// host removed itself.
    pub fn stop_all(&mut self, ctx: &mut ServiceContext<'_>, cause: ChangeCause) -> LeftOver {
        let mut left_over = LeftOver::default();
        for place in (0..self.modules.len()).rev() {
            let Some(entry) = self.board.entries.get(place) else {
                continue;
            };
            match self.modules[place].phase {
                Phase::On(_) => {
                    // Asked off, then on again: the switch-on is cancelled by this stop.
                    let started = entry.start_pending().then(|| entry.take_start());
                    let ends = ended_by(entry.take_stop(), cause);
                    self.ask(place, false);
                    if let Some(started) = started {
                        self.say_start_failed(place, started, codes::START_CANCELLED);
                    }
                    if let Some(left) = self.stop_one(place, ctx, None, (ends, None)) {
                        left_over = left_over.with(left);
                    }
                }
                Phase::Prepared(_) | Phase::Blocked(_) => {
                    let ends = ended_by(entry.take_stop(), cause);
                    self.fail_start(place, ends, codes::START_CANCELLED, None);
                }
                Phase::Preparing => {
                    // No longer the preparation under way: its outcome drops when it comes, and
                    // what it would have said is said here.
                    self.end_unwanted_preparation(place, cause, None);
                }
                Phase::Off if entry.start_pending() || entry.stop_pending() => {
                    // Asked and never played — waiting for a thread or an offer of an earlier
                    // life, or asked since the last pass —: answered as a pass answers a switch
                    // undone, the demand down after.
                    self.answer_switches_of_off(place, cause);
                    self.ask(place, false);
                }
                Phase::Off => {}
            }
        }
        left_over
    }

    /// Answers the switches asked of the module at `place`, off, which it never played: a
    /// switch-on asked is said cancelled, a switch-off asked said done — the module had not
    /// run —, the end said with its cause, or `cause` for none. A switch-off alone — a module
    /// that went off since it was asked — says no switch-on.
    fn answer_switches_of_off(&mut self, place: usize, cause: ChangeCause) {
        let Some(entry) = self.board.entries.get(place) else {
            return;
        };
        let started = entry.start_pending().then(|| entry.take_start());
        let stopped = entry.take_stop();
        entry.set_byte(StateByte::Off);
        self.modules[place].starting = false;
        if let Some(started) = started {
            self.say_start_failed(place, started, codes::START_CANCELLED);
        }
        self.say_without_record(
            place,
            RecordedState::Off,
            ended_by(stopped, cause),
            started.map(|_| codes::START_CANCELLED),
        );
    }

    /// Asks the module at `place` on or off, as the host does itself.
    fn ask(&self, place: usize, on: bool) {
        if let Some(entry) = self.board.entries.get(place) {
            entry.ask(on);
            if on && entry.byte() == StateByte::Off {
                entry.set_byte(StateByte::Starting);
            }
        }
    }

    /// Whether every module the module at `place` requires runs.
    fn requirements_run(&self, place: usize) -> bool {
        self.board.entries.get(place).is_some_and(|entry| {
            entry.requires.iter().all(|&required| {
                self.modules
                    .get(required)
                    .is_some_and(|module| matches!(module.phase, Phase::On(_)))
            })
        })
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

    /// Posts the preparation of the module at `place`, with `inputs`: for a new life, or
    /// `again` for its living one, blocked. What it reads of the facts is noted as seen. A
    /// refusal is the error with its own code — the code of the scheduler for a job refused —:
    /// at the launch as while the host runs, the switch-on fails with it, whatever the length
    /// of its message.
    fn post(
        &mut self,
        place: usize,
        inputs: PrepareInputs,
        again: bool,
    ) -> Result<(), EngineError> {
        let name = self.modules[place].present.name;
        // A switch-on under way from here: refused or not, its end is said once.
        self.modules[place].starting = true;
        if !again {
            // A new life of the module: its handles carry its number, never given before.
            let Some(next) = next_life(self.lives) else {
                drop_caught(&self.board.counts, name, inputs);
                return Err(lives_exhausted(name));
            };
            self.lives = next;
            self.modules[place].instance = next;
            self.modules[place].cancelled = None;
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
        let offers = self.modules[place].declarations.offered().to_vec();
        let to_take = self.offers_to_take(place);
        let job = PrepareJob::new(
            (place, instance),
            self.modules[place].present,
            inputs.with_offers(offers, to_take),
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
        // A preparation may read its files: it blocks in the system.
        let traits = JobTraits {
            priority: t3dd_command::JobPriority::Normal,
            blocking: true,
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
                "module",
                "the preparation of the module {} took {} ns",
                name.0,
                took.0
            );
        }
        let asked_on = self
            .board
            .entries
            .get(place)
            .is_some_and(BoardEntry::asked_on);
        if !asked_on {
            // Asked off while it was prepared, or failed by the host meanwhile: what it
            // prepared, offered or kept drops here, and that end is said and recorded.
            drop_caught(&self.board.counts, name, (prepared, offered, blocked));
            self.end_unwanted_preparation(place, cause_of(0), facts);
            return Ok(true);
        }
        // Asked on again since a fall of this preparation: its switch-on is taken up again,
        // and the cause of its fall forgotten.
        module.cancelled = None;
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
                if core::mem::take(&mut module.was_blocked) {
                    // The state first, then the pair: a reader never sees it blocked by nothing.
                    if let Some(entry) = self.board.entries.get(place) {
                        entry.set_byte(StateByte::Starting);
                        entry.clear_blocked();
                    }
                    if let Some(commands) = &self.commands {
                        crate::commands::say_unblocked(commands, place);
                    }
                }
                Ok(true)
            }
            Err(_) if let Some(blocked) = blocked => {
                drop_caught(&self.board.counts, name, offered);
                // Its life stays: its handles, its outbox and its threads live on.
                module.phase = Phase::Blocked(blocked.keep);
                module.was_blocked = true;
                let mut invocation = 0;
                if let Some(entry) = self.board.entries.get(place) {
                    entry.set_blocked(blocked.name, blocked.head);
                    invocation = entry.start_invocation();
                }
                let reason = blocked.reason.to_string();
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "module.blocked: the module {} waits, blocked: it misses {} ({}); asked on by the invocation {}",
                    name.0,
                    blocked.capability,
                    reason.as_str(),
                    invocation
                );
                if let Some(commands) = &self.commands {
                    crate::commands::say_blocked(commands, place, blocked.head);
                }
                Ok(true)
            }
            Err(error) => {
                drop_caught(&self.board.counts, name, (offered, blocked));
                module.phase = Phase::Off;
                let failed = step_failed("prepare", name, &error);
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "the preparation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                self.fail_start(place, ChangeCause::Failure, error.code, facts);
                Err(failed)
            }
        }
    }

    /// Ends the preparation of the module at `place`, no longer wanted — asked off, failed by
    /// the host while it prepared, or the host stopping —: the module goes off, and what its
    /// outcome would have said is said. A fall kept for it is the end recorded: a switch-on asked
    /// since the fall — the fall took the one before — is said cancelled first, then the fall
    /// is recorded with its cause and its code, then a switch-off asked since is said done, the
    /// module never having run. Without a fall, the end is recorded with the cause of the
    /// switch-off asked, or `cause` for none, and the code of a switch-on cancelled.
    fn end_unwanted_preparation(
        &mut self,
        place: usize,
        cause: ChangeCause,
        facts: Option<&FactSet>,
    ) {
        let module = &mut self.modules[place];
        module.phase = Phase::Off;
        let fall = module.cancelled.take();
        let Some(entry) = self.board.entries.get(place) else {
            return;
        };
        let stopped = entry.take_stop();
        let Some((fall_cause, fall_code)) = fall else {
            self.fail_start(
                place,
                ended_by(stopped, cause),
                codes::START_CANCELLED,
                facts,
            );
            return;
        };
        if entry.start_pending() {
            let started = entry.take_start();
            self.say_start_failed(place, started, codes::START_CANCELLED);
        }
        self.fail_start(place, fall_cause, fall_code, facts);
        if stopped != 0 {
            self.say_without_record(place, RecordedState::Off, cause_of(stopped), None);
        }
    }

    /// The switch-on of the module at `place` fails, or is cancelled, with `code`: what it
    /// prepared or kept drops, its life ends — its handles refuse, what it opened is closed,
    /// its facts go absent —, it goes back off with `cause`, never left starting; its
    /// switch-on is said failed (`module.start_failed`) unless already said; and the modules
    /// that require it and wait go off with it (`module.requirement_failed`).
    pub(super) fn fail_start(
        &mut self,
        place: usize,
        cause: ChangeCause,
        code: ErrorCode,
        facts: Option<&FactSet>,
    ) {
        // The modules still to fail, in the room the declaration reserved: nothing allocated, at
        // a panic too. Each is there once at most: the dependents of a module come after it in
        // the order of the start and are pushed in that order, so the last pushed, taken first,
        // is never a requirement of one still waiting below it.
        let mut stack = core::mem::take(&mut self.failing);
        stack.clear();
        stack.push((place, code));
        while let Some((at, code)) = stack.pop() {
            let Some(module) = self.modules.get_mut(at) else {
                continue;
            };
            let preparing = matches!(module.phase, Phase::Preparing);
            let alive = !preparing
                && self
                    .board
                    .entries
                    .get(at)
                    .is_some_and(|entry| entry.lives(module.instance));
            if !preparing {
                // What it prepared or kept drops before its life ends.
                drop_caught(
                    &self.board.counts,
                    module.present.name,
                    core::mem::replace(&mut module.phase, Phase::Off),
                );
            }
            if preparing {
                // Its outcome, which comes later, is recorded with this cause and this code.
                module.cancelled = Some((cause, code));
            }
            // Said once: a switch-on posted, or asked by a command and not posted yet — one
            // that waits for a thread or an offer of an earlier life.
            let said = core::mem::take(&mut module.starting)
                || self
                    .board
                    .entries
                    .get(at)
                    .is_some_and(BoardEntry::start_pending);
            // Its switch-on asked is taken before the byte and the demand a command reads: a
            // command takes a module still asked on only once it reads the byte off or the
            // demand down, both written after this take and published by their release, so
            // what it writes comes after the take, which never takes its invocation. A module
            // a command switched off already may be taken at any time: its new switch-on may
            // be taken here and said failed while its demand comes back — a race of the
            // protocol of the switches, left to a word that holds the demand and the switches.
            let invocation = if said {
                self.board.entries.get(at).map_or(0, BoardEntry::take_start)
            } else {
                0
            };
            if !preparing && let Some(entry) = self.board.entries.get(at) {
                // Off before its life ends, which forgets what a blocked module missed: a
                // reader never sees it blocked by nothing.
                entry.set_byte(StateByte::Off);
            }
            self.ask(at, false);
            if !preparing && alive {
                self.end_life(at, facts);
            }
            if said {
                self.say_start_failed(at, invocation, code);
            }
            if !preparing {
                // It had not run: the state did not change.
                let said = ChangeSaid {
                    unchanged: true,
                    code: Some(code),
                };
                self.record_change(at, RecordedState::Off, cause, said);
            }
            if let Some(entry) = self.board.entries.get(at) {
                for &dependent in &entry.required_by {
                    let waits = self
                        .board
                        .entries
                        .get(dependent)
                        .is_some_and(BoardEntry::asked_on)
                        && !matches!(self.modules[dependent].phase, Phase::On(_));
                    if waits {
                        stack.push((dependent, codes::REQUIREMENT_FAILED));
                    }
                }
            }
        }
        self.failing = stack;
    }

    /// The code of a module running at `place` panicked in `step`: the modules running that
    /// require it stop first, in the reverse order of the sort (`module.requirement_failed`),
    /// those that wait for it fail; then it is dropped without its `stop` — its fields drop: a
    /// lease gives its offer back, a thread kept is asked by the close —, its resources are
    /// removed, its life ends, its facts go absent, and its stop is said with the cause
    /// `failure`. A module that requires it and whose own trim panicked is not stopped: it is
    /// torn down for its panic the same way. What it wrote in the world before it panicked
    /// stays. The engine goes on. The panics torn down: it, and those dependents.
    fn fail_running(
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
            "module",
            "module.panicked: the {} of the module {} panicked: it goes off, with the modules that require it",
            step,
            name.0
        );
        self.mark_dependents(place);
        let mut torn = 1;
        for dependent in (place + 1..self.modules.len()).rev() {
            if !self.dependents.get(dependent).copied().unwrap_or(false) {
                continue;
            }
            if matches!(self.modules[dependent].phase, Phase::On(_))
                && core::mem::take(&mut self.modules[dependent].trim_panicked)
            {
                // Its trim panicked in the same trim: never stopped on what the panic left.
                t3dd_journal::journal!(
                    error,
                    "module",
                    "module.panicked: the trim of the module {} panicked: it goes off, its requirement {} failed too",
                    self.modules[dependent].present.name.0,
                    name.0
                );
                self.drop_panicked(dependent, ctx, facts);
                torn += 1;
            } else if matches!(self.modules[dependent].phase, Phase::On(_)) {
                t3dd_journal::journal!(
                    warn,
                    "module",
                    "module.requirement_failed: the module {} stops, its requirement {} failed",
                    self.modules[dependent].present.name.0,
                    name.0
                );
                self.ask(dependent, false);
                self.stop_one(
                    dependent,
                    ctx,
                    None,
                    (ChangeCause::Failure, Some(codes::REQUIREMENT_FAILED)),
                );
            } else if self
                .board
                .entries
                .get(dependent)
                .is_some_and(BoardEntry::asked_on)
            {
                self.fail_start(
                    dependent,
                    ChangeCause::Failure,
                    codes::REQUIREMENT_FAILED,
                    facts,
                );
            }
        }
        self.drop_panicked(place, ctx, facts);
        torn
    }

    /// Drops the module running at `place`, whose code panicked, without its `stop`: its fields
    /// drop — a lease gives its offer back, a thread kept is asked by the close —, its
    /// resources are removed, its life ends, its facts go absent, and its stop is said with the
    /// cause `failure` and the code of a panic.
    fn drop_panicked(
        &mut self,
        place: usize,
        ctx: &mut ServiceContext<'_>,
        facts: Option<&FactSet>,
    ) {
        let module = &mut self.modules[place];
        module.presence.set_absent();
        module.trim_panicked = false;
        // Its fields drop here, caught as well.
        drop_caught(
            &self.board.counts,
            module.present.name,
            core::mem::replace(&mut module.phase, Phase::Off),
        );
        let _ = self.modules[place].record.clear_left_over(ctx.world);
        self.ask(place, false);
        self.end_life(place, facts);
        // Switched off in the registry of the settings by the end of this pass.
        self.settings_owed = true;
        self.want_another_set();
        let said = ChangeSaid {
            unchanged: false,
            code: Some(codes::PANICKED),
        };
        self.record_change(place, RecordedState::Off, ChangeCause::Failure, said);
    }

    /// A failure took modules out of the set wanted: the generation wanted rises, and node S3
    /// is woken, so that the recipe of the set left is built at its next pass even when this
    /// one built its recipe already.
    fn want_another_set(&self) {
        self.board.raise_wanted();
        self.board.wake();
    }

    /// Marks in `dependents` each module that requires the module at `place`, at any depth: one
    /// walk of the links `required_by`, each module visited once, in the room the declaration
    /// reserved for every module. Nothing allocated, at a panic only.
    pub(super) fn mark_dependents(&mut self, place: usize) {
        self.dependents.fill(false);
        self.to_visit.clear();
        self.to_visit.push(place);
        while let Some(at) = self.to_visit.pop() {
            let Some(entry) = self.board.entries.get(at) else {
                continue;
            };
            for &dependent in &entry.required_by {
                if let Some(seen) = self.dependents.get_mut(dependent)
                    && !*seen
                {
                    *seen = true;
                    self.to_visit.push(dependent);
                }
            }
        }
    }

    /// Cancels every switch-on the failed launch began, in the reverse order of the sort, as
    /// stops go: each module prepared and not installed, or blocked, says its own cancellation
    /// (`module.start_failed`, `module.start_cancelled`, the cause « start of the host »), what
    /// it prepared or kept drops caught, its life ends; never a requirement that fell before it.
    fn drop_prepared(&mut self) {
        for place in (0..self.modules.len()).rev() {
            if matches!(
                self.modules[place].phase,
                Phase::Prepared(_) | Phase::Blocked(_)
            ) {
                self.fail_start(place, ChangeCause::HostStart, codes::START_CANCELLED, None);
            }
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
    ) -> Result<(), EngineError> {
        let module = &mut self.modules[place];
        let Phase::Prepared(prepared) = core::mem::replace(&mut module.phase, Phase::Off) else {
            return Ok(());
        };
        let name = module.present.name;
        let mut output = StartOutput::new();
        let installed = match caught(|| prepared.install(ctx, &mut output)) {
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
                    "module",
                    "the installation of the module {} failed ({}): it stays off",
                    name.0,
                    error.code.as_str()
                );
                // The prepared value is gone; its life ends with the failure.
                self.fail_start(place, ChangeCause::Failure, error.code, facts);
                self.want_another_set();
                return Err(failed);
            }
        };
        let module = &mut self.modules[place];
        module.record = output;
        module.presence.set_present();
        module.phase = Phase::On(running);
        module.starting = false;
        if let Some(service) = settings.as_deref_mut() {
            service.registry_mut().set_module_on(name, true);
        }
        let started = self
            .board
            .entries
            .get(place)
            .map_or(0, BoardEntry::take_start);
        let cancelled_stop = self
            .board
            .entries
            .get(place)
            .filter(|entry| entry.stop_pending())
            .map(BoardEntry::take_stop);
        self.record_change(
            place,
            RecordedState::On,
            cause_of(started),
            ChangeSaid::default(),
        );
        if let Some(stopped) = cancelled_stop {
            self.say_stop_cancelled(place, stopped);
        }
        if let Some(service) = settings.as_deref() {
            self.read_stop_wait(place, service.registry());
        }
        let registry = settings.as_deref().map(SettingsService::registry);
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
            let every = FieldBits::all(set.settings.len());
            let Phase::On(running) = &mut self.modules[place].phase else {
                return Ok(());
            };
            if caught(|| running.settings_changed(set, &every, values, ctx)).is_none() {
                self.fail_running(place, ctx, registry, "settings_changed");
                return Err(step_failed("settings_changed", name, &panicked(name)));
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

    /// Takes `module.thread_stop_grace_ms` from `values`, the set of the settings of the host.
    fn take_grace(&mut self, values: &dyn t3dd_settings::SettingSetValue) {
        if let Some(own) = t3dd_reflect::value_as::<ModuleStateSettings>(values) {
            self.grace = millis(u64::from(own.thread_stop_grace_ms));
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
            module.stop_wait = millis(*ms);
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
        (cause, code): (ChangeCause, Option<ErrorCode>),
    ) -> Option<LeftOver> {
        let module = &mut self.modules[place];
        let name = module.present.name;
        module.presence.set_absent();
        // Stopped, it is not torn down for a panic of its trim as well.
        module.trim_panicked = false;
        let Phase::On(running) = core::mem::replace(&mut module.phase, Phase::Off) else {
            return None;
        };
        let panicked = {
            let mut stop = StopContext::new(ctx.track, ctx.world, &mut module.record);
            caught(|| running.stop(&mut stop)).is_none()
        };
        if panicked {
            t3dd_journal::journal!(
                error,
                "module",
                "module.panicked: the stop of the module {} panicked: it counts as stopped",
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
        say_left_over(name, left);
        if let Some(commands) = &self.commands {
            crate::commands::say_left_over(commands, place, name, left);
        }
        let (cause, code) = if panicked {
            (ChangeCause::Failure, Some(codes::PANICKED))
        } else {
            (cause, code)
        };
        let said = ChangeSaid {
            unchanged: false,
            code,
        };
        self.record_change(place, RecordedState::Off, cause, said);
        Some(left)
    }
}

impl ModuleHost {
    /// Fills `recipe` from the set wanted: its generation, the modules in it, the mode of
    /// authority waited, the target of the launch, and the counts of passes read in `registry`
    /// when it is given. Notes it as the last recipe built.
    fn fill(&mut self, recipe: &mut GraphRecipe, registry: Option<&SettingsRegistry>) {
        let generation = self.board.wanted_generation();
        recipe.generation = generation;
        for (place, included) in recipe.included.iter_mut().enumerate() {
            *included = self.in_set(place);
        }
        recipe.authority = self.board.authority_waited();
        if let Some(base) = &mut self.base {
            if let Some(registry) = registry {
                base.settings.counts.clear();
                for (part, _) in self
                    .parts
                    .iter()
                    .zip(&recipe.included)
                    .filter(|(_, included)| **included)
                {
                    for system in &part.systems {
                        let Ok(Some(key)) = system.decl.passes_setting(&base.settings.index) else {
                            continue;
                        };
                        let known = base.settings.counts.iter().any(|(held, _)| *held == key);
                        if !known && let Some(count) = count_of(registry, key) {
                            base.settings.counts.push((key, count));
                        }
                    }
                }
            }
            recipe.target.world = base.world;
            recipe.target.types = Arc::clone(&base.types);
            recipe.target.authority = base.authority;
            recipe.target.settings.index = Arc::clone(&base.settings.index);
            recipe.target.settings.counts.clear();
            recipe
                .target
                .settings
                .counts
                .extend_from_slice(&base.settings.counts);
        }
        self.built = generation;
        self.in_flight = Some(generation);
        self.built_set.copy_from_slice(&recipe.included);
        self.built_authority = recipe.authority;
        self.recipe_due = false;
        self.board
            .counts
            .recipe_generation
            .store(generation, Ordering::Release);
    }

    /// Whether the module at `place` is in the set wanted and shapes the graphs.
    fn in_set(&self, place: usize) -> bool {
        self.board
            .entries
            .get(place)
            .is_some_and(BoardEntry::asked_on)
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
        if self.base.is_none() {
            return true;
        }
        let wanted = self.board.wanted_generation();
        let authority = self.board.authority_waited();
        if !(wanted > self.built || authority != self.built_authority || self.recipe_due) {
            return true;
        }
        // A recipe still in flight — built, neither in force nor refused yet — may carry another
        // set: the graphs it brings would come in force after the shortcut, so the shortcut
        // waits.
        let nothing_in_flight = self.in_flight.is_none();
        let same =
            (0..self.modules.len()).all(|place| self.in_set(place) == self.in_force_set[place]);
        if nothing_in_flight && same && !self.recipe_due && authority == self.built_authority {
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
        let Some(mut recipe) = self
            .spare
            .take()
            .or_else(|| self.board.recipe_back())
            .or_else(|| self.board.await_recipe())
        else {
            // Both recipes are out: the one given back wakes node S3.
            return true;
        };
        self.fill(&mut recipe, settings.map(SettingsService::registry));
        if let Some(older) = self.board.post_recipe(recipe) {
            self.spare = Some(older);
        }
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
        module
            .declarations
            .taken()
            .iter()
            .zip(&module.suppliers)
            .map(|(&(from, name), &offer)| OfferToTake {
                from,
                name,
                place: self.offer_place(offer).cloned(),
            })
            .collect()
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
            u32::try_from(self.waiting.len()).unwrap_or(u32::MAX),
            Ordering::Release,
        );
    }

    /// Says the switch-on of the module at `place`, by `invocation`, failed with `code`:
    /// `module.start_failed`.
    fn say_start_failed(&self, place: usize, invocation: u64, code: ErrorCode) {
        if let (Some(commands), Some(module)) = (&self.commands, self.modules.get(place)) {
            crate::commands::say_start_failed(
                commands,
                place,
                module.present.name,
                invocation,
                code,
            );
        }
    }

    /// Says the switch-off of the module at `place`, by `invocation`, was cancelled:
    /// `module.stop_cancelled`.
    fn say_stop_cancelled(&self, place: usize, invocation: u64) {
        if let (Some(commands), Some(module)) = (&self.commands, self.modules.get(place)) {
            crate::commands::say_stop_cancelled(commands, place, module.present.name, invocation);
        }
    }

    /// Says `state` of the module at `place` for `cause` — the invocation it carries —, with
    /// `code`, without a change recorded: the end of a switch undone, the module as it was, its
    /// state unchanged.
    fn say_without_record(
        &self,
        place: usize,
        state: RecordedState,
        cause: ChangeCause,
        code: Option<ErrorCode>,
    ) {
        if let (Some(commands), Some(module)) = (&self.commands, self.modules.get(place)) {
            let change = ModuleChange {
                place: u32::try_from(place).unwrap_or(u32::MAX),
                state,
                cause,
                at: self.clock.now(),
            };
            let said = ChangeSaid {
                unchanged: true,
                code,
            };
            crate::commands::say_change(commands, module.present.name, &change, said);
        }
    }
}

/// The facts of the registry of `settings`, when it is lent.
fn facts_of(settings: Option<&SettingsService>) -> Option<&FactSet> {
    settings.map(|service| service.registry().facts())
}

/// The count of passes of the setting `key` in `registry`, its common value.
fn count_of(registry: &SettingsRegistry, key: t3dd_settings::SettingKey) -> Option<u32> {
    match registry.effective(key, Address::Common) {
        Some(SettingValue::Unsigned(count)) => u32::try_from(*count).ok(),
        _ => None,
    }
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

/// The cause of a change asked by `invocation`: a command, or the start of the host for none.
fn cause_of(invocation: u64) -> ChangeCause {
    ended_by(invocation, ChangeCause::HostStart)
}

/// The cause of an end: the switch-off `stopped` asked, or `otherwise` when none was.
fn ended_by(stopped: u64, otherwise: ChangeCause) -> ChangeCause {
    if stopped == 0 {
        otherwise
    } else {
        ChangeCause::Command {
            invocation: stopped,
        }
    }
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
            "module",
            "module.stop_left_over: the module {} left {} {} after its stop; the host removed them",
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
}
