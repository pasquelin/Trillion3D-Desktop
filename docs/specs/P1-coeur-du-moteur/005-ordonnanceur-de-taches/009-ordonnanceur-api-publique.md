# ordonnanceur — 4. API publique
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

## 4. API publique

Esquisses. Les seuls génériques publics sont des conteneurs (`WorkerLocal<T>`,
`BlockOutput<T>` : la justification de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §4 vaut ici) et les petites méthodes qui
délèguent. Les frontières entre crates passent par des objets-traits (`FrameTask`,
`ExclusiveTask`, `RunInput`, `CompletionPort`) et des types concrets.

```rust
// t3dd_topology
pub struct CpuTopology { /* levels, permitted units, quota, line_bytes, page_bytes, source */ }
pub enum TopologySource { Read, Given }                                      // Given: setting.facts_override, --fact, setting.fact.simulate
pub struct CoreLevel { pub rank: u8, pub label: LevelLabel, pub capacity: Option<f32>,
                       pub cores_permitted: u16, pub cores_max: u16, pub threads_per_core: u8,
                       pub cores_per_l2: u16, pub l1d_bytes: u32, pub l2_bytes: u64 }
pub fn read_topology(line_bytes: u32, page_bytes: u32) -> Result<CpuTopology, TopologyError>; // never in a frame
impl CpuTopology { pub fn from_description(d: &TopologyDescription) -> Result<Self, TopologyError>; }
pub struct WorkerRules { /* the rule constants of §3.3; a test may pass other values to explore a rule change */ }
pub struct WorkerPlan { pub frame: u32, pub service: u32, pub blocking: u32, pub oversubscribed: bool }
pub fn plan_workers(topology: &CpuTopology, occupying: u32, rules: &WorkerRules) -> WorkerPlan; // pure
pub struct EnergyState { pub low_power: Option<bool>, pub thermal: Option<ThermalLevel> }
pub fn read_energy_state() -> EnergyState;
pub enum ThreadClass { Critical, Prompt, Standard, Economy, Idle, FixedRealtime, RealtimeAudio }   // RealtimeAudio: second pass, refused everywhere in P1 (§3.23)
pub struct ClassReport { pub requested: ThreadClass, pub read_back: ReadBack, pub mechanism: ClassMechanism }
pub enum ReadBack { Exact(ThreadClass), Differs(ThreadClass), NotReadable }
pub fn apply_class_to_current_thread(class: ThreadClass) -> Result<ClassReport, TopologyError>;
pub fn current_thread_class() -> ReadBack;

// t3dd_tasks
pub enum Band { Urgent, Frame, Service, Deferred }
pub enum Family { Frame, Service }
pub enum CoreOccupancy { DuringFrame, Sleeping }                            // §3.19
pub struct SchedulerConfig { /* resolved task.* settings, built by the façade (001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) */ }
pub struct Scheduler; // owns the participants; created by the façade (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md)
impl Scheduler {
    pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Result<Scheduler, TaskError>;
    pub fn apply(&self, config: &SchedulerConfig, topology: &CpuTopology) -> Result<ApplyReport, TaskError>; // §3.15, from settings_changed
    pub fn set_target_frame_period(&self, period: Nanos);                    // from the conductor (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.5): budgets are fractions of it
    pub fn worker_counts(&self) -> WorkerCounts;                             // applied numbers; task.workers.changed when they change
    pub fn register_port(&self, port: Arc<dyn CompletionPort>) -> Result<PortId, TaskError>;  // once, off-frame (§3.8)
    pub fn unregister_port(&self, port: PortId) -> Result<(), TaskError>;    // no run in flight on it
    pub fn reserve_graph_slot(&self) -> Result<GraphSlot, TaskError>;        // may grow the table by a segment: off-frame (§3.7)
    pub fn release_graph_slot(&self, slot: GraphSlot) -> Result<(), TaskError>; // a removed track's graphs; generation bumped
    pub fn compile_graph(&self, spec: GraphSpec) -> Result<CompiledGraph, GraphError>;      // time 1: background work, no world; allocates
    pub fn install_graph(&self, slot: GraphSlot, graph: BoundGraph) -> Result<(), TaskError>; // time 3: step graph by node S6; service graph by the conductor, between two lots of the track
    pub fn attach_current_thread(&self, role: AttachedRole, occupancy: CoreOccupancy) -> Result<AttachedThread, TaskError>; // refused at once from a task (task.wait_inside_task) or on a worker outside a task (task.wait_on_worker): `002-boucle-d-image` A32
    pub fn spawn_dedicated(&self, spec: DedicatedSpec,
                           body: Box<dyn FnOnce(&DedicatedContext) + Send>) -> Result<DedicatedThread, TaskError>;
    pub fn spawn_fixed(&self, kind: &'static TaskKind, payload: TaskPayload, band: Band) -> Result<(), TaskError>;
    pub fn spawn_boxed(&self, band: Band, traits: TaskTraits,
                       body: Box<dyn FnOnce(&TaskContext<'_>) + Send>) -> Result<TaskHandle, TaskError>; // off-frame only
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError>;
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError>;
    pub fn signal_milestone(&self, milestone: MilestoneRef);
    pub fn job_runner(&self) -> JobRunner;                                   // implements 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md's BackgroundRunner
    pub fn status(&self) -> SchedulerStatus;                                 // read by task.* commands, never in a frame
    pub fn stop(self) -> StopReport;                                     // also the drop of the last Arc; from a task or a worker it waits for no worker (`002-boucle-d-image` A34)
    pub fn stop_here(&self) -> StopReport;                               // the host's stop, whatever other handles live; waits as stop does
}
pub struct LoopPlayer; // the attachment by which the thread of a loop plays what has no worker, behind the frontier of a worker (§3.24)
impl LoopPlayer {
    pub fn new(scheduler: &Scheduler, name: &'static str, family: Family, waker: Waker) -> Self; // attached at its first slice; poses no class; the waker ends the sleep of the loop (§3.9)
    pub fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>>; // just before the wait of the loop; None: play instead (§3.9)
    pub fn leave(&mut self); // nothing left to play: gives its place and its arena back (§3.7)
    pub fn rest(&mut self); // attached, plays nothing now: says its cache of the graphs is clean (§3.7)
    pub fn pump(&mut self, scheduler: &Scheduler, budget: NanoDuration) -> Result<PumpReport, TaskError>;
    pub fn pump_service(&mut self, scheduler: &Scheduler, budget: NanoDuration) -> Result<PumpReport, TaskError>; // the bands of the service too, whatever its workers
}
pub struct LoopSleep<'a>; // the loop among the sleepers of each family without a worker, held during its wait
impl LoopSleep<'_> {
    pub const fn until(&self) -> Option<Nanos>; // the deadline of the timers bounds it
}
pub struct AttachedThread; // !Send: belongs to the thread that attached
impl AttachedThread {
    pub fn woken_by(&self, waker: Waker); // its loop sleeps by a wait of its own, which the waker ends
    pub fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>>; // the same, for a loop that plays on its own attachment
    /// 002-boucle-d-image/001-frame-sommaire-et-validation.md's lots (step or service): the input is moved in, without allocation, and comes back
    /// through the registered port with the report, whatever happens (end, early end, fault).
    /// Posts one start task; evaluates no plan, runs nothing.
    pub fn run_graph_owned(&mut self, slot: GraphSlot, band: Band, version_base: VersionBase,
                           input: Box<dyn RunInput>, port: PortId) -> Result<RunTicket, RunRefused>;
    pub fn run_graph(&mut self, slot: GraphSlot, band: Band, version_base: VersionBase) -> Result<RunTicket, TaskError>;
    pub fn run_graph_after(&mut self, slot: GraphSlot, band: Band, after: RunTicket) -> Result<RunTicket, TaskError>;
    pub fn wait(&mut self, ticket: RunTicket) -> Result<WaitReport, TaskError>; // cooperative for a Participant
    pub fn is_done(&self, ticket: RunTicket) -> bool;
    pub fn pump(&mut self, budget: NanoDuration) -> Result<PumpReport, TaskError>; // tasks bound to this thread; task.wait_inside_task from a task
    pub fn prewake(&self, family: Family, count: u32);
}
pub struct RunRefused { pub error: TaskError, pub input: Box<dyn RunInput> } // queue full, unknown port...: the input comes back; retry next cycle
pub struct VersionBase(pub u64);                                            // the track's; advanced by the node count at each re-arm
pub struct PortId(u16);
pub struct WorkerCounts { pub frame: u32, pub service: u32, pub blocking_allowed: u32 }
pub trait FrameTask: Send + Sync + 'static {                                // holds what it reaches since it was built
    fn plan(&self, input: &PlanInput) -> WorkPlan;                          // blocks this run; 0 = nothing to do
    fn run(&self, ctx: &TaskContext<'_>, blocks: core::ops::Range<u32>) -> Result<(), TaskFault>;
    fn finish(&self) {}                                                     // once per execution, by the worker of the last batch
    fn bind(&mut self, binding: &mut dyn core::any::Any) -> Result<(), BindError> { let _ = binding; Ok(()) } // time 2; default: needs nothing
}
pub struct CompiledGraph { /* Arc<GraphBody>, made at compile time (background work) and held alone until installed; nodes with an empty place for their storage share */ }
impl CompiledGraph {
    /// Time 2, in the service lot, out of a step: Arc::get_mut on the body (sole owner), then bind on every node, in rank order; no allocation.
    pub fn bind(self, binding: &mut dyn core::any::Any) -> Result<BoundGraph, BindRefused>;
}
pub struct BoundGraph { /* the same Arc<GraphBody>; the only thing install_graph accepts, which moves the Arc into the slot: a pointer swap, no allocation */ }
pub struct BindRefused { pub node: &'static str, pub error: BindError, pub graph: CompiledGraph } // retry at the next service
pub struct BindError { pub code: ErrorCode }
pub struct WorkPlan { pub blocks: u32, pub rows: Option<u32> }              // rows: occupied rows, optional (004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.9)
pub enum ExclusiveOutcome { Continue, RepeatStep, Finish, EndRun }          // RepeatStep, Finish: final node only; EndRun: any exclusive node
pub trait ExclusiveTask: Send + Sync + 'static {
    fn run(&self, ctx: &TaskContext<'_>, input: &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>;
    fn bind(&mut self, binding: &mut dyn core::any::Any) -> Result<(), BindError> { let _ = binding; Ok(()) }
}
pub struct GraphSpec { pub nodes: Vec<NodeSpec> }
pub struct NodeSpec { pub name: &'static str, pub module: ModuleName, pub band: Band, pub affinity: Option<AttachedId>,
                      pub access: AccessSet, pub order: Vec<OrderConstraint>, pub kind: NodeKind,
                      pub presence: Option<ModulePresence> }   // None: an engine-core node; Some: read before the plan
#[derive(Clone)] pub struct ModulePresence { /* shared AtomicBool: infrastructure, not game data */ }
impl ModulePresence {
    pub fn new_absent() -> Self;          // by the module host, once per module, at declare
    pub fn set_present(&self);            // node S3, after the module's install succeeded
    pub fn set_absent(&self);             // node S3, at the start of the module's stop
    pub fn is_present(&self) -> bool;     // read by the worker before a node's plan: one relaxed load
}
pub enum NodeKind { Parallel(Box<dyn FrameTask>), Exclusive(Box<dyn ExclusiveTask>), Milestone }
pub struct AccessSet { /* reads, writes: BitSet of AccessKey (the world's keys, 004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §3.4) */ }
pub struct NodeRank(pub u32);                                               // stable while the spec is unchanged
pub struct TaskContext<'t> { /* participant, band, version base, node rank, graph version, scratch, cancel flag, step budget */ }
impl<'t> TaskContext<'t> {
    pub fn scratch(&self) -> &TaskScratch<'t>;                              // 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md §6.1, level (a)
    pub fn participant(&self) -> ParticipantIndex;
    pub fn node_rank(&self) -> NodeRank;
    pub fn version(&self) -> u64;                                           // version base of the step + node rank
    pub fn spawn_child(&self, kind: &'static TaskKind, payload: TaskPayload) -> Result<(), TaskError>; // counted in the node
    pub fn is_cancelled(&self) -> bool;
    pub fn suspensions(&self) -> Option<SuspensionMark>;   // what Scheduler::suspensions_moved compares (§3.24 point 1)
    pub fn is_suspended(&self, node: NodeRank) -> bool;    // a node of the graph the task runs for
    pub fn should_yield(&self) -> bool;
    pub fn publish_progress(&self, ratio: f32, step: &'static str);
}
pub struct TaskKind { pub name: &'static str, pub run: fn(&TaskContext<'_>, TaskPayload) }
pub struct TaskPayload(pub [u64; 4]);
pub struct WorkerLocal<T> { /* one CacheAligned cell per POSSIBLE participant: task.max_participants
                                + task.attached_participants_max, made at creation; workers added
                                at run time (§3.15) stay under it, so it never grows; exact integer
                                reductions only (§3.18) */ }
impl<T: Send> WorkerLocal<T> {
    pub fn new(scheduler: &Scheduler, make: impl FnMut() -> T) -> Self;
    pub fn with_mut<R>(&self, ctx: &TaskContext<'_>, f: impl FnOnce(&mut T) -> R) -> R; // own cell: never contended
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut T>;              // reduction, exclusive
}
pub struct BlockOutput<T> { /* one cell per block of the plan, read back in block order (§3.18) */ }
impl<T: Send> BlockOutput<T> {
    pub fn with_capacity(cases: u32, make: impl FnMut() -> T) -> Self;     // anyone, off-frame (a node, or the world in its shared storage)
    pub fn begin(&self, cases: u32) -> Result<(), OutputError>;            // at a barrier; NeedsGrowth, or task.output_busy
    pub fn grow(&mut self, cases: u32, make: impl FnMut() -> T);           // allocation, counted out of steady state
    pub fn room(&self) -> usize;   // the bytes its cases hold, each alone on its line: what its owner counts its memory by (`002-boucle-d-image` A21.12 (c))
    pub fn write<R>(&self, block: u32, f: impl FnOnce(&mut T) -> R) -> Result<R, OutputError>;
    pub fn read_in_order(&self) -> impl Iterator<Item = BlockCase<'_, T>>;
}
pub struct RunTicket { /* slot + generation */ }
pub enum AttachedRole { Conductor, Main, Participant(&'static str) }
pub trait RunInput: Send + 'static { fn as_any_mut(&mut self) -> &mut dyn core::any::Any; }
pub trait CompletionPort: Send + Sync { fn finish(&self, input: Box<dyn RunInput>, report: &RunReport, outcome: RunOutcome); }
pub struct RunReport { /* fixed size, reused: nodes run and skipped, steps, batches, overruns, version_base_end, per-node times if enabled */ }
pub enum RunOutcome { Done, Ended { node: &'static str, steps_completed: u32 }, Failed { node: &'static str, origin: NodeOrigin, code: ErrorCode } }
// third pass (DEC-204, §3.24): a system lot that panics returns Panicked; its node is suspended from the next step
pub enum LotOutcome { Done, Panicked }
// third pass (DEC-211, DEC-215, §3.24 point 6): threads come from a provider chosen once by the facade
pub trait ThreadProvider: Send + Sync {
    fn spawn(&self, name: &str, body: Box<dyn FnOnce() + Send>) -> Result<(), TaskError>;   // NativeThreads: std::thread; NoThreads: refused
    fn max_threads(&self) -> u32;  fn caller_may_block(&self) -> bool;  // false on the browser main thread: no blocking wait ever
}
pub struct NativeThreads;  pub struct NoThreads;
pub enum PanicPolicy { Suspend, Stop }                                 // task.panic.on_system
pub struct SuspendedSystem { pub node: NodeId, pub module: ModuleName, pub step: TickIndex }   // listed by task.status; task.system.resume
pub struct TaskTraits { pub blocking: bool, pub family: Option<Family> }  // family: Some(Frame) = taken only by frame workers, between runs (§3.13)
pub struct DedicatedSpec { pub name: &'static str, pub class: ThreadClass, pub stack_bytes: usize, pub occupancy: CoreOccupancy }
// second pass (§3.23)
pub enum DedicatedRole { Service, Peripheral { clock: bool } }               // DedicatedSpec gains `role`
pub struct CacheDomain { pub units: UnitSet, pub last_level_bytes: Option<u64>, pub memory_node: u16 }  // CpuTopology gains `domains`, `memory_nodes`
pub enum CapacitySource { Capacity, MaxFrequency, CoreType, NamesOnly }   // which link of the Linux fallback chain served
pub trait PerfHintSink: Send {                                              // empty by default (NoPerfHint); Android in P2/P7
    fn open(&mut self, threads: &[OsThreadId], target_ns: u64) -> PerfHintState;
    fn report_actual(&mut self, work_ns: u64);  fn set_target(&mut self, target_ns: u64);  fn close(&mut self);
}
pub enum Determinism { Required, Free }                                    // NodeSpec and JobSpec gain `determinism`, `gpu_variant: Option<GpuVariantId>`
pub struct GpuVariantId(pub u32);                                          // declared, never chosen in P1 (DEC-173)
// TimerSpec gains `tolerance_ns: Option<u64>` (default: task.timer.tolerance_fraction of its period)
// third pass (§3.25 point 3): the speed probe, run by a frame worker about to sleep, never by the conductor
pub fn run_probe_loop(iterations: u32, clock: &MonotonicClock) -> Nanos;  // L1: fixed integer loop, no memory
pub struct SpeedProbe { pub ratio_to_reference: f32, pub throttled: bool, pub age: Nanos }   // fact cpu.throttled; task.throttled / task.unthrottled; age in task.topology.get
// L2: the worker runs it before sleeping, outside any lot, only when nothing is in flight (or past task.throttle.max_probe_age_ms)
// AttachedThread gains `set_timer_slack(&self, ns: Option<NonZeroU64>) -> Result<(), TaskError>`: Linux by rustix, elsewhere `task.unsupported_on_platform` (002-boucle-d-image/001-frame-sommaire-et-validation.md §3.16)
pub enum JobStep { Done, Continue }
pub trait JobTask: Send + 'static { fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep; } // resumable; owns its buffers (§3.13)
pub struct JobHandle; impl JobHandle { pub fn cancel(&self); }             // flag read between two steps
```

Codes d'erreur (domaine `task`, liste fermée, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3) : `task.pool_full`,
`task.inbox_full`, `task.lane_full`, `task.graph_busy`, `task.graph_cycle`,
`task.graph_band_inversion`, `task.graph_exclusive_unordered`, `task.unknown_graph`,
`task.too_many_graphs`, `task.wait_inside_task`, `task.wait_on_worker`,
`task.access_conflict`, `task.input_busy`, `task.blocking_in_frame_band`,
`task.blocking_on_frame_worker`, `task.repeat_not_final`, `task.unknown_port`,
`task.output_busy`, `task.queue_full`, `task.inbox_too_small`, `task.port_table_full`,
`task.bind_failed`, `task.node_unbound`,
`task.class_refused`, `task.thread_spawn_failed`, `task.too_many_threads`,
`task.timer_table_full`, `task.topology_invalid`, `task.stopping` ; complétée le 2026-11-19 des
codes que les passes suivantes ont introduits sans les y inscrire : `task.blocking_without_worker`
(§3.24 point 6), `task.unsupported_on_platform` (§4, `set_timer_slack`),
`task.gpu_variant_on_deterministic_node` (§3.23) et `task.system_not_suspended` (§9,
`task.system.resume`) ; et, par l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive), `task.task_panicked` (la tâche de la réserve
attendue a paniqué) et `task.outcome_lost` (elle a fini, mais son issue n'est plus gardée : une
tâche plus récente de la même place a paniqué avant la lecture) ; et `task.job_panicked` (le pas
d'un travail par étapes a paniqué : l'état du travail le porte ; accordé par l'ancien texte `034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot` (archive)
point 27) ; et `task.node_not_a_system` (l'interrupteur visé sur un nœud qui n'est pas un système, ou sur un jalon ; l'ancien texte `050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts` (archive) point 2 et 60 point 6) ; et `task.milestone_with_presence` (un jalon qui déclare la présence d'un module, refusé à la compilation ; l'ancien texte `060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit` (archive) point 7).

