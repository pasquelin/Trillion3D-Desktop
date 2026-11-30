//! What a module's `prepare` is given (`docs/design/core.md` §3.7, §4): reads of the frozen
//! registry of the commands, of the facts and of its own settings; the handle that opens its
//! threads and timers, and the outbox of its facts; and, of the task it runs in, only its
//! cancel, its yield, its progress and its scratch arena. Never the world.
//!
//! The preparation runs as a task of the background, which outlives any borrow of the caller:
//! what it reads is moved into it once, when it is posted (`PrepareInputs`).
//!
//! The context of its task is not handed out: what a preparation opens goes through its
//! opener, under the name of its module, never straight through the task
//! (`prepare_context_gives_no_task_context`):
//!
//! ```compile_fail,E0599
//! // A preparation that asks the context of the task it runs in.
//! fn task<'a>(context: &'a t3dd_module::PrepareContext<'a>) -> &'a t3dd_tasks::TaskContext<'a> {
//!     context.task()
//! }
//! ```
//!
//! A preparation enlists the priming task of its module through its context
//! (`PrepareContext::enlist_priming`), borrowed for the time of `prepare` only: kept nowhere,
//! it is never reached from node S3 nor from a step, so no enlistment happens inside a batch,
//! and the compiler alone holds that rule. The module keeps the `Priming` in its prepared value,
//! then in its running state: it falls with the module, and nothing of it goes to the register
//! of the stop (`priming_context_cannot_be_kept`):
//!
//! ```compile_fail,E0521
//! // A preparation that sends its context away, to enlist after `prepare` returned.
//! fn keep(
//!     context: &mut t3dd_module::PrepareContext<'_>,
//!     send: std::sync::mpsc::Sender<&'static mut t3dd_module::PrepareContext<'static>>,
//! ) {
//!     let _ = send.send(context);
//! }
//! ```
//!
//! Nor can it keep a copy of the context:
//!
//! ```compile_fail,E0599
//! // A preparation that clones its context.
//! fn copy(context: &t3dd_module::PrepareContext<'_>) {
//!     let _kept = t3dd_module::PrepareContext::clone(context);
//! }
//! ```
//!
//! Nor enlist through the handle it keeps, which reaches the scheduler only inside the crate:
//!
//! ```compile_fail,E0624
//! // A module that reaches the opener of the scheduler beneath its handle.
//! fn beneath(context: &t3dd_module::PrepareContext<'_>) {
//!     let _tasks = context.opener().tasks();
//! }
//! ```

use core::any::Any;
use std::sync::Arc;

use t3dd_alloc::TaskScratch;
use t3dd_base::{EngineError, ErrorMessage, ModuleName, MonotonicClock};
use t3dd_collections::NameId;
use t3dd_command::Registry;
use t3dd_settings::{FactSet, SettingSetDecl, SettingSetValue};
use t3dd_tasks::TaskContext;

use crate::codes;
use crate::facts::FactOutbox;
use crate::offer::{OfferLease, OfferPlace};
use crate::opener::ModuleOpener;

/// What a preparation reads, moved into its task when it is posted: the frozen registry of
/// the commands, the facts as they were, and the values of the module's settings as they were
/// resolved (a copy of each of its sets).
pub struct PrepareInputs {
    commands: Arc<Registry>,
    facts: FactSet,
    settings: Vec<Box<dyn SettingSetValue>>,
    /// The clock of the engine.
    clock: MonotonicClock,
    /// The offers the module makes, as it declared them: posed by the host.
    offers: Vec<&'static str>,
    /// The offers the module takes, each with the place of its value when the life of the
    /// module that makes it offered it: posed by the host.
    to_take: Vec<OfferToTake>,
    /// What the blocked preparation of this life kept, posed by the host when it posts it
    /// again; taken by the job into the context.
    pub(crate) kept: Option<Box<dyn Any + Send>>,
}

/// What a preparation that says itself blocked hands the host.
pub(crate) struct Blocked {
    /// The capability it misses.
    pub(crate) capability: &'static str,
    /// Its name interned in the preparation, `None` when the table of names refused it.
    pub(crate) name: Option<NameId>,
    /// The head of the hash of its name.
    pub(crate) head: u64,
    /// Why.
    pub(crate) reason: ErrorMessage,
    /// What it keeps for its next preparation.
    pub(crate) keep: Option<Box<dyn Any + Send>>,
}

/// An offer a preparation may take: the module that makes it, its name, and its place.
pub(crate) struct OfferToTake {
    pub(crate) from: &'static str,
    pub(crate) name: &'static str,
    pub(crate) place: Option<Arc<OfferPlace>>,
}

impl PrepareInputs {
    /// The inputs of a preparation: the frozen registry of the commands, the facts, and the
    /// clock of the engine — the one the facade starts and gives the scheduler, so that the
    /// instants a module reads compare with those of the frame, of the journal, of the events.
    pub fn new(commands: Arc<Registry>, facts: FactSet, clock: MonotonicClock) -> Self {
        Self {
            commands,
            facts,
            settings: Vec::new(),
            clock,
            offers: Vec::new(),
            to_take: Vec::new(),
            kept: None,
        }
    }

    /// Takes what a module made among the inputs — what its blocked life kept, the places of
    /// the offers it may take —, so that the host drops it caught. Nothing allocated.
    pub(crate) fn take_module_values(&mut self) -> (Option<Box<dyn Any + Send>>, Vec<OfferToTake>) {
        (self.kept.take(), core::mem::take(&mut self.to_take))
    }

    /// The facts as they were when the preparation was posted.
    pub(crate) fn facts(&self) -> &FactSet {
        &self.facts
    }

    /// Poses what the module offers and the offers it may take, with their places.
    pub(crate) fn with_offers(
        mut self,
        offers: Vec<&'static str>,
        to_take: Vec<OfferToTake>,
    ) -> Self {
        self.offers = offers;
        self.to_take = to_take;
        self
    }

    /// Adds the copy of one of the module's sets of settings.
    #[must_use]
    pub fn with_settings(mut self, copy: Box<dyn SettingSetValue>) -> Self {
        self.settings.push(copy);
        self
    }
}

impl core::fmt::Debug for PrepareInputs {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PrepareInputs")
            .field("facts", &self.facts)
            .field("settings", &self.settings.len())
            .finish_non_exhaustive()
    }
}

/// What `prepare` receives: what it may read, what it opens and publishes through, and the
/// little of its task it may use.
pub struct PrepareContext<'a> {
    module: ModuleName,
    inputs: &'a PrepareInputs,
    opener: &'a ModuleOpener,
    facts_out: &'a FactOutbox,
    task: &'a TaskContext<'a>,
    /// The offers made, each in its place, which the host takes with the outcome.
    pub(crate) made: Vec<(&'static str, Arc<OfferPlace>)>,
    /// What a blocked preparation of this life kept, until `take_kept`.
    kept: Option<Box<dyn Any + Send>>,
    /// Set by `blocked`: what the host keeps while the module waits.
    pub(crate) blocked: Option<Blocked>,
}

impl<'a> PrepareContext<'a> {
    /// The context of the preparation of `module`, from `inputs`, opening through `opener`,
    /// publishing through `facts_out`, in the task `task`.
    pub(crate) fn new(
        module: ModuleName,
        inputs: &'a PrepareInputs,
        handles: (&'a ModuleOpener, &'a FactOutbox),
        task: &'a TaskContext<'a>,
        kept: Option<Box<dyn Any + Send>>,
    ) -> Self {
        let (opener, facts_out) = handles;
        Self {
            module,
            inputs,
            opener,
            facts_out,
            task,
            made: Vec::new(),
            kept,
            blocked: None,
        }
    }

    /// Says the module cannot run yet, missing `capability` (no device good enough, for one),
    /// and why: the preparation returns the error given. The host keeps `keep` and the life
    /// of the module — its opener, its outbox, its threads stay — and the module waits,
    /// blocked. When one of its threads asks its service (`ModuleOpener::request_service`), the
    /// host posts its preparation again, for the same life, with fresh copies of the facts and
    /// the settings; it takes back what it kept by `take_kept`. Switched off meanwhile, the
    /// life ends and `keep` drops. Nothing on a step; a module blocked costs what it keeps.
    /// The name of the capability is interned here, in the background, so that the commands
    /// read it without a lock; a name the table of names refuses leaves the capability unknown
    /// to them, its head and the journal still saying it.
    pub fn blocked(
        &mut self,
        capability: &'static str,
        reason: ErrorMessage,
        keep: Option<Box<dyn Any + Send>>,
    ) -> EngineError {
        let error = EngineError::new(codes::BLOCKED, reason.clone());
        self.blocked = Some(Blocked {
            capability,
            name: t3dd_collections::intern(capability).ok(),
            head: crate::commands::name_head(capability),
            reason,
            keep,
        });
        error
    }

    /// What the blocked preparation of this life kept, once: `None` for a first preparation.
    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>> {
        self.kept.take()
    }

    /// Offers `value` under `name` to the module that requires this one and takes it. The value
    /// rests in a place the host holds from the outcome of this preparation; a lease lends it,
    /// and gives it back as it drops. Off a step: a box and an `Arc`.
    ///
    /// # Errors
    ///
    /// `module.offer_undeclared` (not declared by `offers`), `module.offer_twice` (offered
    /// already in this life).
    pub fn offer(
        &mut self,
        name: &'static str,
        value: Box<dyn Any + Send>,
    ) -> Result<(), EngineError> {
        if !self.inputs.offers.contains(&name) {
            return Err(offer_error(
                codes::OFFER_UNDECLARED,
                self.module,
                "offers",
                name,
            ));
        }
        if self.made.iter().any(|(made, _)| *made == name) {
            return Err(offer_error(
                codes::OFFER_TWICE,
                self.module,
                "offers again",
                name,
            ));
        }
        let place = OfferPlace::holding(value, self.opener.board());
        self.made.push((name, place));
        Ok(())
    }

    /// Takes the offer `name` of the module `from`, which this one requires: a lease on its
    /// value, which the module converts once (`OfferLease::value_mut`) and keeps — in its
    /// prepared value, its running state or one of its threads. Dropping the lease gives the
    /// value back. One pop of a queue.
    ///
    /// # Errors
    ///
    /// `module.offer_undeclared` (not declared by `takes`), `module.offer_absent` (the life of
    /// `from` made no such offer), `module.offer_held` (a lease still holds the value).
    pub fn take_offer(
        &mut self,
        from: &'static str,
        name: &'static str,
    ) -> Result<OfferLease, EngineError> {
        let Some(offer) = self
            .inputs
            .to_take
            .iter()
            .find(|offer| offer.from == from && offer.name == name)
        else {
            return Err(offer_error(
                codes::OFFER_UNDECLARED,
                self.module,
                "takes",
                name,
            ));
        };
        let Some(place) = &offer.place else {
            return Err(offer_error(
                codes::OFFER_ABSENT,
                self.module,
                "takes the absent offer",
                name,
            ));
        };
        place.lease(name).ok_or_else(|| {
            offer_error(codes::OFFER_HELD, self.module, "takes the held offer", name)
        })
    }

    /// The clock of the engine: a copy the module keeps — in its prepared value, its running
    /// state, one of its threads — and reads where it needs an instant that compares with
    /// those of the frame. Nothing for a module that does not read it; a read of the clock of
    /// the system per read.
    pub fn clock(&self) -> MonotonicClock {
        self.inputs.clock
    }

    /// The module prepared.
    pub fn module(&self) -> ModuleName {
        self.module
    }

    /// The frozen registry of the commands.
    pub fn commands(&self) -> &Registry {
        &self.inputs.commands
    }

    /// The facts, as they were when the preparation was posted.
    pub fn facts(&self) -> &FactSet {
        &self.inputs.facts
    }

    /// The values of the module's set `set`, as they were resolved when the preparation was
    /// posted; `None` for a set it was not given.
    pub fn settings(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue> {
        self.inputs
            .settings
            .iter()
            .find(|copy| core::ptr::eq(copy.decl(), set))
            .map(|copy| &**copy)
    }

    /// What opens the module's threads, timers and lanes, under its name: clone it to keep it.
    pub fn opener(&self) -> &ModuleOpener {
        self.opener
    }

    /// What publishes the facts the module gives: clone it to keep it.
    pub fn facts_out(&self) -> &FactOutbox {
        self.facts_out
    }

    /// Whether the preparation was cancelled: it returns soon after, with an error.
    pub fn is_cancelled(&self) -> bool {
        self.task.is_cancelled()
    }

    /// Whether the preparation should give its worker back soon: work of the frame waits.
    pub fn should_yield(&self) -> bool {
        self.task.should_yield()
    }

    /// Says how far the preparation went (`ratio`, from 0 to 1) and at which stage.
    pub fn publish_progress(&self, ratio: f32, stage: &'static str) {
        self.task.publish_progress(ratio, stage);
    }

    /// The arena of the worker, lent for the time the preparation runs: what is allocated
    /// there cannot outlive it.
    pub fn scratch(&self) -> &TaskScratch<'a> {
        self.task.scratch()
    }
}

/// The error `code` of the module `module`, which `what` the offer `name`.
fn offer_error(
    code: t3dd_base::ErrorCode,
    module: ModuleName,
    what: &str,
    name: &str,
) -> EngineError {
    EngineError::new(
        code,
        t3dd_base::message!(
            "the module {module} {what} {name}",
            module = module.0,
            what = what,
            name = name;
            hint = "declare offers with ModuleDeclarations::offers and takes; a module takes an offer of a module it requires, once"
        ),
    )
}

impl PrepareContext<'_> {
    /// Enlists the priming task `kind`, with `payload`, under the module prepared (§3.7,
    /// §3.11): played once on each thread that runs tasks, off the image. The module keeps the
    /// `Priming` in its prepared value, then in its running state: dropped with it, it is
    /// withdrawn. It waits for no thread to play it, only for another enlistment under way, a
    /// few writes.
    ///
    /// # Errors
    ///
    /// `task.priming_table_full` when every case of `task.priming.max_entries` is taken, or
    /// that setting is 0; `task.stopping`.
    pub fn enlist_priming(
        &mut self,
        kind: &'static t3dd_tasks::PrimingKind,
        payload: t3dd_tasks::TaskPayload,
    ) -> Result<t3dd_tasks::Priming, t3dd_tasks::TaskError> {
        self.opener.tasks().enlist_priming(t3dd_tasks::PrimingSpec {
            kind,
            payload,
            module: self.module,
        })
    }
}

#[cfg(test)]
mod priming_tests {
    use core::sync::atomic::{AtomicU32, Ordering};
    use core::time::Duration;
    use std::num::NonZeroUsize;
    use std::sync::Arc;
    use std::time::Instant;

    use t3dd_alloc::{TrimReport, TrimScope};
    use t3dd_base::{
        EngineError, ErrorCode, HostKind, HostProfile, HostSet, ModuleName, MonotonicClock,
        NanoDuration, SessionSeed, TrackId,
    };
    use t3dd_command::{
        Capabilities, CommandSettingsValues, HostFacts, RegistryBuilder, ShippedOutput,
    };
    use t3dd_settings::FactSet;
    use t3dd_tasks::{
        Count, Priming, PrimingKind, PrimingSpec, Scheduler, SchedulerConfig, TaskPayload,
    };
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    use super::{PrepareContext, PrepareInputs};
    use crate::contract::{
        InitialState, ModuleDefinition, PreparedModule, PresentModule, RunningModule,
    };
    use crate::declarations::ModuleDeclarations;
    use crate::fingerprint::{FINGERPRINT_PART_BYTES, LoadFingerprint};
    use crate::host::{ModuleHost, ModuleHostValues, ServeLent, Switch, SwitchSense};
    use crate::output::{StartOutput, StopContext};
    use crate::{ChangeCause, ModuleState, ServiceContext};

    /// Fixed (structure): the bound of a wait for something that must come. Only a hang
    /// reaches it.
    const WAIT_LIMIT: Duration = Duration::from_secs(60);

    /// Fixed (structure): the pause between two looks of a wait.
    const LOOK_PAUSE: Duration = Duration::from_micros(100);

    /// Waits until `done`, at most `WAIT_LIMIT`: whether it came.
    fn until(mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while !done() {
            if start.elapsed() > WAIT_LIMIT {
                return false;
            }
            std::thread::sleep(LOOK_PAUSE);
        }
        true
    }

    /// The plays of the priming task of the module of the test.
    static PLAYS: AtomicU32 = AtomicU32::new(0);

    fn count_play(_payload: TaskPayload) -> Result<(), ErrorCode> {
        PLAYS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    static COUNT_PLAY: PrimingKind = PrimingKind {
        name: "test.priming.module",
        run: count_play,
    };

    fn play_nothing(_payload: TaskPayload) -> Result<(), ErrorCode> {
        Ok(())
    }

    static PLAY_NOTHING: PrimingKind = PrimingKind {
        name: "test.priming.other",
        run: play_nothing,
    };

    /// A module that enlists its priming task at its preparation and keeps it.
    struct Primer;

    /// The module prepared, then running: the enlistment it keeps, held for its drop alone.
    struct Keeping {
        _priming: Priming,
    }

    impl ModuleDefinition for Primer {
        fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
            Ok(ModuleDeclarations::new())
        }

        fn prepare(
            &self,
            context: &mut PrepareContext<'_>,
        ) -> Result<Box<dyn PreparedModule>, EngineError> {
            let priming = context
                .enlist_priming(&COUNT_PLAY, TaskPayload([0; 4]))
                .map_err(|_refused| {
                    EngineError::new(
                        crate::codes::STEP_FAILED,
                        t3dd_base::message!("the enlistment of the preparation was refused"),
                    )
                })?;
            Ok(Box::new(Keeping { _priming: priming }))
        }
    }

    impl PreparedModule for Keeping {
        fn install(
            self: Box<Self>,
            _ctx: &mut ServiceContext<'_>,
            _output: &mut StartOutput,
        ) -> Result<Box<dyn RunningModule>, EngineError> {
            Ok(self)
        }
    }

    impl RunningModule for Keeping {
        fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

        /// Nothing to give back by hand: the enlistment drops with the running state.
        fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
    }

    static PRIMER: Primer = Primer;

    static PRESENT: PresentModule = PresentModule {
        name: ModuleName("primer"),
        extra_domains: &[],
        requires: &[],
        hosts: HostSet::of(&[HostKind::Game]),
        switch_needs_admin: false,
        needs: &[],
        initial_state: InitialState {
            development: true,
            shipped: true,
        },
        module: &PRIMER,
        reloadable: false,
        fingerprint: LoadFingerprint {
            toolchain: [0; FINGERPRINT_PART_BYTES],
            build_options: [0; FINGERPRINT_PART_BYTES],
            api_catalog: [0; FINGERPRINT_PART_BYTES],
        },
    };

    /// Fixed (structure): the cases of the table of the priming tasks of the test — one, so
    /// that a case held refuses the next enlistment.
    const ONE_CASE: u32 = 1;

    /// Whether another enlistment finds a case free: the one it took is withdrawn at once.
    fn a_case_is_free(scheduler: &Scheduler) -> bool {
        scheduler
            .enlist_priming(PrimingSpec {
                kind: &PLAY_NOTHING,
                payload: TaskPayload([0; 4]),
                module: ModuleName("test.other"),
            })
            .is_ok()
    }

    /// A preparation enlists the priming task of its module through its context; the workers
    /// play it while the module runs, which holds the one case of the table; switched off, the
    /// module drops it with its running state, its `stop` doing nothing, and the case is free
    /// again.
    #[test]
    fn a_priming_enlisted_by_the_preparation_falls_with_its_module()
    -> Result<(), Box<dyn std::error::Error>> {
        let topology = CpuTopology::from_description(&TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 4)],
            128,
            16_384,
        ))?;
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.frame_workers = Count::Set(1);
        config.service_workers = Count::Set(1);
        config.priming_max_entries = ONE_CASE;
        let scheduler = Scheduler::start(&config, &topology)?;
        let facts = HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(0x5e),
            steps_per_second: 120,
            project_fingerprint: 0x5e7,
        };
        let commands = Arc::new(
            RegistryBuilder::new(
                &[],
                &CommandSettingsValues::with_rules(None, 1 << 30),
                facts,
            )
            .freeze()?,
        );
        let clock = MonotonicClock::start();
        let values = ModuleHostValues {
            history_records: NonZeroUsize::MIN.saturating_add(15),
            install_budget_fraction: 0.25,
            prepare_warn: NanoDuration(100_000_000),
            max_dedicated_threads: 1,
            switch_requests_per_module: 4,
            switch_outcomes_kept: NonZeroUsize::MIN.saturating_add(15),
            blocked_reasons_kept: 16,
        };
        let mut host = ModuleHost::declare(&[&PRESENT], &[], values, clock)?;
        host.prepare_all(
            &scheduler.job_spawner(),
            &scheduler.task_opener(),
            &|_| true,
            &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
            &mut |_| {},
        )?;
        host.attach_commands(Arc::clone(&commands));
        let types = t3dd_ecs::TypeRegistry::new().freeze()?;
        let rules = t3dd_ecs::EcsRules::with_rules(t3dd_ecs::EcsFacts {
            l1d_bytes: Some(128 * 1024),
            page_bytes: 4 * 1024,
            allowed_bytes: 16 << 30,
            returns_to_system: true,
            memory_budget_bytes: 8 << 30,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        });
        let mut world = t3dd_ecs::World::new(&types, &rules)?;
        let mut ctx = ServiceContext {
            track: TrackId::from_raw(0),
            world: &mut world,
        };
        let mut serve_until = |host: &mut ModuleHost, wanted: ModuleState| {
            until(|| {
                // The graphs the conductor installs are those the host wants, at once.
                let wanted_graphs = host.board().wanted_generation();
                host.graphs_in_force(wanted_graphs);
                host.serve(
                    &mut ctx,
                    ServeLent {
                        settings: None,
                        budget: None,
                    },
                );
                host.board().state_of(PRESENT.name.0) == Some(wanted)
            })
        };

        assert!(serve_until(&mut host, ModuleState::On), "never on");
        assert!(
            until(|| PLAYS.load(Ordering::Relaxed) > 0),
            "no worker played the enlistment of the preparation"
        );
        assert!(
            !a_case_is_free(&scheduler),
            "the running module does not hold its enlistment"
        );

        drop(host.board().request(
            PRESENT.name.0,
            Switch {
                sense: SwitchSense::Off { cascade: false },
                admin: true,
                invocation: 1,
            },
        )?);
        assert!(serve_until(&mut host, ModuleState::Off), "never off");
        assert!(
            a_case_is_free(&scheduler),
            "the enlistment outlived the module switched off"
        );

        let _ = host.stop_all(&mut ctx, ChangeCause::HostStop);
        let _ = scheduler.stop();
        Ok(())
    }
}
