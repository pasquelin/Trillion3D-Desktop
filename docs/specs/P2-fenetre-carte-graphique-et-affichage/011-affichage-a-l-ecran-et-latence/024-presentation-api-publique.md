# presentation — 4. API publique
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates : les
seuls traits sont des traits objets appelés à des frontières froides (création d'un producteur,
d'une source de rythme, d'un outil de fabricant) ou une fois par pas et par image (le point
d'accroche de la frontière, l'étage de sortie), comme `002-boucle-d-image/001-frame-sommaire-et-validation.md` les définit.

```rust
// --- t3dd_platform (module `window`) ---
define_handle! { pub struct WindowId; }                       // generational, from 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md
pub struct DisplayKey(pub u64);   // native display identity; asked of 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md as a shared type (§13.6)
pub struct DisplayInfo {
    pub key: DisplayKey, pub name: NameId, pub position_px: [i32; 2], pub size_px: [u32; 2], pub scale: f64,
    pub nominal: Rate,                                         // exact where the platform gives a fraction
    pub variable_range: Option<(NanoDuration, NanoDuration)>,  // min and max refresh interval, when read
    pub hdr: HdrCaps, pub adapter: Option<AdapterId>,          // AdapterId from 010-carte-graphique/001-gpu-sommaire-et-validation.md
}
pub struct HdrCaps { pub current_headroom: Option<f32>, pub potential_headroom: Option<f32>, pub peak_nits: Option<f32>, pub profiles: OutputProfileSet }
pub enum WindowMode { Windowed, Borderless { display: Option<DisplayKey> }, Exclusive { display: DisplayKey, mode: VideoModeId } }
pub enum CursorMode { Visible, Hidden, Confined, Locked }
pub struct WindowSpec { pub title: NameId, pub size_px: Option<[u32; 2]>, pub mode: WindowMode, pub decorations: bool, pub ime: bool }
pub enum WindowChange { Title(NameId), Size([u32; 2]), Position([i32; 2]), Mode(WindowMode), Cursor(CursorMode), CursorIcon(CursorIconId), Ime(bool), Decorations(bool),
                        Visible(bool), Minimized(bool), Maximized(bool), Focus, Attention(AttentionKind) }   // the system may refuse; window.get says what it did
pub enum WindowNotice {                                        // fixed size; one ring per reader (present thread, frame output, commands)
    Created { id: WindowId }, Resized { id: WindowId, size_px: [u32; 2], scale: f64 }, Moved { id: WindowId },
    Focus { id: WindowId, focused: bool }, Occluded { id: WindowId, occluded: bool }, Exposed { id: WindowId }, DisplayChanged { id: WindowId, display: DisplayKey },
    SurfaceRevoked { id: WindowId }, SurfaceRestored { id: WindowId }, CloseRequested { id: WindowId }, Destroyed { id: WindowId },
}
/// Shared hold of the native window (infrastructure, off-frame, one per window, listed by window.list).
/// Implements 010-carte-graphique/001-gpu-sommaire-et-validation.md's SurfaceWindow; the last hold is always dropped on the main thread (§3.7).
pub struct WindowKeepAlive { /* winit window, shared */ }
pub struct WindowClient;                                       // Send + Sync; never calls the window system itself
impl WindowClient {
    pub fn request_create(&self, spec: &WindowSpec) -> Result<WindowId, WindowError>;   // window.table_full, window.no_display
    pub fn request_change(&self, id: WindowId, change: &WindowChange) -> Result<(), WindowError>;  // window.stale_handle
    pub fn request_destroy(&self, id: WindowId) -> Result<(), WindowError>;
    pub fn displays(&self) -> DisplayListView<'_>;             // sequenced read, no lock
    pub fn window(&self, id: WindowId) -> Result<WindowView, WindowError>;
}
/// Given the main thread by the facade when the `window` module is present (asked of 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md, §13.6).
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
    fn client(&self) -> Option<WindowClient> { None }                    // for a realisation that makes its own windows and lends them to the module it is the host of
}
pub trait NativeWindows { fn create(&mut self, spec: &WindowSpec) -> Result<NativeWindowId, WindowError>; fn change(&mut self, id: NativeWindowId, change: &WindowChange) -> Result<(), WindowError>; fn destroy(&mut self, id: NativeWindowId); }
// What an interface of the engine receives (§3.9.1); a game reads the rings of the input.
pub struct WindowPlacement { pub place: Option<WindowPlace>, pub child: Option<ChildWindow>, pub least_size_px: Option<[u32; 2]>, pub resizable: bool,
                             pub visible: bool, pub transparent: bool, pub active: bool, pub dark: Option<bool>,
                             pub own_surface: bool, pub own_close: bool }   // `WindowSpec::placement`; `own_surface`: its program draws in it, `present` gives it no output;
                             // `own_close`: its program alone closes it, `window.destroy` is refused (`window.program_closes`)
pub enum WindowPlace { Desktop([i32; 2]), OnDisplay { display: DisplayKey, at_px: [i32; 2] }, InParent([i32; 2]), CentredOnParent }
pub struct ChildWindow { pub parent: WindowId, pub role: ChildRole }
pub enum ChildRole { Palette, Menu, Tooltip }
// `WindowChange` gains Place(WindowPlace), LeastSize(Option<[u32; 2]>), CompositionArea { position_px, size_px }, DocumentEdited(bool).
// `PlatformEvent::Key` holds `code: Option<u16>` and `logical: LogicalKey`; the enum gains Modifiers, Composition, PointerMoved, PointerLeft, RedrawRequested, AppearanceChanged, Maximized { window, maximized }.
pub enum LogicalKey<'a> { Named(NamedKey), Sign(&'a str), Dead(Option<char>), Unknown }
pub trait EventWindows: LineWindows { fn client(&self) -> WindowClient; fn frame_of(&mut self, window: WindowId) -> Option<WindowFrame>;
                                       fn place_of(&mut self, window: WindowId) -> Option<WindowPlace>; }
pub trait EventLine { fn opened(&mut self, window: WindowId, windows: &mut dyn EventWindows);
                      fn event(&mut self, window: Option<WindowId>, event: &PlatformEvent<'_>, received: Nanos, windows: &mut dyn EventWindows);
                      fn closed(&mut self, window: WindowId); fn serve(&mut self, windows: &mut dyn EventWindows, now: Nanos);
                      fn due(&self) -> Option<Nanos>; fn ended(&self) -> bool; }
// WindowClient::serve_events(EventLineMaker) -> Result<(), WindowError>; WindowClient::floats_children() -> bool
pub trait DisplaySource { fn read(&mut self, out: &mut DisplayTable) -> DisplayReadOutcome; fn notifies_changes(&self) -> bool; }

// --- t3dd_input (module `input`) ---
define_handle! { pub struct AttachedDevice; }
#[repr(C, align(64))]
pub struct InputRecord { pub at_ns: u64, pub seq: u32, pub device: u32, pub window: u32, pub kind: InputKind, pub flags: RecordFlags,
                         pub code: u16, pub payload: [u8; 36], _reserved: u32 }             // 64 bytes: a format
pub enum InputKind { Key, Button, Axis, Relative, Wheel, Touch, Text, Attach, Detach }   // repr(u8)
pub struct ProducerRing { /* SpscRing<InputRecord> of 001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md + text bytes; exactly one writer */ }
pub struct InputStateBoard { /* per device slot: monotonic sums (AtomicI64, MOTION_SUM_SCALE), sequenced axis values (one writer) or packed injected values, held-button bit words */ }
// Defined in t3dd_command, whose sink copies their value; t3dd_input takes them from there.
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
/// The consumer side of every ring; implements the boundary hook asked of 002-boucle-d-image/001-frame-sommaire-et-validation.md (§13.6).
pub struct InputSampler;
impl BoundarySampler for InputSampler {
    fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport;   // never allocates, never waits
}
/// Read-only glance at the start of an image and before submission; fills a buffer the image lot owns.
pub struct InputGlance;
impl InputGlance { pub fn read(&self, shown_step: TickIndex, out: &mut LateInputBuffer) -> InputSinceBoundary<'_>; }   // bounded re-reads (input.read_retries)
pub(crate) struct InjectionPort;                               // internal to the crate: input.event.simulate writes here
impl InjectionPort { pub(crate) fn check(&self, event: &InjectedEvent<'_>) -> Result<CheckedInjection, InputError>; pub(crate) fn begin(&self, events: usize) -> InjectionCall<'_>; }  // two steps: check writes nothing; only a full queue stops write, said by the warning input.ring_full; CheckedInjection borrows nothing (point 96)
pub trait InputProducer: Send { fn run(&mut self, out: &mut ProducerRing, board: &InputStateBoard, stop: &StopToken); }   // gilrs, raw input, a console kit; on its own thread (§3.20)
/// XInput on Windows (rusty-xinput): made and used on t3dd-input-raw only, never shared; its one reader.
pub trait PadPoller { fn poll(&mut self, out: &mut ProducerRing, board: &InputStateBoard, now: Nanos) -> PollReport; }   // never waits on anything but the system call
pub struct ReadAims { /* last boundary instant and step period (written by the sampler), next departure per output (written by each present thread): atomic words */ }
impl ReadAims { pub fn next_read(&self, now: Nanos, lead: NanoDuration) -> Option<Nanos>; }   // None: no pad, or at rest (rest cadence)
// --- t3dd_input: the gamepads under Windows (DEC-268); InputPath gains GameInput ---
pub enum PadPath { GameInput, Fallback, Gilrs, GameController, Off }   // which path serves the gamepads, said by input.gamepad.status
pub enum PadPathReason { Native, Forced, NoRuntime, ApiRefused, WrongMachine, LoadFailed { code: i32 }, FallbackBlocked, NoWindowAutoOff, PathNotOnThisSystem }   // the last two
pub enum PadWake { Handle, Aimed { handle_stuck: bool } }   // how t3dd-input-raw is woken for GameInput; said by input.gamepad.status
/// Writes the readings the GameInput boundary hands over (t3dd_win32_bridge::PadSink) into the ring of t3dd-input-raw;
/// fixed tables reserved at switch-on, one slot per device; never allocates, never waits.
pub(crate) struct GameInputPads { /* per slot: last state, last recorded axis values, generation; the clock pair of the last wake */ }
/// The wake floor of the gamepad axes (input.gamepad.axis_change_floor_permille), called by every gamepad producer on every platform
///: true when the reading becomes a ring record (|read - last_recorded| >= floor, or read is a bound of the course,
/// or read is the neutral value); the device's slot in InputStateBoard always takes the exact reading, whatever this returns.
pub(crate) fn axis_moved(last_recorded: f32, read: f32, floor: f32, course: AxisCourse) -> bool;   // AxisCourse: Trigger (0..1) or Stick (-1..1)

// --- asked of 002-boucle-d-image/001-frame-sommaire-et-validation.md (§13.6): the hook and the type it hands to the late presentation, in t3dd_frame ---
// --- coded in P2 by frame-accroche-entrees; LatePresentation, which takes InputSinceBoundary, then by frame-presentation-tardive ---
pub trait BoundarySampler: Send { fn sample(&mut self, at: BoundaryAt, sink: &mut dyn PlayActionSink) -> SampleReport; }
pub struct BoundaryAt { pub track: TrackId, pub tick: TickIndex, pub now: Nanos }
pub struct LateInputValue { pub player: PlayerId, pub command: CommandId, pub value: [f32; 2] }   // CommandId of 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md: no other identity
pub struct InputSinceBoundary<'a> { pub boundary_tick: TickIndex, pub newest_at: Nanos, pub newest_from_os: bool, pub values: &'a [LateInputValue] }
// --- asked of 007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md (§13.6), in t3dd_command ---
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
pub struct PacingClock;                                        // implements 002-boucle-d-image/001-frame-sommaire-et-validation.md's PresentationClock
pub struct PresentStage;                                       // implements 002-boucle-d-image/001-frame-sommaire-et-validation.md's OutputStage
impl OutputStage for PresentStage {                             // 002-boucle-d-image/001-frame-sommaire-et-validation.md §4 (as coded in t3dd_frame)
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest>;  // Some at every refresh the start flag and the in-flight bound allow while the signal runs; redraw when a request is held, or at the refresh due for a dated one; what is new is judged by the conductor (`002-boucle-d-image` A22.2 et A22.10)
    fn next_due(&self) -> Option<Nanos>;                          // None: the present thread wakes the conductor itself (WakeHandle)
    fn rate(&self) -> Option<Rate>;                               // None for a window (its cadence is the PresentationClock's); frame.output.rate_hz for an offscreen output
    fn graph(&self) -> GraphSlot;                                 // never written: the graph lives with the conductor, made by the render graph and deposited by the module (P1 below)
    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies);   // hands the image's times to the present thread's prediction; rereads redraw
    fn system_image_requested(&mut self);                         // `002-boucle-d-image` A13.91: sets a plain bool, read by the next image_due
    fn system_image_requested_at(&mut self, display_at: Nanos);   // `002-boucle-d-image` A22.10 (c): keeps the nearest time, in its state and in the state word; served at the first refresh with V >= display_at - period / 2 (precision 11)
    fn rest(&mut self, resting: bool);                            // `002-boucle-d-image` A22.10 (a): writes the state word (resting, nearest dated time), then unparks the present thread (precision 11)
}
pub struct OutputStateWord { /* one per output, atomic: resting or not, the nearest dated time; written by PresentStage only, read by the present thread after each return and by the main thread when it applies the link's pause */ }
pub struct ImageSubmitted { pub image: FrameIndex, pub output: TextureId, pub compose: Option<CommandTape>, pub submit_value: TimelinePoint }
pub struct PresentThread;                                      // owns the GpuSurface (lent to the main thread under Apple), the TimingSource, the markers ring
impl PresentThread { pub fn spawn(scheduler: &Scheduler, surface: Option<GpuSurface>, source: Box<dyn TimingSource>, requests: Option<ImageRequestHandle>, settings: &PresentSettings) -> Result<PresentHandle, PresentError>; }
// surface: None for a window, whose surface the present thread asks for after it starts (Apple: made on the main thread, §3.6)
pub struct SurfaceLoan { /* one slot per window: the surface moves to the main thread and back; a state word changed only by atomic exchange: home, lent, returned, to_destroy, orphan, none (§3.7); Send */ }
pub struct PresentHandle;                                      // Send + Sync: push ImageSubmitted, requests, read status
impl PresentHandle { pub fn image_submitted(&self, notice: ImageSubmitted) -> Result<(), PresentError>; pub fn status(&self) -> PresentStatusView<'_>; }   // never full by construction (§3.12)
impl PresentHandle { pub fn link_sink(&self) -> DisplayLinkSink; }   // Metal: the present thread to unpark, given to display_link at creation (l'ancien texte `004-deux-defauts-que-le-troisieme-controle-de-presentation` (archive) line 1); written by presentation-L2
pub struct ImageMarkers { /* fixed record per image; one writer per field, each field stamped with its image; complete when presented or lost */ }
impl ImageMarkers { pub fn milestone(&self, name: MilestoneId, image: FrameIndex, at: Nanos) -> Result<(), MarkerRefusal>; }   // one atomic write; present.milestone_dropped beyond the per-image bound
pub enum ImageOutcome { Displayed { at: Nanos, estimated: bool, late_by: Option<NanoDuration> }, Lost(LostReason) }
pub enum LostReason { NoReserve, AcquireTimeout, Occluded, Recreating, RejectedByApi, ReplacedUnseen, NoticeRingFull,
    RuntimeQueueBusy }   // a headset image whose retries after gpu.queue_busy reached their bound (§3.17)
pub trait LatencyAssist: Send {                                // T-LAT-13; `engine` always exists
    fn kind(&self) -> AssistKind;                              // Engine | Reflex | AntiLag | Xell
    fn sleep_before_input(&mut self, image: FrameIndex) -> AssistSlept;   // "did you wait?": Slept | NotSlept
    fn mark(&mut self, image: FrameIndex, marker: PacingMarker);
    fn report(&self) -> Option<AssistReport>;
}
pub enum OutputProfile { Sdr, ExtendedLinear, Hdr10Pq, Hlg }
```

`Rate`, `Nanos`, `NanoDuration`, `NameId`, `define_handle!`, `PlayerId`, `TickIndex`, `FrameIndex`
viennent de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `AttachedThread`, `Scheduler`, `StopToken` d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ;
`OutputStage`, `PresentationClock`, `PacingMarker`, `GraphSlot`, `ImageRequest`, `ImageReport` de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (et `ImageRequestHandle`, `OutputId`, `FrameConductor::image_requests`, de sa précision 13, point 91) ; `PublishedCopies` de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ;
`CommandId`, `SourceId`, `PlayArgs` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `GpuSurface`, `SurfaceImage`, `TextureId`,
`CommandTape`, `TimelinePoint`, `AdapterId`, `MainThreadToken` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (et `DisplayLinkControl`,
`DisplayLinkSink`, `LinkUpdate`, de ses ancien texte `003-la-fenetre-d-abord-les-lots-du-chemin-de-la-premiere-fenetre` (archive) et l'ancien texte `004-l-accord-avec-gpu-md-le-puits-du-lien-garde-l-image` (archive)). Ce que ce design
demande d'ajouter à `002-boucle-d-image/001-frame-sommaire-et-validation.md` et `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (le point d'accroche, `InputSinceBoundary`,
`LateInputValue`, le puits typé des actions) est écrit ici pour qu'on le relise, et demandé au
§13.6 : `t3dd_frame` est en couche 1 et ne peut pas nommer un type de `t3dd_input`. Une valeur
tardive est nommée par le `CommandId` de sa commande d'entrée, l'identité que `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
donne déjà : aucun identifiant de plus, et aucun type défini deux fois.


#### Le graphe de l'image construit par le graphe de rendu (P1)

Précision du 2026-12-21, lot `graphe-sortie` (spec 345). Elle répond à la demande P1 du graphe de rendu
([§13.6](../../P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/008-ecarts-risques-et-questions.md)). **État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).**
La part du graphe de rendu est en [R5.1 à R5.10](../../P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/005-api-publique.md). Le remplacement en marche est F1
([boucle d'image, partie 008](../../P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md)).

- (P1.1) **Le résultat.** Le module `render_graph` fabrique le graphe de l'image de chaque fenêtre. `present` garde l'étage, son bail, sa surface et son fil de présentation. Il n'existe plus qu'une façon de faire le graphe d'une image. Un autre module ajoute ses passes à la fenêtre par une contribution, sans toucher à `present`. La personne voit la même image qu'avant, aux mêmes pixels

- (P1.2) **La surface.** Esquisse :

  ```rust
  // t3dd_present
  pub struct OutputRecord { /* … */ pub graph: Option<RenderOutputId> }   // where a module deposits its passes for this window
  impl OutputShared {
      pub fn show(&self, shown: Option<(TextureId, [u32; PAIR], TextureFormat)>);   // unchanged: any thread, taken at the next image
  }
  // t3dd_present, inside the crate
  struct PresentHooks { shared: Arc<OutputShared> }       // OutputHooks: head, before_submit, after_submit
  struct ShownCopy { /* the two tokens of its uses */ }   // PassRecord: the pass "present.copy"
  fn output_contribution(shared: &OutputShared) -> Result<PassSet, RenderGraphError>;
  struct OutputGraph { id: RenderOutputId, step: GraphStep }
  enum GraphStep { Compiling, Deposited, InForce, Refused(ErrorCode) }
  ```

  `PresentStage::new` reçoit `OutputOutcome` (R5.4) à la place de `ImageTapesSlot`. La fonction `fn graph(&self) -> GraphSlot` de l'esquisse du §4 n'existe pas : le graphe vit chez le conducteur (A39)

- (P1.3) **Qui fait quoi.**

  | Travail | Qui | Où |
  |---------|-----|-----|
  | ouvrir la sortie, déposer la contribution de la fenêtre | `present` | son point de service |
  | compiler la forme | `render_graph` | un travail de fond (R3) |
  | créer les objets de la carte, faire le graphe de l'ordonnanceur | `render_graph` | la fin du travail, hors de l'image |
  | déposer le premier graphe (`add_stage`), puis les suivants (`replace_graph`) | `present`, seul possesseur du bail | son point de service |
  | échanger | le conducteur | entre deux images (F1.5) |
  | garder la forme d'avant, refaire son graphe | `render_graph` (R5.6) | hors de l'image |
  | décider du retour à la forme d'avant | `present`, qui lit le résultat des images | son point de service |

- (P1.4) **Le déroulé.** *Ouverture* : la fenêtre a une taille, sa période est posée et l'appareil est là. `present` appelle `open_output` (nom `present_window_<case>`, la porte de l'image, une vue, l'étendue de la fenêtre, `images_in_flight` égal à la capacité de l'appareil, marge de bord 0). Il dépose sa contribution. L'étage s'ajoute quand la première forme est prête, et le fil de présentation part après l'étage, comme aujourd'hui (`a_full_board_starts_no_thread_before_its_stage`). *Forme neuve* : `render_graph` demande le service de `present` (R5.5) ; `present` prend le graphe par `take_ready_graph` et le dépose par `replace_graph`. **Un seul dépôt à la fois** : tant que `graph_state` dit `Waiting`, `present` ne prend rien ; la forme la plus récente attend chez `render_graph`. F1 n'a donc jamais deux demandes d'un même bail ici. Pendant `Waiting`, `present` redemande son service au lot suivant : cette cause passe toujours. Un `Err` de `replace_graph` garde le graphe rendu et le redépose au service suivant. *Marge de bord* : la valeur viendra de la reprojection, avec le lot `presentation-L4`, qui écrit ses réglages ; ce lot passe 0

- (P1.5) **Ce que devient la passe d'affichage.** La chaîne d'aujourd'hui (`build_graph`, `image_nodes`, `bind_chain`, `CopyTask`, `Life::claims`, `PublishedTexture`) disparaît. Aucun second chemin ne reste.

  | Aujourd'hui | Avec ce lot |
  |-------------|-------------|
  | `present.root` | le crochet de tête : `ImageInput::apply_settings`, puis le numéro de l'image |
  | `present.copy`, un nœud exclusif | la passe déclarée `present.copy`, `optional` et `keeps_output`, enregistrée sur un worker |
  | `present.lend`, `present.encode`, `present.submit`, `present.take_back` | les mêmes nœuds de la couche graphique, posés par le graphe |
  | `present.notice` | le crochet d'après : `shown` vaut vrai si l'image de sortie a un contenu juste (P1.6) |
  | rien | le crochet d'avant la soumission rend `None` : le verrou de la caméra est à `presentation-L4`, qui lira l'adresse du bloc par l'image de la forme (R5.3) |

  La présentation elle-même ne change pas : le fil de présentation prend l'image de l'écran au dernier moment et y copie l'image de sortie (chemin `copy`). Le chemin `compose` ne change pas non plus

- (P1.6) **Deux textures courantes.** L'image montrée et l'image de sortie sont deux importations **courantes** (`TextureCell`, R5.1) : leur possesseur les publie de tout fil, et le graphe les lit une fois au début de chaque image. Elles ne sont pas dans la forme : en changer ne compile rien et ne remplace aucun graphe. `present.copy` copie le coin commun des deux tailles, comme aujourd'hui. Elle n'est **pas due** (R5.2) quand une des deux manque, ou quand leurs formats diffèrent (compté `format_mismatch`). L'avis dit alors `shown = faux`, compté `empty`, et la fenêtre garde son image. Si rien n'a changé et que le système redemande un dessin, la copie est sautée (`keeps_output`) et l'image de sortie est présentée de nouveau. **Dispositions**, là où l'API en a : l'image de sortie entre et sort en source de copie ; sa première image entre sans contenu. L'image donnée à `show` est en source de copie : c'est le contrat de `show`, écrit au manuel

- (P1.7) **Chaque cas.**

  | Cas | Règle |
  |-----|-------|
  | changement de taille | le fil de présentation refait l'image de sortie et la publie ; l'image suivante est à la nouvelle taille ; il écrit aussi l'étendue du graphe (`OutputExtent`). Une forme sans ressource relative à l'étendue ne se recompile jamais (R5.7) ; une autre se recompile en fond au-delà de sa marge. Aucune attente de la carte |
  | changement de format | l'image de sortie est refaite et publiée dans le format neuf ; le producteur redonne son image ; d'ici là, rien n'est copié. Une contribution qui dessine dans l'image de sortie par une passe de rendu se redépose elle-même : son pipeline dépend du format |
  | changement d'écran | la période change, sans toucher au graphe ; `present` la donne au graphe pour la taille de l'anneau des temps (R5.8). Un écran d'une autre plage passe par la ligne du format |
  | `present.images_in_flight` changé | rien à refaire : la sortie est ouverte à la capacité de l'appareil |
  | appareil perdu ou remplacé | l'étage part, `present` ferme la sortie, le fil s'arrête ; après sa fin vue, tout se rouvre sur l'appareil présent. `render_graph` oublie le réservoir d'un appareil mort (R5.9) |
  | fenêtre cachée (`present.occluded_policy = pause`) | aucune image due ; une forme neuve se compile et s'échange quand même ; elle n'est éprouvée qu'au retour. `memory.trim` peut lâcher la forme d'avant |
  | fenêtre fermée | bail lâché, puis sortie fermée ; une image de l'étage encore dehors est perdue sans bruit : ses objets sont refusés par leur génération, jamais lus |
  | liste des bandes perdue | comme aujourd'hui, l'étage ne demande plus d'image ; `present` ferme la sortie et la rouvre |
  | compilation refusée | la forme en place dessine ; `render_graph.compile_failed` la dit. Sans forme en place : échec de la sortie, `present.output_failed`, repris dans la borne de `present.output.max_restarts` |
  | `render_graph` rechargé ou éteint | `present` le requiert : il s'arrête avant et repart après ; les fenêtres restent ouvertes |
  | un module contributeur rechargé | il redépose ses passes ; la forme est remplacée en place, la fenêtre gardée |
  | casque, rendu hors écran | une sortie comme une autre ; rien de propre à ce lot |

- (P1.8) **L'échec d'une image du graphe neuf** (F1.8 (c)). Une forme neuve est **à l'essai** jusqu'à sa première image rendue. Au retour de chaque image, l'étage lit son résultat (`OutputOutcome::last`) : la forme qui l'a dessinée et la cause d'une perte. (a) *Première image réussie* : l'étage note la forme éprouvée et demande le service ; `present` le dit à `render_graph` (`form_proved`), qui rend la forme d'avant. (b) *Image perdue par une faute de passe, ou image en échec* (`ImageReport::failed`) : l'étage redemande une image. À la perte de rang `render_graph.trial.lost_images` de suite, il demande le service ; `present` appelle `graph_before` et redépose la forme d'avant par `replace_graph`. L'écran garde la dernière image présentée pendant tout ce temps. (c) *Une perte passagère* (réserve prise, appareil qui finit, prêt refusé) ne compte pas contre la forme. **Une texture courante remplacée pendant l'image non plus** : si la passe qui échoue touche elle-même une cellule publiée de nouveau depuis la lecture du plan, **et** si la couche graphique refuse un objet qui n'existe plus (`gpu.stale_handle`) ou détruit et pas encore retiré (`gpu.use_after_destroy`), la perte est `Retaken`, et l'étage redemande une image. Elle l'est aussi quand la passe dit que sa faute n'accuse pas la forme (`PassRecord::blames`) : ce qu'elle lit n'est pas encore là, ou la forme est plus ancienne que ce qu'elle lit et sa suite, déjà déposée, compile ou attend. Tout autre refus est une faute de passe : un producteur qui publie à chaque image ne cache jamais une forme fautive. Sans cette règle, un glissé de fenêtre rejetterait une forme juste. **Une image incomplète** (`Incomplete`) ne prouve pas la forme et ne compte pas contre elle : la carte a sauté une commande dont l'objet a disparu après l'enregistrement, ou a refusé l'image (R5.4). Elle s'affiche si `holds_content` le dit : un objet détruit pour de bon ne fige pas la fenêtre. L'étage redemande une image seulement si la forme est à l'essai, dans une borne (P1.21 (k)). (d) *Aucune forme d'avant* (la première forme ; `graph_before` rend `NoFormBefore`) : échec de la sortie, dans la borne des reprises. (e) La forme rejetée ne revient pas d'elle-même : une contribution redéposée, ou d'autres mots de forme, la relancent (R3.4). Pas de boucle : la forme d'avant était éprouvée, et une forme n'est jamais rejetée deux fois. (f) *Une forme éprouvée qui perd ses images ensuite* : l'étage redemande une image, `render_graph.trial.lost_images` fois de suite au plus ; au-delà, c'est l'échec de la sortie, dans la borne des reprises. La fenêtre ne reste donc jamais figée sans le dire

  | Cause (`ImageLoss`) | Compte de `present` | Suite |
  |---|---|---|
  | `NoReserve` | `NoReserve` (aujourd'hui `empty`) | l'image suivante |
  | `DeviceEnded` | `DeviceEnded` | sortie refaite |
  | `TapesLost` | `ImageAborted`, `tapes_lost` | sortie refaite |
  | `LendRefused` | `ImageOverlap` | l'image suivante |
  | `PassFault`, `Interrupted` | `ImageAborted` | l'essai ci-dessus |
  | `Retaken` | `ImageOverlap` | l'image suivante, avec la texture neuve ou ce qui manquait |
  | `Incomplete` | aucun : l'image s'affiche, et `gpu` compte les commandes sautées | l'image suivante, tout enregistré ; à l'essai, la forme attend encore sa preuve |
  | `CommandFault` (commande sautée pour sa propre faute) | aucun : l'image s'affiche | comme une faute de passe : l'essai ci-dessus |
  | `NotResidentYet`, `PathBlocked` (saut passager, ou commande que cette carte n'encode pas) | aucun : l'image s'affiche | rien contre la forme, rien pour elle ; à l'essai, une autre image dans la borne de P1.21 (k) |

  **Pourquoi `OutputOutcome`** : une image perdue finit par `EndRun` avant le prêt des bandes. Le nœud de l'avis ne tourne pas, et `ImageTapesSlot::last_outcome` garde la réponse d'une image plus ancienne. Sans ce résultat, une liste perdue ne ferait jamais refaire la sortie

- (P1.9) **Où tombent les objets.** `present` ne détruit que l'image de sortie, sur son fil, comme aujourd'hui. Les objets d'une forme remplacée restent tenus jusqu'à ce que la forme neuve soit en vigueur **et** éprouvée. `render_graph` les rend alors à la file de retrait de la couche graphique, à son point de service ; la carte finit d'abord. Le graphe de l'ordonnanceur remplacé tombe sur un worker de service (F1.11). Quatre formes au plus vivent par fenêtre : l'éprouvée, celle à l'essai, celle en dépôt et celle qui est prête. Au repos, il n'en reste qu'une

- (P1.10) **Zéro allocation, zéro verrou, zéro attente par image.** L'étage lit deux mots atomiques au retour d'une image. Le crochet de tête et celui de l'avis gardent leurs mots d'aujourd'hui. Le graphe lit chaque texture courante par un mot de génération et recopie les coupures de la passe dans une place réservée à la compilation (R5.1). Aucun nœud n'attend la carte, la compilation ni un point de service. Le verrou de `OutputRecord` reste au point de service et aux commandes

- (P1.11) **Commandes, état, événements.** *Aucune commande neuve* : l'action pilotable est celle du graphe. Pour la fenêtre, `render_graph.output.list`, `render_graph.graph.get`, `render_graph.pass.list`, `render_graph.stats.read` et `render_graph.timing.read` répondent enfin sur une vraie sortie. `render_graph.pass.disable` éteint `present.copy` : la fenêtre garde son image. `present.output.run` relance une sortie en échec. *`present.output.list`, par sortie* : `graph_output` (l'identifiant pour `render_graph.*`), `graph_state` (`compiling`, `waiting`, `on_trial`, `in_force`, `refused`), `graph_failure` (le dernier code). *`present.status`, par sortie* : `graph_output` aussi, le même identifiant. *`render_graph.status`, par sortie* : `trial` et `forms_held` (R5.10). *Événements* : `frame.output_graph_replaced` (F1.12), `render_graph.compiled`, `render_graph.compile_failed`, et le neuf `render_graph.form_rejected` (la sortie, les images perdues, 1 si une forme d'avant reprend). Le journal `present` écrit chaque rejet (`warn`)

- (P1.12) **Réglages.** `present` n'en gagne aucun. `render_graph` en gagne un, `render_graph.trial.lost_images` (R5.6). Les réglages `render_graph.*` entrent dans l'hôte de l'éditeur par le module lui-même, et non plus par la liste des ensembles sans module (R1.52). L'éditeur ne fait pas encore tourner `present` : ses lignes disent toujours qu'une valeur n'y change rien

- (P1.13) **État de l'art**, vérifié sur internet le 2026-12-21 (DEC-313).

  | Technique | Source | Retenue ? |
  |-----------|--------|-----------|
  | texture venue de dehors importée dans le graphe, l'image de l'écran par exemple ; le graphe ne gère pas sa vie | forme courante | oui pour la possession ; dépassé pour le reste : ici l'importation se déclare une fois, et seule sa texture se lit à chaque image |
  | graphe compilé gardé tant que le rendu ne change pas | forme courante | oui (R3) ; une fenêtre qui change de taille n'est pas ici un changement de rendu |
  | texture de l'écran prise par le moteur et rangée hors du graphe, reprise à l'image suivante au besoin | forme courante | la séparation oui ; l'image de l'écran se prend ici après le rendu, sur le fil de présentation |
  | chaîne d'images refaite sans attendre la carte ; l'ancienne détruite une fois la première présentation de la neuve finie | Khronos, *Swapchain Recreation*, https://docs.vulkan.org/samples/latest/samples/api/swapchain_recreation/README.html ; `VK_EXT_swapchain_maintenance1`, https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_swapchain_maintenance1.html | oui, dans la couche graphique ; la même règle vaut ici pour les formes : l'ancienne part après la première image de la neuve |

  Aucune source lue ne décrit le retour à la forme d'avant après une image en faute

- (P1.14) **Ce que ce lot apporte, et sa mesure.** Règle : une fenêtre qui change de taille ne fait pas attendre que la carte ait tout fini, et le graphe n'est pas refait à chaque image. **C-10** : une fenêtre qui change de taille ne compile rien et n'attend rien (`a_window_resized_compiles_nothing`) ; le coût du graphe immobile garde le seuil de la spec 012 (3 µs plus 30 ns par passe), lu par `bench/graphe-rendu` ; l'enregistrement quitte un nœud exclusif pour les workers. **C-11** : aucune image noire ni figée à un changement de rendu ou à une faute de passe (`a_form_that_loses_its_images_gives_way_to_the_one_before`). Le renderer écrit ensuite dans la même sortie. Coût nouveau, à mesurer et à dire au rapport : la première image attend la compilation d'une forme d'une passe

- (P1.15) **Les défauts.**

  | # | Réponse | Vérification |
  |---|---------|--------------|
  | D1 | aucune donnée de jeu ; les `Arc` sont ceux de la sortie, de l'infrastructure | revue |
  | D2 | la copie s'enregistre sur un worker ; `show` et la publication depuis tout fil, sans verrou | `an_image_given_to_show_asks_the_next_image` |
  | D3 | ni la carte ni la compilation n'arrêtent une image | `resize_never_waits_for_gpu_idle`, `a_window_resized_compiles_nothing` |
  | D4 | zéro allocation par image, texture courante comprise | `the_image_path_of_the_conductor_allocates_nothing`, `a_current_texture_that_changes_allocates_nothing` |
  | D5 | aucune réflexion à l'image | revue |
  | D6 | une copie n'a pas de pipeline ; un échange n'en crée aucun | revue |
  | D7 | une copie par fenêtre, quel que soit le nombre d'objets | revue |
  | D8 | les coupures viennent de la déclaration ; aucune écrite à la main | `the_output_enters_its_first_image_without_content` |
  | D10 | un module contributeur rechargé remplace la forme, fenêtre gardée | `module_reload_recompiles_in_place` |
  | D11 | une sortie en faute ne touche pas les autres | `a_fault_on_one_window_leaves_the_other_running` |
  | D13 | aucune lecture de fichier | revue |
  | D14 | aucun générique public ; une dépendance entre crates de plus, déclarée | `tools/check.sh conformity` |
  | D15 | la forme en place dessine jusqu'à l'échange ; la forme d'avant reprend après une faute | `a_form_that_loses_its_images_gives_way_to_the_one_before` |
  | D16 | rien ne se compile ni ne se copie quand rien ne change ; un point de service au repos lit des mots | `a_redraw_asked_by_the_system_copies_nothing`, `present_off_costs_nothing` |

  D9 et D12 : sans objet ; ni script, ni monde, ni réseau

- (P1.16) **Écartés.** (a) *L'importation fixe, redéposée à chaque changement de texture* : une compilation et un échange à chaque pas d'un glissé, et à chaque image pour un producteur qui en donne une neuve ; l'ancien graphe nommerait une texture détruite. (b) *L'importation variable, une image de sortie par image en vol* (le texte du §3.17) : elle fige aussi ses textures dans la forme, et `present` n'a qu'une image de sortie par fenêtre ; elle reste offerte. (c) *Garder l'ancienne chaîne pour la première image* : deux chemins, un doublon. (d) *Un nœud qui dit la fin d'une image* : il ne tourne pas quand l'image est perdue. (e) *Le conducteur redépose la forme d'avant* : F1.8 (c) l'écarte. (f) *Rejeter à la première perte* : une liste de bandes pleine une fois ferait perdre une forme juste

- (P1.17) **Le lot `graphe-sortie`**, en deux temps sur une même branche. Chaque temps passe ses essais.
  - **Temps 1, le graphe** : `crates/t3dd_render_graph/src/current.rs` (neuf), `src/declare.rs`, `src/content.rs`, `src/bind.rs`, `src/record.rs`, `src/image.rs`, `src/nodes.rs`, `src/output.rs`, `src/graphs.rs`, `src/module.rs`, `src/commands.rs`, `src/settings.rs`, `src/error.rs`, `src/lib.rs`, `src/compile/form.rs`, `src/compile/graph.rs`, `src/compile/tests.rs`, `src/graphs_tests.rs`, `src/nodes_tests.rs`, `src/image_tests.rs`, `src/commands_tests.rs`, `src/test_kit.rs`, `docs/help/en/rendering/render-graph.md`, `crates/t3dd_editor/tests/fixtures/declared-names.txt` (la ligne de `render_graph.trial.lost_images`). Exception nommée : `crates/t3dd_gpu/src/image_gate.rs`, `src/lib.rs`, `src/encode.rs` et `src/module/tests_gate.rs` (`ImageTapesReport` et l'image incomplète, R5.4 ; `same_gate`, R5.9)
  - **Temps 2, la présentation** : `crates/t3dd_present/Cargo.toml` (la dépendance, `requires = ["gpu", "render_graph"]`, `public-deps`), `src/graph.rs` (neuf : les crochets, la passe, la contribution, le suivi des dépôts), `src/stage.rs`, `src/module.rs`, `src/thread.rs` (la publication par `TextureCell`), `src/commands/mod.rs`, `src/commands/status.rs`, `src/lib.rs`, `src/stage_tests.rs`, `src/tests.rs`, `docs/help/en/gpu-and-display/present.md` ; `examples/p2-fenetre/Cargo.toml`, `src/main.rs`, `src/tests.rs` ; `crates/t3dd_editor/src/engine_host.rs`, `src/engine_settings.rs`, `tests/fixtures/declared-names.txt` (une ligne) ; `Cargo.lock`
  - **Ordre** : après la fusion de `frame-graphe-remplace`. Jamais ouvert en même temps que `present-consommateurs`, `present-passe-finale`, `presentation-L2` ou `presentation-L4`, qui touchent `stage.rs` et `module.rs`

- (P1.18) **Les essais**, chacun vu rouge avec sa faute.

  | Essai | Fichier | Ce qu'il montre | Faute qui le rend rouge |
  |-------|---------|-----------------|-------------------------|
  | `the_window_draws_through_the_render_graph` | `stage_tests.rs` | une sortie ouverte au nom de la fenêtre, une passe `present.copy`, l'image montrée dans l'image de sortie, au pixel près | la contribution non déposée |
  | `image_nodes_in_gpu_order` | `stage_tests.rs` | l'ordre des nœuds avec les vrais crochets de `present` | le crochet de tête posé après le plan |
  | `a_new_texture_shown_is_read_at_the_next_image` | `graphs_tests.rs` | texture changée entre deux images : lue tout de suite, zéro compilation, zéro échange | la texture figée à la liaison |
  | `a_current_texture_that_changes_allocates_nothing` | `nodes_tests.rs` | une texture neuve à chaque image, zéro allocation sur chaque fil de l'image | la place des coupures refaite à chaque image |
  | `the_output_enters_its_first_image_without_content` | `nodes_tests.rs` | forme compilée pour Vulkan : la première image part d'une disposition indéfinie, la seconde d'une source de copie | la première entrée non suivie |
  | `a_shader_read_of_a_current_texture_is_refused` | `compile/tests.rs` | `render_graph.current_import_use`, la passe nommée | le contrôle retiré |
  | `a_window_resized_compiles_nothing` | `stage_tests.rs` | vingt tailles de suite : une seule compilation depuis l'ouverture | la capacité gardée dans les mots d'une forme sans ressource relative |
  | `a_redraw_asked_by_the_system_copies_nothing` | `stage_tests.rs` | rien de neuf, un dessin redemandé : passe sautée, image présentée | `shown` lu de la seule passe enregistrée |
  | `an_image_of_another_format_is_not_copied` | `stage_tests.rs` | formats différents : `format_mismatch`, avis `shown = faux`, aucune faute de passe | la réponse « non due » ignorée |
  | `a_lost_list_closes_and_opens_the_output_once` (remplace `a_lost_list_rebuilds_the_output_once`, même promesse) | `stage_tests.rs` | la perte au rassemblement est vue, la sortie refaite une fois | le résultat lu de la case des bandes d'une forme passée |
  | `a_case_refused_is_an_image_without_reserve` | `stage_tests.rs` | la perte est dite `NoReserve`, la suivante part | la perte non écrite par le plan |
  | `the_objects_of_a_form_stay_until_the_new_one_draws` | `graphs_tests.rs` | graphe pris, pas encore échangé : une image de l'ancien passe ; objets rendus après la première image du neuf | les objets rendus à `take_ready_graph` (le code d'aujourd'hui) |
  | `a_form_that_loses_its_images_gives_way_to_the_one_before` | `stage_tests.rs` | passe en faute dans la forme neuve : deux images perdues, la forme d'avant redessine, `render_graph.form_rejected` dit, l'écran n'a montré aucune autre image | la forme d'avant rendue à l'échange |
  | `a_rejected_form_is_not_compiled_again_by_itself` | `graphs_tests.rs` | dix services sans contribution : aucune compilation ; une contribution : une | les mots rejetés non notés |
  | `a_passing_loss_never_rejects_a_form` | `graphs_tests.rs` | réserve refusée deux fois à l'essai : la forme reste | toutes les pertes comptées |
  | `an_image_the_card_skipped_proves_no_form` | `graphs_tests.rs` | texture détruite entre l'enregistrement et l'encodage : image `Incomplete`, forme ni éprouvée ni rejetée, fenêtre non figée ; l'image d'après est juste | l'image prise pour une image partie |
  | `a_texture_replaced_during_the_image_never_rejects_a_form` | `stage_tests.rs` | forme à l'essai, image de sortie refaite entre le plan et la passe, trois fois de suite : la forme reste, l'image d'après est juste | la publication non comparée à la perte |
  | `a_proved_form_that_loses_its_images_fails_its_output` | `stage_tests.rs` | forme éprouvée puis en faute : images redemandées dans la borne, puis `present.output_failed` | la perte ignorée après l'essai |
  | `a_first_form_that_fails_fails_its_output` | `stage_tests.rs` | sans forme d'avant : `present.output_failed`, reprises bornées | le retour demandé sans forme d'avant (la fenêtre reste vide sans rien dire) |
  | `a_first_image_whose_head_fails_fails_its_output`, `a_new_form_whose_head_fails_gives_way_to_the_one_before` | `stage_tests.rs` | la tête échoue avant le plan : la sortie échoue à la borne, ou la forme d'avant redessine | le résultat lu sans savoir si un plan a tourné |
  | `a_form_before_refused_fails_the_output` | `stage_tests.rs` | `graph_before` refusé : échec par ce code, puis reprise | le refus pris pour une réponse déjà donnée |
  | `a_first_compilation_interrupted_starts_the_output_again` | `stage_tests.rs` | première compilation interrompue : échec dit, sortie rouverte ; à chaque fois : échec à la borne | l'interruption seulement comptée |
  | `a_command_at_fault_rejects_its_form` | `stage_tests.rs` | copie hors de sa texture : forme d'avant rendue ; première forme : échec par le code de la commande | l'image prise pour une image partie |
  | `a_form_that_names_a_texture_gone_for_good_is_given_up` | `stage_tests.rs` | texture détruite pour de bon, un producteur publie à chaque image : abandon à la borne | ces images jamais comptées ; toute publication prise pour l'explication |
  | `a_form_on_trial_asks_a_bounded_number_of_images` | `tests.rs` | sauts passagers : `trial.lost_images` images redemandées, pas une de plus ; une image entière éprouve | une image redemandée à chaque fois |
  | `a_panic_of_the_notice_loses_one_image_and_fails_at_the_bound` | `stage_tests.rs` | une panique de l'avis perd une image ; à chaque image, échec à la borne par sa cause | la panique laissée au nœud |
  | `a_panic_of_the_card_loses_one_image_and_fails_at_the_bound` | `stage_tests.rs` | une panique au plan de l'encodage, à l'encodage ou à la soumission perd une image ; à chaque image, échec dit à la borne, puis reprises | la panique laissée au nœud |
  | `an_output_made_again_after_the_notice_is_never_presented`, `a_resize_loses_the_image_of_the_size_before` | `tests.rs` | image de sortie refaite entre l'avis et la présentation : `Recreating`, l'image d'après présentée | l'image de sortie du moment présentée |
  | `a_hidden_window_takes_its_form_and_proves_it_on_return` | `stage_tests.rs` | cachée : échange fait, zéro image ; au retour, première image du neuf, forme d'avant rendue | la forme éprouvée à l'échange |
  | `four_forms_at_most_for_one_window` | `graphs_tests.rs` | dix contributions, fenêtre cachée : jamais plus de quatre formes tenues ; une seule après la première image du retour | une forme jamais éprouvée gardée |
  | `an_arena_of_a_dead_device_is_never_used_again` | `graphs_tests.rs` | appareil rouvert sous le même numéro : réservoir neuf | la recherche par le seul numéro |
  | `module_reload_recompiles_in_place` | `stage_tests.rs` | une contribution retirée puis déposée, ce que fait le rechargement de son module : forme remplacée, étage et fenêtre gardés | la sortie fermée au retrait de la contribution |
  | `a_fault_on_one_window_leaves_the_other_running` | `stage_tests.rs` | deux fenêtres d'un appareil, une en faute | le rejet appliqué à toutes les sorties |
  | `the_ring_of_the_times_follows_the_fastest_output` | `graphs_tests.rs` | 240 Hz : l'anneau couvre `render_graph.stats.history_ms` ; jamais sous `history_images` | la période de la première sortie seule |
  | `the_example_takes_the_render_graph` | `examples/p2-fenetre/src/tests.rs` | l'exemple part avec le module ; `render_graph.graph.get` montre `present.copy` | le module absent de la liste |
  | `a_device_gone_closes_the_outputs_and_the_next_opens_them` | `stage_tests.rs` | appareil parti : étage et sortie lâchés, fenêtre gardée ; appareil revenu : autre sortie, image présentée | le changement d'appareil non suivi |
  | `a_device_replaced_takes_the_outputs_to_the_next` | `stage_tests.rs` | un autre appareil à la place du premier : autre sortie, image présentée sur le second ; de retour sur le premier, rien ne garde le second | un appareil pris pour celui d'avant dès qu'il y en a un |
  | `the_period_of_the_display_sizes_the_ring_of_the_times` | `stage_tests.rs` | écran à 240 Hz : `present` donne sa période au graphe, l'anneau des temps grandit, zéro compilation | la période jamais donnée |
  | `a_copy_switched_off_keeps_the_image_of_the_window` | `stage_tests.rs` | `render_graph.pass.disable` sur la copie : rien de neuf montré, l'image de sortie gardée même si le producteur en écrit une autre ; rallumée, la fenêtre présente cette autre | la passe éteinte prise pour une passe qui a dessiné ; la copie non facultative |

- (P1.19) **Critère de fin.** Ces essais verts, chacun vu rouge. Les essais de `presentation-L1` verts sur le nouveau chemin : leur mise en place peut changer, leurs affirmations non. `render_graph.*` dans la fenêtre des réglages de l'éditeur par le module. Sur la machine de mesure, la mire à l'écran aux mêmes pixels que la capture d'avant. Le poids du module mesuré par la taille de `examples/p2-fenetre` (R1.43). Les deux manuels écrits. `tools/check.sh` complet, forcé par `Cargo.lock`. Relecture complète et conformité

- (P1.20) **Ce qui reste ouvert.** La marge de bord et le crochet du verrou attendent `presentation-L4`. Les dispositions ne sont vérifiées que sur la forme compilée : aucune machine Vulkan ni Direct3D 12 n'exécute ce code. Le premier lot de chacune doit ajouter à `p2-image-d-essai` la coupure qui laisse la mire en source de copie. Le défaut de `render_graph.trial.lost_images` est raisonné, non mesuré

- (P1.21) **Précisions de réalisation du temps 2** (2026-12-21, écrites avec le code ; la conformité les relit). (a) *Noms* : une clé de nom refuse le point. La passe s'appelle `present_copy`, ses deux importations `present_shown` et `present_output`. Là où P1 écrit `present.copy` pour la passe, lis `present_copy`. Les nœuds gardent `present.root` et `present.notice`. (b) *Contribution* : celle de `present` porte le numéro 0 et le rang 0 ; les autres modules prennent d'autres numéros. (c) *Fenêtre sans taille* (réduite à l'ouverture) : la sortie s'ouvre à un point sur un ; le fil de présentation écrit l'étendue quand il fait l'image de sortie. (d) *`present.output.list`* : `graph_output`, `graph_state` et `graph_failure` sont absents tant qu'aucune sortie n'est ouverte. `present.status` rend le même `graph_output`, absent dans le même cas. `compiling` dit la première forme ; `waiting`, un graphe donné et pas encore échangé ; `refused`, une première forme ou un dernier graphe refusé. `graph_failure` garde le code d'une forme rejetée ou refusée tant qu'il vaut, même quand `graph_state` dit `in_force`. (e) *Sortie rouverte* : son identifiant change ; le producteur des images est demandé alors, comme pour une image de sortie refaite (`follow_outputs`), et un module contributeur redépose ses passes sur le nouvel identifiant. (f) *Code d'un échec* : la cause la plus précise que `render_graph` connaît au moment du rejet (R5.12 (q)) ; sinon `present.node_panicked` si un nœud de `present` a paniqué ; sinon `render_graph.form_rejected`. Ce dernier code reste donc dans trois cas : un nœud a échoué hors d'une passe (sa cause est dans `frame.stage_failed`), la carte a refusé l'image (sa cause est au journal de `gpu`), ou la dernière image a fini avant son plan. Le journal dit la même cause quand la forme d'avant redessine. (g) *Image d'un autre format* : rien n'est copié ni présenté, comme P1.6 le dit ; l'avis ne nomme aucune image de sortie, compté `empty`, et l'écran garde la dernière image présentée. (h) *Forme à remplacer* : un mot dit la forme éprouvée, un autre la forme abandonnée ; `present` compare la seconde à la forme en vigueur (R5.12 (l)) et l'oublie si elle a été remplacée entre-temps. (i) *Essais* : `t3dd_render_graph` ouvre une option `test-support` (R5.12 (n)) ; `a_window_resized_compiles_nothing` lit une compilation depuis l'ouverture. Dans `module_reload_recompiles_in_place`, aucun vrai module n'est rechargé : l'essai joue ce qu'un rechargement fait à la sortie, un retrait de contribution puis un dépôt. (j) *Une image qui finit avant son plan* : la tête a échoué, et `OutputOutcome` dit encore l'image d'avant. L'étage le voit au compte des images (`ImageEnd::begun`, R5.12 (o)). Il juge alors l'image `Interrupted`, de la forme que la tête a écrite dès son premier mot. Ses comptes sont par forme. (k) *Images redemandées à l'essai* : pour une image incomplète, non résidente ou bloquée, l'étage redemande au plus `render_graph.trial.lost_images` images ; ensuite il attend une image demandée pour une autre raison. Si la forme nomme un objet détruit pour de bon, il l'abandonne (R5.12 (p)). Une forme **éprouvée** n'est jamais abandonnée pour cela : un objet détruit ne fige pas la fenêtre. (l) *Compilation sans forme* : une première compilation interrompue, ou refusée pour de bon par l'ordonnanceur, fait échouer la sortie (`render_graph.compile_interrupted`), qui se rouvre dans la borne des reprises. (m) *Refus de `graph_before`* : la forme reste rejetée, et la sortie échoue par ce code. (n) *Panique d'un nœud de `present`* : elle est arrêtée dans le nœud et devient la faute `present.node_panicked`, la tête comme l'avis. Elle perd une seule image, comptée `ImageAborted`, et le journal (canal `task`) la dit une fois par série. Laissée au nœud, elle le suspendrait pour toujours. Les nœuds de la carte et du graphe suivent la même règle par la même aide, `t3dd_tasks::NodeCatch` (R5.12 (u), 2026-12-22) : l'image est perdue (`Interrupted`), la sortie échoue à la borne, puis se rouvre. (o) *Image de sortie refaite après l'avis* (demande 98) : `ImageSubmitted::shown` nomme l'image de sortie que le plan a lue (R5.12 (r)). Le fil de présentation la compare à celle du moment ; si elle a changé, l'image est perdue (`Lost(Recreating)`, [017](017-presentation-les-fils-qui-recoit-qui-presente.md)). Les deux essais du prêt de `presentation-L1` gardent leurs affirmations ; leur image de sortie est faite d'avance à la taille demandée. (p) *Sortie rouverte sur le même fil* : l'étage neuf demande une image pour l'image montrée, que son producteur ne redonne pas forcément. Le temps de marche sans échec (`present.output.healthy_run_ms`) repart, après un échec, de l'ajout de cet étage. (q) *Forme remise en vigueur* : elle a un numéro neuf mais reste éprouvée ; (k) vaut pour elle

- (P1.22) **Les deux règles sur toute machine** (2026-12-22, demande 119). Le côté de la carte : la carte simulée des essais prend les dispositions d'image de l'API de sa plateforme. `every_image_leaves_on_a_card_that_keeps_layouts` (`stage_tests.rs`) la fait tourner avec des dispositions sur toute machine : la seconde image part, la forme d'un autre module est éprouvée. Faute : la disposition laissée par une passe inconnue du vérificateur strict (toute image après la première refusée). Une texture qu'aucun possesseur n'a disposée se déclare « sans contenu » (`FirstEntry::WithoutContent`). Le côté de la surface : un essai qui attend un fil précis nomme sa règle, `SurfaceThread::Main` ou `SurfaceThread::Presenter`, et chaque règle a son essai. Sur le fil de présentation, une surface finit sur ce fil, même après une panique ou un échec ; un changement de taille ne prête rien et ne retarde aucune image ; une fenêtre que la boucle écrit fait attendre la surface, faite au tour suivant

- (P1.23) **La présentation part de ce que le graphe laisse** (2026-12-22, demande 133). Le graphe sait dans quel état il rend l'image de sortie : la disposition de l'usage de sortie que déclare la contribution, puis les étapes et les accès de cet usage et de chaque passe qui écrit l'image. Les passes qui écrivent sont nommées aussi : sous Metal 4, une coupure ordonne du travail, pas d'autres coupures ; la coupure de sortie de la dernière passe n'y retient donc pas la copie d'une fenêtre dessinée. La fenêtre copiée attend une copie, comme avant. `ContentSlot::left` le dit, lu une fois par forme. L'avis « image soumise » le porte avec la texture (`DrawnOutput`), et la copie de la présentation part de là, puis y rend l'image. Avant, la présentation supposait une destination de copie, alors que le graphe rend une source de copie : faux sous Vulkan et Direct3D 12, sans effet sous Metal, qui n'a pas de dispositions. Par image : aucune allocation, aucune attente, aucune recherche de plus. Essai `a_present_starts_from_what_the_graph_leaves` (`stage_tests/final_pass.rs`), sur la carte simulée qui garde les dispositions : la disposition que prend la copie est celle que les listes ont laissée, fenêtre copiée puis dessinée par un autre module ; les étapes et les accès attendus contiennent ceux de la passe qui écrit. Fautes : la destination de copie supposée ; les étapes de cette passe oubliées

#### Les consommateurs nourris à la tête de l'image (PC)

Précision du 2026-12-21, lot `present-consommateurs` (spec 401). Elle répond à la demande F-R3, côté `present`, du
rendu de la scène ([§13.6](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/010-ecarts-risques-et-questions.md)).
**État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Elle s'appuie sur P1 et sur A55 à A57 de la
[boucle d'image](../../P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md).

- (PC.1) **Le résultat.** Chaque image d'une fenêtre donne au rendu les mouvements des objets, avant que le graphe décide quoi dessiner. Un objet qui bouge se voit à l'image qui prend son pas, jamais une image plus tard. Sans module inscrit, la fenêtre ne paie qu'une lecture de longueur

- (PC.2) **Ce qui existe déjà**, lu dans le code le 2026-12-21. `ImageInput::feed_consumers(instant)`, `OutputBoard::add_consumer` et `ConsumerLease` sont fusionnés (`a9925f1a0`). `OutputCadence` sait calculer l'instant affiché. Trois choses manquent. (a) Personne n'appelle `feed_consumers` hors des essais. (b) Aucun étage ne calcule l'instant : le lot `frame-calage-images` (spec 289), qui devait le faire (A21.42), n'est pas fait et vient plus tard au plan. (c) Un module ne peut pas s'inscrire : `OutputRecord::stage` donne un nombre, et rien ne le change en `OutputId`

- (PC.3) **La surface.** Esquisse :

  ```rust
  // t3dd_frame
  pub struct ImagePlacing { /* OutputCadence, the newest step, its anchor, the rules read: owned by the input of the stage */ }
  impl ImageInput {
      pub fn place_image(&mut self) -> DisplayInstant;    // once per image, after apply_settings, before feed_consumers
  }
  pub struct ImageReport { /* unchanged, and */ pub consumer_fault: bool }   // a consumer panicked in its call
  // t3dd_present
  pub struct OutputRecord { /* … */ pub stage: Option<(OutputId, u32)> }     // what add_consumer takes
  impl PresentShared {
      pub fn follow_outputs(&self, follower: ServiceRequester) -> OutputFollow;   // several followers; dropped: no longer asked
  }
  ```

- (PC.4) **La place exacte.** Tout se passe dans le crochet de tête de P1.5, un seul nœud exclusif, dans cet ordre :

  | Rang | Geste | Raison |
  |:---:|-------|--------|
  | 1 | `ImageInput::apply_settings` | les réglages de l'image d'abord (A7.4) |
  | 2 | le numéro de l'image, écrit dans l'état de la sortie | l'avis le relit |
  | 3 | le canal tardif, par `late_mut` | vide dans ce lot ; `presentation-L4` y met la caméra |
  | 4 | `place_image` | l'instant affiché |
  | 5 | `feed_consumers(instant)` | une fois par image, même sans pas neuf |

  Le nœud suivant est `PlanImageTask` : les passes lisent donc des faits à jour quand le plan les éteint. **Qui l'appelle** : `PresentHooks::head`, et lui seul. Un nœud de plus ne servirait à rien : la tête possède déjà l'entrée

- (PC.5) **L'instant affiché.** `place_image` suit la piste principale, que le conducteur écrit dans l'entrée au départ de l'image, avec la durée nominale de son pas. Elle appelle `take_slot` pour chaque emplacement de cette piste, puis `instant` au début de l'image (`ImageRequest::at`). Elle note le tout par `note_shown` : l'historique des images dit enfin le retard et la fraction. *Le cas* : **retard mesuré**, toujours, tant que `frame-calage-images` n'est pas fait. La cadence de l'écran est donnée inconnue à `choose` ; le verrouillage de phase demande la part du conducteur, et sans elle il ferait saccader. `frame.interpolation.mode` est obéi ; `follow_sim` forcé garde le cas d'avant et le journal le dit une fois. *Où vit l'état* : dans l'entrée possédée de l'étage, faite par le conducteur à la première inscription, hors de l'image. Il survit donc à un changement de graphe, sans verrou. *Aucun pas encore reçu* : instant 0, fraction 1. *Une image en avance sur le dernier pas* relève le retard **une fois par pas reçu** : une scène endormie ne le fait pas monter sans fin. *Une piste principale absente à l'inscription* : l'état part de la valeur déclarée de `frame.sim.rate_hz` ; la première image d'une piste principale y met la cadence de ses pas. *Une inscription suivante* relit tous les réglages : sans consommateur, aucune image ne les a lus. *Des pas qui ne suivent pas le temps réel* (2026-12-22, issue 100) : en `as_fast_as_possible`, `lockstep` ou `external`, le pas publié ne porte aucune ancre réelle. L'image montre alors le dernier pas : retard 0, fraction 1. Le cas reste dit « mesuré ». L'état oublie les instants gardés et le retard en cours, pas la fenêtre des mesures. Au retour au temps réel, le premier pas ancré place l'image. Le retard visé est alors pris entier, sur les mesures gardées. Essais : `steps_off_the_real_time_show_the_newest`, `as_fast_as_possible_shows_the_newest_step`, `lockstep_shows_the_newest_step`, `an_external_source_shows_the_newest_step`.

- (PC.6) **Comment un module s'inscrit.** À son point de service, il suit les sorties (`follow_outputs`), lit `OutputRecord::stage` et appelle `add_consumer` pour chaque étage neuf, avec la même clé pour toutes les fenêtres d'un appareil (A55.5). Il lâche le bail d'un étage parti. `present` demande le service de ses suiveurs quand une sortie s'ajoute, se refait, part, ou change d'image de sortie. Aujourd'hui un seul suiveur existe et le dernier gagne : le rendu ferait taire le producteur de la mire. La liste des suiveurs vit sous le verrou d'aujourd'hui, pris hors de l'image

- (PC.7) **Une image perdue après l'appel.** La boucle tient pour lus les emplacements d'une image qui finit, même perdue : ils ne reviennent pas. **La règle du consommateur** : il garde les paquets d'une image tant que ses propres passes ne les ont pas copiés **et** que la sortie n'a pas dit cette image rendue. Il sait la première chose par un mot que ses passes écrivent (le numéro de l'image), la seconde par `OutputOutcome::last` (R5.4). À l'image suivante, il les applique de nouveau, dans l'ordre des pas ; un pas appliqué deux fois donne le même état. Si sa réserve déborde, il se réinscrit et reçoit une publication complète (R2.14 (c)). **R2.13 se lit avec cette règle** : « les paquets de l'image d'avant » veut dire ceux d'une image rendue

- (PC.8) **Chaque cas.**

  | Cas | Règle |
  |-----|-------|
  | fenêtre cachée (`pause`) | aucune image, aucun appel ; la boucle ne retient rien pour elle. Au retour, la scène complète (§3.9 de la boucle d'image) |
  | deux fenêtres d'un appareil | jamais deux images à la fois ; la première prend les paquets, la seconde reçoit les numéros des pas (`already_taken`) |
  | changement de taille ou de format | sans effet sur l'appel. L'image en cours peut être perdue (`Retaken`) : PC.7 |
  | appareil perdu ou remplacé | l'étage part avec ses consommateurs ; leurs baux tombent. Le module s'inscrit sur l'étage neuf et reçoit une publication complète |
  | `present` ou `render_graph` rechargé | de même : l'étage est neuf |
  | le module du consommateur rechargé | son bail lâché le retire entre deux cycles ; l'étage et la fenêtre restent |
  | graphe de l'image remplacé | rien ne change : le consommateur et l'instant vivent dans l'entrée, non dans le graphe |
  | image redemandée sans pas neuf | l'appel a lieu, sans emplacement ; l'instant avance |
  | piste en pause, puis reprise | l'instant ne passe jamais, à l'affichage, la fin du dernier pas : le consommateur montre l'état de cette fin. À la reprise, l'instant revient à cette fin et repart d'elle ; ce qui est montré ne recule pas et ne saute pas |
  | vitesse ou cadence des pas changée en marche | une image placée avant le changement suit l'allure d'avant, jamais au-delà du premier pas de l'allure neuve : ce qui est montré n'attend pas et ne prend pas l'avance du retard. La fraction est celle du pas qui contient l'instant, même si sa durée n'est pas celle du dernier. L'étage garde pour cela les seize derniers pas reçus, chacun avec son ancre |
  | réserve courte | l'emplacement est prêté pour l'appel (A55.3 (d)) ; rien n'attend |

- (PC.9) **Une panique d'un consommateur.** La tête s'arrête, le plan ne tourne pas, l'image est perdue. Ce n'est pas une faute de la forme : `image_done` lit `ImageReport::consumer_fault` **avant** `OutputOutcome::last`, qui parle alors d'une image plus ancienne. La forme à l'essai n'est jamais rejetée pour cela. L'image est comptée `ImageAborted` et `consumer_faults`, puis redemandée. À la perte de rang `render_graph.trial.lost_images` de suite, c'est l'échec de la sortie, dans la borne des reprises (comme P1.8 (f)). Le journal de la boucle nomme le consommateur (A56.13). *Autres erreurs* : aucune ; `feed_consumers` ne rend pas d'erreur, et un refus d'inscription se lit sur le bail

- (PC.10) **Coût par image.** Zéro allocation, zéro verrou, zéro attente. Sans consommateur : deux lectures. Avec : un enregistrement par pas reçu, un parcours de 65 compteurs au plus, puis les échanges de A55.10. La réserve et l'anneau du retard se font hors de l'image

- (PC.11) **Commandes, état, événements, réglages.** *Commandes* : aucune neuve. `frame.consumer.list` dit déjà chaque consommateur, ses pas, ses prêts, ses paniques. `present.output.list` gagne `consumer_faults`. L'historique des images montre `delay` et `fraction`, vides jusqu'ici. *Événements* : aucun neuf ; `frame.consumer_reserve_short` et `present.output_failed` suffisent. *Réglages* : aucun neuf. `frame.interpolation.*` et `frame.consumers.*` prennent effet sur une vraie fenêtre. `frame.interpolation.delay_window_ticks` attend le rechargement `delay_window` : le conducteur le dit au retour du lot de service de la piste principale, dès qu'une valeur attend, commune ou propre à un étage. L'étage refait son anneau hors de l'image et garde son dernier retard. `frame.cadence.lock` reste sans effet jusqu'à `frame-calage-images` ; le manuel le dit

- (PC.12) **Les défauts.**

  | # | Réponse | Vérification |
  |---|---------|--------------|
  | D1 | aucun objet partagé ; la clé est une valeur | revue |
  | D2 | la tête tourne sur un worker, jamais sur le conducteur | `image_nodes_in_gpu_order` |
  | D3, D15 | rien n'attend : une réserve courte prête | `a_window_feeds_its_consumer_before_the_plan` |
  | D4 | zéro allocation, instant compris | `feeding_a_window_allocates_nothing` |
  | D7 | le rendu reçoit des tampons, jamais un objet à la fois | revue |
  | D10 | un module rechargé se réinscrit, fenêtre gardée | `a_consumer_leaves_and_comes_back_without_the_window` |
  | D11 | une panique ne touche ni l'autre fenêtre ni la forme | `a_consumer_that_panics_never_rejects_a_form` |
  | D16 | sans pas neuf, aucun échange ; sans consommateur, deux lectures | `a_window_without_consumer_places_nothing` |

  D5, D6, D8, D9, D12, D13, D14 : sans objet ; ni réflexion à l'image, ni pipeline, ni coupure, ni script, ni réseau, ni fichier, ni dépendance neuve (revue, `tools/check.sh conformity`)

- (PC.13) **C-10 et C-11.** C-10 : l'instant et les échanges ont un coût constant, quel que soit le nombre d'objets ; `bench/frame-pipeline` le mesure. C-11 : le mouvement est lissé sur un écran de cadence quelconque. Aucun pas de durée variable par image sans interpolation (`FRM-R5`) : l'image montre l'instant exact entre deux pas fixes

- (PC.14) **État de l'art**, vérifié sur internet le 2026-12-21 (DEC-313).

  | Technique | Source | Retenue ? |
  |-----------|--------|-----------|
  | mêler l'état d'avant et l'état courant selon le temps restant | *Fix Your Timestep!*, https://gafferongames.com/post/fix_your_timestep/ | oui ; la fraction est une par image, la carte fait le mélange |
  | garder deux placements par objet, lire une fraction par image, remettre à zéro après un saut | forme courante | oui pour la notion ; ici aucun parcours des objets sur le processeur |
  | ne copier vers le rendu que ce qui a changé | forme courante | oui, et sans copie : les tampons changent de main (A55.3) |
  | une étape d'extraction, tenue la plus courte possible pour que la simulation continue | forme courante | dépassé : l'image ne touche jamais le monde |

  Aucune source lue ne dit ce que devient l'extraction d'une image perdue

- (PC.15) **Écartés.** (a) *Appeler après le plan* : une passe éteinte à tort, un mouvement en retard d'une image. (b) *Un instant provisoire, la fin du dernier pas* : il saccade sur tout écran qui n'est pas à la cadence des pas, et le lot de calage devrait tout défaire. (c) *L'état de la cadence dans `present`* : un verrou, ou une perte à chaque graphe neuf ; chaque autre sorte d'étage le réécrirait. (d) *Attendre `frame-calage-images`* : il retarde la première image pour une part du conducteur dont elle n'a pas besoin. (e) *Rendre à la boucle les emplacements d'une image perdue* : leurs tampons sont déjà chez le consommateur

- (PC.16) **Le lot `present-consommateurs`**, en deux temps sur une même branche.
  - **Temps 1, la boucle** : `crates/t3dd_frame/src/cadence/placing.rs` (neuf), `src/cadence/mod.rs` (les derniers pas reçus), `src/conductor/lot.rs`, `src/conductor/output.rs`, `src/conductor/cycle.rs` (la piste principale au départ, l'état fait à l'inscription, le drapeau au retour, le rechargement de la fenêtre du retard), `src/settings/history.rs` (un commentaire), `tests/slot_consumers.rs`, `tests/l3b_cases/delay_window.rs` (neuf), `docs/help/en/frame/frame.md`. Il part dès la fusion de `frame-graphe-remplace`, **sans attendre `graphe-sortie`**. Un seul fichier en commun : `crates/t3dd_present/src/tests.rs`, une ligne (un `ImageReport` écrit à la main y reçoit le champ neuf) ; le second qui fusionne la reprend
  - **Temps 2, la fenêtre** : `crates/t3dd_present/src/graph.rs`, `src/stage.rs`, `src/module.rs`, `src/counters.rs`, `src/commands/status.rs`, `src/lib.rs`, `src/stage_tests.rs`, `src/tests.rs`, `docs/help/en/gpu-and-display/present.md` ; `examples/p2-fenetre/src/main.rs` (le bail du suivi). Après la fusion de `graphe-sortie`

- (PC.17) **Les essais**, chacun vu rouge avec sa faute.

  | Essai | Fichier | Ce qu'il montre | Faute qui le rend rouge |
  |-------|---------|-----------------|-------------------------|
  | `a_window_feeds_its_consumer_before_the_plan` | `stage_tests.rs` | une passe lit, à la même image, le pas que le consommateur vient de prendre | l'appel mis dans le crochet d'après |
  | `the_settings_are_applied_before_the_feed` | `stage_tests.rs` | un mode changé vaut pour l'instant de la même image | l'appel avant `apply_settings` |
  | `a_window_feeds_once_per_image_without_a_new_step` | `stage_tests.rs` | dessin redemandé : un appel, aucun emplacement, instant plus grand | l'appel sauté sans emplacement |
  | `a_window_without_consumer_places_nothing` | `placing.rs` | aucun état de cadence, historique vide | l'état fait à l'ajout de l'étage |
  | `the_placed_instant_never_goes_back` | `placing.rs` | 60, 90, 144 et 240 images par seconde contre 120 pas : instants croissants, dans les pas connus | le retard oublié |
  | `an_asleep_track_raises_the_delay_once` | `placing.rs` | cent images sans pas : le retard monte une fois | la marque « déjà relevé » retirée |
  | `what_is_shown_goes_on_evenly_after_a_pause` | `placing.rs` | pause puis reprise à 144 images par seconde : ce qui est montré ne recule pas et ne saute pas | l'ancre d'avant la pause gardée à la reprise |
  | `what_is_shown_goes_on_through_a_new_speed_or_rate` | `placing.rs` | vitesse ralentie, accélérée, puis cadence de 60 pas, à 60 et 144 images par seconde : aucune image ne garde l'instant d'avant, aucune ne saute, la fraction est celle du bon pas | l'ancre neuve seule suivie ; la fraction prise sur la durée du dernier pas |
  | `a_new_window_keeps_the_delay` | `placing.rs` | l'anneau refait garde le retard | l'anneau et le retard refaits ensemble |
  | `a_window_written_while_the_loop_runs_reserves_the_ring_anew` | `l3b_cases/delay_window.rs` | deux valeurs écrites dans le projet courent tour à tour et l'anneau les suit | le rechargement jamais dit |
  | `the_instant_goes_on_through_a_new_graph` | `stage_tests.rs` | graphe remplacé : ni saut d'instant, ni consommateur perdu | l'état tenu par le crochet |
  | `feeding_a_window_allocates_nothing` | `stage_tests.rs` | mille images, zéro allocation | l'anneau du retard fait dans l'image |
  | `a_consumer_that_panics_never_rejects_a_form` | `stage_tests.rs` | forme à l'essai, trois paniques : la forme reste, `consumer_faults` vaut 3 | `last` lu avant `consumer_fault` |
  | `a_consumer_that_always_panics_fails_its_output` | `stage_tests.rs` | `present.output_failed`, reprises bornées | la perte jamais comptée |
  | `two_windows_share_one_key` | `stage_tests.rs` | la seconde fenêtre reçoit les pas « déjà pris », rien deux fois | une clé par fenêtre |
  | `a_consumer_leaves_and_comes_back_without_the_window` | `stage_tests.rs` | bail lâché puis refait : publication complète, étage gardé | l'étage refait à l'inscription |
  | `every_follower_hears_of_a_new_output` | `tests.rs` | deux suiveurs, une fenêtre ouverte : deux demandes de service | le dernier suiveur garde seul la place |

- (PC.18) **Critère de fin.** Ces essais verts, chacun vu rouge ; ceux de P1.18 et de A55 verts sans changer leurs affirmations. Un essai de bout en bout : un consommateur d'essai relève la place d'un objet à vitesse constante ; elle avance de façon égale à 90 images et 120 pas par seconde. Le contrôle d'un lot, la relecture complète et la conformité passés

- (PC.19) **Ce qui reste ouvert.** Un seul instant par image, celui de la piste principale : les objets d'une autre piste demandent un instant à eux, à dire dans la spec du rendu. `frame-calage-images` garde la cadence de l'écran, le verrouillage de phase et `frame.cadence_changed`. La règle de PC.7 est à coder par `rendu-L1`

- (PC.20) **Précisions de réalisation du temps 2** (2026-12-21). Aucune promesse ne change.
  - *Le nœud de tête* garde l'origine `System`. Une panique qui sort d'un tel nœud le suspend : les réglages et les consommateurs des images suivantes seraient oubliés. La tête arrête donc toute panique et rend une faute ; une faute rendue ne suspend rien. Une panique de son propre travail rend `present.node_panicked` et compte contre la forme. Une panique d'un consommateur rend `present.consumer_panicked` et ne compte contre aucune forme : la forme n'a rien dessiné. L'image est perdue seule, comme PC.9 le demande. Une seule fonction (`caught`) sert à la tête, au nœud `present.notice` et aux consommateurs. Le journal écrit le texte de la première panique d'une suite
  - *Le code* `present.consumer_panicked` est aussi la cause de l'échec de la sortie. Il vient à la fin de la liste : la cause d'un événement est un rang
  - *La suite des images perdues* par un consommateur se compte à part de celles de la forme. Une image qui revient sans panique la remet à zéro. Le mot qui dit l'échec appartient à un seul étage : une image tardive de l'ancien étage ne fait pas échouer le nouveau
  - *Les suiveurs* vivent dans `crates/t3dd_present/src/follow.rs` (neuf). Leur service est aussi demandé quand l'étage est ajouté ou change : c'est là qu'ils s'inscrivent
  - *Les essais* du temps 2 vivent dans `crates/t3dd_present/src/stage_tests/consumers.rs` (neuf), `every_follower_hears_of_a_new_output` compris. Deux essais s'ajoutent. `a_consumer_panic_fails_its_image_alone` est rouge avec l'origine `System`, rouge aussi si la panique sort de la tête. `a_stage_answered_or_let_go_is_told_to_the_followers` (`module.rs`) est rouge si l'étage manque à ce que la publication compare. `the_instant_goes_on_through_a_new_graph` porte à la fenêtre le critère de PC.18, à 90 images et 120 pas par seconde
  - *`a_consumer_that_panics_never_rejects_a_form`* relève `render_graph.trial.lost_images` au-dessus de trois : au défaut (deux), trois paniques de suite font échouer la sortie, ce que montre `a_consumer_that_always_panics_fails_its_output`
  - *Une image perdue avant la fin des appels* (panique d'un consommateur, ou échec de la tête avant eux) : ses pas ne reviennent pas, et les consommateurs suivants ne l'apprennent pas. Chaque piste donne donc une publication complète à son pas suivant, comme à une inscription. Essai : `a_consumer_panic_costs_no_consumer_its_scene`
  - *Une sortie relancée avec son fil gardé* compte sa marche saine (`present.output.healthy_run_ms`) depuis l'ajout de son étage neuf. Des échecs rares, chacun après une marche saine, ne s'ajoutent donc pas. Essai : `failures_apart_never_add_up`
  - *Trois lignes de PC.8 ont leur essai à la fenêtre*, dans le même fichier. `a_window_resized_keeps_its_consumer` : un appel par image, étage et consommateur gardés. `a_hidden_window_feeds_no_consumer_then_the_whole_scene` : aucun appel, puis une publication complète. `a_reload_of_present_drops_the_consumer_and_feeds_the_next_whole` : le consommateur part avec son étage, le suivant reçoit une publication complète

- (PC.21) **Relire un paquet gardé** (précision du 2026-12-21). PC.7 et R2.13 du rendu demandent d'appliquer de nouveau les paquets d'une image perdue ; la réserve ne laissait pas les relire après l'appel. Elle le permet :

  ```rust
  // t3dd_frame::publish
  impl ConsumerReserve {
      pub fn kept(&self, image: FrameIndex) -> Option<KeptSlots<'_>>;   // a borrow: no copy, no allocation
  }
  pub struct KeptSlots<'r> { /* … */ }   // Iterator<Item = TakenSlot<'r>>
  ```

  - *Ce qu'elle donne* : les emplacements pris à cette image, comme l'appel les a donnés. Les pas que la clé avait déjà restent à part (`already_taken`)
  - *Le refus* : `None` pour une image rendue par `release_through`, ou qui n'a rien pris. Le numéro d'une image ne revient jamais sur un étage : il tient lieu de génération. Des voies reprises par une autre image ne se lisent donc jamais sous l'ancien numéro. L'emprunt empêche de rendre un paquet pendant sa lecture
  - *Pendant l'appel* : les paquets de l'image en cours se lisent par `SlotFeed`, ceux des images d'avant par `kept`
  - *Un emplacement prêté* (`held()` faux) n'est pas gardé. Si son image est perdue, le consommateur se réinscrit, comme pour une réserve qui déborde (PC.7)
  - *Essais*, dans `crates/t3dd_frame/src/conductor/consumers.rs` : `a_package_kept_is_read_again_until_given_back`, `a_package_kept_says_the_steps_its_key_had`

#### La passe finale en SDR (PF)

Précision du 2026-12-21, lot `present-passe-finale` (spec 335). Elle écrit la demande P-R3 du
[rendu de la scène, §3.20](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md),
dont le mainteneur a validé l'aspect par défaut (question 12). P-R1 est tenue par la même passe. **État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).**

- (PF.1) **Le résultat.** L'image du moteur, calculée en lumière linéaire, arrive à l'écran avec des couleurs justes. Les hautes lumières s'adoucissent au lieu de saturer. La passe s'ajoute au graphe de la fenêtre ; `present` copie ensuite l'image de sortie à l'écran, comme en P1. L'écran est en gamme standard (sRGB)

- (PF.2) **Ce qui existe déjà**, lu dans le code le 2026-12-21. Les courbes sRGB, PQ et HLG du processeur (`t3dd_math::TransferCurve`), les espaces de couleur (`t3dd_base::ColorSpace`), les recettes et la porte de chargement (`shader`). Rien de la passe n'existe : ni shader, ni réglage. L'image de sortie n'est créée que pour la copie. Son format est `Bgra8Unorm`, sinon `Rgba8Unorm` : la carte ne code donc pas le sRGB toute seule, **le shader le fait**

- (PF.3) **Où elle vit.** La passe est un module au choix, `screen_pass`, dans une crate neuve `t3dd_screen_pass` (couche 2, `requires = ["present", "render_graph", "shader"]`, pris par défaut). **Pourquoi pas dans `t3dd_present`** : il devrait alors dépendre de `t3dd_shader`, donc l'imposer à toute fenêtre. La spec des shaders promet le contraire (§3.1 : sans `shader`, la copie de `present` reste). Le réglage de la courbe, lui, **reste à `present`**, comme P-R3 le demande

- (PF.4) **La surface.** Esquisse :

  ```rust
  // t3dd_present
  pub enum ToneCurve { Neutral, None }                                    // present.final.tone_curve
  pub const DRAWN_OUTPUT: NameKey;                                        // "present_output_drawn"
  impl OutputShared {
      pub fn output_cell(&self) -> &TextureCell;                          // R5.1: the output, read once per image by the plan
      pub fn tone_curve(&self) -> ToneCurve;
  }
  // t3dd_screen_pass
  pub fn screen_pass(world: &World) -> Option<Arc<ScreenPass>>;           // None: module absent or off
  impl ScreenPass {
      pub fn plan(&self, output: &Arc<OutputShared>) -> Result<ScreenPassPlan, ScreenPassError>;   // off the image: the pipeline of the format of the output
      pub fn follow(&self, follower: ServiceRequester) -> ScreenPassFollow;                        // asked when a plan may change
  }
  pub enum SourceExtent { Output, Published(OutputExtent) }               // the part of the source this image drew
  pub struct ScreenSource { pub texture: DeclaredTexture, pub color_space: ColorSpace, pub extent: SourceExtent }
  impl ScreenPassPlan { pub fn declare(self, set: &mut PassSetBuilder, source: ScreenSource); }     // the pass "present_final"
  ```

- (PF.5) **Qui l'appelle.** Celui qui produit l'image linéaire : le rendu, à son point de service. Il appelle `plan`, puis `declare` **dans sa propre contribution**, après les sections de ses vues. La raison : une contribution ne nomme pas les ressources d'une autre (spec 012, §3.6). `declare` importe l'image de sortie par sa cellule, sous le nom `present_output_drawn` : elle entre et sort en source de copie. La passe lit la source au fragment, écrit l'image entière en cible de couleur, et pose `optional` et `keeps_output`

- (PF.6) **Un seul écrivain par image.** La forme elle-même dit qui remplit la fenêtre. Si elle porte `present_output_drawn`, `present.copy` n'est pas due et l'avis lit le contenu de cette importation. Sinon, rien ne change à P1. Le crochet de tête, fait pour chaque forme, écrit ce mot à chaque image ; `present.copy` le relit. Aucun basculement à demander : la fenêtre garde sa copie jusqu'à la première image de la forme neuve, et la retrouve quand le rendu part. Deux passes finales sur une fenêtre : la seconde est refusée à la compilation (`render_graph.name_taken`)

- (PF.7) **Ce que calcule le shader**, dans l'ordre :

  | Étape | Règle |
  |-------|-------|
  | lire | le point exact quand la source a la taille de la sortie ; sinon une lecture filtrée, étirée à la fenêtre |
  | nettoyer | une valeur qui n'est pas un nombre devient 0 ; l'infini devient la plus grande valeur du format |
  | gamut | une matrice, de l'espace de travail au sRGB linéaire ; ensuite, rien sous 0. La courbe publiée attend ces primaires et des valeurs positives |
  | tonalité | `neutral` : la courbe de Khronos, ses trois constantes publiées (0,04 ; 0,76 ; 0,15). `none` : coupée à 1 |
  | transfert | sRGB, par morceaux, comme `TransferCurve::Srgb` |
  | tramer | après le transfert, un motif fixe par pixel, d'un demi-pas de 8 bits au plus de chaque côté. Sans lui, un ciel ou un dégradé montre des bandes. Le motif ne dépend ni du temps ni du numéro de l'image : une vue immobile reste immobile. Il ne touche pas le noir ni le blanc exacts. Sur une sortie de plus de 8 bits, l'amplitude suit le pas de son format |
  | écrire | opaque |

  L'espace de travail est `ScreenSource::color_space`. Le rendu y met le fait `render.working_color_space`, qu'il fournira ; la passe marche donc avant que ce fait existe

- (PF.8) **Les quatre profils.** Un axe `program` : `sdr`, `extended_linear`, `hdr10_pq`, `hlg`. Les quatre programmes sont écrits, compilés et essayés hors écran dans ce lot. Un pipeline n'est créé qu'au chargement et seulement pour un chemin ouvert : ici `sdr`, pour les deux formats de `SDR_PREFERENCE`. Les trois autres sont bloqués et dits (`screen_pass.profile_blocked`, `present.path.list`) jusqu'à `presentation-L4`. La courbe est un axe `branch`, lu dans les données poussées : en changer ne crée aucun pipeline

- (PF.9) **Les données poussées.** 80 octets, sous les 128 du plancher (`gpu.push_data_bytes`), dans la forme close de la spec des shaders (§3.7) : trois lignes de matrice (`float4`), l'échelle de la source (`float2`), sa taille (`uint2`), l'indice de la texture, celui de l'échantillonneur, les drapeaux (courbe, lecture exacte, tramage), et le blanc de papier (1 en SDR). La place reste pour la crête que demande `R-OCI-9`

- (PF.10) **Chaque cas.**

  | Cas | Règle |
  |-----|-------|
  | fenêtre cachée | aucune image |
  | changement de taille | l'image suivante remplit la nouvelle taille ; la source, encore à l'ancienne, est étirée une image ou deux. Aucune compilation, aucune attente |
  | changement de format | la passe n'est pas due (`format_mismatch`) ; `present` prévient ses suiveurs ; le producteur rappelle `plan` et redépose. Le pipeline de l'autre format est déjà prêt |
  | appareil perdu ou remplacé | la sortie se ferme (P1.7) ; `screen_pass` redemande ses pipelines sur l'appareil neuf ; `plan` rend `screen_pass.not_ready` d'ici là, puis prévient |
  | `screen_pass` ou `shader` éteint ou rechargé | le rendu le requiert : il s'arrête avant et repart après. La fenêtre garde sa dernière image, puis la copie |
  | paquet de shaders absent, ou refusé faute de clé | `plan` rend `screen_pass.shader_absent` ou `screen_pass.pipeline_refused` ; l'événement `screen_pass.unavailable` le dit une fois. Le producteur ne dépose rien : aucune forme en faute, aucune boucle |
  | pipeline pas prêt pendant une image | la passe est sautée et comptée (spec 012, §3.6) ; la fenêtre garde son image |
  | image perdue | la règle de P1.8, sans changement |
  | rien n'a changé | la passe est sautée, l'image de sortie est présentée de nouveau |
  | casque, rendu hors écran | une sortie comme une autre |

- (PF.11) **Zéro allocation, verrou, attente par image.** La passe lit trois mots atomiques (la courbe, l'étendue de la source, la cellule), écrit 80 octets et enregistre un triangle. Son empreinte mêle la courbe, l'espace, l'étendue et la case de l'échantillonneur (ses commandes la nomment) ; la version de la cellule et de la source fait le reste. `plan`, la demande des pipelines et les suiveurs vivent aux points de service

- (PF.12) **Réglage.** `present.final.tone_curve` : choix `neutral`, `none` ; défaut `neutral` ; origine `standard:` Khronos PBR Neutral ; portée globale ; sources projet, utilisateur, session ; `writer = author` ; effet à l'image suivante, qu'il redemande. `none` sert au diagnostic. Second réglage, `present.final.dither` : oui ou non, défaut oui, mêmes sources et même effet ; origine `reasoning:` un dégradé sans bandes à 8 bits. Il est lu dans les données poussées, avec la courbe. Troisième réglage (demande 370), `present.final.stretch_filter` : choix `smooth`, `sharp` ; défaut `smooth` ; mêmes sources et même effet ; `sharp` garde chaque pixel de l'image carré quand la fenêtre est plus grande. Un module absent n'a aucun choix listé : L18 (`ombres-ciel-et-image`) ajoutera `peak_adaptive` par une ligne. L'éditeur le montre dans la fenêtre des réglages, par le module

- (PF.13) **Commandes, état, événements, codes.** *Commande neuve* : `screen_pass.status`, une ligne par format et profil (prêt, en attente, bloqué, refusé, avec la raison). `setting.set present.final.tone_curve` change la courbe ; `render_graph.pass.disable present_final` éteint la passe ; `gpu.surface.export` montre l'image finale. *`present.output.list`* gagne `content` (`none`, `copied`, `drawn`), `profile` et `tone_curve`. *Événement neuf* : `screen_pass.unavailable {format, code}`. *Codes neufs* : `screen_pass.shader_absent`, `screen_pass.pipeline_refused`, `screen_pass.profile_blocked`, `screen_pass.not_ready`, `screen_pass.format_unserved`

- (PF.14) **Les défauts.**

  | # | Réponse | Vérification |
  |---|---------|--------------|
  | D1, D9, D12 | sans objet : ni objet de jeu, ni script, ni réseau | revue |
  | D2 | enregistrée sur un worker | revue |
  | D3, D15 | ni la carte ni une compilation n'arrêtent une image | `a_format_changed_is_deposited_again_never_drawn_wrong` |
  | D4 | zéro allocation | `the_final_pass_allocates_nothing` |
  | D5 | structure générée, vérifiée au chargement ; aucune réflexion à l'image | `shared_structs_match_their_slang_source` (spec 332) |
  | D6 | deux pipelines demandés, créés au chargement ; la courbe n'en crée aucun (inventaire livré : PF.23) | `a_curve_changed_creates_no_pipeline` |
  | D7 | un triangle par fenêtre, quelle que soit la scène | revue |
  | D8 | les coupures viennent de la déclaration | `the_output_enters_its_first_image_without_content` |
  | D10 | un shader changé se recharge par la voie de la spec des shaders | lot `shader-rechargement` |
  | D11 | un shader refusé laisse la fenêtre vivante | `a_missing_package_is_said_once` |
  | D13 | le paquet est lu en fond, par `shader` | revue |
  | D14 | aucun générique public ; `present` ne tire pas `shader` | `a_window_without_the_shader_module_still_copies` |
  | D16 | rien ne se redessine quand rien ne change | `a_still_view_records_no_final_pass` |

- (PF.15) **Ce que ce lot apporte, et sa mesure.** C-11 : la courbe laisse les couleurs d'un objet telles que son auteur les a peintes, puis adoucit les hautes lumières. Une courbe de film appliquée par défaut les déplacerait. *Vérification* : `final_pass_on_copy_writes_the_final_image` et les captures côte à côte de P3. C-10 : une lecture et une écriture par pixel, aucun travail quand la vue ne bouge pas. *Mesure* : `render_graph.timing.read` sur `present_final`, puis `bench/hdr-sortie` (lot `bancs-L3`), qui fixe le seuil. Ce lot ne publie aucun chiffre

- (PF.16) **État de l'art**, vérifié sur internet le 2026-12-21 (DEC-313).

  | Technique | Source | Retenue ? |
  |-----------|--------|-----------|
  | courbe neutre de Khronos : entrée linéaire Rec. 709 positive, sortie sous 1, sans passage de gamut | spécification, https://github.com/KhronosGroup/ToneMapping/tree/main/PBR_Neutral ; code, https://raw.githubusercontent.com/KhronosGroup/ToneMapping/main/PBR_Neutral/pbrNeutral.glsl | oui, réécrite dans notre shader d'après la formule publiée |
  | courbe qui traite couleur et lumière ensemble, faite pour les écrans à grande gamme, exemple sous licence MIT | cours de SIGGRAPH 2025, https://blog.selfshadow.com/publications/s2025-shading-course/ | pas ici : elle vise le rendu d'un jeu, non la couleur exacte d'un objet. Signalée à la spec de l'image finale, comme choix de plus |
  | un triangle plus grand que l'écran, au lieu de deux | mesure, https://wallisc.github.io/rendering/2021/04/18/Fullscreen-Pass.html (8 µs des deux façons pour un shader simple, 0,1 ms d'écart pour un shader lourd ; carte RTX 2070) | oui |
  | codage sRGB par la carte, dans un format `_srgb` | formats d'une couche, https://developer.apple.com/documentation/quartzcore/cametallayer/pixelformat | non : la copie veut le même format des deux côtés, et la sortie est `Bgra8Unorm` |

  Non établi : le gain d'une passe de calcul sur un triangle. Le triangle est pris parce qu'une texture courante ne s'écrit pas par un shader (R5.1 (e))

- (PF.17) **Écartés.** (a) *`present` lit l'exportation du rendu dans sa contribution* : le graphe n'a pas de nom entre contributions. (b) *Le rendu donne sa texture à `show`* : une copie n'a pas de tonalité, et `show` ne lit pas une texture du graphe. (c) *La passe dans `t3dd_renderer`* : l'interface et le film en ont besoin sans lui. (d) *Une option de compilation de `t3dd_present`* : la liste des modules ne sait pas dire « requiert `shader` si l'option est prise ». (e) *Un repli par le processeur quand le shader manque* : un second chemin, une image fausse montrée comme juste

- (PF.18) **Le lot `present-passe-finale`**, en deux temps sur une même branche, fusionnée une fois.
  - **Temps 1, sans aucun shader compilé** : `crates/t3dd_screen_pass/` (`Cargo.toml`, `src/lib.rs`, `src/module.rs`, `src/pass.rs`, `src/reference.rs` (la passe sur le processeur, pour les essais seulement), `src/commands.rs`, `src/codes.rs`, `src/tests.rs`), tous neufs ; `crates/t3dd_present/src/settings/final_pass.rs` (neuf), `src/settings/mod.rs`, `src/graph.rs`, `src/stage.rs`, `src/thread.rs` (l'image de sortie créée aussi comme cible de couleur), `src/module.rs`, `src/commands/status.rs`, `src/lib.rs`, `src/stage_tests.rs` ; `Cargo.toml` (le membre), `Cargo.lock`, `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` (régénéré) ; `crates/t3dd_editor/tests/fixtures/declared-names.txt` ; `docs/help/en/gpu-and-display/present.md`
  - **Temps 2, après `shader-build-L1`** : `crates/t3dd_screen_pass/shaders/final_pass.slang`, `shaders/manifest.toml`, `src/shaders/generated.rs`, `src/sealed_tests/mod.rs`, `src/sealed_tests/final_pass.rs` ; `tools/check.sh` (la crate dans `sealed_crates`)

- (PF.19) **Ce que le lot attend vraiment de `shader-build-L1`** (spec 332) :

  | Attendu | Pour |
  |---------|------|
  | la chaîne Slang vers Metal et la signature du paquet | dessiner ; seul le temps 2 en dépend |
  | le manifeste, `RecipeDecl` et la structure poussée générés | `src/shaders/generated.rs` |
  | `t3dd_binding.slang` | les liaisons 0, 1 et 2 |
  | l'empreinte des structures remplie dans `shader` | le refus d'un paquet d'une autre version |

  Ne sont pas attendus : la part DXIL (question 7), la clé posée par `dev.program.launch` (spec 338), le rechargement à chaud. Le temps 1 n'attend que `graphe-sortie` et `present-consommateurs`

- (PF.20) **Les essais**, chacun vu rouge avec sa faute. Les essais « scellés » demandent une carte et `slangc` ; ils tournent par l'étape `sealed-draw`.

  | Essai | Fichier | Ce qu'il montre | Faute qui le rend rouge |
  |-------|---------|-----------------|-------------------------|
  | `final_pass_on_copy_writes_the_final_image` | scellé | un dégradé de 0 à 16 ; l'image de sortie égale la référence du processeur, à un pas de 1/255 | le transfert sRGB retiré |
  | `every_transfer_matches_the_curves_of_the_engine` | scellé | les quatre programmes, hors écran, contre `TransferCurve` | PQ sans sa normalisation |
  | `a_slow_gradient_shows_no_band` | scellé | un dégradé très lent sur 1 024 pixels : la moyenne de chaque bloc suit la valeur exacte à un quart de pas ; deux images de suite sont égales au bit près ; noir et blanc exacts | le tramage retiré, ou lié au numéro de l'image |
  | `the_neutral_curve_keeps_a_painted_colour` | `tests.rs` | valeurs calculées à la main d'après la formule publiée | une constante changée |
  | `a_value_not_finite_never_reaches_the_screen` | scellé | non-nombre, infini, négatif : pixels finis | le nettoyage retiré |
  | `a_drawn_window_copies_nothing` | `stage_tests.rs` | la forme porte la passe : `present.copy` non due, `content = drawn`, image présentée | le mot de la tête non lu |
  | `the_copy_comes_back_when_the_drawer_leaves` | `stage_tests.rs` | contribution retirée : l'image donnée à `show` revient | le mot gardé d'une forme à l'autre |
  | `two_final_passes_on_one_window_are_refused` | `tests.rs` | `render_graph.name_taken`, la forme en place reste | un nom par producteur |
  | `a_curve_changed_creates_no_pipeline` | `tests.rs` | courbe changée : une image, zéro pipeline, zéro compilation | la courbe en axe `program` |
  | `a_curve_changed_is_drawn_on_a_still_view` | `tests.rs` | vue immobile : la passe se réenregistre | la courbe hors de l'empreinte |
  | `a_format_changed_is_deposited_again_never_drawn_wrong` | `tests.rs` | format neuf : passe non due, puis le bon pipeline | la comparaison des formats retirée |
  | `a_source_smaller_than_the_window_fills_it` | `tests.rs` | l'échelle poussée couvre toute la sortie | l'échelle fixée à 1 |
  | `a_still_view_records_no_final_pass` | `tests.rs` | rien de neuf : passe sautée | l'empreinte `ALWAYS` |
  | `the_final_pass_allocates_nothing` | `tests.rs` | mille images, zéro allocation | la matrice refaite dans une liste |
  | `a_missing_package_is_said_once` | `tests.rs` | aucun paquet : un événement, aucun dépôt | l'événement à chaque service |
  | `no_final_pipeline_is_created_after_the_loading` | `tests.rs` | les deux formats prêts à la porte | la demande faite au premier `plan` |
  | `a_window_without_the_shader_module_still_copies` | `examples/p2-fenetre/src/tests.rs` | l'exemple sans `shader` ni `screen_pass` montre la mire | `requires` de `present` élargi |

- (PF.21) **Critère de fin.** Ces essais verts, chacun vu rouge ; les scellés joués sur la machine de mesure, jamais dits passés sans avoir tourné. `tools/check.sh` complet, forcé par `Cargo.lock`. Les manuels écrits. Relecture complète et conformité. L'image dans une vraie scène est le critère de `rendu-L1`

- (PF.22) **Ce qui reste ouvert.** Le passage au chemin `compose`, la grande gamme et la crête sont à `presentation-L4`. Le lissage contre les bandes est à `R-OCI-10`. Aucune machine Vulkan ni Direct3D 12 n'exécute ce code. Une source tenue par le graphe demande l'empreinte G6 (`gpu-empreinte`) : les essais de ce lot emploient une importation, `rendu-L1` l'attend. Le manifeste du rendu doit requérir `present` et `screen_pass` : à écrire par `rendu-L1`

- (PF.23) **Précisions du lot**, écrites par l'implémenteur le 2026-12-21, à relire par la conformité. Elles comblent un silence du texte ; aucune promesse ne change.

  | Point | Précision |
  |-------|-----------|
  | noms dans le graphe (PF.4, PF.5, PF.13) | la grammaire des noms (`NameKey` : une minuscule, puis des minuscules, des chiffres et `_`) refuse les points. Le premier texte disait `present.output.drawn` et `present.final` ; le code et cette spec disent `present_output_drawn` et `present_final`. Les réglages, qui sont des chemins, gardent leur point (`present.final.tone_curve`) |
  | source (PF.5) | une importation fixe ou une texture du graphe. Une importation courante n'a pas de vue, donc un shader ne la lit pas : le graphe la refuse à la compilation. La sortie, cible de couleur, reste courante |
  | espace de la source (PF.4, PF.7) | `declare` rend un `Result`. Un espace codé, ou nommé par un projet, est refusé par un code de plus, `screen_pass.color_space_unserved` : rien n'est déposé |
  | matrice de l'espace (PF.7) | `t3dd_math::color_space::linear_matrix`, calculée une fois à `declare`. Le blanc s'adapte par la matrice de Bradford |
  | recettes (PF.8) | une recette par format : `screen_pass.final_bgra8`, `final_rgba8`, `final_rgba16f`. Seule la dernière porte l'axe `profile` à quatre valeurs. Les deux premières n'ont que `sdr` : la passe demande deux pipelines, pas plus ; ce que crée la porte est à la ligne « inventaire livré » |
  | essai des profils à grande gamme (PF.8, PF.20) | hors écran, en `Rgba16Float` : le moteur n'a pas de format à 10 bits. Le tramage de PQ et de HLG suit le pas de 10 bits |
  | courbe dans une grande gamme (PF.8) | elle finit à 1, comme en gamme standard, jusqu'à la crête de `presentation-L4` |
  | blanc de papier (PF.9) | multiplie la lumière avant le transfert : 1 en gamme standard ; des cd/m² pour PQ ; la lumière de scène du blanc pour HLG |
  | motif du tramage (PF.7) | bruit à gradient entrelacé, `fract(52,9829189 × fract(0,06711056 x + 0,00583715 y))`. Le noir et le blanc exacts se lisent sur la lumière, avant le transfert : en 32 bits, le signal du blanc tombe un arrondi sous 1 |
  | nettoyage (PF.7) | lu sur les bits du nombre : une carte qui calcule en mode rapide ne peut pas le retirer |
  | événement (PF.10, PF.13) | `screen_pass.unavailable` : une fois par format, et de nouveau après un retour à l'état prêt |
  | surface de `present` (PF.4) | s'y ajoutent `OutputShared::dithers`, `FinalProfile`, `SDR_FORMATS` et `OutputContent`, que la passe et l'état lisent |
  | éditeur (PF.3) | l'éditeur déclare `shader` et `screen_pass` à son hôte, avec les réglages, les commandes et les codes de ces modules (`engine_host.rs`), car un projet les prend par défaut. Il ne les fait pas encore tourner : sans paquet de shaders, il démarre comme avant |
  | essais de plus (PF.7, PF.10, PF.13) | `the_reference_gives_the_signals_of_the_standards`, `the_reference_cleans_a_value_not_finite`, `the_dither_of_the_reference_keeps_the_mean_and_the_ends` : la référence du processeur, contre les valeurs publiées, sur toutes les plateformes ; `a_device_lost_has_its_pipelines_asked_again`, `a_module_off_is_told_and_comes_back`, `the_status_says_each_line_and_why` (`src/tests.rs` et `src/module_tests.rs`, dans un hôte de modules) ; `a_hidden_drawn_window_makes_no_image` (`t3dd_present`) |
  | paquet chargé après coup (PF.10) | `ShaderState::follow_packages` (crate `t3dd_shader`) demande le service de la passe à chaque paquet chargé : par une commande, ou parce que `shader` revient. Sans ce rappel, la fenêtre garderait sa copie. Un hôte qui ne crée rien après le chargement garde la ligne refusée |
  | inventaire livré (PF.8) | **fait le 2026-12-22** (demande 129). La recette `final_rgba16f` porte `development_only = true` (spec 013, R6.16) : ses quatre variantes sont compilées et dans le paquet, et la porte d'un jeu livré ne les crée pas. Elle crée deux pipelines, un par format de la gamme standard. Un hôte de développement prépare encore les quatre autres. Essai : `a_shipped_game_creates_two_pipelines_of_the_final_pass` (`t3dd_shader_build`), sa faute étant la clé retirée |
  | échantillonneur refusé (PF.7, PF.10) | l'échantillonneur se crée sous Metal depuis le lot `gpu-echantillonneurs-metal`. Si une carte le refuse, ou si la table est pleine, la passe refuse de dessiner et `present` garde sa copie. `screen_pass.status` dit chaque format `refused`, avec `screen_pass.pipeline_refused` et la cause ; l'événement `screen_pass.unavailable` le dit une fois par format. L'essai est redemandé aux points de service, jamais à une image. Essai : `a_sampler_refused_is_said_once_by_each_line` |
  | lecture étirée (PF.7, PF.20) | **jouée sur la carte le 2026-12-22** (demande 130). Essai scellé `a_stretched_source_fills_the_output_on_the_card`, avec l'échantillonneur que le module crée : une source plus petite que la sortie, une plus grande, et la part dessinée d'une texture. Chaque pixel égale la référence du processeur (`reference::read`), à un pas de 1/255. La source est en demi-flottants : une carte ne filtre pas toujours les flottants de 32 bits. Reste à prouver : `content = drawn` dans une fenêtre sous Metal, quand un producteur dessine (spec 336) |
  | shaders scellés (PF.20) | le sceau fait un fichier par source : `tests/shaders/final_<profil>.slang`, une par profil, inclut `shaders/final_pass.slang` et fixe la valeur de l'axe |

  Fichiers de plus que PF.18, temps 1 : dans `t3dd_screen_pass`, `src/error.rs`, `src/state.rs`, `src/pipelines.rs`, `src/shaders/mod.rs`, et `src/shaders/generated.rs`, écrit par `shader_build.bindings.generate` depuis le temps 2 ; `crates/t3dd_math/src/color_space.rs`, `color.rs`, `lib.rs` ; dans `t3dd_present`, `src/final_pass.rs`, `src/test_support.rs`, `src/commands/mod.rs`, `src/stage_tests/final_pass.rs` ; `examples/p2-fenetre/src/tests.rs`, nommé par PF.20 ; `crates/t3dd_editor/src/engine_host.rs`, `src/engine_settings.rs`, `Cargo.toml` et `tests/fixtures/engine-sets.txt` ; `docs/help/en/rendering/final-pass.md`, `engine-core/math.md`, `README.md`. Pour les essais seulement : `crates/t3dd_gpu/src/conformance/{mod,sealed,unrun}.rs`, `src/reference/seal.rs`, `src/reference/seal/unrun.rs` (un pipeline qui n'exécute rien) ; `crates/t3dd_render_graph/Cargo.toml`, `src/{nodes,test_support}.rs` (l'image d'une sortie jouée à la main, la seule aide de ce genre). Dans `crates/t3dd_shader` : `src/module.rs`, `src/module/tests.rs`, `src/sealed_tests/loading.rs` (le rappel des paquets). Temps 2 : `crates/t3dd_screen_pass/tests/shaders/`, et la ligne de ce dossier dans `dev.test_shaders.sources` ; `crates/t3dd_shader_build/src/bindings.rs` (le commentaire d'une recette générée)

  Sources, vérifiées le 2026-12-21 : matrice de Bradford, http://www.brucelindbloom.com/Eqn_ChromAdapt.html ; bruit entrelacé, https://blog.demofox.org/2022/01/01/interleaved-gradient-noise-a-different-kind-of-low-discrepancy-sequence/ (Jimenez, SIGGRAPH 2014) ; passage de BT.709 à BT.2020, recommandation UIT-R BT.2087

#### Les notes de chaque image, pour qui mesure (PM)

Précision du 2026-12-22, pour le panneau de mesures ([004](004-mires-les-familles-de-l-image-le-cadre.md) §3.15).

- **PM.1** `OutputShared::events` (`ImageEvents`) note quatre choses : l'heure d'affichage de chaque image, quand le système la dit (une heure estimée n'est pas notée) ;
  l'heure où chaque image est remise au système et acceptée ;
  le temps processeur et le temps carte de chaque image revenue ; l'image qui part après un refus faute de nouveauté.
- **PM.2** Un seul suiveur par sortie (`follow`, `unfollow`). Sans suiveur, une image paie une lecture atomique par note et rien n'est
  réservé. Suivie, chaque note entre dans une file bornée, sans verrou ni allocation. File pleine : `take_missed` le dit.
- **PM.3** Une image demandée alors que la précédente n'est jamais partie suit un repos ; la première qui part ensuite le dit, même si une autre est
  perdue avant elle. La boucle ne demande rien tant qu'une image
  est dehors : une image lente ne passe donc jamais pour un repos. Une fenêtre cachée compte comme un repos.
- **PM.4** Le suiveur peut dormir (`wake_at_next`). Le fil de présentation le réveille à l'image suivante remise ou affichée, jamais un nœud de
  l'image. Chaque suiveur a un tour (`next_turn`), pris par celui qui le remplace, pas par son fil. Un suiveur ne prend jamais la place
  d'un tour plus récent : un fil arrêté, repris tard par le système, ne prive pas le nouveau de son réveil.
- **PM.5** `OutputShared::screen_period` et `OutputShared::ask_image` sont publics : la cadence de l'écran, absente quand aucun
  écran ne la dit ; une image demandée quand
  ce qui remplit la sortie change.
- **PM.6** `OutputShared::was_presented` dit si une image de l'étage qui dessine, par son numéro, est présentée : jamais vrai pour une
  image perdue. Chaque étage recommence ses numéros. La notice et les numéros gardés portent donc aussi le numéro de l'étage : une image
  d'un étage fermé ne compte pas pour le suivant, même si sa notice arrive tard. La sortie garde les 32 derniers numéros. Celui qui écrit un tampon par ses images sait ainsi laquelle est réellement partie.
