//! The host of the modules of a program (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md` §3.6, §3.7): the modules
//! present in the order of the start, their declarations merged, their flags of presence,
//! their states and history, and their steps.
//!
//! - **Built once**, at the start of the program (`ModuleHost::declare`): the order, then the
//!   `declare` of each module in that order, a name declared by two modules refused with both
//!   named, a flag of presence per module made absent, kept for the life of the host.
//! - **Prepared in the background** (`ModuleHost::prepare_all` at the start, node S3 later):
//!   the modules of one rank at once, each giving back its own prepared value; none sees
//!   another's.
//! - **Installed, stopped, told at node S3** (`ModuleHost::serve`): stops in the reverse order;
//!   a module asked on is installed, in the order of the sort, once prepared, once what it
//!   requires runs, and once the graphs in force carry its generation; then the sets of
//!   settings that changed, the facts it reads that changed, and the service it asked. The flag
//!   of presence of a module is set present when its installation succeeds, absent at the start
//!   of its stop. The recipe of the graphs of a new set of modules is built there too, and the
//!   values that wait for the reload of a target of a module are told and said there
//!   (`module_reload`).
//! - **Trimmed at node S5** (`ModuleHost::trim`), a module whose flag says absent skipped.

mod board;
mod graph_reload;
mod history;
mod module_reload;
mod prepare_job;
mod reads;
mod recipe;
mod serve;
mod switch_outcomes;
mod switch_queue;
mod switch_rules;
mod waiting;
mod worlds;

use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, OnceLock};

use t3dd_base::{
    EngineError, KnownModule, ModuleName, MonotonicClock, NanoDuration, Nanos, TrackId,
};
use t3dd_collections::{BoundedQueue, FastMap, SequencedRing, WORD_BITS};
use t3dd_command::{Capabilities, Registry};
use t3dd_ecs::{AuthorityCheck, FrozenTypes, TypeRegistry};
use t3dd_frame::step::StepSystem;
use t3dd_settings::{DeclaredKey, FieldBits, SettingKey, SettingsRegistry};
use t3dd_tasks::{JobSpawner, ModulePresence, TaskOpener, ThreadWatch};

pub(crate) use board::{
    BoardEntry, StateByte, SwitchFound, admin_refused, authority_name, blocked_refused, list_busy,
    required_refused,
};
pub use board::{ModuleBoard, ModuleDemand, Switch, SwitchDeposit, SwitchSense};
pub use history::{ChangeCause, ModuleChange, RecordedState};
pub use recipe::{GraphRecipe, RecipeId};
pub(crate) use serve::drop_caught;
pub use serve::{ServeLent, ServeReport};
pub(crate) use switch_outcomes::{Direction, SwitchDecision};
pub use switch_outcomes::{OutcomeRecord, SwitchOutcome};

use crate::codes;
use crate::contract::{PreparedModule, PresentModule, RunningModule};
use crate::declarations::{ModuleDeclarations, declared_twice, declared_twice_by};
use crate::loading::{HostLoading, LoadingRelay};
use crate::offer::OfferPlace;
use crate::order::place;
use crate::output::{LeftOver, StartOutput};
use crate::prepare::{OfferList, OfferToTake, PrepareInputs};
use board::{BackgroundValues, DeclaredNames, SwitchBoard};
use prepare_job::{ModuleShelf, Outcomes};
use reads::FactReads;
use recipe::RecipePart;
use switch_outcomes::{OutcomeRing, ReasonTable, ring_capacity};
use switch_queue::{Hardware, MOST_PLACES, SwitchQueue};
use switch_rules::{Act, Effects, RuleCodes, SwitchRules};
use waiting::Waiting;

/// The values the host runs with, resolved by the registry of the settings and handed by the
/// facade: `module.history_records`, `module.install_budget_fraction`,
/// `engine.module_prepare_warn_ms`, `task.max_dedicated_threads`,
/// `module.switch_requests_per_module`, `module.switch_outcomes_kept`,
/// `module.blocked_reasons_kept`, `module.background_per_module`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ModuleHostValues {
    /// The changes of state the history keeps.
    pub history_records: NonZeroUsize,
    /// The share of the service lot node S3 takes for its stops, installations and settings.
    pub install_budget_fraction: f64,
    /// Past this duration, a preparation is said slow in the journal; nothing is stopped.
    pub prepare_warn: NanoDuration,
    /// The dedicated threads the scheduler may hold at once: the most threads of stopped
    /// modules the host watches, for which it reserves its room.
    pub max_dedicated_threads: usize,
    /// The most switches of one sense that wait on one module: the reserve of the places holds
    /// twice this many per module present, plus one per module. Read when the host is born.
    pub switch_requests_per_module: u32,
    /// The records the ring of the outcomes keeps, at least two whole outcomes. Read when the
    /// host is born.
    pub switch_outcomes_kept: NonZeroUsize,
    /// The distinct reasons of a block the table keeps for the life of the process. Read when
    /// the host is born.
    pub blocked_reasons_kept: usize,
    /// The works of the background a module holds at once, posted and not taken back yet
    /// (`module.background_per_module`, declared by the facade): the cases of the shelf of a
    /// module. Read when the host is born.
    pub background_per_module: NonZeroUsize,
}

/// Where the settings of the core of the engine are applied when the host has tracks: node S3
/// is the one taker of the sets a pass changed, and tells this sink first, then the modules.
/// The facade plugs its application of the settings of the core here.
pub trait CoreSettingsSink: Send {
    /// The sets of ranks `sets` changed, read in `registry`: a value, or where one comes from
    /// alone; the ranks are the word, the changed bits may be those of a later pass. Writes of
    /// values only. What may make a thread or take the locks of the scheduler is handed to the facade, out of the lot.
    fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry);

    /// The facts of `registry` moved (their generation changed): called by node S3 before the
    /// modules are told, even when no module reads a fact. Nothing by default.
    fn facts_moved(&mut self, registry: &SettingsRegistry) {
        let _ = registry;
    }
}

/// Where a module is in its steps.
enum Phase {
    /// Off: nothing prepared, nothing installed.
    Off,
    /// Its preparation runs in the background.
    Preparing,
    /// Prepared, waiting for its installation.
    Prepared(Box<dyn PreparedModule>),
    /// Installed and running.
    On(Box<dyn RunningModule>),
    /// Its preparation said it blocked: its life stays, with what it kept, until a thread of
    /// it asks its service.
    Blocked(Option<Box<dyn core::any::Any + Send>>),
}

/// One module present, as the host keeps it.
struct Hosted {
    present: &'static PresentModule,
    declarations: ModuleDeclarations,
    /// The fields of each of its sets of settings, every one marked, in the order of
    /// `ModuleDeclarations::setting_sets`: made once at the declaration, lent to each notice
    /// that tells a set whole (its installation, a pass missed), which allocates none.
    every_field: Vec<FieldBits>,
    presence: ModulePresence,
    phase: Phase,
    /// What its installation registered, emptied by its stop.
    record: StartOutput,
    /// The time its threads may take to end after its stop, read for the living life from the
    /// setting it names (`stop_wait`), and the key of that setting once found.
    stop_wait: NanoDuration,
    stop_wait_key: Option<SettingKey>,
    /// Since when its preparation waits for an offer a lease of an earlier life still holds.
    held_since: Option<Nanos>,
    /// Whether its trim panicked: node S3, which has the world, takes it off at its next pass.
    trim_panicked: bool,
    /// The number of its current or last life: 0 before its first switch-on.
    instance: u32,
    /// The places of the offers its living life made, each at the rank of its offer in
    /// `ModuleDeclarations::offered`, held from the outcome of its preparation until the life
    /// ends.
    offered: Vec<Option<Arc<OfferPlace>>>,
    /// Whether its living life was blocked: its next success is said unblocked.
    was_blocked: bool,
    /// Whether it waits blocked for a fact it needs (`PresentModule::needs`): a change of the
    /// facts that gives them all asks its preparation again.
    blocked_on_need: bool,
    /// The module that makes each offer it takes, and the rank of that offer among those it
    /// declares, in the order of `ModuleDeclarations::taken`, resolved at the declaration:
    /// node S3 reads them without a search. `usize::MAX` for none, which the check of the
    /// offers refuses.
    suppliers: Vec<SupplierOffer>,
    /// The offers it declares, in the order declared, each with whether a module present takes
    /// it, switched on or not, made at the merge of the declarations; `None` when it offers
    /// nothing. Lent to each of its preparations by `ModuleHost::lend_offers`
    /// (`PrepareContext::offer`, `PrepareContext::offer_taken`).
    offer_list: Option<OfferList>,
    /// The instant its living life wants to be served again without a request, as its last
    /// `serve` gave it (`RunningModule::service_due`): cleared at node S3 once passed, before
    /// the `serve` it causes, and when the value of its life running falls.
    due: Option<Nanos>,
    /// The life whose due given already passed was said in the journal: once per life.
    past_due_said: u32,
    /// Whether the end of a life left a case of its works of the background that a list or a
    /// cancel held: the ends of every life but the living one are tried again at the next pass
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3).
    works_left: bool,
}

/// What the host took of the request of one place of the reserve: the use of the place, the word
/// of the request, and the word of the source of its invocation.
#[derive(Clone, Copy, Default, Debug)]
struct TakenPlace {
    count: u64,
    request: u64,
    source: u64,
}

/// An offer a module takes: the place of the module that makes it, and the rank of the offer
/// among those that module declares.
type SupplierOffer = (usize, usize);

/// Which module declares the set of one rank of the registry of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SetOwner {
    /// Not looked for yet: no pass changed that rank.
    Unread,
    /// No module present declares it: a set of the engine.
    Nobody,
    /// The module at that place.
    Module(usize),
}

/// The host of the modules of a program.
pub struct ModuleHost {
    modules: Vec<Hosted>,
    board: Arc<ModuleBoard>,
    outcomes: Arc<Outcomes>,
    history: SequencedRing<ModuleChange>,
    pub(crate) values: ModuleHostValues,
    clock: MonotonicClock,
    /// What posts the preparations, given at the start.
    spawner: Option<JobSpawner>,
    /// What opens, for each module, its threads and timers, given at the start.
    opener: Option<TaskOpener>,
    /// The frozen registry of the commands, once attached: what a preparation reads, and where
    /// the changes of state are said.
    commands: Option<Arc<Registry>>,
    /// The last number given to a life of a module: each switch-on takes the next.
    lives: u32,
    /// What each module brings to a recipe of graphs, made at the declaration.
    parts: Arc<[RecipePart]>,
    /// The recipe node S3 fills next, when it is home, for any world; the generation of the last
    /// recipe of the main world built, its set and its mode; the set of the graphs in force; the
    /// recipe of the main world in flight — built, and neither in force nor refused yet.
    spare: Option<GraphRecipe>,
    built: u64,
    built_set: Vec<bool>,
    built_authority: Option<AuthorityCheck>,
    in_force_set: Vec<bool>,
    /// The identity of the last recipe built, beside its generation, set and mode: only its
    /// graphs make them those in force (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
    built_id: RecipeId,
    in_flight: Option<RecipeId>,
    /// A `Reloaded` was said at the last pass of node S3 (`graph_reload`): the ends of the waits
    /// of the common values it made ask nothing.
    reload_said: bool,
    /// The track of the main world, as node S3 is lent it: a world other than the main one is
    /// never held on it.
    main_track: Option<TrackId>,
    /// One more at each world held or let go (`worlds_version`).
    worlds_version: u64,
    /// The worlds whose graph of steps the host builds, the main one first once the recipe of
    /// the launch is made, then the others in the order they were held (`worlds`).
    worlds: Vec<worlds::HeldWorld>,
    /// The recipes filled so far: the identity of the next is one more (`RecipeId`).
    recipes_filled: u64,
    /// The recipe whose refusal without a module was said, so that it is said once.
    failed_said: Option<RecipeId>,
    /// The application of the settings of the core.
    sink: Option<Box<dyn CoreSettingsSink>>,
    /// The ranks of the sets a pass changed, copied before the registry is read: reserved for
    /// every set of the registry at the recipe of the launch.
    ranks: Vec<usize>,
    /// The module that declares the set of each rank of the registry of the settings, found
    /// at the first change of that rank: reserved for every set at the recipe of the launch.
    set_owner: Vec<SetOwner>,
    /// The facts the modules read, and what the host last saw of them.
    reads: FactReads,
    /// The threads of the modules stopped that still run, watched until they end or outlive
    /// the time their module gives them; and the vector the scheduler fills at a stop.
    waiting: Vec<Waiting>,
    still_running: Vec<ThreadWatch>,
    /// The decider of the switches, and the buffers each of its entries fills, made at birth.
    rules: SwitchRules,
    effects: Effects,
    /// The acts one entry of the decider asks, copied out of its buffers before they are done:
    /// one place per module, made at birth.
    acts: Vec<Act>,
    /// The use and the word of the request each place of the reserve holds, as the host took
    /// it: one pair per place, made at birth.
    taken: Vec<TakenPlace>,
    /// The writing end of the ring of the outcomes.
    ring: OutcomeRing,
    /// The heads of the codes the host says, hashed once at birth.
    heads: RuleCodes,
    /// What the stops an entry of the decider asks left, which `stop_all` gives back.
    left_by_acts: LeftOver,
    /// The modules torn down for a panic by the acts of the decider, which `fail_running`
    /// counts.
    torn_by_acts: u32,
    /// `module.thread_stop_grace_ms` in force.
    grace: NanoDuration,
    /// Where the trim of the modules goes on: the place of the next module to trim.
    trim_cursor: usize,
    /// Whether the host was lent to a lot: the recipe of the launch is refused from then on, and
    /// the first pass, which puts off no stop, recipe, installation nor service asked, is over.
    lent_once: bool,
    /// Whether a module went off where the registry of the settings was not lent — a panic,
    /// a stop of the host —: the next pass that has it switches every module not running off
    /// there.
    settings_owed: bool,
    /// Whether a module present needs a fact to run: only then does a change of the facts look
    /// at the modules blocked.
    any_needs: bool,
    /// The values the program of the host offered at its launch, each in its place, held as
    /// long as the host: a lease taken by a module comes back here.
    host_offers: Vec<(&'static str, Arc<OfferPlace>)>,
    /// The nearest of the dues of the modules running (`Hosted::due`), made again once per pass
    /// of node S3 that changed one, at its end, and at the end of the stop of the host.
    nearest_due: Option<Nanos>,
    /// Whether a due of a module changed since the nearest was made.
    dues_changed: bool,
    /// The instant a switch-on that waits for a thread of an earlier life or for an offer held
    /// is looked at again (`module.start_wait_look_us`, or sooner when the thread or the offer
    /// passes its time): part of `service_due`; `None` while no switch-on waits so.
    wait_due: Option<Nanos>,
    /// The nominal step of the main track, given by node S3 before each pass
    /// (`set_main_step`): the default of the gap of a due passed and of the look at a wait.
    main_step: Option<NanoDuration>,
    /// `module.service_min_gap_us` in force; `None`: one nominal step of the main track.
    min_gap: Option<NanoDuration>,
    /// `module.start_wait_look_us` in force; `None`: one nominal step of the main track.
    wait_look: Option<NanoDuration>,
    /// What the host keeps of the window of loading: its relay, the first window armed, the last
    /// window said open, the instant past which the window open is said late
    /// (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`).
    loading: HostLoading,
}

impl core::fmt::Debug for ModuleHost {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModuleHost")
            .field("board", &self.board)
            .field("values", &self.values)
            .finish_non_exhaustive()
    }
}

impl Drop for ModuleHost {
    /// The recipes of the graphs the board holds drop with the host: each holds the board, which
    /// would otherwise hold itself alive. Then, in one order: the queue of the switches closes,
    /// and each request deposited is answered `module.host_stopped`, nothing applied; then,
    /// module by module in the reverse order of the sort, as every teardown goes, what it made
    /// — the value of its life, its offers, then the value it kept for the host, taken out of
    /// the lock of its cell — drops caught, a module before what it requires: a drop that
    /// panics never leaves the host as it goes, during another panic too; its state is
    /// published off and the switches waiting on it answered. The outcomes not taken drop
    /// caught with their queue.
    fn drop(&mut self) {
        self.board.close_recipes();
        self.drop_all();
    }
}

impl ModuleHost {
    /// The host of the modules `present`: placed in the order of the start, each declared in
    /// that order, with the directory of every module of the engine.
    ///
    /// # Errors
    ///
    /// A module given twice in `present` (`module.declared_twice`); a requirement unknown or in a
    /// loop (`module.requires_unknown`, `module.requires_cycle`); a `declare` that failed
    /// (`module.step_failed`, the module and its code named); a name declared by two modules
    /// (`module.declared_twice`, both named), or an error code or an offer declared twice by one
    /// module (`module.declared_twice`); an offer taken twice (`module.offer_taken_twice`); two
    /// takers of one depot of loading (`module.declared_twice`); depots of loading that close a
    /// loop (`module.loading_depot_loop`, the modules of the loop named).
    pub fn declare(
        present: &[&'static PresentModule],
        directory: &'static [KnownModule],
        values: ModuleHostValues,
        clock: MonotonicClock,
    ) -> Result<Self, EngineError> {
        let placed = place(present)?;
        let count = placed.len();
        // The reserve: twice the bound per module present, which the commands take, plus one
        // place per module for the reopening the host poses itself, kept out of their reach;
        // none without a module. Refused before the code of any module runs.
        let bound = values.switch_requests_per_module;
        let places = count
            .saturating_mul(RESERVE_HALVES)
            .saturating_mul(usize::try_from(bound).unwrap_or(usize::MAX))
            .saturating_add(count);
        if places > MOST_PLACES {
            return Err(reserve_too_large(count, bound));
        }
        let mut modules = Vec::with_capacity(count);
        for module in &placed {
            let declarations = module
                .present
                .module
                .declare()
                .map_err(|error| step_failed("declare", module.present.name, &error))?;
            // One place per offer it declares, made here.
            let offered = vec![None; declarations.offered().len()];
            let every_field = declarations
                .setting_sets()
                .iter()
                .map(|set| FieldBits::all(set.settings.len()))
                .collect();
            modules.push(Hosted {
                present: module.present,
                declarations,
                every_field,
                presence: ModulePresence::new_absent(),
                phase: Phase::Off,
                record: StartOutput::new(),
                stop_wait: NanoDuration(0),
                stop_wait_key: None,
                held_since: None,
                trim_panicked: false,
                instance: 0,
                offered,
                was_blocked: false,
                blocked_on_need: false,
                suppliers: Vec::new(),
                offer_list: None,
                due: None,
                past_due_said: 0,
                works_left: false,
            });
        }
        check_names(&modules)?;
        check_depot_loops(&modules)?;
        check_offers(&modules)?;
        let suppliers: Vec<Vec<SupplierOffer>> = modules
            .iter()
            .map(|module| {
                module
                    .declarations
                    .taken()
                    .iter()
                    .map(|&(from, name)| {
                        let supplier = modules
                            .iter()
                            .position(|supplier| supplier.present.name.0 == from);
                        let rank = supplier.and_then(|at| {
                            modules[at]
                                .declarations
                                .offered()
                                .iter()
                                .position(|offered| *offered == name)
                        });
                        (supplier.unwrap_or(usize::MAX), rank.unwrap_or(usize::MAX))
                    })
                    .collect()
            })
            .collect();
        for (module, suppliers) in modules.iter_mut().zip(suppliers) {
            module.suppliers = suppliers;
        }
        let offer_lists = offer_lists_of(&modules);
        for (module, list) in modules.iter_mut().zip(offer_lists) {
            module.offer_list = list;
        }
        let parts: Arc<[RecipePart]> = modules
            .iter()
            .map(|module| RecipePart {
                systems: module
                    .declarations
                    .systems()
                    .iter()
                    .map(|&decl| StepSystem {
                        decl,
                        presence: Some(module.presence.clone()),
                    })
                    .collect(),
                families: module.declarations.families().to_vec(),
            })
            .collect();
        let reads = FactReads::of(
            modules
                .iter()
                .map(|module| module.declarations.read_facts()),
        );
        let history = SequencedRing::new(values.history_records);
        let links: Vec<(Vec<usize>, Vec<usize>)> = placed
            .iter()
            .enumerate()
            .map(|(at, module)| {
                let required_by = placed
                    .iter()
                    .enumerate()
                    .filter(|(_, other)| other.requires.contains(&at))
                    .map(|(other, _)| other)
                    .collect();
                (module.requires.clone(), required_by)
            })
            .collect();
        let needs_admin: Vec<bool> = placed
            .iter()
            .map(|module| module.present.switch_needs_admin)
            .collect();
        let entries = placed
            .iter()
            .zip(&modules)
            .zip(&links)
            .map(|((module, hosted), links)| {
                BoardEntry::new(
                    module.present,
                    module.rank,
                    links.clone(),
                    DeclaredNames::of(&hosted.declarations),
                    hosted.declarations.facts().to_vec(),
                    module_reload::ReloadFlags::of(&hosted.declarations),
                )
            })
            .collect();
        let switches = NonZeroUsize::new(places)
            .map(|places| SwitchQueue::<Hardware>::new(places, count, words_for(count)));
        let reserve = switches.as_ref().map_or(0, SwitchQueue::len);
        let ring = OutcomeRing::new(ring_capacity(values.switch_outcomes_kept.get(), count));
        if ring.capacity() > values.switch_outcomes_kept.get() {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    "the ring of the outcomes of the switches holds {} records, above ",
                    crate::ModuleStateSettings::SWITCH_OUTCOMES_KEPT_NAME,
                    " ({}): two whole outcomes of {} modules"
                ),
                ring.capacity(),
                values.switch_outcomes_kept.get(),
                count
            );
        }
        let switch = SwitchBoard {
            switches,
            outcomes: ring.reader(),
            reasons: ReasonTable::new(values.blocked_reasons_kept),
        };
        let background = BackgroundValues {
            per_module: values.background_per_module,
            clock,
        };
        let board = Arc::new(ModuleBoard::new(
            directory,
            entries,
            history.reader(),
            (switch, background),
        ));
        // One place per module present: a module has one preparation at most in flight.
        let capacity = NonZeroUsize::new(modules.len()).unwrap_or(NonZeroUsize::MIN);
        let outcomes = Arc::new(Outcomes {
            results: BoundedQueue::new(capacity),
            waiter: OnceLock::new(),
            launching: core::sync::atomic::AtomicBool::new(false),
            board: Arc::clone(&board),
            shelves: modules.iter().map(shelf_of).collect(),
        });
        let heads = rule_codes();
        let rules = SwitchRules::new(&links, &needs_admin, reserve, bound, heads);
        let grace = crate::settings::ModuleStateSettings::default().thread_stop_grace_ms;
        Ok(Self {
            modules,
            board,
            outcomes,
            history,
            values,
            clock,
            spawner: None,
            opener: None,
            commands: None,
            lives: 0,
            parts,
            spare: None,
            built: 0,
            built_set: vec![false; count],
            built_authority: None,
            in_force_set: vec![false; count],
            built_id: RecipeId::default(),
            in_flight: None,
            reload_said: false,
            main_track: None,
            worlds_version: 0,
            worlds: Vec::new(),
            recipes_filled: 0,
            failed_said: None,
            sink: None,
            ranks: Vec::new(),
            set_owner: Vec::new(),
            reads,
            waiting: Vec::with_capacity(values.max_dedicated_threads),
            still_running: Vec::with_capacity(values.max_dedicated_threads),
            rules,
            effects: Effects::with_room(reserve, count),
            acts: Vec::with_capacity(count),
            taken: vec![TakenPlace::default(); reserve],
            ring,
            heads,
            left_by_acts: LeftOver::default(),
            torn_by_acts: 0,
            grace: NanoDuration::from_millis(u64::from(grace)),
            trim_cursor: 0,
            lent_once: false,
            settings_owed: false,
            any_needs: present.iter().any(|module| !module.needs.is_empty()),
            host_offers: Vec::new(),
            nearest_due: None,
            dues_changed: false,
            wait_due: None,
            main_step: None,
            min_gap: None,
            wait_look: None,
            loading: HostLoading::for_modules(count),
        })
    }

    /// The nearest of the dues of the modules running and of the look at a switch-on that
    /// waits: the instant, on the clock of the engine, at which node S3 serves again without a
    /// request; `None` for none. Node S3 writes it in the load of the main track at the end of
    /// each pass (`MainServiceLoad::modules_due`).
    pub fn service_due(&self) -> Option<Nanos> {
        [self.nearest_due, self.wait_due, self.loading.late_due]
            .into_iter()
            .flatten()
            .min()
    }

    /// Gives the host the relay of the window of loading, `relay`, and arms the first window: it
    /// opens, of the kind `LoadingScreen`, at the first service point after which every module
    /// asked on runs or failed (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 2 (a)): a module asked on
    /// that waits blocked — a device missing — keeps it shut until it runs or fails; past the
    /// delay of the relay (`LoadingRelay::late_after`), the journal names each such module once
    /// (`engine.loading_first_waits`). The service point is asked. By the facade at its start.
    pub fn open_first_loading(&mut self, relay: Box<dyn LoadingRelay>) {
        // Past the delay a window is said late after, the modules asked on that keep the first
        // window shut are named once in the journal.
        self.loading.late_due = Some(self.clock.now().saturating_add(relay.late_after()));
        self.loading.relay = Some(relay);
        self.loading.first_armed = true;
        self.board.wake();
    }

    /// The nominal step of the main track, `step`: the default of the gap after the service of
    /// a module whose due had passed (`module.service_min_gap_us`) and of the look at a
    /// switch-on that waits (`module.start_wait_look_us`). Given by node S3 before each pass:
    /// one store.
    pub fn set_main_step(&mut self, step: NanoDuration) {
        self.main_step = Some(step);
    }

    /// The gap of `own`, the value of its setting, or else one nominal step of the main track,
    /// or else, before node S3 gave one, the least the setting admits.
    fn gap_or_step(&self, own: Option<NanoDuration>) -> NanoDuration {
        own.or(self.main_step)
            .unwrap_or(crate::settings::SERVICE_GAP_LEAST)
    }

    /// Writes `due` in the case of the module at `place`: at a change only, the board told and
    /// the flag of the changes raised, so that the nearest is made again at the end of the pass.
    fn set_due(&mut self, place: usize, due: Option<Nanos>) {
        let Some(module) = self.modules.get_mut(place) else {
            return;
        };
        if module.due == due {
            return;
        }
        module.due = due;
        self.dues_changed = true;
        if let Some(entry) = self.board.entries.get(place) {
            entry.set_due(due);
        }
    }

    /// Makes the nearest of the dues again when one changed since it was last made: the test of
    /// a flag, and a walk of the modules present when it was raised.
    fn renew_nearest_due(&mut self) {
        if core::mem::take(&mut self.dues_changed) {
            self.nearest_due = self.modules.iter().filter_map(|module| module.due).min();
        }
    }

    /// Poses on `inputs`, for a preparation of the module at `place`, the list of its offers the
    /// host made at the merge of the declarations — a clone of the pointer, nothing copied —
    /// and `to_take`, the offers it may take. The one place the list is lent.
    fn lend_offers(
        &self,
        place: usize,
        inputs: PrepareInputs,
        to_take: Vec<OfferToTake>,
    ) -> PrepareInputs {
        let list = self
            .modules
            .get(place)
            .and_then(|module| module.offer_list.as_ref())
            .map(Arc::clone);
        inputs.with_offers(list, to_take)
    }

    /// Offers the value `value` under the name `name` to the modules that take it
    /// (`ModuleDeclarations::takes_from_host`, `PrepareContext::take_host_offer`): what the
    /// program of the host gives at its launch (`EngineBuilder::host_offer`), before the
    /// preparations. A second value of one name replaces the first, which drops caught.
    pub fn host_offer(&mut self, name: &'static str, value: Box<dyn core::any::Any + Send>) {
        let place = OfferPlace::holding(value, Arc::downgrade(&self.board));
        match self
            .host_offers
            .iter_mut()
            .find(|(offered, _)| *offered == name)
        {
            Some((_, former)) => {
                let former = core::mem::replace(former, place);
                serve::drop_host_offer(&self.board.counts, former);
            }
            None => self.host_offers.push((name, place)),
        }
    }

    /// Plugs the application of the settings of the core: node S3 tells it first of the sets
    /// a pass changed, before the modules. Once, by the facade, before the first lot.
    pub fn set_core_settings(&mut self, sink: Box<dyn CoreSettingsSink>) {
        self.sink = Some(sink);
    }

    /// The values the host runs with changed (`task.max_dedicated_threads` among them): the
    /// room of the threads watched grows at the next pass of node S3, never at a stop.
    pub fn values_changed(&mut self, values: ModuleHostValues) {
        self.values = values;
    }

    /// The main world changed its keys: the graphs bound to the old ones would be refused, so a
    /// recipe is built with the types `types` at the next pass of node S3. Before the lot that
    /// follows, by whoever rekeys the main world.
    pub fn types_changed(&mut self, types: Arc<FrozenTypes>) {
        if let Some(main) = self.main_world() {
            main.base.types = types;
            main.due = true;
        }
        self.board.wake();
    }

    /// Attaches the frozen registry of the commands, once it is made with the board published
    /// (`RegistryBuilder::publish`): the preparations asked later read it, and each change of
    /// state is said on it (`module.started`, `module.stopped`, `module.stop_left_over`). The
    /// registry is born with the flag of every module up: the flag of each module present that
    /// is not installed is lowered here, before the first lot of service, so that the gate says
    /// a module on only once its state is in the world.
    pub fn attach_commands(&mut self, commands: Arc<Registry>) {
        for (module, entry) in self.modules.iter().zip(self.board.entries.iter()) {
            let name = module.present.name.0;
            if !matches!(module.phase, Phase::On(_)) {
                commands.set_module_on(name, false);
            }
            // One starting or blocked already, at a launch: the gate says it so.
            entry.tell_gate(&commands, entry.byte());
            // What it gives once on, as it declares it: a command of it allowed while it is not
            // on is never refused for it.
            let gives = module
                .declarations
                .capabilities()
                .iter()
                .fold(Capabilities::NONE, |set, name| {
                    set.with(capability_named(name))
                });
            commands.set_module_capabilities(name, gives);
        }
        self.commands = Some(commands);
    }

    /// The board the commands read: published with the registry of the commands.
    pub fn board(&self) -> Arc<ModuleBoard> {
        Arc::clone(&self.board)
    }

    /// The modules present and their declarations, in the order of the start: what the facade
    /// merges into the registries, in that order.
    pub fn declarations(&self) -> HostDeclarations<'_> {
        HostDeclarations {
            modules: self.modules.iter(),
        }
    }

    /// Declares to `types` the types of each module present, switched on or not, in the order
    /// of the start: its components, then its resources and events. What the facade declares
    /// before the freeze of the types of the main world, after those of the engine; written
    /// once, for the facade and for the hosts of the tests.
    pub fn declare_types(&self, types: &mut TypeRegistry) {
        for module in &self.modules {
            for set in module.declarations.component_sets() {
                types.declare(set);
            }
            for set in module.declarations.resource_sets() {
                types.declare_resources(set);
            }
        }
    }

    /// The flag of presence of the module `name`: what each node of the module carries
    /// (`NodeSpec::presence`).
    pub fn presence(&self, name: &str) -> Option<&ModulePresence> {
        self.modules
            .iter()
            .find(|module| module.present.name.0 == name)
            .map(|module| &module.presence)
    }

    /// The keys of `frame.family.*.budget_permille`, one per family of the modules present,
    /// each with the budget its module gives by default: what the facade gives the registry of
    /// the settings at its freeze.
    pub fn family_budget_keys(&self) -> Vec<DeclaredKey> {
        let mut keys = Vec::new();
        for module in &self.modules {
            module.declarations.family_budget_keys(&mut keys);
        }
        keys
    }

    /// The keys of `module.*.initial_state`, one per module present, each with the state its
    /// manifest gives for the profile of the launch `profile` (`initial-state`): what the facade
    /// gives the registry of the settings at its freeze, as the keys of the families.
    pub fn initial_state_keys(&self, profile: t3dd_base::HostProfile) -> Vec<DeclaredKey> {
        self.modules
            .iter()
            .filter_map(|module| {
                let key = t3dd_base::NameKey::new(module.present.name.0).ok()?;
                let on = module.present.initial_state.for_profile(profile);
                Some(DeclaredKey::with_default(
                    key,
                    t3dd_settings::KeyDefault {
                        value: crate::settings::InitialChoice::of(on).value(),
                        module: module.present.name,
                        text: crate::settings::INITIAL_STATE_ORIGIN,
                    },
                ))
            })
            .collect()
    }

    /// Writes into `into` the capabilities the modules installed give: those each declares,
    /// less those its installation withheld for this life — what `publish_capabilities` adds to
    /// those of the kind of host in the registry of the commands, at each installation and stop.
    /// A reading for a host or a test, at any time.
    pub fn capabilities(&self, into: &mut Vec<&'static str>) {
        into.extend(self.given_capabilities());
    }

    /// The capabilities the modules installed give, each module's in the order it declares
    /// them, less those its installation withheld for this life.
    fn given_capabilities(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.modules
            .iter()
            .filter(|module| matches!(module.phase, Phase::On(_)))
            .flat_map(|module| {
                module
                    .declarations
                    .capabilities()
                    .iter()
                    .copied()
                    .filter(|given| !module.record.withheld().contains(given))
            })
    }

    /// Writes in the registry of the commands, when it is attached, the capabilities in force:
    /// those of the kind of host, plus those the modules installed give. At an installation or
    /// a stop only: a walk of the modules present and one atomic store.
    pub(super) fn publish_capabilities(&self) {
        if let Some(commands) = &self.commands {
            let given = self
                .given_capabilities()
                .fold(Capabilities::NONE, |set, name| {
                    set.with(capability_named(name))
                });
            commands.set_capabilities(commands.host().capabilities.with(given));
        }
    }

    /// Writes a change of state of the module at `place` in the history, at the instant read
    /// now, with what `said` adds: off the steady state, only when a state changes. The state
    /// the commands read is the decider's, published by the host: the history does not write
    /// it. Gives back the change, which its event says (`serve::Said`).
    fn record_change(
        &mut self,
        place: usize,
        state: RecordedState,
        cause: ChangeCause,
        said: crate::commands::ChangeSaid,
    ) -> serve::Said {
        if let Some(entry) = self.board.entries.get(place) {
            entry.note_cause(cause);
        }
        let change = ModuleChange {
            place: t3dd_base::saturated_u32(place),
            state,
            cause,
            at: self.clock.now(),
        };
        self.history.push(change);
        serve::Said { change, said }
    }
}

/// Drops `value`, made by the code of the module `module`, out of the host as the host drops its
/// own: a drop that panics is caught, counted on `board` and said in the journal. For a value a
/// preparation replaces in the cell it keeps for the host.
pub(crate) fn drop_module_value<T>(board: &ModuleBoard, module: ModuleName, value: T) {
    serve::drop_caught(&board.counts, module, value);
}

/// The shelf of the module `module`, made when the host is born: the cell of the value it keeps
/// for the host, empty, and the topics its sets of commands declare.
fn shelf_of(module: &Hosted) -> ModuleShelf {
    ModuleShelf {
        kept: Arc::new(Mutex::new(None)),
        topics: module
            .declarations
            .command_sets()
            .iter()
            .flat_map(|set| set.topics.iter().map(|topic| topic.name))
            .collect(),
    }
}

/// Fixed (structure): the halves of the reserve, each `module.switch_requests_per_module` places
/// per module present: one for the lists of the modules, the other for the requests between
/// their deposit and their application and for the outcomes their wait has not read yet.
const RESERVE_HALVES: usize = 2;

/// The refusal of a host whose reserve of places, for `modules` modules present and `bound`
/// switches of one sense per module, passes what a receipt can name: the largest bound admitted
/// said, and the setting to lower; or, that largest bound under the least value the setting
/// admits, that no value of the setting admits that many modules.
fn reserve_too_large(modules: usize, bound: u32) -> EngineError {
    let most = MOST_PLACES.saturating_sub(modules) / modules.saturating_mul(RESERVE_HALVES).max(1);
    let least = least_switch_requests();
    let message = if u64::try_from(most).is_ok_and(|most| most >= least) {
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the host of the modules is not born: {modules} modules present with ",
                crate::ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE_NAME,
                " = {bound} make a reserve of switches past the {places} places a receipt can name; the largest value admitted for {modules} modules is {most}"
            ),
            modules = modules,
            bound = bound,
            places = MOST_PLACES,
            most = most;
            hint = t3dd_base::joined_text!(
                "lower ",
                crate::ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE_NAME,
                " to {most} or less"
            )
        )
    } else {
        t3dd_base::message!(
            t3dd_base::joined_text!(
                "the host of the modules is not born: {modules} modules present make a reserve of switches past the {places} places a receipt can name whatever ",
                crate::ModuleStateSettings::SWITCH_REQUESTS_PER_MODULE_NAME,
                ", whose least value {least} admits {most_modules} modules at most"
            ),
            modules = modules,
            places = MOST_PLACES,
            least = least,
            most_modules = modules_admitted(least);
            hint = "present fewer modules"
        )
    };
    EngineError::new(codes::RESERVE_TOO_LARGE, message)
}

/// The least value `module.switch_requests_per_module` admits, read in its declaration; 0 when
/// it declares no range.
fn least_switch_requests() -> u64 {
    let desc = <crate::settings::ModuleStateSettings as t3dd_reflect::Reflected>::TYPE_DESC;
    desc.field_rank("switch_requests_per_module")
        .and_then(|rank| desc.fields.get(rank))
        .and_then(|field| match field.range {
            Some(t3dd_reflect::NumericRange::Unsigned { min, .. }) => Some(min),
            _ => None,
        })
        .unwrap_or(0)
}

/// The most modules present whose reserve, at `bound` switches of one sense per module, fits
/// in what a receipt can name.
fn modules_admitted(bound: u64) -> usize {
    let per_module = usize::try_from(bound)
        .unwrap_or(usize::MAX)
        .saturating_mul(RESERVE_HALVES)
        .saturating_add(1);
    MOST_PLACES / per_module
}

/// The words of bits a place holds for the modules an outcome names: one bit per module.
fn words_for(modules: usize) -> usize {
    modules.div_ceil(WORD_BITS)
}

/// The heads of the codes the decider answers with, hashed once when a host is born.
fn rule_codes() -> RuleCodes {
    let head = |code: &t3dd_base::ErrorCode| t3dd_collections::name_head(code.as_str());
    RuleCodes {
        start_cancelled: head(&codes::START_CANCELLED),
        stop_cancelled: head(&codes::STOP_CANCELLED),
        required: head(&codes::REQUIRED),
        permission_denied: head(&t3dd_command::codes::PERMISSION_DENIED),
        switches_busy: head(&codes::SWITCHES_BUSY),
        host_stopped: head(&codes::HOST_STOPPED),
        blocked: head(&codes::BLOCKED),
        requirement_failed: head(&codes::REQUIREMENT_FAILED),
        panicked: head(&codes::PANICKED),
        unavailable: head(&t3dd_command::codes::UNAVAILABLE),
    }
}

/// The modules present and their declarations, in the order of the start
/// (`ModuleHost::declarations`).
#[derive(Clone)]
pub struct HostDeclarations<'a> {
    modules: core::slice::Iter<'a, Hosted>,
}

impl<'a> Iterator for HostDeclarations<'a> {
    type Item = (ModuleName, &'a ModuleDeclarations);

    fn next(&mut self) -> Option<Self::Item> {
        self.modules
            .next()
            .map(|module| (module.present.name, &module.declarations))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.modules.size_hint()
    }
}

impl ExactSizeIterator for HostDeclarations<'_> {}

impl core::fmt::Debug for HostDeclarations<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HostDeclarations")
            .field("left", &self.modules.len())
            .finish()
    }
}

/// The error of a step of `module` that failed: the module and the code of its failure named.
pub(crate) fn step_failed(step: &str, module: ModuleName, error: &EngineError) -> EngineError {
    EngineError::new(
        codes::STEP_FAILED,
        t3dd_base::message!(
            "the step {step} of the module {module} failed: {code}",
            step = step,
            module = module.0,
            code = error.code
        ),
    )
}

/// Refuses a name declared by two modules: a command or a topic, a set of settings, a journal
/// channel, a memory account, a family of systems, a set of keys, an error code; an error code
/// one module declares twice; a set of types of another module; a journal channel whose name is no
/// key; and a fact, a capability or a `stop_wait` that a module may not declare.
fn check_names(modules: &[Hosted]) -> Result<(), EngineError> {
    // At the start of the program only: the table borrows the names from the declarations, each
    // checked and noted by one hashed search, without a copy.
    // Made at its size, from the length of every list of every module: it never grows.
    let names: usize = modules
        .iter()
        .map(|module| {
            let declared = &module.declarations;
            let commands: usize = declared
                .command_sets()
                .iter()
                .map(|set| set.commands.len() + set.topics.len())
                .sum();
            let settings: usize = declared
                .setting_sets()
                .iter()
                .map(|set| set.settings.len())
                .sum();
            commands
                + settings
                + declared.channels().len()
                + declared.accounts().len()
                + declared.families().len()
                + declared.keyed_sets().len()
                + declared.codes().len()
                + declared.depots_taken().len()
        })
        .sum();
    let mut seen: FastMap<(&'static str, &str), ModuleName> =
        FastMap::with_capacity_and_hasher(names, Default::default());
    // Whether `module` itself declared the name already. A name declared twice by one module is
    // refused here for an error code only, which no registry after this one checks: a command,
    // a topic, a setting, a channel or a family twice are refused by their own registries; a
    // memory account is kept once at its declaration; a set of keys declared again the same
    // changes nothing (`SettingsBuilder::declare_keys`).
    let mut note =
        |what: &'static str, name, module: ModuleName| match seen.insert((what, name), module) {
            Some(first) if first != module => Err(declared_twice(what, name, first, module)),
            again => Ok(again.is_some()),
        };
    for module in modules {
        let name = module.present.name;
        if name.0.is_empty() {
            return Err(name_empty());
        }
        let declared = &module.declarations;
        for set in declared.command_sets() {
            for command in set.commands {
                note("command", command.name, name)?;
            }
            for topic in set.topics {
                note("topic", topic.name, name)?;
            }
        }
        for set in declared.setting_sets() {
            for setting in set.settings {
                note("setting", setting.name, name)?;
            }
        }
        for set in declared.component_sets() {
            check_types_owner("components", set.module, name)?;
        }
        for set in declared.resource_sets() {
            check_types_owner("resources", set.module, name)?;
        }
        for channel in declared.channels() {
            t3dd_base::NameKey::new(channel.name)
                .map_err(|refused| channel_name_refused(channel.name, name, &refused))?;
            note("journal channel", channel.name, name)?;
        }
        for account in declared.accounts() {
            note("memory account", account.name, name)?;
        }
        for family in declared.families() {
            note("family", family.name.as_str(), name)?;
        }
        for keys in declared.keyed_sets() {
            note("set of keys", keys.name, name)?;
        }
        for code in declared.codes() {
            if note("error code", code.as_str(), name)? {
                return Err(declared_twice_by("error code", code.as_str(), name));
            }
        }
        // One taker per depot of loading (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 3 (b)).
        for depot in declared.depots_taken() {
            if note("taker of a depot of loading", depot, name)? {
                return Err(declared_twice_by(
                    "taker of a depot of loading",
                    depot,
                    name,
                ));
            }
        }
        for &capability in declared.capabilities() {
            check_capability(capability, name)?;
        }
        // Each fact names one provider and the names of the modules differ: two modules that
        // pass this check never give the same fact.
        for fact in declared.facts() {
            check_fact(fact, name)?;
        }
        if let Some(setting) = declared.stop_wait_setting() {
            check_stop_wait(declared, setting, name)?;
        }
    }
    Ok(())
}

/// Refuses a set of `what` (components, resources) declared by the module `module` under the name of
/// another, `owner`: its types would be counted, named and refused as those of that module.
fn check_types_owner(
    what: &str,
    owner: &'static str,
    module: ModuleName,
) -> Result<(), EngineError> {
    if owner == module.0 {
        return Ok(());
    }
    Err(EngineError::new(
        codes::TYPES_NOT_ITS_OWN,
        t3dd_base::message!(
            "the module {module} declares a set of {what} of the module {owner}",
            module = module.0,
            what = what,
            owner = owner;
            hint = "give the set the name of the module that declares it"
        ),
    ))
}

/// The refusal of the journal channel `channel` of `module`, whose name is no key of
/// `journal.level.*`: its level could be neither written nor read.
fn channel_name_refused(
    channel: &str,
    module: ModuleName,
    refused: &t3dd_base::BaseError,
) -> EngineError {
    EngineError::new(
        codes::CHANNEL_NAME_REFUSED,
        t3dd_base::message!(
            "the journal channel `{channel}` of the module {module} has no name of a key ({code})",
            channel = channel,
            module = module.0,
            code = t3dd_base::HasErrorCode::code(refused);
            hint = "name the channel as a module is named: its level is the setting journal.level.<name>"
        ),
    )
}

/// Refuses depots of loading that close a loop (`module.loading_depot_loop`): a module that
/// posts in a depot it takes from, or modules each posting in a depot the next one takes from,
/// back to the first. A taker says the window done after each of its posters
/// (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` point 2 (c)): in a loop, each would wait for the other, and
/// the window would never close. The one order of a graph of the engine
/// (`t3dd_collections::stable_order`) finds a module of the loop, the shortest way back to it
/// names the others; at the launch only, after `check_names` (one taker per depot); nothing
/// built when no module posts in a depot.
fn check_depot_loops(modules: &[Hosted]) -> Result<(), EngineError> {
    if modules
        .iter()
        .all(|module| module.declarations.depots_posted().is_empty())
    {
        return Ok(());
    }
    let mut taker_of: FastMap<&str, usize> = FastMap::default();
    for (place, module) in modules.iter().enumerate() {
        for &name in module.declarations.depots_taken() {
            taker_of.insert(name, place);
        }
    }
    // The modules each module feeds: the takers of the depots it posts in.
    let feeds: Vec<Vec<usize>> = modules
        .iter()
        .map(|module| {
            module
                .declarations
                .depots_posted()
                .iter()
                .filter_map(|name| taker_of.get(name).copied())
                .collect()
        })
        .collect();
    let Err(t3dd_collections::OnCycle { node }) = t3dd_collections::stable_order(&feeds) else {
        return Ok(());
    };
    // The shortest way from `node` back to itself, breadth first: each module reached keeps the
    // module it was reached from.
    let mut reached_from: Vec<Option<usize>> = vec![None; modules.len()];
    let mut file = std::collections::VecDeque::from([node]);
    'walk: while let Some(at) = file.pop_front() {
        for &next in &feeds[at] {
            if reached_from[next].is_none() {
                reached_from[next] = Some(at);
                if next == node {
                    break 'walk;
                }
                file.push_back(next);
            }
        }
    }
    let mut back = Vec::new();
    let mut at = reached_from[node];
    while let Some(place) = at.filter(|&place| place != node) {
        back.push(modules[place].present.name.0);
        at = reached_from[place];
    }
    back.push(modules[node].present.name.0);
    back.reverse();
    Err(depot_loop(&back.join(", ")))
}

/// The refusal of depots of loading that close a loop between `modules`.
fn depot_loop(modules: &str) -> EngineError {
    EngineError::new(
        codes::LOADING_DEPOT_LOOP,
        t3dd_base::message!(
            "the depots of loading close a loop between the modules {modules}: each taker waits for its posters, and the window would never close",
            modules = modules;
            hint = "post in a depot a module does not take from, directly or through another"
        ),
    )
}

/// Refuses an offer declared twice by its module (`module.declared_twice`: it would hold two
/// places, the second never filled, and be listed twice), taken from a module not required
/// (`module.offer_not_required`), never made by the module named (`module.offer_unknown`), or
/// taken twice, by two modules or by one (`module.offer_taken_twice`).
fn check_offers(modules: &[Hosted]) -> Result<(), EngineError> {
    let mut takers: Vec<(&str, &str, ModuleName)> = Vec::new();
    for module in modules {
        let taker = module.present.name;
        // A module makes a handful of offers: each compared with those before it, without a
        // table.
        let offered = module.declarations.offered();
        for (at, &name) in offered.iter().enumerate() {
            if offered[..at].contains(&name) {
                return Err(declared_twice_by("offer", name, taker));
            }
        }
        for &(from, name) in module.declarations.taken() {
            let fault = if !module.present.requires.contains(&from) {
                Some((codes::OFFER_NOT_REQUIRED, "a module it does not require"))
            } else if !modules.iter().any(|offerer| {
                offerer.present.name.0 == from && offerer.declarations.offered().contains(&name)
            }) {
                Some((codes::OFFER_UNKNOWN, "a module that never makes it"))
            } else {
                None
            };
            if let Some((code, why)) = fault {
                return Err(EngineError::new(
                    code,
                    t3dd_base::message!(
                        "the module {taker} takes the offer {name} of {from}, {why}",
                        taker = taker.0,
                        name = name,
                        from = from,
                        why = why
                    ),
                ));
            }
            take_once(&mut takers, (from, name, taker))?;
        }
        // A value of the host has one taker too: a second would find it held at each switch-on.
        for &name in module.declarations.taken_from_host() {
            take_once(&mut takers, (crate::prepare::OFFERED_BY_HOST, name, taker))?;
        }
    }
    Ok(())
}

/// Notes `taker` as the taker of the offer `name` of `from` (`OFFERED_BY_HOST` for a value of the
/// host): refused (`module.offer_taken_twice`) when a module took it already, both named, or
/// when `taker` itself did, named once.
fn take_once<'a>(
    takers: &mut Vec<(&'a str, &'a str, ModuleName)>,
    (from, name, taker): (&'a str, &'a str, ModuleName),
) -> Result<(), EngineError> {
    let Some(&(_, _, first)) = takers
        .iter()
        .find(|(held_from, held_name, _)| *held_from == from && *held_name == name)
    else {
        takers.push((from, name, taker));
        return Ok(());
    };
    let by_host = from == crate::prepare::OFFERED_BY_HOST;
    let message = if first == taker && by_host {
        t3dd_base::message!(
            "the value {name} the program of the host offers is taken twice by the module {taker}",
            name = name,
            taker = taker.0;
            hint = "take each value once"
        )
    } else if first == taker {
        t3dd_base::message!(
            "the offer {name} of {from} is taken twice by the module {taker}",
            name = name,
            from = from,
            taker = taker.0;
            hint = "take each offer once"
        )
    } else if by_host {
        t3dd_base::message!(
            "the value {name} the program of the host offers is taken by the module {first} and by the module {second}",
            name = name,
            first = first.0,
            second = taker.0;
            hint = "let one module only take the value {name}"
        )
    } else {
        t3dd_base::message!(
            "the offer {name} of {from} is taken by the module {first} and by the module {second}",
            name = name,
            from = from,
            first = first.0,
            second = taker.0;
            hint = "let one module only take the offer {name} of {from}"
        )
    };
    Err(EngineError::new(codes::OFFER_TAKEN_TWICE, message))
}

/// For each module, in the order of `modules`, the list of the offers it declares, in the order
/// declared, each with whether a module present takes it — every module present counts,
/// switched on or not —; `None` for a module that offers nothing. Each list is collected
/// straight from the walk of the offers declared, whose length is known: one allocation per
/// module that offers. At the start of the program only, after `check_offers`.
fn offer_lists_of(modules: &[Hosted]) -> Vec<Option<OfferList>> {
    modules
        .iter()
        .map(|offerer| {
            let from = offerer.present.name.0;
            let offered = offerer.declarations.offered();
            (!offered.is_empty()).then(|| {
                offered
                    .iter()
                    .map(|&name| {
                        let taken = modules
                            .iter()
                            .any(|taker| taker.declarations.taken().contains(&(from, name)));
                        (name, taken)
                    })
                    .collect()
            })
        })
        .collect()
}

/// The refusal of a module present whose name is empty: the empty name means no module.
fn name_empty() -> EngineError {
    EngineError::new(
        codes::NAME_EMPTY,
        t3dd_base::message!(
            "a module present has an empty name: the empty name means no module";
            hint = "give the module its name in `[package.metadata.t3dd.module]` of its manifest"
        ),
    )
}

/// The capability named `name`, alone, read in `Capabilities::WORDS`; none for a name no host
/// has, which the launch refuses (`check_capability`).
fn capability_named(name: &str) -> Capabilities {
    Capabilities::WORDS
        .iter()
        .find(|(_, word)| *word == name)
        .map_or(Capabilities::NONE, |&(capability, _)| capability)
}

/// Refuses a capability `module` declares it gives that is none of the capabilities of a host
/// (`Capabilities::WORDS`): a name mistyped is refused at the launch, never left unannounced.
fn check_capability(capability: &str, module: ModuleName) -> Result<(), EngineError> {
    if !capability_named(capability).is_empty() {
        return Ok(());
    }
    Err(EngineError::new(
        codes::CAPABILITY_UNKNOWN,
        t3dd_base::message!(
            "the module {module} declares it gives the capability {capability}, which no host has; a host has: {names}",
            module = module.0,
            capability = capability,
            names = Capabilities::WORDS.map(|(_, word)| word).join(", ");
            hint = "name one of the capabilities a host has"
        ),
    ))
}

/// Refuses a `stop_wait` of `module` that names a setting none of its sets declares.
fn check_stop_wait(
    declared: &ModuleDeclarations,
    setting: &str,
    module: ModuleName,
) -> Result<(), EngineError> {
    let known = declared
        .setting_sets()
        .iter()
        .any(|set| set.settings.iter().any(|decl| decl.name == setting));
    if known {
        return Ok(());
    }
    Err(EngineError::new(
        codes::STOP_WAIT_UNKNOWN,
        t3dd_base::message!(
            "the module {module} names {setting} as the time its threads may take to end, a setting none of its sets declares",
            module = module.0,
            setting = setting;
            hint = "name one of the module's own settings, in milliseconds"
        ),
    ))
}

/// Refuses a fact `module` declares it gives that the engine does not know, or whose provider
/// is another.
fn check_fact(fact: &str, module: ModuleName) -> Result<(), EngineError> {
    let provider = match t3dd_settings::known_fact(fact) {
        Some(known) => Some(known.provider),
        None if fact.ends_with(".*") => family_provider(fact),
        None => None,
    };
    let Some(provider) = provider else {
        return Err(EngineError::new(
            codes::FACT_UNKNOWN,
            t3dd_base::message!(
                "the module {module} declares it gives the fact {fact}, which the engine does not know",
                module = module.0,
                fact = fact;
                hint = "add the fact to the facts the engine knows, with this module as its provider"
            ),
        ));
    };
    if provider != module.0 {
        return Err(EngineError::new(
            codes::FACT_NOT_ITS_OWN,
            t3dd_base::message!(
                "the module {module} declares it gives the fact {fact}, whose provider is {provider}",
                module = module.0,
                fact = fact,
                provider = provider
            ),
        ));
    }
    Ok(())
}

/// The provider of a family `prefix.*` that no line of its own declares: the one provider of
/// every line under the prefix, when there is at least one and they all name the same;
/// `SEVERAL_PROVIDERS` when they differ, which no module is.
fn family_provider(family: &str) -> Option<&'static str> {
    let mut lines = t3dd_settings::KNOWN_FACTS
        .iter()
        .filter(|known| t3dd_settings::name_matches(family, known.name));
    let first = lines.next()?.provider;
    if lines.all(|known| known.provider == first) {
        Some(first)
    } else {
        Some(SEVERAL_PROVIDERS)
    }
}

/// What a refusal names as the provider of a family whose lines name several.
const SEVERAL_PROVIDERS: &str = "several modules";

/// What the tests of the host and of its board share, written once.
#[cfg(test)]
mod test_kit {
    use std::num::NonZeroUsize;

    use t3dd_base::test_support::Outcome;
    use t3dd_base::{EngineError, HostKind, HostSet, InitialState, ModuleName, NanoDuration};

    use super::ModuleHostValues;
    use crate::contract::{ModuleDefinition, PreparedModule, PresentModule};
    use crate::declarations::ModuleDeclarations;
    use crate::prepare::PrepareContext;

    /// The values the hosts of the tests run with.
    pub(super) fn host_values() -> ModuleHostValues {
        ModuleHostValues {
            history_records: NonZeroUsize::MIN,
            install_budget_fraction: 0.25,
            prepare_warn: NanoDuration(1),
            max_dedicated_threads: 1,
            switch_requests_per_module: 4,
            switch_outcomes_kept: NonZeroUsize::MIN.saturating_add(63),
            blocked_reasons_kept: 16,
            // The one copy of the default the facade declares, which its test keeps equal.
            background_per_module: crate::test_support::host_values(1).background_per_module,
        }
    }

    /// A frozen registry of the commands, without a command.
    pub(super) fn empty_commands() -> Outcome<t3dd_command::Registry> {
        Ok(t3dd_command::test_support::test_registry(&[], Vec::new())?)
    }

    /// An empty world, on a machine given rather than read.
    pub(super) fn test_world() -> Outcome<t3dd_ecs::World> {
        Ok(t3dd_ecs::test_support::test_world(
            t3dd_ecs::TypeRegistry::new(),
        )?)
    }

    /// A module of the tests that declares what `declare` gives and is never prepared: its
    /// preparation is refused `module.step_failed`.
    pub(super) struct NeverPrepared {
        pub(super) declare: fn(&mut ModuleDeclarations),
    }

    impl ModuleDefinition for NeverPrepared {
        fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
            let mut declared = ModuleDeclarations::new();
            (self.declare)(&mut declared);
            Ok(declared)
        }

        fn prepare(
            &self,
            _context: &mut PrepareContext<'_>,
        ) -> Result<Box<dyn PreparedModule>, EngineError> {
            Err(EngineError::new(
                crate::codes::STEP_FAILED,
                t3dd_base::message!("never prepared"),
            ))
        }
    }

    /// A module present of the tests, named `name`, requiring `requires`, made of `module`,
    /// switched on at start when `switched_on`, in development as when shipped.
    pub(super) const fn present_switched(
        name: &'static str,
        requires: &'static [&'static str],
        module: &'static dyn ModuleDefinition,
        switched_on: bool,
    ) -> PresentModule {
        PresentModule {
            initial_state: InitialState {
                development: switched_on,
                shipped: switched_on,
            },
            ..PresentModule::new(
                ModuleName(name),
                requires,
                HostSet::of(&[HostKind::Game]),
                module,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use t3dd_base::MonotonicClock;
    use t3dd_base::test_support::Outcome;
    use t3dd_settings::FactSet;

    use super::test_kit::{NeverPrepared, empty_commands, host_values, present_switched};
    use super::{ModuleHost, least_switch_requests, modules_admitted, reserve_too_large};
    use crate::contract::PresentModule;
    use crate::prepare::PrepareInputs;

    /// Each capability alone is named by its word.
    #[test]
    fn each_capability_is_named_by_its_name() {
        for (capability, word) in t3dd_command::Capabilities::WORDS {
            let alone = super::capability_named(word);
            assert_eq!(alone, capability);
            assert_eq!(alone.words().collect::<Vec<_>>(), [word]);
        }
        assert!(super::capability_named("gpus").is_empty());
    }

    /// Fixed (format): the first offer of the offerer of the tests, which the taker takes.
    const FIRST: &str = "first";

    /// Fixed (format): the second offer of the offerer of the tests, which no module takes.
    const SECOND: &str = "second";

    static OFFERER: NeverPrepared = NeverPrepared {
        declare: |declared| {
            declared.offers(FIRST);
            declared.offers(SECOND);
        },
    };
    static TAKER: NeverPrepared = NeverPrepared {
        declare: |declared| declared.takes("lend_offerer", FIRST),
    };

    static P_OFFERER: PresentModule = present_switched("lend_offerer", &[], &OFFERER, false);
    static P_TAKER: PresentModule =
        present_switched("lend_taker", &["lend_offerer"], &TAKER, false);

    /// The inputs of a preparation, over a frozen registry of the commands without a command.
    fn inputs(clock: MonotonicClock) -> Outcome<PrepareInputs> {
        Ok(PrepareInputs::new(
            Arc::new(empty_commands()?),
            FactSet::new(),
            clock,
        ))
    }

    /// The list of the offers a module makes is made once, at the merge of the declarations —
    /// its offers in the order declared, each with whether a module present takes it, switched
    /// off as it is —, and lent to a preparation without a copy: a clone of the pointer, no
    /// allocation.
    #[test]
    fn lending_the_offers_allocates_nothing() -> Outcome {
        let clock = MonotonicClock::start();
        let host = ModuleHost::declare(&[&P_OFFERER, &P_TAKER], &[], host_values(), clock)?;
        let place = host
            .board
            .place_of("lend_offerer")
            .ok_or("the offerer is present")?;
        let list = host.modules[place]
            .offer_list
            .as_ref()
            .ok_or("the offerer has a list")?;
        assert_eq!(&list[..], [(FIRST, true), (SECOND, false)]);
        let taker = host
            .board
            .place_of("lend_taker")
            .ok_or("the taker is present")?;
        assert!(
            host.modules[taker].offer_list.is_none(),
            "it offers nothing"
        );
        let inputs = inputs(clock)?;
        let mut lent = None;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            lent = Some(host.lend_offers(place, inputs, Vec::new()));
        });
        assert_eq!(counted, 0);
        assert_eq!(Arc::strong_count(list), 2, "the list is shared, not copied");
        drop(lent);
        assert_eq!(Arc::strong_count(list), 1);
        Ok(())
    }

    static OFFERS_TWICE: NeverPrepared = NeverPrepared {
        declare: |declared| {
            declared.offers(FIRST);
            declared.offers(SECOND);
            declared.offers(FIRST);
        },
    };
    static P_OFFERS_TWICE: PresentModule =
        present_switched("twice_offerer", &[], &OFFERS_TWICE, false);

    static TAKES_TWICE: NeverPrepared = NeverPrepared {
        declare: |declared| {
            declared.takes("lend_offerer", FIRST);
            declared.takes("lend_offerer", FIRST);
        },
    };
    static P_TAKES_TWICE: PresentModule =
        present_switched("twice_taker", &["lend_offerer"], &TAKES_TWICE, false);
    static TAKES_HOST_TWICE: NeverPrepared = NeverPrepared {
        declare: |declared| {
            declared.takes_from_host(FIRST);
            declared.takes_from_host(FIRST);
        },
    };
    static P_TAKES_HOST_TWICE: PresentModule =
        present_switched("twice_host_taker", &[], &TAKES_HOST_TWICE, false);

    /// An offer, or a value of the host, one module takes twice refuses the declaration, saying
    /// it is taken twice by that module, named once.
    #[test]
    fn an_offer_taken_twice_by_one_module_names_it_once() {
        for (present, said) in [
            (
                [&P_OFFERER, &P_TAKES_TWICE],
                format!(
                    "the offer {FIRST} of lend_offerer is taken twice by the module twice_taker"
                ),
            ),
            (
                [&P_OFFERER, &P_TAKES_HOST_TWICE],
                format!(
                    "the value {FIRST} the program of the host offers is taken twice by the module twice_host_taker"
                ),
            ),
        ] {
            let refused =
                ModuleHost::declare(&present, &[], host_values(), MonotonicClock::start()).err();
            let Some(refused) = refused else {
                panic!("the module took its offer twice");
            };
            assert_eq!(refused.code, crate::codes::OFFER_TAKEN_TWICE);
            let text = refused.to_string();
            assert!(text.contains(&said), "{text}");
        }
    }

    /// An offer its module declares twice refuses the declaration, the offer and the module
    /// named: it would hold a second place, never filled, and be listed twice.
    #[test]
    fn an_offer_declared_twice_by_its_module_is_refused() {
        let refused = ModuleHost::declare(
            &[&P_OFFERS_TWICE],
            &[],
            host_values(),
            MonotonicClock::start(),
        )
        .err();
        let Some(refused) = refused else {
            panic!("the module declared its offer twice");
        };
        assert_eq!(refused.code, crate::codes::DECLARED_TWICE);
        let text = refused.to_string();
        assert!(
            text.contains(&format!(
                "the offer {FIRST} is declared twice by the module twice_offerer"
            )),
            "{text}"
        );
    }

    /// A reserve too large says the largest value admitted while one the setting admits
    /// exists; past the most modules its least value admits, it never advises a value the
    /// setting refuses: it says that no value admits that many modules.
    #[test]
    fn a_reserve_too_large_never_advises_a_value_refused() {
        let least = least_switch_requests();
        assert!(least > 0, "the setting declares its least value");
        let most_modules = modules_admitted(least);
        let admitted = reserve_too_large(most_modules, u32::MAX).to_string();
        assert!(
            admitted.contains(&format!(
                "the largest value admitted for {most_modules} modules is {least}"
            )),
            "{admitted}"
        );
        let past = reserve_too_large(most_modules + 1, u32::MAX).to_string();
        assert!(
            past.contains(&format!(
                "whatever module.switch_requests_per_module, whose least value {least} admits {most_modules} modules at most"
            )),
            "{past}"
        );
        assert!(!past.contains("largest value admitted"), "{past}");
    }
}
