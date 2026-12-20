# presentation — 4. API publique
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates : les
seuls traits sont des traits objets appelés à des frontières froides (création d'un producteur,
d'une source de rythme, d'un outil de fabricant) ou une fois par pas et par image (le point
d'accroche de la frontière, l'étage de sortie), comme `frame.md` les définit.

```rust
// --- t3dd_platform (module `window`) ---
define_handle! { pub struct WindowId; }                       // generational, from core.md
pub struct DisplayKey(pub u64);   // native display identity; asked of core.md as a shared type (§13.6)
pub struct DisplayInfo {
    pub key: DisplayKey, pub name: NameId, pub position_px: [i32; 2], pub size_px: [u32; 2], pub scale: f64,
    pub nominal: Rate,                                         // exact where the platform gives a fraction
    pub variable_range: Option<(NanoDuration, NanoDuration)>,  // min and max refresh interval, when read
    pub hdr: HdrCaps, pub adapter: Option<AdapterId>,          // AdapterId from gpu.md
}
pub struct HdrCaps { pub current_headroom: Option<f32>, pub potential_headroom: Option<f32>, pub peak_nits: Option<f32>, pub profiles: OutputProfileSet }
pub enum WindowMode { Windowed, Borderless { display: Option<DisplayKey> }, Exclusive { display: DisplayKey, mode: VideoModeId } }
pub enum CursorMode { Visible, Hidden, Confined, Locked }
pub struct WindowSpec { pub title: NameId, pub size_px: Option<[u32; 2]>, pub mode: WindowMode, pub decorations: bool, pub ime: bool }
pub enum WindowChange { Title(NameId), Size([u32; 2]), Position([i32; 2]), Mode(WindowMode), Cursor(CursorMode), CursorIcon(CursorIconId), Ime(bool), Decorations(bool),
                        Visible(bool), Minimized(bool), Maximized(bool), Focus, Attention(AttentionKind) }   // the system may refuse; window.get says what it did
pub enum WindowNotice {                                        // fixed size; one ring per reader (present thread, frame output, commands)
    Created { id: WindowId }, Resized { id: WindowId, size_px: [u32; 2], scale: f64 }, Moved { id: WindowId },
    Focus { id: WindowId, focused: bool }, Occluded { id: WindowId, occluded: bool }, DisplayChanged { id: WindowId, display: DisplayKey },
    SurfaceRevoked { id: WindowId }, SurfaceRestored { id: WindowId }, CloseRequested { id: WindowId }, Destroyed { id: WindowId },
}
/// Shared hold of the native window (infrastructure, off-frame, one per window, listed by window.list).
/// Implements gpu.md's SurfaceWindow; the last hold is always dropped on the main thread (§3.7).
pub struct WindowKeepAlive { /* winit window, shared */ }
pub struct WindowClient;                                       // Send + Sync; never calls the window system itself
impl WindowClient {
    pub fn request_create(&self, spec: &WindowSpec) -> Result<WindowId, WindowError>;   // window.table_full, window.no_display
    pub fn request_change(&self, id: WindowId, change: &WindowChange) -> Result<(), WindowError>;  // window.stale_handle
    pub fn request_destroy(&self, id: WindowId) -> Result<(), WindowError>;
    pub fn displays(&self) -> DisplayListView<'_>;             // sequenced read, no lock
    pub fn window(&self, id: WindowId) -> Result<WindowView, WindowError>;
}
/// Given the main thread by the facade when the `window` module is present (asked of core.md, §13.6).
pub struct WindowPump;
impl WindowPump {
    pub fn new(attached: AttachedThread, backend: Box<dyn WindowBackend>, producers: PumpProducers, settings: &WindowSettings) -> Result<WindowPump, WindowError>;
    pub fn run(self) -> Result<PumpReport, WindowError>;       // returns when the engine stops; never returns on iOS and the Web (§3.7)
}
/// The contract a realisation fills (winit here, a console kit elsewhere, §3.20); cold calls only.
pub trait WindowBackend {
    fn run(self: Box<Self>, host: &mut dyn PumpHost) -> Result<PumpReport, WindowError>;  // owns the main thread until stop
}
pub trait PumpHost {                                           // what the shared code gives the realisation, on the main thread
    fn on_event(&mut self, event: &PlatformEvent, received: Nanos);      // dated at receipt, written to its ring
    fn take_requests(&mut self, out: &mut dyn NativeWindows);           // create, change, destroy, lend-back of a surface (Apple)
}
pub trait NativeWindows { fn create(&mut self, spec: &WindowSpec) -> Result<NativeWindowId, WindowError>; fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError>; fn destroy(&mut self, id: NativeWindowId); }
pub trait DisplaySource { fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome; fn notifies_changes(&self) -> bool; }

// --- t3dd_input (module `input`) ---
define_handle! { pub struct AttachedDevice; }
#[repr(C, align(64))]
pub struct InputRecord { pub at_ns: u64, pub seq: u32, pub device: u32, pub window: u32, pub kind: InputKind, pub flags: RecordFlags,
                         pub code: u16, pub payload: [u8; 36], _reserved: u32 }             // 64 bytes: a format
pub enum InputKind { Key, Button, Axis, Relative, Wheel, Touch, Text, Attach, Detach }   // repr(u8)
pub struct ProducerRing { /* SpscRing<InputRecord> of core.md + text bytes; exactly one writer */ }
pub struct InputStateBoard { /* per device slot: monotonic sums (AtomicI64, MOTION_SUM_SCALE), sequenced axis values (one writer) or packed injected values, held-button bit words */ }
// The four value kinds an input command takes (a command declared `play = input` by a game module; no other catalogue)
pub enum InputValueKind { Press, Scalar, Planar, Motion }
pub struct InputPress { pub down: bool }  pub struct InputScalar { pub value: f32 }
pub struct InputPlanar { pub x: f32, pub y: f32 }  pub struct InputMotion { pub dx: f32, pub dy: f32 }
pub enum Element { Key(PhysicalKey), Face(FacePosition), Trigger(Side), Stick(Side), Pad(PadControl), MouseAxis(Axis2), MouseButton(u8), Wheel(Axis2), Touch(u8) }   // named by position
pub enum Gesture { Down, Up, Held { ms: Option<u32> }, Tap { ms: Option<u32> }, Double { gap_ms: Option<u32> }, Toggle }   // None: the player's input.gesture.*
pub enum Slot { Whole, X, Y, PlusX, MinusX, PlusY, MinusY }
pub struct SituationMask(pub u64);                             // SITUATION_BITS = 64: one word, one mask test
pub struct MapRow { pub element: Element, pub gesture: Gesture, pub when: SituationMask, pub together: bool, pub command: CommandId, pub slot: Slot }
pub struct SourceShape { pub dead_inner: f32, pub dead_outer: f32, pub radial: bool, pub sensitivity: f32, pub curve_exponent: f32, pub invert: [bool; 2], pub smoothing_ms: Option<u32> }
pub struct InputMap { /* rows ranged by element code, tables reserved at load; one per player once his rows are applied */ }
impl InputMap {
    pub fn load(bytes: &[u8], commands: &InputCommandCatalog, limits: &MapLimits) -> Result<InputMap, MapError>;   // off-frame; unknown_command, kind_mismatch, ambiguous_rows, duplicate_row
    pub fn with_player(&self, rows: &[MapRow], shapes: &[(Element, SourceShape)]) -> Result<InputMap, MapError>; // background job, swapped at a service point
}
pub struct Situations;                                         // per player, one AtomicU64 read at each boundary
impl Situations { pub fn set(&self, player: PlayerId, on: SituationMask, off: SituationMask); }
/// The consumer side of every ring; implements the boundary hook asked of frame.md (§13.6).
pub struct InputSampler;
impl BoundarySampler for InputSampler {
    fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport;   // never allocates, never waits
}
/// Read-only glance at the start of an image and before submission; fills a buffer the image lot owns.
pub struct InputGlance;
impl InputGlance { pub fn read(&self, shown_step: TickIndex, out: &mut LateInputBuffer) -> InputSinceBoundary<'_>; }   // bounded re-reads (input.read_retries)
pub(crate) struct InjectionPort;                               // internal to the crate (amendment 8, point 73): input.event.simulate writes here
impl InjectionPort { pub(crate) fn check(&self, event: &InjectedEvent<'_>) -> Result<CheckedInjection, InputError>; pub(crate) fn begin(&self, events: usize) -> InjectionCall<'_>; }  // two steps (amendment 8, point 78): check writes nothing; only a full queue stops write, said by the warning input.ring_full; CheckedInjection borrows nothing (point 96)
pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, board: &InputStateBoard, stop: &StopToken); }   // gilrs, raw input, a console kit; on its own thread (§3.20)
/// XInput on Windows (rusty-xinput): made and used on t3dd-input-raw only, never shared; its one reader.
pub trait PadPoller { fn poll(&mut self, out: &mut ProducerRing, board: &InputStateBoard, now: Nanos) -> PollReport; }   // never waits on anything but the system call
pub struct ReadAims { /* last boundary instant and step period (written by the sampler), next departure per output (written by each present thread): atomic words */ }
impl ReadAims { pub fn next_read(&self, now: Nanos, lead: NanoDuration) -> Option<Nanos>; }   // None: no pad, or at rest (rest cadence)
// --- t3dd_input: the gamepads under Windows (amendment 12, DEC-268); InputPath gains GameInput ---
pub enum PadPath { GameInput, Fallback, Gilrs, GameController, Off }   // which path serves the gamepads, said by input.gamepad.status
pub enum PadPathReason { Native, Forced, NoRuntime, ApiRefused, WrongMachine, LoadFailed { code: i32 }, FallbackBlocked, NoWindowAutoOff, PathNotOnThisSystem }   // the last two: amendment 12, point 17
pub enum PadWake { Handle, Aimed { handle_stuck: bool } }   // how t3dd-input-raw is woken for GameInput (amendment 12, point 11); said by input.gamepad.status
/// Writes the readings the GameInput boundary hands over (t3dd_win32_bridge::PadSink) into the ring of t3dd-input-raw;
/// fixed tables reserved at switch-on, one slot per device; never allocates, never waits.
pub(crate) struct GameInputPads { /* per slot: last state, last recorded axis values, generation; the clock pair of the last wake */ }
/// The wake floor of the gamepad axes (input.gamepad.axis_change_floor_permille), called by every gamepad producer on every platform
/// (amendment 12, point 26): true when the reading becomes a ring record (|read - last_recorded| >= floor, or read is a bound of the course,
/// or read is the neutral value); the device's slot in InputStateBoard always takes the exact reading, whatever this returns.
pub(crate) fn axis_moved(last_recorded: f32, read: f32, floor: f32, course: AxisCourse) -> bool;   // AxisCourse: Trigger (0..1) or Stick (-1..1)

// --- asked of frame.md (§13.6): the hook and the type it hands to the late presentation, in t3dd_frame ---
// --- coded in P2 by frame-accroche-entrees; LatePresentation, which takes InputSinceBoundary, then by frame-presentation-tardive ---
pub trait BoundarySampler: Send { fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport; }
pub struct BoundaryAt { pub track: TrackId, pub tick: TickIndex, pub now: Nanos }
pub struct LateInputValue { pub player: PlayerId, pub command: CommandId, pub value: [f32; 2] }   // CommandId of commandes.md: no other identity
pub struct InputSinceBoundary<'a> { pub boundary_tick: TickIndex, pub newest_at: Nanos, pub newest_from_os: bool, pub values: &'a [LateInputValue] }
// --- asked of commandes.md (§13.6), in t3dd_command ---
pub trait PlayActionSink { fn push(&mut self, command: CommandId, source: SourceId, args: &dyn PlayArgs) -> Result<(), PlayRefusal>; }

// --- t3dd_present (module `present`) ---
pub enum PresentMode { Auto, FifoPaced, Mailbox, Fifo, Immediate }
pub enum ClockPath { DisplayLink, Waitable, CompositorClock, PresentWait, PresentTiming, Choreographer, XrRuntime, Timer }
pub struct DisplaySignal { pub target_display: Nanos, pub render_deadline: Option<Nanos>, pub period: NanoDuration, pub path: ClockPath }
pub trait TimingSource: Send {                                 // one per output, on its present thread
    fn wait_signal(&mut self, surface: Option<&mut GpuSurface>, timeout: NanoDuration) -> SignalOutcome;   // Signal(DisplaySignal) | Woken | TimedOut | Occluded
    // surface: None while lent to the main thread. DisplayLink (Metal): link_update(), then park_timeout, then link_update() again (§3.6)
    fn set_paused(&mut self, paused: bool);
    fn path(&self) -> ClockPath;
}
pub struct PacingClock;                                        // implements frame.md's PresentationClock
pub struct PresentStage;                                       // implements frame.md's OutputStage
impl OutputStage for PresentStage {                             // frame.md §4 with its amendments 8 and 9 (as coded in t3dd_frame)
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest>;  // Some at every refresh the start flag and the in-flight bound allow while the signal runs; redraw when a request is held, or at the refresh due for a dated one; what is new is judged by the conductor (`002-boucle-d-image/005-scene-immobile-et-latence.md` A22.2 et A22.10; amendments 10 and 11)
    fn next_due(&self) -> Option<Nanos>;                          // None: the present thread wakes the conductor itself (WakeHandle)
    fn rate(&self) -> Option<Rate>;                               // None for a window (its cadence is the PresentationClock's); frame.output.rate_hz for an offscreen output
    fn graph(&self) -> GraphSlot;                                 // the image's graph; before render-graph.md, the minimal one of presentation-L1 (copy, SubmitTask, the notice node), posed by PresentStage itself
    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies);   // hands the image's times to the present thread's prediction; rereads redraw
    fn system_image_requested(&mut self);                         // `002-boucle-d-image/005-scene-immobile-et-latence.md` A13.91: sets a plain bool, read by the next image_due
    fn system_image_requested_at(&mut self, display_at: Nanos);   // `002-boucle-d-image/005-scene-immobile-et-latence.md` A22.10 (c): keeps the nearest time, in its state and in the state word; served at the first refresh with V >= display_at - period / 2 (amendment 11)
    fn rest(&mut self, resting: bool);                            // `002-boucle-d-image/005-scene-immobile-et-latence.md` A22.10 (a): writes the state word (resting, nearest dated time), then unparks the present thread (amendment 11)
}
pub struct OutputStateWord { /* one per output, atomic: resting or not, the nearest dated time; written by PresentStage only, read by the present thread after each return and by the main thread when it applies the link's pause */ }   // amendment 11
pub struct ImageSubmitted { pub image: FrameIndex, pub output: TextureId, pub compose: Option<CommandTape>, pub submit_value: TimelinePoint }
pub struct PresentThread;                                      // owns the GpuSurface (lent to the main thread under Apple), the TimingSource, the markers ring
impl PresentThread { pub fn spawn(scheduler: &Scheduler, surface: Option<GpuSurface>, source: Box<dyn TimingSource>, requests: Option<ImageRequestHandle>, settings: &PresentSettings) -> Result<PresentHandle, PresentError>; }
// surface: None for a window, whose surface the present thread asks for after it starts (Apple: made on the main thread, §3.6)
pub struct SurfaceLoan { /* one slot per window: the surface moves to the main thread and back; a state word changed only by atomic exchange: home, lent, returned, to_destroy, orphan, none (§3.7); Send */ }
pub struct PresentHandle;                                      // Send + Sync: push ImageSubmitted, requests, read status
impl PresentHandle { pub fn image_submitted(&self, notice: ImageSubmitted) -> Result<(), PresentError>; pub fn status(&self) -> PresentStatusView<'_>; }   // never full by construction (§3.12)
impl PresentHandle { pub fn link_sink(&self) -> DisplayLinkSink; }   // Metal: the present thread to unpark, given to display_link at creation (`010-carte-graphique/amendements/004-deux-defauts-que-le-troisieme-controle-de-presentation.md` line 1); written by presentation-L2
pub struct ImageMarkers { /* fixed record per image; one writer per field, each field stamped with its image; complete when presented or lost */ }
impl ImageMarkers { pub fn milestone(&self, name: MilestoneId, image: FrameIndex, at: Nanos) -> Result<(), MarkerRefusal>; }   // one atomic write; present.milestone_dropped beyond the per-image bound
pub enum ImageOutcome { Displayed { at: Nanos, estimated: bool, late_by: Option<NanoDuration> }, Lost(LostReason) }
pub enum LostReason { NoReserve, AcquireTimeout, Occluded, Recreating, RejectedByApi, ReplacedUnseen, NoticeRingFull,
    RuntimeQueueBusy }   // amendment 2: a headset image whose retries after gpu.queue_busy reached their bound (§3.17)
pub trait LatencyAssist: Send {                                // T-LAT-13; `engine` always exists
    fn kind(&self) -> AssistKind;                              // Engine | Reflex | AntiLag | Xell
    fn sleep_before_input(&mut self, image: FrameIndex) -> AssistSlept;   // "did you wait?": Slept | NotSlept
    fn mark(&mut self, image: FrameIndex, marker: PacingMarker);
    fn report(&self) -> Option<AssistReport>;
}
pub enum OutputProfile { Sdr, ExtendedLinear, Hdr10Pq, Hlg }
```

`Rate`, `Nanos`, `NanoDuration`, `NameId`, `define_handle!`, `PlayerId`, `TickIndex`, `FrameIndex`
viennent de `core.md` ; `AttachedThread`, `Scheduler`, `StopToken` d'`ordonnanceur.md` ;
`OutputStage`, `PresentationClock`, `PacingMarker`, `GraphSlot`, `ImageRequest`, `ImageReport` de `frame.md` (et `ImageRequestHandle`, `OutputId`, `FrameConductor::image_requests`, de son amendement 13, point 91) ; `PublishedCopies` de `reglages.md` ;
`CommandId`, `SourceId`, `PlayArgs` de `commandes.md` ; `GpuSurface`, `SurfaceImage`, `TextureId`,
`CommandTape`, `TimelinePoint`, `AdapterId`, `MainThreadToken` de `gpu.md` (et `DisplayLinkControl`,
`DisplayLinkSink`, `LinkUpdate`, de ses amendement [`003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre`](amendements/003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre.md) et amendement [`004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image`](amendements/004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image.md)). Ce que ce design
demande d'ajouter à `frame.md` et `commandes.md` (le point d'accroche, `InputSinceBoundary`,
`LateInputValue`, le puits typé des actions) est écrit ici pour qu'on le relise, et demandé au
§13.6 : `t3dd_frame` est en couche 1 et ne peut pas nommer un type de `t3dd_input`. Une valeur
tardive est nommée par le `CommandId` de sa commande d'entrée, l'identité que `commandes.md`
donne déjà : aucun identifiant de plus, et aucun type défini deux fois.

