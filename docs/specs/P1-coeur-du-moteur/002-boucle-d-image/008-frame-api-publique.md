# frame — 4. API publique
Index : [frame.md](001-frame-sommaire-et-validation.md)

## 4. API publique

Esquisses. Les génériques publics se limitent aux canaux de publication et aux tampons de
commandes, qui sont des conteneurs (justification D14 de `core.md`).

```rust
// t3dd_frame — time
pub struct SimInstant(pub u64);
pub struct SimClock { pub tick: TickIndex, pub start: SimInstant, pub end: SimInstant } // changes every tick
pub struct SimStep { pub duration_ns: u64, pub seconds: f32, pub seconds_f64: f64 }     // nominal
pub enum StepMode { Fixed, Variable }
pub enum ClockMode { Realtime, AsFastAsPossible, Lockstep, External }   // Lockstep, External: second pass (§3.16)
pub fn tick_start(anchor: RateAnchor, tick: TickIndex) -> SimInstant;                  // exact integer arithmetic
pub fn tick_at(anchor: RateAnchor, at: SimInstant) -> TickIndex;                        // k0 + rate.index_at_ns(at - instant0): last tick starting at or before `at` (core.md §3.13)

// tracks
// TrackId(u16) lives in t3dd_base (core.md); its meaning and allocation are here
pub enum TrackState { Awake, Asleep { since: TickIndex, until: Option<TickIndex> }, Paused { at: TickIndex } }
pub struct TrackSpec { pub name: NameId, pub rate: Rate, pub step_mode: StepMode, pub paused: bool }   // rate: Rate since the second pass (DEC-181)

// conductor
pub trait ConductorWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause;    // early return on wake(); spurious allowed
    fn wake_handle(&self) -> WakeHandle;
}
pub struct ParkWaiter;
#[derive(Clone)] pub struct WakeHandle { /* the conductor's std::thread::Thread */ }
impl WakeHandle { pub fn wake(&self); pub fn to_waker(&self) -> std::task::Waker; } // lock-free, never allocates; the waker is handed to the journal by the facade
pub struct FrameCompletionPort { /* fixed-capacity lock-free queue + per-run notify flags + one RunEndHook slot per lot kind */ }
/// Called by FrameCompletionPort::finish on the worker, before deposit, when the outcome is not Done (frame-L2 holds the slot, frame-L3 writes the step lot's hook).
pub type RunEndHook = fn(input: &mut dyn RunInput, outcome: &RunOutcome);
// implements ordonnanceur.md's CompletionPort; registered once, owned shared by the scheduler (§13)

pub struct FrameConductor;
impl FrameConductor {
    pub fn new(settings: &FrameSettings, waiter: Box<dyn ConductorWaiter>, attached: AttachedThread) -> Result<Self, FrameError>;
    pub fn add_track(&mut self, spec: TrackSpec, world: World) -> Result<TrackId, FrameError>;   // grows the table (§3.4)
    pub fn set_output_stage(&mut self, stage: Box<dyn OutputStage>);
    pub fn run(&mut self, services: &mut dyn ServiceSource) -> Result<RunReport, FrameError>;  // returns at engine.stop
}

// the step graph template (§3.7)
pub enum PhaseName { Boundary, Simulate, React, Publish }
pub struct StepTemplate { /* phases, exclusive nodes, application points */ }
impl StepTemplate {
    pub fn assemble(self, target: &StepTarget<'_>, systems: &[StepSystem]) -> Result<StepGraph, FrameError>; // compiled without the world, then by the scheduler (amendment 12 point 60)
}

// service (§3.8): the facade hands over what a track's service lot needs
pub trait ServiceSource {
    fn pending(&self, track: TrackId) -> ServiceDemand;                // a few atomic loads
    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle; // moves RunningModules out
    fn give_back(&mut self, bundle: ServiceBundle);
}
pub struct ServiceBundle { /* returned worlds; served: owns the served modules (RunningModule), trimmed by the exclusive part of S5; compiled graphs waiting to be bound; reserved world ids of tracks being born */ }
// MainServiceLoad (the state of the main track's service, moved into each of its service lots) gains
// `pub modules_due: Option<Nanos>`: None at creation; written by node S3 at each lot of the main track
// (None in a lot that came without the host of the modules), read by node S6, which writes ServiceDue at
// the nearer of SettingsService::next_due and it (amendment 7 point 6, accord of 2026-12-01, draft by the
// architect, DEC-233; core.md amendment 25 point 287)

// output stage (P1 test stage, P3 render preparation)
pub trait OutputStage: Send {
    fn image_due(&self, now: Nanos) -> Option<ImageRequest>;           // P2: target time, display cadence
    fn system_image_requested(&mut self) {}                            // amendment 13 point 91: the system asked for an image of this stage; called at most once per stage and per cycle, before image_due, a led master too; a mark the stage keeps is lowered in image_due, never in image_done (amendment 21 point 48 (c)); default: nothing
    fn system_image_requested_at(&mut self, display_at: Nanos) { self.system_image_requested() }   // amendment 22 point 10 (c): served at the first due image whose target display time is not earlier than display_at by more than half a period; default: now
    fn rest(&mut self, resting: bool) {}                               // amendment 22 point 10 (a): told by the conductor alone; true once, at a due image refused for lack of news; false at the first news; on true, a stage lowers what would make it due without a new signal (PresentStage: its departure flag; point 12, m2), never a dated time it holds (point 12, M-F1); default: nothing
    fn image_group(&self) -> Option<ImageGroup> { None }   // amendment 39 point 7: read when the stage is added; never two images of one group out, the stages of a group take turns
    // next_due (amendment 13 point 2), its contract at rest (amendment 22 point 10 (a) (3)): a stage that follows next_due, at rest and holding a dated time, returns the deadline of the first due image that serves it (not earlier than the time asked minus half a period)
}
#[derive(Clone, Debug)] pub struct ImageRequestHandle { /* the table of the requests, shared; Send + Sync */ }   // amendment 13 point 91, amendment 21 point 46; the table itself stays inside the crate
impl ImageRequestHandle { pub fn request(&self, stage: OutputId); pub fn request_all(&self); }   // no lock, no allocation; wakes the conductor only when it rests
impl ImageRequestHandle { pub fn request_at(&self, stage: OutputId, display_at: Nanos); }   // amendment 22 point 10 (c): fetch_min on the stage's dated word, then its dated bit, then, like request, the stage's bit in the summary word and a wake of the conductor when it rests (point 12, m1); the producer poses its next time again at each image it prepares
impl FrameConductor { pub fn image_requests(&self) -> ImageRequestHandle; }
// amendment 22 point 3: what changes the image continuously says so; Send + Sync, taken at installation
#[derive(Clone, Debug)] pub struct OutputActivity { /* one stage and one module: the stage's table of places (one atomic word each: taken, generation, count) and its total */ }
impl OutputActivity { pub fn register(&self, holder: &'static str) -> Result<ActivityKey, FrameError>; }   // outside the image; at most frame.output.activity_holders_max places; FrameError::ActivityHoldersFull (frame.activity_holders_full) beyond
#[derive(Debug)] pub struct ActivityKey { /* one place; not Clone: owned by its module, dropped with it */ }   // drop: the place is given back, every hold still out with it
impl ActivityKey { pub fn hold(&self) -> ActivityHold; }      // adds to the total, then to its place; 0 -> 1 of the total raises the stage's request (wakes a resting conductor)
pub struct ActivityHold { /* place and generation; drop gives the share back, after an unwinding panic too, only in its own generation; 1 -> 0 asks one last image */ }
impl FrameConductor { pub fn output_activity(&self, stage: OutputId, module: ModuleName) -> OutputActivity; }
impl FrameConductor { pub fn release_activities(&self, module: ModuleName); }   // called by the host after the stop of a module (asked of core.md): gives back every place of the module
// ConductorStatus gains `pub system_image_requests: u64` (the cycles that found the summary word raised) and `pub system_image_wakes: u64` (the requests that woke the conductor at rest) (amendment 21 point 46)
pub struct DisplayCadence { pub nominal_ns: u64, pub variable_range: Option<(u64, u64)> } // supplied by P2
// second pass (§3.16)
pub trait PresentationClock: Send {                                       // filled per platform by P2; simulated by the P1 test stage
    fn cadence(&self) -> DisplayCadence;  fn next_target(&self) -> Option<Nanos>;  fn last_gpu_end(&self) -> Option<Nanos>;
    fn last_presented(&self) -> Option<(FrameIndex, Nanos)>;  fn frame_generation(&self) -> bool;  fn may_follow_sim(&self) -> bool;
}
pub enum PacingMarker { SimStart, SimEnd, RenderPrepStart, RenderPrepEnd, Present }
pub trait PacingMarkers: Send { fn mark(&self, marker: PacingMarker, image: FrameIndex); }   // always called; empty in P1
pub struct ExternalTick { pub at: Nanos, pub image: Option<u64>, pub timecode: Option<Timecode>, pub wall: Option<WallTime>, pub display_at: Option<Nanos> }
// `timecode` is read in the format the source declares; a change of format is a loss then a new registration
pub trait ExternalClockSource: Send {                                     // runs on a Peripheral thread (ordonnanceur.md §3.23)
    fn kind(&self) -> ClockSourceKind;  fn cadence(&self) -> Rate;  fn timecode_format(&self) -> Option<TimecodeFormat>;
    fn run(&mut self, out: &mut SpscRing<ExternalTick>, wake: &WakeHandle, stop: &DedicatedContext);
}
pub enum ClockSourceKind { Test, Genlock, Timecode, Ptp, XrRuntime, Audio }
pub struct WaitPrecision { pub p99_ns: u64, pub p999_ns: u64, pub method: WaitMethod }   // ConductorWaiter gains `fn precision(&self) -> WaitPrecision`
pub struct FutexDeadlineWaiter;                                          // Linux, Android: absolute monotonic deadline (rustix futex wait_bitset), taken if B1 asks
pub struct HelperSleepWaiter;                                             // safe Windows fallback: frame.wait.helper_threads helpers (2), std::thread::sleep + unpark
pub struct FrameLoad { pub cpu_ns: u64, pub gpu_ns: Option<u64>, pub period_ns: u64 }    // per output stage, per image (DEC-173)
pub struct OutputId(u16);  // `FrameConductor::add_output_stage(&mut self, scheduler: &Scheduler, name: NameKey, stage: Box<dyn OutputStage>, graph: BoundGraph) -> Result<(OutputId, u32), FrameError>` (the stage and the generation of its place); while running, a module asks through `OutputBoard::add_stage` and removes by dropping its `StageLease`; an activity is taken by `output_activity(stage, generation, module)` (amendments 39 and 42 point 9)
pub struct SystemFamily { pub name: NameKey, pub cadence: FamilyCadence, pub default_budget_permille: u32, pub passes: Option<FamilyPasses> }  // declared by a module; the only budget
// setting is frame.family.<name>.budget_permille, whose default this field gives; quota recorded per step
pub enum FamilyCadence { EveryStep, OneIn(NonZeroU32), Rate(Rate), SubSteps(NonZeroU32) }   // SubSteps: n runs per step, dt / n each
pub struct StepQuota { /* system parameter: units allowed this step, recorded for replay */ }
// third pass (§3.17): hooks and services offered by the loop; each is absent, or a null pointer, without its module
pub trait CodeSwap: Send { fn has_pending(&self) -> bool; fn swap(&mut self, ctx: &mut ServiceContext<'_>) -> Result<Option<SwapReport>, FrameError>; }   // P7's reloader, between two steps; `has_pending` is one read, `swap` runs only when it said so (amendment 13 point 85)
pub enum ServiceHook { CodeSwap(Box<dyn CodeSwap>) }                    // FrameConductor gains `set_service_hook(&mut self, hook: Option<ServiceHook>)`
pub struct EffectClockRules { pub rate: Rate, pub max_steps_per_image: u32, pub follow_game_pause: bool }   // the three values of frame.effects.*, given by the effects module
pub struct EffectClock { /* exact whole count of nanoseconds, scale, paused, rules */ }
impl EffectClock {
    pub fn new(rules: EffectClockRules) -> Self; pub fn rules(&self) -> EffectClockRules; pub fn set_rules(&mut self, rules: EffectClockRules);
    pub fn advance(&mut self, shown: Nanos) -> u32;                     // effect steps due this image, at most frame.effects.max_steps_per_image
    pub fn pause(&mut self); pub fn resume(&mut self); pub fn set_game_paused(&mut self, paused: bool); pub fn set_scale(&mut self, scale: f32);
    pub fn skip(&mut self, by: RationalTime); pub fn prewarm(&mut self, span: RationalTime) -> u32;   // steps to run before the first image
    pub fn now(&self) -> RationalTime; pub fn age(&self, born: RationalTime) -> RationalTime; pub fn given_up(&self) -> u64;   // now and age at 10⁹ per second, never going back when the rate changes (amendment 21 point 37); given_up: steps dropped by the cap per image
}
pub enum ConductorDrive { Owned, Host }                                  // third pass: Host = the page calls run_one_image (§3.17 point 9)
// FrameConductor gains `run_one_image(&mut self, host_time: Nanos, display_at: Option<Nanos>) -> Result<ImageOutcome, FrameError>` (Host only; never waits)
pub struct InterfaceStage { /* image-graph node of the ui module: budget = frame.ui.budget_permille of the image period; never waits */ }

// slots and publication (§3.9)
#[repr(C, align(16))]
pub struct TransformRecord { pub instance: u32, pub flags: u32, pub position_high: [f32; 3], pub position_low: [f32; 3],
                             pub rotation: [f32; 4], pub scale: [f32; 3], _reserved: u32 }   // 64 bytes
pub struct FrameSlot { /* lanes: borrow-checked-at-run-time FrameBuffers; per-tick segment index; channels */ }
pub struct PublishChannel<T: Copy + Send + 'static> { /* typed handle, declared at a module's `declare` */ }
pub struct SlotStep { pub clock: SimClock, pub real: Option<RealAnchor>, pub ends: SegmentEnds, pub complete: bool }   // one entry of the index of the steps of a slot
pub struct SegmentEnds { /* where the step ends in each family of lanes */ }  pub struct PublishedStep<'s> { /* clock, anchor, lanes of one step */ }
pub struct PublishedSteps<'s>;   // Iterator<Item = PublishedStep<'s>> + ExactSizeIterator, no allocation (amendment 21 point 47 (a))
pub struct SlotPublication;  pub struct Lanes;  pub struct SegmentIndexFull;
impl FrameSlot { pub fn steps(&self) -> PublishedSteps<'_>; pub fn step_index(&self) -> &[SlotStep]; pub fn publication(&self) -> &SlotPublication; pub fn anchored(self, real: RealAnchor) -> Self; pub fn close_tick(&mut self, clock: SimClock) -> Result<(), SegmentIndexFull>; pub fn release_capacity(&mut self, keep: usize) -> usize; }   // release_capacity: replaced by release_capacity_keeping at frame-vidage (point 5)
pub struct SlotSettings;  pub struct SettingsExtraction;  pub struct CopyRefused;   // the settings of the render, copied at the extraction
pub struct ChannelDecls;  pub struct ChannelsFull;  pub struct SlotChannels;   // the channels of the modules, indexed by step; amendment 55 point 13 (draft, DEC-233): ChannelDecls and ChannelsFull replaced by ChannelRegistry (OutputBoard::channels), the one way to declare a channel
impl TransformRecord { pub fn new(instance: u32, flags: u32, position: WorldPosition, rotation: Quat, scale: Vec3) -> Self; pub const fn has(&self, mask: u32) -> bool; pub fn position(&self) -> WorldPosition; pub fn rotation(&self) -> Quat; pub fn scale(&self) -> Vec3; }
pub fn split_position(position: WorldPosition) -> ([f32; 3], [f32; 3]);  pub const TRANSFORM_RECORD_BYTES: usize = 64;  pub const TRANSFORM_RECORD_ALIGN: usize = 16;
pub mod flags { /* TELEPORT, SHEARED, VANISHED, LATE_IN, LATE_OUT, CPU_IN, CPU_OUT, LATE_MEMBER, CPU_MEMBER; APPEARED reserved to the format, never set */ }
pub struct LatePresented;  pub struct CpuInterpolated;  pub static DISPLAY_SET_TYPES: ComponentSet;
pub const PUBLISH_SETS: &[&SettingSetDecl];  pub const PUBLISH_THREADS_MOST: u32;  pub const COPY_SATURATION_FACT: &str;
pub fn publish_threads(workers: Option<u32>, saturation: Option<u32>, fastest: Option<u32>) -> u32;  pub fn copy_saturation_threads(throughputs: &[u64], min_gain_permille: u32) -> Option<u32>;
impl StepTemplate { pub fn publish_cases(self, cases: NonZeroU32) -> Self; }
pub mod codes { /* in publish: PUBLISH_CASES_SHORT, PUBLISH_ABSENT, PUBLISH_SETTINGS_MISSING; in interp: INSTANT_NOT_KEPT, FOLLOW_SIM_UNAVAILABLE */ }

// interpolation
pub enum InterpolationMode { Auto, Interpolate, Latest, Extrapolate, FollowSim }   // FollowSim: second pass (T-CPU-21)
pub struct DisplayInstant { pub tau: SimInstant, pub fraction: f32 }  // the single number a GPU consumer needs
pub struct CpuInterpolation { /* SoA over a registered entity set: previous, last, last_end */ }
impl CpuInterpolation {
    pub fn new(track: TrackId, account: MemoryAccount, members: usize, steps: usize) -> Self; pub fn set_extrapolate_max_ticks(&mut self, ticks: u32); pub fn set_snap_distance(&mut self, metres: f64); pub fn read_track_copy(&mut self, copy: &dyn SettingSetValue); pub fn members(&self) -> usize; pub fn starved(&self) -> u64; pub fn shown(&self) -> Option<SimClock>; pub fn kept(&self) -> Option<(SimInstant, SimInstant)>;
    pub fn apply(&mut self, slot: &FrameSlot);
    pub fn sample(&mut self, at: DisplayInstant, mode: InterpolationMode, out: &mut FrameBuffer<InterpolatedTransform>);
    pub fn sample_at(&mut self, at: SimInstant, out: &mut FrameBuffer<InterpolatedTransform>) -> Result<(), FrameError>;  // second pass: exact instant, refused if not kept
    pub fn sample_many(&mut self, at: &[SimInstant], out: &mut FrameBuffer<InterpolatedTransform>) -> Result<(), FrameError>;
}
// cadence of an output stage (amendment 21 points 35, 36), by the exclusive node of its image
pub struct CadenceChoice { pub case: CadenceCase, pub mode: InterpolationMode }   // CadenceCase: Locked, ImagesPerStep(NonZeroU32), StepsPerImage(NonZeroU32), Measured, FollowSim
pub struct CadenceInputs { pub display: DisplayCadence, pub steps: Rate, pub may_follow_sim: bool, pub mode: InterpolationMode, pub lock: CadenceLock, pub tolerance_ppm: u32 }
pub fn choose_cadence(inputs: &CadenceInputs) -> Result<CadenceChoice, FrameError>;   // frame.follow_sim_unavailable
pub struct DelayRules { pub window_ticks: u32, pub quantile_permille: u32, pub margin_fraction: u32, pub slew_fraction: u32, pub starved_raise_fraction: u32 }
impl DelayRules { pub fn check(&self) -> Result<(), FrameError>; }   // setting.out_of_range, by the ranges of FrameInterpolationSettings
pub struct DelayMeter;   // the measure of the display delay D of one output stage
impl DelayMeter { pub fn new(rules: DelayRules, step_ns: u64) -> Result<Self, FrameError>; }
impl DelayMeter { pub fn set_rules(&mut self, rules: DelayRules) -> Result<(), FrameError>; }
impl DelayMeter { pub fn reload_window(&mut self, window_ticks: u32) -> Result<(), FrameError>; }   // keeps D
pub struct OutputCadence;   // the cadence case of one output stage, its delay meter and its blend
impl OutputCadence { pub fn new(first: CadenceChoice, rules: DelayRules, step_ns: u64) -> Result<Self, FrameError>; }   // first: given by choose_cadence, never a mode written in the code
impl OutputCadence { pub fn choose(&mut self, inputs: &CadenceInputs, blend_ticks: u32, now: Nanos) -> Result<CadenceChoice, FrameError>; }
impl OutputCadence { pub fn choice(&self) -> CadenceChoice; }
impl OutputCadence { pub fn mode(&self) -> InterpolationMode; }   // what the image is drawn in: interpolate during a blend towards a case that shows the last step
impl OutputCadence { pub fn take_slot(&mut self, slot: &FrameSlot, taken: Nanos); }
impl OutputCadence { pub fn instant(&mut self, start: Nanos, real: RealAnchor, newest: SimClock, starved: bool) -> DisplayInstant; }
impl OutputCadence { pub fn meter(&self) -> &DelayMeter; pub fn meter_mut(&mut self) -> &mut DelayMeter; pub fn changes(&self) -> u64; }
impl DelayMeter { pub fn rules(&self) -> DelayRules; pub fn step_ns(&self) -> u64; pub fn set_step(&mut self, step_ns: u64); pub fn record(&mut self, delay_ns: u64); pub fn measured(&self) -> usize; pub fn centile(&self) -> Option<u64>; pub fn target(&self) -> Option<u64>; pub fn image(&mut self, starved: bool) -> Option<u64>; }
pub struct StageRules { pub delay: DelayRules, pub mode: InterpolationMode, pub lock: CadenceLock, pub tolerance_ppm: u32, pub extrapolate_max_ticks: u32 }
impl StageRules { pub fn of(interpolation: &FrameInterpolationSettings, cadence: &FrameCadenceSettings) -> Self; pub fn read_changed(&self, copies: &PublishedCopies) -> Option<Self>; }
pub enum CadenceLock { Auto, Off }
pub trait LatePresentation: Send { fn present(&self, last: &Placement, inputs: &InputSinceBoundary, target_display: Nanos) -> Placement; } // P7 writes it; target_display: second pass

// systems
pub struct WakeAt { /* system parameter */ }
impl WakeAt {
    pub fn at(&mut self, tick: TickIndex);
    pub fn after(&mut self, ticks: u32);
    pub fn after_duration(&mut self, duration_ns: u64); // simulated time, turned into a tick by the current rate anchor (§3.10)
}
```

`World`, `Placement`, `GlobalPlacement`, `SystemNodes`, `ApplyNodeFactory`, `GraphSpec`,
`GraphSlot`, `AttachedThread` viennent de `ecs.md` et `ordonnanceur.md` ; `InputSinceBoundary` de P2.

Ajouts de DEC-136 (§3.15), esquisses :

```rust
// always present (generic hooks: no option code)
pub enum TrackRole { Authority, Mirror { authority: TrackId }, Predicting { authority: Option<TrackId> }, View }  // frame-L1
// TrackSpec gains: pub role: TrackRole ; PhaseName gains: Send (reserved, no node in P1)
/// frame-L1: tracks paused and resumed together; a check runs before resuming. Default: alone.
pub struct TrackGroup { pub tracks: InlineVec<TrackId, 2>, pub check: Option<Box<dyn GroupCheck>> }
pub trait GroupCheck: Send { fn may_resume(&self, worlds: &[&World]) -> Result<(), FrameError>; }
/// frame-L2: asked before each lot of the track when one is installed; none: one null-pointer test.
pub trait TrackHook: Send {
    fn next_lot(&mut self, track: TrackId) -> LotChoice;               // asked before each step lot
    fn validate_graph(&mut self, track: TrackId, graph: &GraphDescriptors) -> Result<(), FrameError>; // frame-L3, at each compile
}
pub enum LotChoice {
    Run { graph: GraphSlot, max_ticks: u32 },   // max_ticks >= 1, at most frame.sim.max_ticks_per_job
    NotYet { wake_on: TrackId },                // launch nothing; ask again when a step lot of `wake_on` ends
}
/// frame-L3: chosen when the graph is compiled, never per step.
pub struct StepVariant { pub actions: ActionSource, pub side_nodes: SideNodes,   // next to publication
                         pub sleep_decided: bool, pub publish: PublishPolicy }    // EveryStep | LastOfLot
/// frame-L3: called by node 1 around each game action, and for player changes; none: one Option read.
pub trait BoundaryHook: Send {
    fn before_input(&mut self, stamp: &PlayStamp, command: CommandId) -> Result<(), CommandError>;  // may refuse
    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs);
    fn player_change(&mut self, call: InvocationId, change: &PlayerChange) -> ChangeRoute;          // Here | DatedForGroup (the call answered pending); commandes.md amendment 34 point 1
}
/// frame-L3: called when node S1 deposits a settings version for the track.
pub trait SettingsFanout: Send { fn deposited(&mut self, track: TrackId, version: &SettingsVersion, at: TickIndex); }
// BoundaryInput gains: pub play_limits: PlayLimits — command.play.* read from the track's applied version

// frame-L9 only
pub struct EffectOutbox<'w, T> { /* system parameter */ }
impl<T: Copy + Send + 'static> EffectOutbox<'_, T> { pub fn emit(&mut self, key: u64, value: T); } // key dropped without "rollback"
#[cfg(feature = "rollback")] pub struct EffectLedger { /* frame.effects.ledger_capacity keys, reserved when the track turns predicting */ }
#[cfg(feature = "rollback")]
impl EffectLedger { pub fn admit(&mut self, key: u64, tick: TickIndex, resimulated: bool, now: TickIndex) -> EffectVerdict; } // Emit | Skip | EmitLate | Drop
#[cfg(feature = "paired-tracks")]
pub struct TrackPair { pub authority: TrackId, pub mirror: TrackId }          // one mirror in P1 (§3.15)
#[cfg(feature = "rollback")]
pub struct ResimRequest { pub track: TrackId, pub from: TickIndex }          // to: the current step
```


