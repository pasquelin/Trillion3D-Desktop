# core — amendement 25, suite 19
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Bloc du point 155 : les signatures publiques du contrat des modules** (esquisse de signatures, aucun corps ; il remplace le bloc du point 107 et, au §4, le bloc `t3dd_module` pour ce qu'il nomme) :

```rust
// t3dd_module: the contract a module implements and what it is given
pub struct PresentModule {
    pub name: ModuleName, pub extra_domains: &'static [&'static str], pub requires: &'static [&'static str],
    pub hosts: HostSet, pub switch_needs_admin: bool, pub module: &'static dyn ModuleDefinition,
    pub reloadable: bool, pub fingerprint: LoadFingerprint,
    pub needs: &'static [&'static str], pub initial_state: InitialState,
}
pub struct InitialState { pub development: bool, pub shipped: bool }
impl InitialState { pub const fn for_profile(self, profile: HostProfile) -> bool; }   // Headless: development
pub struct BuildMark(pub &'static str);

pub trait ModuleDefinition: Send + Sync {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError>;                           // pure
    fn prepare(&self, context: &mut PrepareContext<'_>) -> Result<Box<dyn PreparedModule>, EngineError>;
}
pub trait PreparedModule: Send {
    fn install(self: Box<Self>, ctx: &mut ServiceContext<'_>, output: &mut StartOutput)
        -> Result<Box<dyn RunningModule>, EngineError>;
}
pub trait RunningModule: Send {
    fn trim(&mut self, scope: TrimScope, report: &mut TrimReport);
    fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
                        values: &dyn SettingSetValue, ctx: &mut ServiceContext<'_>) {}
    fn facts_changed(&mut self, changed: &[&'static str], facts: &FactSet, ctx: &mut ServiceContext<'_>) {}
                                                     // changed: the declared names or patterns
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {}           // when its service was requested
    fn stop(self: Box<Self>, context: &mut StopContext<'_>);       // never waits: asks its threads
}
// every call at the service node is caught: a panic turns this module off, never the engine

pub struct ModuleDeclarations;
impl ModuleDeclarations {
    pub fn new() -> Self;
    pub fn commands(&mut self, set: &'static CommandSet);
    pub fn settings(&mut self, set: &'static SettingSetDecl);
    pub fn components(&mut self, set: &'static ComponentSet);
    pub fn memory_account(&mut self, name: &'static str) -> Result<MemoryAccount, EngineError>;
    pub fn journal_channel(&mut self, name: &'static str, default_level: JournalLevel);
    pub fn family(&mut self, family: SystemFamily);
    pub fn system(&mut self, decl: &'static SystemDecl);
    pub fn fact(&mut self, name: &'static str);          // provided: a fact or a family `prefix.*`
    pub fn reads_fact(&mut self, name: &'static str);    // told by facts_changed
    pub fn stop_wait(&mut self, setting: &'static str);  // one of its settings, in ms: how long its threads may take to end
    pub fn setting_keys(&mut self, keys: &'static str, list: Vec<DeclaredKey>);   // the keys of one of its keyed sets
    pub fn error_codes(&mut self, codes: &'static [&'static ErrorCode]);          // its codes (its `codes::ALL`)
    pub fn offers(&mut self, name: &'static str);                       // a value its preparation offers
    pub fn takes(&mut self, from: &'static str, name: &'static str);    // an offer of a module it requires
    pub fn capability(&mut self, name: &'static str);                   // one of Capabilities::NAMES; given while installed
    pub fn takes_from_host(&mut self, name: &'static str);              // a value the program of the host may give; added by core-L6b
    pub fn resources(&mut self, set: &'static ResourceSet);   // the resources its commands read; readers for the host: command_sets, setting_sets, component_sets, resource_sets, accounts, channels,
    // families, systems, facts, read_facts, stop_wait_setting, keyed_sets (DeclaredKeys), codes,
    // offered, taken, capabilities, same_as
}

pub struct PrepareInputs;                                  // moved once into the preparation's task
impl PrepareInputs { pub fn new(commands: Arc<Registry>, facts: FactSet, clock: MonotonicClock) -> Self;
                     pub fn with_settings(self, copy: Box<dyn SettingSetValue>) -> Self;
                     }
pub struct PrepareContext<'a>;
impl<'a> PrepareContext<'a> {
    pub fn module(&self) -> ModuleName;
    pub fn commands(&self) -> &Registry;
    pub fn facts(&self) -> &FactSet;
    pub fn settings(&self, set: &'static SettingSetDecl) -> Option<&dyn SettingSetValue>;
    pub fn clock(&self) -> MonotonicClock;                 // the engine's clock: keep the copy
    pub fn opener(&self) -> &ModuleOpener;                 // clone it to keep it
    pub fn facts_out(&self) -> &FactOutbox;                // clone it to keep it
    pub fn is_cancelled(&self) -> bool;
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, stage: &'static str);
    pub fn scratch(&self) -> &TaskScratch<'a>;
    pub fn blocked(&mut self, capability: &'static str, reason: ErrorMessage,
                   keep: Option<Box<dyn Any + Send>>) -> EngineError;   // return it: the module waits, blocked
    pub fn take_kept(&mut self) -> Option<Box<dyn Any + Send>>;   pub fn shared_commands(&self) -> Arc<Registry>;   pub fn keep_for_host(&mut self, value: Arc<dyn Any + Send + Sync>);   pub fn kept_for_host(&self) -> Option<Arc<dyn Any + Send + Sync>>;   // take_kept: what a blocked preparation kept; the three others added by modules-garde: the frozen registry for a thread of the module (point 189), a value the host holds till its own end, written at once (points 192 et 196)
    pub fn offer(&mut self, name: &'static str, value: Box<dyn Any + Send>) -> Result<(), EngineError>;
    pub fn take_offer(&mut self, from: &'static str, name: &'static str) -> Result<OfferLease, EngineError>;
    pub fn take_host_offer(&mut self, name: &'static str) -> Result<OfferLease, EngineError>;   pub fn emitter(&self, topic: &'static str) -> Result<TopicEmitter, EngineError>;   // take_host_offer: absent gives module.offer_absent, not a failure, added by core-L6b; emitter: one of its own topics, added by modules-garde
    pub fn enlist_priming(&mut self, kind: &'static PrimingKind, payload: TaskPayload)
        -> Result<Priming, TaskError>;                     // added by modules-amorcage
}

pub struct OfferLease;                                     // Send, not Sync, not Clone
impl OfferLease {
    pub fn name(&self) -> &'static str;
    pub fn value_mut(&mut self) -> &mut (dyn Any + Send);  // downcast once, keep the reference
}
// dropping the lease puts the value back in its place, on any thread

#[derive(Clone)] pub struct ModuleOpener;                  // Send, not Sync: no step can hold it directly
// an opening by a revoked opener: TaskError::OwnerRevoked (task.owner_revoked)
impl ModuleOpener {
    pub fn module(&self) -> ModuleName;
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;
    pub fn spawn_dedicated(&self, spec: DedicatedSpec, body: Box<dyn FnOnce(&DedicatedContext) + Send>)
        -> Result<DedicatedThread, TaskError>;
    pub fn spawn_dedicated_indexed(&self, spec: DedicatedSpec, index: u32,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;   // spec.module set to the module
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool;
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool;
    pub fn spawn_fixed(&self, kind: &'static TaskKind, payload: TaskPayload, band: Band) -> Result<(), TaskError>;
    pub fn request_service(&self);                         // running: serve at the next service; blocked: prepare again
    pub fn service_requester(&self) -> ServiceRequester;   // for its commands, through its state in the world
    pub fn earlier_threads_alive(&self) -> u32;            // threads of its earlier lives still running
}
#[derive(Clone)] pub struct ServiceRequester;              // Send + Sync: asks a service, opens nothing
impl ServiceRequester { pub fn request(&self); }   #[derive(Clone)] pub struct TopicEmitter;   impl TopicEmitter { pub fn emit(&self, payload: [u64; EVENT_PAYLOAD_WORDS]) -> bool; }   // Send + Sync; a revoked life: neither does anything
#[derive(Clone)] pub struct FactOutbox;                    // Send, not Sync: no step can hold it directly
impl FactOutbox { pub fn publish(&self, name: &'static str, value: FactValue) -> Result<(), EngineError>; }
// a revoked outbox refuses: module.handle_revoked; DedicatedThread::request_stop is not refused

pub use t3dd_frame::service::ServiceContext;               // { track, world }
pub struct HeldResource { pub name: &'static str, pub remove: fn(&mut World) -> bool }
pub struct StartOutput;
impl StartOutput { pub fn new() -> Self; pub fn resource(&mut self, held: HeldResource);
                   pub fn withhold_capability(&mut self, name: &'static str); }   // for this life
pub struct StopContext<'a>;
impl StopContext<'_> { pub fn track(&self) -> TrackId; pub fn world(&mut self) -> &mut World;
                       pub fn remove_resource(&mut self, name: &str) -> bool; }

pub struct LoadFingerprint { pub toolchain: [u8; 16], pub build_options: [u8; 16], pub api_catalog: [u8; 16] }
pub fn check_load_fingerprint(module: ModuleName, expected: &LoadFingerprint, found: &LoadFingerprint)
    -> Result<(), EngineError>;
pub enum ModuleState { Absent, Off, On, Starting, Stopping, Blocked { capability: &'static str } }

// t3dd_tasks: what ModuleOpener delegates to
#[derive(Clone)] pub struct TaskOpener;                    // holds the shared state by a Weak
#[derive(Clone)] pub struct ThreadWatch;                   // is_finished, stop_requested, request_stop, name (its spec's name, no index)
pub struct TaskOwner { pub module: ModuleName, pub instance: u32 }
pub struct OwnedReport { pub timers_disarmed: u32, pub threads_asked: u32, pub still_running: Vec<ThreadWatch> }   // a watch of every living thread of the life; the caller's vector, reserved
impl TaskOpener { pub fn close_owned(&self, owner: TaskOwner, report: &mut OwnedReport); }   // one life
impl TaskOpener { pub fn enlist_priming(&self, spec: PrimingSpec) -> Result<Priming, TaskError>; }   // what PrepareContext::enlist_priming delegates to; added by modules-amorcage (point 54; written in the block by point 283)
impl DedicatedContext {
    pub fn index(&self) -> Option<u32>;
    pub fn enlist_priming(&self, kind: &'static PrimingKind, payload: TaskPayload)
        -> Result<Priming, TaskError>;                     // added by modules-amorcage
}

// t3dd_settings: what the facts of a module rest on
impl FactSet { pub fn members(&self, pattern: &'static str) -> FactMembers<'_>; }   // a family, by its sorted range
impl FactSet { pub fn clear(&mut self); }   // empties the set, its room kept; called by take_facts (reglages.md amendment 22 point 14)

// t3dd_module: the host of the modules, what the facade and the tests of the crate employ
pub struct ModuleHostValues { pub history_records: NonZeroUsize, pub install_budget_fraction: f64, pub prepare_warn: NanoDuration, pub max_dedicated_threads: usize }
pub trait CoreSettingsSink: Send { fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry); }
pub struct ModuleHost;
pub struct HostDeclarations<'a>;   // Iterator<Item = (ModuleName, &'a ModuleDeclarations)>, Clone
pub struct LeftOver;   // what a stop or an abandon left, said by module.stop_left_over (t3dd_module::output)
impl ModuleHost { pub fn declare(present: &[&'static PresentModule], directory: &'static [KnownModule], values: ModuleHostValues, clock: MonotonicClock) -> Result<Self, EngineError>; }
impl ModuleHost { pub fn set_core_settings(&mut self, sink: Box<dyn CoreSettingsSink>); }
impl ModuleHost { pub fn values_changed(&mut self, values: ModuleHostValues); }
impl ModuleHost { pub fn types_changed(&mut self, types: Arc<FrozenTypes>); }
impl ModuleHost { pub fn attach_commands(&mut self, commands: Arc<Registry>); }
impl ModuleHost { pub fn board(&self) -> Arc<ModuleBoard>; }
impl ModuleHost { pub fn declarations(&self) -> HostDeclarations<'_>; }   // a named iterator of (ModuleName, &ModuleDeclarations)
impl ModuleHost { pub fn presence(&self, name: &str) -> Option<&ModulePresence>; }
impl ModuleHost { pub fn family_budget_keys(&self) -> Vec<DeclaredKey>; }   // at launch
impl ModuleHost { pub fn initial_state_keys(&self, profile: HostProfile) -> Vec<DeclaredKey>; }   // at launch
impl ModuleHost { pub fn capabilities(&self, into: &mut Vec<&'static str>); }
impl ModuleHost { pub fn prepare_all(&mut self, spawner: &JobSpawner, opener: &TaskOpener, initially_on: &dyn Fn(ModuleName) -> bool, inputs: &mut dyn FnMut(ModuleName) -> PrepareInputs, between_ranks: &mut dyn FnMut(&ModuleBoard)) -> Result<(), EngineError>; }
impl ModuleHost { pub fn launch_recipe(&mut self, target: OwnedStepTarget, set_count: usize) -> Result<GraphRecipe, EngineError>; }
impl ModuleHost { pub fn graphs_in_force(&mut self, generation: u64); }
impl ModuleHost { pub fn graphs_refused(&mut self, generation: u64, code: ErrorCode); }
impl ModuleHost { pub fn serve(&mut self, ctx: &mut ServiceContext<'_>, lent: ServeLent<'_>) -> ServeReport; }   // node S3
impl ModuleHost { pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport, end: Option<Nanos>) -> bool; }   // node S5
impl ModuleHost { pub fn stop_all(&mut self, ctx: &mut ServiceContext<'_>, cause: ChangeCause) -> LeftOver; }   // the stop of the host
// amendment 25 point 270: keep the unsaved work before the stop (scene.md amendment 22 points 3 and 9)
pub trait UnsavedKeeper: Send { fn step(&mut self, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError>; fn kept(&self) -> &[KeptCopy]; }
pub struct KeptCopy { pub document: String, pub backup_rank: u32 }
// RunningModule gains, provided: fn keep_unsaved(&self) -> Option<Box<dyn UnsavedKeeper>> { None }
// point 271: fn unsaved_work(&self) -> Option<&'static str> { None }   // Some(the command that saves): read by the host at node S3, no allocation
// point 271: fn stop_refused(&mut self) {}   // a refused stop reopens the commands the module closed when asked for its keeper
// point 274: fn close_edits(&self) -> Option<&'static str> { None }   // close the module's edits (flag stored, SeqCst fence), then read its unsaved count; called at the act before any commanded stop, and first by keep_unsaved; undone by stop_refused
impl ModuleHost { pub fn keep_unsaved(&mut self, ctx: &mut ServiceContext<'_>) -> Vec<(ModuleName, Box<dyn UnsavedKeeper>)>; }   // node S3, before stop_all; empty when nothing is modified
pub struct ServeLent<'a> { pub settings: Option<&'a mut SettingsService>, pub budget: Option<LotBudget> }
pub struct ServeReport { pub installed: u32, pub stopped: u32, pub failed: u32, pub settings_told: u32, pub facts_told: u32, pub served: u32, pub overran: u32, pub recipe_built: bool, pub left_over: LeftOver, pub unfinished: bool }
pub struct ModuleBoard;   // shared with the registry of the commands and the source of the conductor
impl ModuleBoard { pub fn demand(&self) -> ModuleDemand; }
impl ModuleBoard { pub fn pending(&self) -> bool; }
impl ModuleBoard { pub fn raise(&self, bits: ModuleDemand); }
impl ModuleBoard { pub fn take(&self, bits: ModuleDemand) -> bool; }
impl ModuleBoard { pub fn wanted_generation(&self) -> u64; }
impl ModuleBoard { pub fn generation_in_force(&self) -> u64; }
impl ModuleBoard { pub fn take_recipe(&self) -> Option<GraphRecipe>; }   // the facade drops one not above generation_in_force
impl ModuleBoard { pub fn give_recipe_back(&self, recipe: GraphRecipe); }
impl ModuleBoard { pub fn authority_waits(&self, mode: AuthorityCheck); }
impl ModuleBoard { pub fn authority_carried(&self, track: TrackId, lots: u32); }
impl ModuleBoard { pub fn set_wake(&self, wake: WakeHandle); }
impl ModuleBoard { pub fn facts_pending(&self) -> bool; }
impl ModuleBoard { pub fn take_facts(&self, into: &mut FactSet); }
impl ModuleBoard { pub fn place_of(&self, name: &str) -> Option<usize>; }
impl ModuleBoard { pub fn state_of(&self, name: &str) -> Option<ModuleState>; }
impl ModuleBoard { pub fn history(&self) -> &RingReader<ModuleChange>; }
impl ModuleBoard { pub fn request(&self, name: &str, switch: Switch) -> Result<SwitchDeposit, EngineError>; }   // amendment 25 points 265 and 267: deposits, decides nothing
impl ModuleBoard { pub fn plan(&self, name: &str, switch: Switch) -> Result<Vec<ModuleName>, EngineError>; }   // the dry run, on the published state; the refusals the rules would give
impl ModuleBoard { pub fn outcomes(&self) -> &RingReader<OutcomeRecord>; }   // the ring of the outcomes, written by the host alone
pub struct SwitchDeposit;   // amendment 25 point 269: not Clone; the place, its use count, the subject; dropped, it says "reader gone"
impl SwitchDeposit { pub fn subject(&self) -> u32; pub fn hand_to_wait(self) -> u64; }   // the noted word of commandes.md amendment 44 (Ending::noted): place rank (16 bits), use count (48 bits); the wait takes the duty of "reader gone"
impl ModuleBoard { pub fn reader_gone(&self, noted: u64); }   // called by EndingAnswer::ended: gives the place back if the host answered it
pub struct OutcomeRecord;   // point 272 (C4): the one FixedRecord of the ring of outcomes, five words, marked "head" or "bits" (point 265 (a))
pub struct SwitchOutcome;   // the outcome a reader assembles from a head and its records of bits; copied at the answer, read by module.get_switch_outcome
impl ModuleHost { pub fn give_activity_releaser(&mut self, releaser: ActivityReleaser); }   // point 268: given at step 7, before the first prepare; ActivityReleaser::release(&self, ModuleName) -> u32 (frame.md amendment 24 point 3)
pub struct ModuleDemand(u8);   // NONE, WORK, FACTS, RECIPE_READY, TRIM_LEFT, COMPILED, TASK_VALUES; is_empty, contains, with
pub struct Switch { pub sense: SwitchSense, pub admin: bool, pub invocation: u64 }   // amendment 25 point 267: dry_run leaves for plan; admin, the scope the session holds
pub enum SwitchSense { On, Off { cascade: bool }, Reopen }   // Reopen refused (command.unavailable) until modules-reouverture
pub enum ChangeCause { HostStart, Command { invocation: u64 }, Failure, HostStop }
pub enum RecordedState { On, Off }
pub struct ModuleChange { pub place: u32, pub state: RecordedState, pub cause: ChangeCause, pub at: Nanos }
pub struct GraphRecipe;
impl GraphRecipe { pub fn generation(&self) -> u64; }
impl GraphRecipe { pub fn authority(&self) -> Option<AuthorityCheck>; }
impl GraphRecipe { pub fn compile(&self, compiler: &GraphCompiler, step: StepTemplate, service: ServiceTemplate, hook: Option<(TrackId, &mut dyn TrackHook)>) -> Result<CompiledTrackGraphs, FrameError>; }   // refuses a service template that is not the main one: module.recipe_not_main
pub mod commands { /* HostStatus, BlockedEntry and the results of module.* */ }
```

Ce qui change par rapport au bloc du point 107 (les signatures de l'hôte des modules, sous `t3dd_module: the host of the modules`, sont ajoutées par le point 220) :
- **ajoutés** :
  - `ModuleDeclarations::offers`, `takes` et `capability` ;
  - l'horloge, argument de `PrepareInputs::new` ;
  - `PrepareContext::clock`, `offer`, `take_offer` et `enlist_priming` (ce dernier à `modules-amorcage`) ;
  - `OfferLease` ;
  - `ModuleOpener::module` et `service_requester`, et `ServiceRequester` ;
  - `StartOutput::withhold_capability` ;
  - `TaskOpener::close_owned` par `TaskOwner` ;
  - `DedicatedContext::enlist_priming` (à `modules-amorcage`) ;
  - `TaskOpener::enlist_priming` (à `modules-amorcage`, point 54 ; oubliée du bloc, accordé par le point 283) ;
  - `FactSet::members` ;
- **retiré** : le commentaire `enlist_priming` de `ModuleOpener` (plus d'inscription par la poignée) ;
- **nettoyé** : le commentaire mêlé de la ligne `t3dd_tasks` (m2) ;
- **changés par les points 265 et 267** : `ModuleBoard::request` rend `SwitchDeposit` (il dépose, ne décide rien) ; `Switch` perd `on`, `cascade` et `dry_run` pour `sense` (`SwitchSense`) et `admin` ; ajoutés `ModuleBoard::plan` (l'essai à blanc), `ModuleBoard::outcomes`, `SwitchDeposit`, `SwitchSense` et `SwitchOutcome` ; par le point 269, `SwitchDeposit` devient un reçu non clonable (`subject`, `hand_to_wait`), `ModuleBoard::reader_gone` est ajouté, et, par le point 268, `ModuleHost::give_activity_releaser`.

Ce que le bloc du point 107 changeait par rapport au bloc du point 67 :
- **ajoutés** : `RunningModule::serve`, `ModuleDeclarations::stop_wait`, `setting_keys` et `error_codes`, `PrepareContext::blocked` et `take_kept`, `ModuleOpener::spawn_dedicated_indexed`, `request_service` et `earlier_threads_alive`, `TaskOwner`, `DedicatedContext::index`, et `request_stop` et `name` sur `ThreadWatch` ;
- **retiré** : `ModuleOpener::enlist_priming`, qui passe à `modules-amorcage` ;
- **changé** : `ModuleOpener` et `FactOutbox` ne sont plus `Sync`, et `TaskOpener` tient l'état partagé par un `Weak` ;
- le sens de `facts_changed` est dit (noms ou motifs déclarés).

Ce que le bloc du point 67 changeait par rapport aux points 37 à 53 :
- **ajoutés** : `ModuleOpener`, `FactOutbox`, `PrepareContext::opener`, `PrepareContext::facts_out`, la vue réduite (`is_cancelled`, `should_yield`, `publish_progress`, `scratch`), `ModuleDeclarations::fact` et `reads_fact`, `RunningModule::facts_changed`, et côté `t3dd_tasks` `ThreadWatch` et `OwnedReport` ;
- **retirés** : `PrepareContext::tasks`, et les quatre ouvertures directes sur `PrepareContext` ; `PrepareInputs` ne porte plus de `TaskOpener` (l'hôte le tient : seconde étape de la reprise) ; `StopContext::remove_systems` (les systèmes sortent des graphes avec la génération).

`CoreSettingsSink` reste une interface de l'hôte, pas du module : il est repris à la seconde étape de la reprise.

