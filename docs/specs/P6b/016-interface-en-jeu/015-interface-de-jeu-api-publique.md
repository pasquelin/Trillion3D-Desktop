# interface-de-jeu — 4. API publique
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates (D14) : les composants
passent par une table statique de fonctions écrite par la dérivation ; les frontières vers les autres
crates sont des traits objets appelés à des points froids.

```rust
// t3dd_ui — the interface world, roots, elements
pub struct UiWorld { /* the ECS world of the interface: one per host, outside the world photo */ }
define_handle! { pub struct RootId; }                       // a window, a player's share, a world panel, an offscreen capture
define_handle! { pub struct ElementId; }                    // the entity of an element in the interface world
pub struct UiPath(/* <screen>/<id>/<id>, the stable path of ui.* commands */);
pub enum RootTarget { Window(WindowId), PlayerShare { window: WindowId, player: PlayerId }, WorldPanel(EntityRef), Offscreen(Extent2d),
                      Raised { window: WindowId, owner: RootId } }   // a borderless system window of the pool, or a dialog window with our header
pub struct RootInputs { pub size_px: Extent2d, pub scale: f32, pub safe_area: Edges, pub direction: TextDirection,
                        pub locale: LocaleId, pub density: DensityId, pub theme: ThemeId, pub raised_host: RaisedHost }
impl UiWorld {
    pub fn open_root(&mut self, target: RootTarget, inputs: &RootInputs) -> Result<RootId, UiError>;   // off-image or at a service point; command ui.root.open
    pub fn close_root(&mut self, root: RootId) -> Result<(), UiError>;                                   // command ui.root.close
    pub fn set_root_inputs(&mut self, root: RootId, set: &RootInputsSet) -> Result<(), UiError>;        // overrides above the platform's values; ui.root.set / reset
    pub fn hit_at(&self, root: RootId, point: Vec2) -> HitAnswer;                                         // read on the published snapshot; ui.hit.get
    pub fn open_screen(&mut self, root: RootId, screen: &CompiledScreen, under: Option<ElementId>) -> Result<ElementId, UiError>; // one creation batch
    pub fn close(&mut self, element: ElementId) -> Result<(), UiError>;    // one destruction of the subtree, at the application point
    pub fn resolve(&self, path: &UiPath) -> Option<ElementId>;
}

// screens: a scene document of purpose "ui_screen", compiled once per content digest
pub struct CompiledScreen { /* columns ready to copy: keys, rules, style refs, text keys, interactions, semantics, feeds, intents */ }
pub fn compile_screen(doc: &SceneDocument, registry: &ControlRegistry) -> Result<CompiledScreen, UiError>; // off-image
pub struct UiBuilder<'a> { /* the same result as a document, written in Rust: elements by registered kind */ }

// t3dd_ui — the control contract (DEC-265)
pub enum ControlShape { Leaf, Composite }
pub enum ControlRole { FieldText, FieldNumber, /* … the closed list of src/control/roles.rs (§3.5) … */ Game(NameId) }
pub struct ControlSpec {                                      // written by #[derive(Control)]
    pub kind: NameId, pub role: ControlRole, pub shape: ControlShape,
    pub origin: &'static str,                                 // the crate that declares the kind: game.* refused to t3dd_*, the rest refused to a game
    pub variants: &'static [NameId],                          // a variant is a parameter of the kind, never a second kind
    pub intents: &'static [IntentCode],                       // empty for the primitive kinds: nothing can bind Pressed to a box
    pub raises: &'static [RaisedSpec],                        // what this kind can open over the content (§3.15.5); the only way to open
    pub state: ComponentKey,                                  // the ECS component holding the control's state
    pub measure: Option<fn(&ControlCtx<'_>, &LayoutAsk) -> Size>,
    pub paint: Option<fn(&ControlCtx<'_>, &mut Painter<'_>)>,               // Leaf only
    pub compose: Option<fn(&ControlCtx<'_>, &mut Composer<'_>) -> Result<(), UiError>>, // Composite only
    pub event: fn(&mut ControlCtxMut<'_>, &UiEvent) -> Intent,
    pub semantics: fn(&ControlCtx<'_>, &mut SemanticsOut<'_>),
    pub apply: fn(&mut ControlCtxMut<'_>, &UiValue) -> Result<(), UiError>,
}
pub struct ControlRegistry;
impl ControlRegistry {
    pub fn register(&mut self, spec: &'static ControlSpec) -> Result<(), UiError>;  // ui.control_role_taken, _unknown, _reserved, ui.control_shape_mismatch
    pub fn list(&self) -> &[&'static ControlSpec];
}
pub struct Painter<'a> { /* no public constructor: lent by the stage to a registered Leaf's paint only */ }
impl Painter<'_> {
    pub fn rect(&mut self, rect: RectF, fill: Paint, border: Option<(f32, Paint)>, radii: Radii);
    pub fn shadow(&mut self, rect: RectF, radii: Radii, blur: f32, offset: Vec2, color: Paint);
    pub fn text(&mut self, text: &ShapedRef, at: Vec2, color: Paint, cut: Cut);
    pub fn icon(&mut self, icon: IconId, size: f32, at: Vec2, tint: Paint);
    pub fn image(&mut self, image: BindIndex, rect: RectF, uv: RectF, slices: Option<Insets>, tint: Paint);
    pub fn stroke(&mut self, path: StrokePiece, width: f32, paint: Paint, dash: Option<Dash>);
    pub fn view(&mut self, view: ViewOutputId, rect: RectF);       // composed later, never in a tile
    pub fn backdrop(&mut self, rect: RectF, radii: Radii, blur: f32);
    pub fn animate(&mut self, prop: PaintProp, from: f32, to: f32, duration_ms: u32, curve: CurveId); // evaluated in the shader
}
pub struct Composer<'a> { /* creates children by registered kind only; no Painter */ }
impl Composer<'_> {
    pub fn child(&mut self, kind: NameId, key: ElementKeyId) -> Result<ElementId, UiError>;
    pub fn rules(&mut self, element: ElementId, rules: &LayoutRules);
    pub fn style(&mut self, element: ElementId, style: &StyleRefs);
    pub fn text(&mut self, element: ElementId, text: TextSource);
    pub fn on(&mut self, element: ElementId, intent: IntentCode, command: CommandRef, args: &ArgsTemplate) -> Result<(), UiError>; // ui.intent_not_declared
    pub fn feed(&mut self, element: ElementId, slot: PropSlot, source: FeedSource);
}
pub enum Intent { None, Changed(UiValue), Committed(UiValue), Cancelled(UiValue), Pressed, Toggled(bool), Chosen(u32),
                  Opened, Closed, Scrolled(f64), Edited, Submitted, Reverted, Copy, Cut, Paste,
                  DragStarted(DragPayloadRef), Dropped(DropAt), GestureBegin, GestureUpdate(UiValue), GestureEnd(UiValue),
                  Own(IntentCode, UiValue) }
pub enum Availability { Live, Refused { reason: TextKey }, Inert }

// t3dd_ui — feeds (no polling)
pub enum FeedSource { Field { world: PublishedWorldId, entity: EntityRef, path: FieldPath }, Setting(SettingId),
                      Document { doc: DocumentId, path: FieldPath }, Query { topic: TopicId, command: CommandRef, args: ArgsTemplate },
                      Countdown { until: Nanos } }

// t3dd_ui — input. The contract lives in t3dd_input (layer 2, presentation.md amendment, §13.5 request 1):
//   pub enum Routed { App, Ui, HoldAfter, HoldBefore }
//   pub trait InputRouter: Send { fn route(&mut self, record: &InputRecord, board: &InputStateBoard) -> Routed; }
//   pub struct RouteBounds { /* image_started (conductor), hand_published, geometry_published (ui stage),
//                              pending, routed_until (the pass): one AtomicU64 each, one writer each */ }
//   pub struct CaptureBreakChords { /* one bit per chord of one key and modifiers (16 logical modifier sets x BUTTON_CODES,
//                                     for the keyboard and for pad buttons: 2 KiB), never full, reserved when
//                                     the root opens, published by t3dd_ui with the hand, read by the key and
//                                     button producers, one word per key */ }
// The routing lot of frame.md (request 30) owns the router state and calls the routing pass of t3dd_input.
// t3dd_ui only implements it; the producers never name a type of t3dd_ui and decide no target.
pub struct UiRouter { /* the hand of the moment (focus, history, pointer captures, held buttons), the inbox writer,
                          the hand-request reader, the pointer zone it publishes; reads the published hit snapshots
                          and hands (§3.22); never allocates */ }
impl t3dd_input::InputRouter for UiRouter { /* ... */ }
pub enum InboxKind { Entry, HitQuestion }                    // a routed record, or a question for an exact hit
pub struct InboxEntry { pub record: InputRecord, pub target: ElementId, pub kind: InboxKind }   // 80 bytes
pub struct HandDeclaration { pub changes_hand: bool, pub activates_on: ActivationSet, pub may_refuse_close: bool }  // per role
pub enum PointerMoves { None, Over, Captured }               // Interaction.moves
pub enum ViewInputOwner { Ui, Game }                          // Interaction.input_owner, View elements only
pub struct UiEvent { pub at: Nanos, pub root: RootId, pub player: PlayerId, pub device: AttachedDevice, pub origin: InputOrigin, pub kind: UiEventKind }
pub struct ShortcutTable { /* chord -> command, per scope; conflicts refused at load */ }

// t3dd_ui — images (§3.10): no file decoding here; the asset variant arrives in P4
pub enum ImageRef { Bound(BindIndex), Pixels(UiImageId), /* P4: */ Asset(AssetId) }
pub struct UiImages;
impl UiImages { pub fn register(&mut self, rgba8: &[u8], size: Extent2d) -> Result<UiImageId, UiError>; } // off-image copy to a texture

// t3dd_ui — large-component mechanisms
pub trait RowSource: Send { fn count(&self) -> u64; fn key(&self, row: u64) -> RowKey; fn height(&self, row: u64) -> RowHeight;
                            fn fill(&self, row: u64, into: &mut RowBinder<'_>); }   // read only when a RowChange names it, never per image
pub enum RowChange<'a> { Count(u64), Changed(&'a [RowKey]), Inserted { at: u64, n: u64 }, Removed { at: u64, n: u64 },
                         Moved { from: u64, to: u64, n: u64 }, Reset }
impl ControlCtxMut<'_> { pub fn rows_changed(&mut self, list: ElementId, change: RowChange<'_>); }   // from the component, when its feed fires
pub struct FreeSurfaceView { pub offset: [f64; 2], pub zoom: [f32; 2] }
pub struct TextDraft { /* parley PlainEditor + reserved storage + local undo */ }
pub struct TextDocument { /* paragraphs, each its parley layout, virtualised like rows; external style runs */ }
pub struct DragSession { /* per pointer: payload, ghost, current target, allowed operations */ }
// t3dd_ui — what opens over the content (§3.15.5, DEC-275): one form, two hosts
pub enum RaisedHost { System, Layer }                          // per root: editor and tools System, games Layer
pub enum RaisedContentKind { Menu, Alert, Notice, Tip, Screen }
pub struct RaisedSpec {                                        // fixed part, a constant of the control's table
    pub content: RaisedContentKind, pub keys: RaisedKeys, pub pointer_through: bool, pub modal: bool,
    pub close_on: CloseRules, pub sides: &'static [Side], pub align: Align, pub size: SizeAsk,
}
pub enum RaisedKeys { Takes, Shares /* text to the field, navigation keys to the list */, Leaves }
pub struct CloseRules(u16);                                    // Escape, PressOutsideChain, FocusLeftChain, AppDeactivated, OwnerScroll, AnchorGone, SystemDialogOpened
                                                               // the chain (owner window + what it opened) never counts as outside
pub enum RaisedAnchor { Rect(RectF), Point(Vec2), CenterOfWindow }   // in owner-root points; never a screen position
pub enum RaisedContent<'a> { Menu(&'a MenuModel), Alert(&'a AlertModel), Notice(&'a NoticeModel), Tip(&'a TipModel), Screen(&'a CompiledScreen) }
define_handle! { pub struct RaisedId; }
impl ControlCtxMut<'_> {
    pub fn raise(&mut self, slot: u8, anchor: RaisedAnchor, content: RaisedContent<'_>) -> Result<RaisedId, UiError>; // no allocation
    pub fn lower(&mut self, raised: RaisedId);
}
// placement: t3dd_platform::place_raised (presentation.md 14.5), the only placement function, called by the Layer host too
pub struct MenuModel { /* rows; resolved into t3dd_platform::NativeMenuRows, in a fixed reserve, for the system bar and the system context menu (§3.21) */ }
pub struct AlertModel { /* message and detail keys + args, buttons (key, role: default | cancel | destructive), loses_work, what is lost, person_only;
                         default button is always the one that loses nothing */ }
pub struct NoticeModel { /* level, title and body keys + args, optional action (CommandRef + label key), replaces,
                          poster: SessionId — the action plays under it (§3.7, rule 2) */ }
pub struct TipModel { /* name, explanation, shortcut read from the table, refusal reason */ }

// t3dd_ui — where an input comes from (§3.7). The type lives in t3dd_input (layer 2), set by the producer.
//   pub enum InputOrigin { Person, Session(SessionId) }      // device, assistive action, system answer | injected by a command
// Interaction.person_only: events whose origin is not Person are ignored, and ui.* commands aimed at it are refused (ui.needs_a_person).
// Interaction.window_part: t3dd_platform::WindowPart { Content, Drag, Minimize, Maximize, Close, SystemMenu, ResizeEdge } (§3.15.6);
// the interface publishes one t3dd_platform::WindowPartMap per window through its WindowPartWriter (presentation.md 14.3), on change only,
// refilling one of its recycled maps in place: no allocation once warm, resizing included.
// File dialogs: the request is t3dd_platform::FileDialogRequest, opened by system_ui.file_dialog.create; the interface keeps,
// by request id, what to play on the answer and the session that opened it:
pub struct PendingFileAnswer { pub request: RequestId, pub reply: CommandRef, pub reply_args: ArgsTemplate, pub opener: SessionId }

// t3dd_ui — drawing contract towards t3dd_ui_draw (trait object, registered at installation)
pub const UI_INSTANCE_BYTES: usize = 64;                       // Fixed (format): the instance record, read by the shaders
pub struct InstanceRecord([u8; UI_INSTANCE_BYTES]);
pub struct UiFrameWork<'a> { pub roots: &'a [RootWork<'a>] }    // changed instance ranges, damaged tiles, live ranges, palette, compose list
pub trait UiDrawer: Send { fn prepare(&mut self, work: &UiFrameWork<'_>, out: &mut t3dd_present::FinalComposeList) -> Result<(), UiError>; }
// FinalComposeList is declared by t3dd_present (layer 2, §3.21): ordered views, tile layers, live instance ranges,
// backdrops, all in gpu.md terms; filled here, moved into the image slot, read by the final pass.
pub struct ReferenceDrawer;                                    // CPU drawer of the same records: tests, headless captures
impl UiDrawer for ReferenceDrawer { /* ... */ }

// t3dd_ui_text
pub struct TextService { /* fonts, fallbacks, shape cache, shaping tasks, glyph raster tasks, messages */ }
pub struct ShapeKey { /* digest of bytes + resolved style + locale + width bucket */ }
impl TextService {
    pub fn shape_or_queue(&mut self, key: &ShapeKey, text: &str) -> ShapeState;   // sub-step 5 only: Ready(ShapedRef) | Pending(provisional size)
    pub fn measured(&self, shaped: ShapedRef) -> Size;                            // read by the parallel measures through &TextService (§3.22)
    pub fn glyph(&mut self, key: GlyphKey) -> GlyphState;                          // InAtlas(AtlasSlot) | Curves(CurveRef), never waits
    pub fn message(&self, locale: LocaleId, key: TextKey, args: &MessageArgs, out: &mut TextBuf) -> Result<(), UiError>;
}

// t3dd_ui_access
pub struct AccessBridge { /* one AccessKit adapter per window; tree built only when a client connects */ }
```

`WindowId`, `InputRecord`, `AttachedDevice`, `InputOrigin`, `WindowPart` viennent de `presentation.md`
(demandes 1 et 27) ; `PlayerId`, `CommandRef`, `ArgsTemplate`, `TopicId`, `SessionId` de `commandes.md` ; `SettingId` de `reglages.md` ; `FieldPath`,
`ComponentKey`, `EntityRef` de `ecs.md` ; `SceneDocument`, `DocumentId` de `scene.md` ; `Nanos` de
`core.md` ; `BindIndex` de `gpu.md` ; `RectF`, `Vec2`, `Size`, `Edges` de `t3dd_math`. `ViewOutputId`
est à `renderer.md` (§3.20).

