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
//! use t3dd_base::EngineError;
//! use t3dd_module::{ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule};
//!
//! // A module whose preparation sends its context away, to enlist after `prepare` returned.
//! struct Keeper;
//!
//! impl ModuleDefinition for Keeper {
//!     fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
//!         Ok(ModuleDeclarations::new())
//!     }
//!
//!     fn prepare(
//!         &self,
//!         context: &mut PrepareContext<'_>,
//!     ) -> Result<Box<dyn PreparedModule>, EngineError> {
//!         let (send, _receive) =
//!             std::sync::mpsc::channel::<&'static mut PrepareContext<'static>>();
//!         let _ = send.send(context);
//!         Err(EngineError::new(
//!             t3dd_module::codes::STEP_FAILED,
//!             t3dd_base::message!("kept its context"),
//!         ))
//!     }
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
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_alloc::TaskScratch;
use t3dd_base::{EngineError, ErrorMessage, ModuleName, MonotonicClock};
use t3dd_collections::NameId;
use t3dd_command::Registry;
use t3dd_settings::{FactSet, SettingSetDecl, SettingSetValue};
use t3dd_tasks::TaskContext;

use crate::codes;
use crate::emitter::TopicEmitter;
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
    /// The offers the module makes, in the order it declared them, each with whether a module
    /// present declares it takes it, switched on or not: the list the host made at the merge of
    /// the declarations, lent by the host. `None` for a module that offers nothing, read as an
    /// empty list.
    offers: Option<OfferList>,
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

/// The offers a module makes, in the order it declared them, each with whether a module present
/// declares it takes it, switched on or not: made once by the host at the merge of the
/// declarations, never written after, and lent to each preparation by a clone of the pointer.
pub(crate) type OfferList = Arc<[(&'static str, bool)]>;

/// Who makes an offer the program of the host gives at its launch: no module, the empty name.
pub(crate) const OFFERED_BY_HOST: &str = "";

/// An offer a preparation may take: the module that makes it — `OFFERED_BY_HOST` for the
/// host —, its name, and its place.
pub(crate) struct OfferToTake {
    pub(crate) from: &'static str,
    pub(crate) name: &'static str,
    pub(crate) place: Option<Arc<OfferPlace>>,
}

/// The cell of the value a module keeps for the host: one per module present, made when the
/// host is born and held by it until its end, whatever the outcome of each preparation. Its
/// lock is taken by the preparation of the module, one at a time, by the host at its end, and
/// by the queue of the outcomes as it drops; never on the path of an image nor of a service lot.
pub(crate) type KeptCell = Arc<Mutex<Option<Arc<dyn Any + Send + Sync>>>>;

/// What the host lends one preparation beyond its inputs: a clone of the cell of the value its
/// module keeps for the host, and the topics the sets of commands of the module declare. Where
/// the life prepared is read, the opener of the preparation holds.
pub(crate) struct HostShare<'a> {
    pub(crate) kept: KeptCell,
    pub(crate) topics: &'a [&'static str],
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
            offers: None,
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

    /// Poses the list of what the module offers, each offer with whether a module present takes
    /// it (`None` when it offers nothing), and the offers it may take, with their places.
    pub(crate) fn with_offers(
        mut self,
        offers: Option<OfferList>,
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
    /// What the host lends beyond the inputs: the cell of the value kept for it, and the topics
    /// an emitter may be asked for.
    share: HostShare<'a>,
}

impl<'a> PrepareContext<'a> {
    /// The context of the preparation of `module`, from `inputs`, opening through `opener`,
    /// publishing through `facts_out`, in the task `task`, lent `share` by the host.
    pub(crate) fn new(
        module: ModuleName,
        inputs: &'a PrepareInputs,
        handles: (&'a ModuleOpener, &'a FactOutbox),
        task: &'a TaskContext<'a>,
        kept: Option<Box<dyn Any + Send>>,
        share: HostShare<'a>,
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
            share,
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
            head: t3dd_collections::name_head(capability),
            reason,
            keep,
        });
        error
    }

    /// What the blocked preparation of this life kept, once: `None` for a first preparation.
    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>> {
        self.kept.take()
    }

    /// The frozen registry of the commands, shared: a copy of the pointer, taken here, which a
    /// thread of the module keeps for its whole life — one that serves calls, for one. Never in
    /// an image; `commands` reads it for the rest.
    pub fn shared_commands(&self) -> Arc<Registry> {
        Arc::clone(&self.inputs.commands)
    }

    /// Hands `value` to the host, which holds it until its own end, whatever the outcome of
    /// this preparation and of every stop: written at once in the cell the host keeps for the
    /// module, so that a failure, a panic or an abandon after the call leaves it there. One
    /// value per module: a second call replaces the first, which drops out of the lock, caught
    /// as every value of a module the host lets go — a drop that panics is counted and said
    /// (`module.drop_panicked`), the preparation goes on. The next preparations read it by
    /// `kept_for_host`; none takes it. A lock taken without contention, in a preparation only.
    pub fn keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>) {
        let former = self
            .share
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(value);
        let (board, _, _) = self.opener.life_on_board();
        crate::host::drop_module_value(board, self.module, former);
    }

    /// The value the module handed the host: the one given in this preparation if it gave one,
    /// otherwise the one of a life before; `None` if it never gave one. A clone of the pointer,
    /// which a thread of the module may keep for its life (`Arc::downcast` to its type). A lock
    /// taken without contention, in a preparation only.
    pub fn kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>> {
        self.share
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// An emitter of `topic`, one of the topics the sets of commands of the module declare,
    /// for this life of the module: the topic is found here, once, in the registry. Keep it in
    /// the running state, on a thread of the module, or in its state in the world.
    ///
    /// # Errors
    ///
    /// `module.topic_not_its_own` (no set of the module declares `topic`);
    /// `command.not_found` (the registry was frozen without the sets of the module).
    pub fn emitter(&self, topic: &'static str) -> Result<TopicEmitter, EngineError> {
        if !self.share.topics.contains(&topic) {
            return Err(EngineError::new(
                codes::TOPIC_NOT_ITS_OWN,
                t3dd_base::message!(
                    "the module {module} asks an emitter of the topic {topic}, which none of its sets of commands declares",
                    module = self.module.0,
                    topic = topic;
                    hint = "a module emits only the topics its own sets of commands declare"
                ),
            ));
        }
        let Some(found) = self.inputs.commands.topic(topic) else {
            return Err(EngineError::new(
                t3dd_command::codes::NOT_FOUND,
                t3dd_base::message!(
                    "the registry of the commands holds no topic {topic}, which the module {module} declares: its sets were not merged into the registry",
                    topic = topic,
                    module = self.module.0
                ),
            ));
        };
        let (board, place, instance) = self.opener.life_on_board();
        Ok(TopicEmitter::new(
            Arc::clone(&self.inputs.commands),
            found,
            Arc::clone(board),
            (place, instance),
        ))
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
        if self.declared_offer(name).is_none() {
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

    /// Whether the offer `name`, which this module declares it makes, has a taker: a module
    /// present, switched on or not, that declares it takes it — one switched off may be switched
    /// on later and take the offer of this life. The modules present do not change in the life
    /// of the host: the answer is the same for every life. A search in a short list.
    ///
    /// # Errors
    ///
    /// `module.offer_undeclared` (not declared by `offers`): a name mistyped never reads « no
    /// taker ».
    pub fn offer_taken(&self, name: &'static str) -> Result<bool, EngineError> {
        self.declared_offer(name).ok_or_else(|| {
            offer_error(
                codes::OFFER_UNDECLARED,
                self.module,
                "asks whether a module takes",
                name,
            )
        })
    }

    /// Whether a module present takes the offer `name`, when this module declares it makes it;
    /// `None` when it does not, a module that offers nothing declaring none. A search in the
    /// list the host lent.
    fn declared_offer(&self, name: &'static str) -> Option<bool> {
        self.inputs
            .offers
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|&&(offered, _)| offered == name)
            .map(|&(_, taken)| taken)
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
        self.lease_of(from, name)
    }

    /// Takes the value `name` the program of the host offered at its launch
    /// (`EngineBuilder::host_offer`): a lease on it, as for an offer of a module. The host lives
    /// as long as the engine: the value comes back to its place at the stop of the module, and
    /// a switch-on takes it again. One pop of a queue.
    ///
    /// # Errors
    ///
    /// `module.offer_undeclared` (not declared by `takes_from_host`), `module.offer_absent` (the
    /// program offered no such value: the module goes on without it), `module.offer_held` (a
    /// lease still holds the value).
    pub fn take_host_offer(&mut self, name: &'static str) -> Result<OfferLease, EngineError> {
        self.lease_of(OFFERED_BY_HOST, name)
    }

    /// The lease of the offer `name` of `from` — the empty name for the host —, as
    /// `take_offer` and `take_host_offer` give it.
    fn lease_of(&self, from: &'static str, name: &'static str) -> Result<OfferLease, EngineError> {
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

    /// The values of the module's set `set`, read as `T`, the type that declares it; the defaults
    /// of `T` for a set it was not given, and for a set given under another type than `T`.
    /// Generic for the type of the set, which only the module knows: an exception to the
    /// containers of §4 (docs/design/core.md amendment 39 point 2, draft).
    pub fn settings_or_default<T: SettingSetValue + Clone + Default>(
        &self,
        set: &'static SettingSetDecl,
    ) -> T {
        self.settings(set)
            .and_then(|copy| t3dd_reflect::value_as::<T>(copy))
            .cloned()
            .unwrap_or_default()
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
