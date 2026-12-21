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
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest>;  // Some at every refresh the start flag and the in-flight bound allow while the signal runs; redraw when a request is held, or at the refresh due for a dated one; what is new is judged by the conductor (`002-boucle-d-image` A22.2 et A22.10; amendments 10 and 11)
    fn next_due(&self) -> Option<Nanos>;                          // None: the present thread wakes the conductor itself (WakeHandle)
    fn rate(&self) -> Option<Rate>;                               // None for a window (its cadence is the PresentationClock's); frame.output.rate_hz for an offscreen output
    fn graph(&self) -> GraphSlot;                                 // never written: the graph lives with the conductor, made by the render graph and deposited by the module (P1 below)
    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies);   // hands the image's times to the present thread's prediction; rereads redraw
    fn system_image_requested(&mut self);                         // `002-boucle-d-image` A13.91: sets a plain bool, read by the next image_due
    fn system_image_requested_at(&mut self, display_at: Nanos);   // `002-boucle-d-image` A22.10 (c): keeps the nearest time, in its state and in the state word; served at the first refresh with V >= display_at - period / 2 (amendment 11)
    fn rest(&mut self, resting: bool);                            // `002-boucle-d-image` A22.10 (a): writes the state word (resting, nearest dated time), then unparks the present thread (amendment 11)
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

- (P1.8) **L'échec d'une image du graphe neuf** (F1.8 (c)). Une forme neuve est **à l'essai** jusqu'à sa première image rendue. Au retour de chaque image, l'étage lit son résultat (`OutputOutcome::last`) : la forme qui l'a dessinée et la cause d'une perte. (a) *Première image réussie* : l'étage note la forme éprouvée et demande le service ; `present` le dit à `render_graph` (`form_proved`), qui rend la forme d'avant. (b) *Image perdue par une faute de passe, ou image en échec* (`ImageReport::failed`) : l'étage redemande une image. À la perte de rang `render_graph.trial.lost_images` de suite, il demande le service ; `present` appelle `graph_before` et redépose la forme d'avant par `replace_graph`. L'écran garde la dernière image présentée pendant tout ce temps. (c) *Une perte passagère* (réserve prise, appareil qui finit, prêt refusé) ne compte pas contre la forme. **Une texture courante remplacée pendant l'image non plus** : si une cellule lue par le plan a une publication plus récente quand la passe échoue, la perte est `Retaken`, et l'étage redemande une image. Sans cette règle, un glissé de fenêtre rejetterait une forme juste. (d) *Aucune forme d'avant* (la première forme) : échec de la sortie, dans la borne des reprises. (e) La forme rejetée ne revient pas d'elle-même : une contribution redéposée, ou d'autres mots de forme, la relancent (R3.4). Pas de boucle : la forme d'avant était éprouvée, et une forme n'est jamais rejetée deux fois. (f) *Une forme éprouvée qui perd ses images ensuite* : l'étage redemande une image, `render_graph.trial.lost_images` fois de suite au plus ; au-delà, c'est l'échec de la sortie, dans la borne des reprises. La fenêtre ne reste donc jamais figée sans le dire

  | Cause (`ImageLoss`) | Compte de `present` | Suite |
  |---|---|---|
  | `NoReserve` | `NoReserve` (aujourd'hui `empty`) | l'image suivante |
  | `DeviceEnded` | `DeviceEnded` | sortie refaite |
  | `TapesLost` | `ImageAborted`, `tapes_lost` | sortie refaite |
  | `LendRefused` | `ImageOverlap` | l'image suivante |
  | `PassFault`, `Interrupted` | `ImageAborted` | l'essai ci-dessus |
  | `Retaken` | `ImageOverlap` | l'image suivante, avec la texture neuve |

  **Pourquoi `OutputOutcome`** : une image perdue finit par `EndRun` avant le prêt des bandes. Le nœud de l'avis ne tourne pas, et `ImageTapesSlot::last_outcome` garde la réponse d'une image plus ancienne. Sans ce résultat, une liste perdue ne ferait jamais refaire la sortie

- (P1.9) **Où tombent les objets.** `present` ne détruit que l'image de sortie, sur son fil, comme aujourd'hui. Les objets d'une forme remplacée restent tenus jusqu'à ce que la forme neuve soit en vigueur **et** éprouvée. `render_graph` les rend alors à la file de retrait de la couche graphique, à son point de service ; la carte finit d'abord. Le graphe de l'ordonnanceur remplacé tombe sur un worker de service (F1.11). Quatre formes au plus vivent par fenêtre : l'éprouvée, celle à l'essai, celle en dépôt et celle qui est prête. Au repos, il n'en reste qu'une

- (P1.10) **Zéro allocation, zéro verrou, zéro attente par image.** L'étage lit deux mots atomiques au retour d'une image. Le crochet de tête et celui de l'avis gardent leurs mots d'aujourd'hui. Le graphe lit chaque texture courante par un mot de génération et recopie les coupures de la passe dans une place réservée à la compilation (R5.1). Aucun nœud n'attend la carte, la compilation ni un point de service. Le verrou de `OutputRecord` reste au point de service et aux commandes

- (P1.11) **Commandes, état, événements.** *Aucune commande neuve* : l'action pilotable est celle du graphe. Pour la fenêtre, `render_graph.output.list`, `render_graph.graph.get`, `render_graph.pass.list`, `render_graph.stats.read` et `render_graph.timing.read` répondent enfin sur une vraie sortie. `render_graph.pass.disable` éteint `present.copy` : la fenêtre garde son image. `present.output.run` relance une sortie en échec. *`present.output.list`, par sortie* : `graph_output` (l'identifiant pour `render_graph.*`), `graph_state` (`compiling`, `waiting`, `on_trial`, `in_force`, `refused`), `graph_failure` (le dernier code). *`render_graph.status`, par sortie* : `trial` et `forms_held` (R5.10). *Événements* : `frame.output_graph_replaced` (F1.12), `render_graph.compiled`, `render_graph.compile_failed`, et le neuf `render_graph.form_rejected` (la sortie, les images perdues, 1 si une forme d'avant reprend). Le journal `present` écrit chaque rejet (`warn`)

- (P1.12) **Réglages.** `present` n'en gagne aucun. `render_graph` en gagne un, `render_graph.trial.lost_images` (R5.6). Les réglages `render_graph.*` entrent dans l'hôte de l'éditeur par le module lui-même, et non plus par la liste des ensembles sans module (R1.52). L'éditeur ne fait pas encore tourner `present` : ses lignes disent toujours qu'une valeur n'y change rien

- (P1.13) **État de l'art**, vérifié sur internet le 2026-12-21 (DEC-313).

  | Technique | Source | Retenue ? |
  |-----------|--------|-----------|
  | texture venue de dehors importée dans le graphe, l'image de l'écran par exemple ; le graphe ne gère pas sa vie | Unity, *Import a texture into the render graph system*, https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.4/manual/render-graph-import-a-texture.html | oui pour la possession ; dépassé pour le reste : ici l'importation se déclare une fois, et seule sa texture se lit à chaque image |
  | graphe compilé gardé tant que le rendu ne change pas | Unity, *What's new in 17*, https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/whats-new-17.html | oui (R3) ; une fenêtre qui change de taille n'est pas ici un changement de rendu |
  | texture de l'écran prise par le moteur et rangée hors du graphe, reprise à l'image suivante au besoin | Bevy 0.18.1, `view/window/mod.rs`, https://docs.rs/crate/bevy_render/0.18.1/source/src/view/window/mod.rs | la séparation oui ; l'image de l'écran se prend ici après le rendu, sur le fil de présentation |
  | chaîne d'images refaite sans attendre la carte ; l'ancienne détruite une fois la première présentation de la neuve finie | Khronos, *Swapchain Recreation*, https://docs.vulkan.org/samples/latest/samples/api/swapchain_recreation/README.html ; `VK_EXT_swapchain_maintenance1`, https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_swapchain_maintenance1.html | oui, dans la couche graphique ; la même règle vaut ici pour les formes : l'ancienne part après la première image de la neuve |

  Aucune source lue ne décrit le retour à la forme d'avant après une image en faute

- (P1.14) **Ce que ce lot fait mieux, et sa mesure.** L'app de référence attend que la carte ait tout fini quand une fenêtre change de taille (lu dans son chemin Metal le 2026-12-21), et refait son graphe à chaque image. Ici, ni l'un ni l'autre. **C-10** : une fenêtre qui change de taille ne compile rien et n'attend rien (`a_window_resized_compiles_nothing`) ; le coût du graphe immobile garde le seuil de la spec 012 (3 µs plus 30 ns par passe), lu par `bench/graphe-rendu` ; l'enregistrement quitte un nœud exclusif pour les workers. **C-11** : aucune image noire ni figée à un changement de rendu ou à une faute de passe (`a_form_that_loses_its_images_gives_way_to_the_one_before`). Le renderer écrit ensuite dans la même sortie. Coût nouveau, à mesurer et à dire au rapport : la première image attend la compilation d'une forme d'une passe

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
  - **Temps 1, le graphe** : `crates/t3dd_render_graph/src/current.rs` (neuf), `src/declare.rs`, `src/content.rs`, `src/bind.rs`, `src/record.rs`, `src/image.rs`, `src/nodes.rs`, `src/output.rs`, `src/graphs.rs`, `src/module.rs`, `src/commands.rs`, `src/settings.rs`, `src/error.rs`, `src/lib.rs`, `src/compile/form.rs`, `src/compile/graph.rs`, `src/compile/tests.rs`, `src/graphs_tests.rs`, `src/nodes_tests.rs`, `src/image_tests.rs`, `src/commands_tests.rs`, `src/test_kit.rs`, `docs/help/en/rendering/render-graph.md`. Exception nommée : `crates/t3dd_gpu/src/image_gate.rs` et `src/lib.rs` (`ImageTapesReport`, R5.4)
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
  | `a_texture_replaced_during_the_image_never_rejects_a_form` | `stage_tests.rs` | forme à l'essai, image de sortie refaite entre le plan et la passe, trois fois de suite : la forme reste, l'image d'après est juste | la publication non comparée à la perte |
  | `a_proved_form_that_loses_its_images_fails_its_output` | `stage_tests.rs` | forme éprouvée puis en faute : images redemandées dans la borne, puis `present.output_failed` | la perte ignorée après l'essai |
  | `a_first_form_that_fails_fails_its_output` | `stage_tests.rs` | sans forme d'avant : `present.output_failed`, reprises bornées | le retour demandé sans forme d'avant (la fenêtre reste vide sans rien dire) |
  | `a_hidden_window_takes_its_form_and_proves_it_on_return` | `stage_tests.rs` | cachée : échange fait, zéro image ; au retour, première image du neuf, forme d'avant rendue | la forme éprouvée à l'échange |
  | `four_forms_at_most_for_one_window` | `graphs_tests.rs` | dix contributions, fenêtre cachée : jamais plus de quatre formes tenues ; une seule après la première image du retour | une forme jamais éprouvée gardée |
  | `an_arena_of_a_dead_device_is_never_used_again` | `graphs_tests.rs` | appareil rouvert sous le même numéro : réservoir neuf | la recherche par le seul numéro |
  | `module_reload_recompiles_in_place` | `stage_tests.rs` | un module contributeur rechargé : forme remplacée, étage et fenêtre gardés | la sortie fermée au retrait de la contribution |
  | `a_fault_on_one_window_leaves_the_other_running` | `stage_tests.rs` | deux fenêtres d'un appareil, une en faute | le rejet appliqué à toutes les sorties |
  | `the_ring_of_the_times_follows_the_fastest_output` | `graphs_tests.rs` | 240 Hz : l'anneau couvre `render_graph.stats.history_ms` ; jamais sous `history_images` | la période de la première sortie seule |
  | `the_example_takes_the_render_graph` | `examples/p2-fenetre/src/tests.rs` | l'exemple part avec le module ; `render_graph.graph.get` montre `present.copy` | le module absent de la liste |

- (P1.19) **Critère de fin.** Ces essais verts, chacun vu rouge. Les essais de `presentation-L1` verts sur le nouveau chemin : leur mise en place peut changer, leurs affirmations non. `render_graph.*` dans la fenêtre des réglages de l'éditeur par le module. Sur la machine de mesure, la mire à l'écran aux mêmes pixels que la capture d'avant. Le poids du module mesuré par la taille de `examples/p2-fenetre` (R1.43). Les deux manuels écrits. `tools/check.sh` complet, forcé par `Cargo.lock`. Relecture complète et conformité

- (P1.20) **Ce qui reste ouvert.** La marge de bord et le crochet du verrou attendent `presentation-L4`. Les dispositions ne sont vérifiées que sur la forme compilée : aucune machine Vulkan ni Direct3D 12 n'exécute ce code. Le premier lot de chacune doit ajouter à `p2-image-d-essai` la coupure qui laisse la mire en source de copie. Le défaut de `render_graph.trial.lost_images` est raisonné, non mesuré
