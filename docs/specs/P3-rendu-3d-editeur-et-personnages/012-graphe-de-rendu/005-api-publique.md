# Graphe de rendu — 4. API publique
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates : la
contribution est faite de types concrets et d'un trait objet (`PassRecord`) appelé une fois par
unité à enregistrer ; les jetons typés se convertissent en un type concret (`UseToken`) par une
méthode, jamais par un paramètre générique.

```rust
// t3dd_render_graph — outputs (module state; off the image)
pub struct RenderGraphs { /* per device: TransientArena and its generation, MeasuredPolicy; per output: contributions, shape key, in-place form, kept variants */ }
pub struct RenderOutputId(u32);                                   // with a generation; stale ids refused (render_graph.unknown_output)
pub struct OutputDesc {
    pub name: NameKey,
    pub access: ImageAccess,                                       // l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive): the gate of the image; never an Arc<GpuDevice>
    pub tapes: ImageTapesSlot,                                     // l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) line 4
    pub images_in_flight: u32,
    pub extent: Extent2d,                                          // read each image through OutputExtent
    pub guard_band_permille: u32,                                  // present.reprojection.guard_band_permille when on, else 0
    pub views: u32,                                                // 1, or the views of a headset (T-XR-1)
}
pub struct OutputHooks { pub head: Vec<NodeSpec>, pub before_submit: Option<NodeSpec>, pub after_submit: Vec<NodeSpec> }
impl RenderGraphs {
    pub fn open_output(&mut self, desc: OutputDesc, hooks: OutputHooks) -> Result<RenderOutputId, RenderGraphError>;
    pub fn close_output(&mut self, output: RenderOutputId) -> Result<(), RenderGraphError>;
    pub fn take_ready_graph(&mut self, output: RenderOutputId) -> Option<BoundGraph>;   // present deposits or replaces it
    pub fn extent_handle(&self, output: RenderOutputId) -> Result<OutputExtent, RenderGraphError>;
    pub fn image_blocks(&self, output: RenderOutputId) -> Result<ImageBlocks, RenderGraphError>;
}
pub struct OutputExtent { /* one atomic word: width and height, written by its owner any time, read by PlanImageTask */ }
pub struct ContributionSink { /* clone of the module's bounded queue: Send + Sync; deposits never wait */ }
impl ContributionSink {
    pub fn deposit(&self, output: RenderOutputId, set: PassSet) -> Result<(), PassSet>;  // full: the set comes back (render_graph.contribution_queue_full)
    pub fn withdraw(&self, output: RenderOutputId, contribution: ContributionId) -> Result<(), ContributionId>;
}

// declaring (off the image)
pub struct PassSet { /* contribution id and rank, resources, histories, imports, exports, image blocks, passes */ }
impl PassSet {
    pub fn check(&self) -> Result<(), RenderGraphError>;           // alone: what its own order or its own uses refuse, before the deposit
    pub fn ask_at_end(&mut self, service: ServiceRequester);       // one request once nothing holds its passes any more
}
pub struct PassSetBuilder { /* allocates freely: off the image */ }
pub struct DeclaredTexture(u32);  pub struct DeclaredBuffer(u32);  pub struct DeclaredSet(u32);
pub struct DeclaredAccel(u32);    pub struct DeclaredHistory(u32);
pub enum DeclaredResource { Texture(DeclaredTexture), Buffer(DeclaredBuffer) }
pub enum Extent { Explicit(Extent3d), OutputScaled { permille: u32 }, OutputFixed(Extent3d) }
pub struct ImageVarying { /* one TextureId (or BufferId) per image in flight, picked by the image's region */ }
pub enum ReadStage { Vertex, Fragment, Compute, Any }
pub enum Use { Sampled(ReadStage), StorageRead(ReadStage), StorageWrite(ReadStage), StorageReadWrite(ReadStage),
               Color, DepthRead, DepthWrite, LocalRead, CopySource, CopyDest, IndirectArgs, VertexIndex,
               AccelRead, AccelWrite, Present, Undefined }
pub struct ImageBlockId(u16);
pub struct VersionCell { /* an AtomicU64 shared with the owner: the content version it publishes; one value means lost */ }
impl VersionCell { pub fn new() -> Self; pub fn publish(&self, version: u64); pub fn mark_lost(&self); }
pub enum ImportedTexture { Fixed { texture: TextureId, version: VersionCell }, Varying(ImageVarying) }
pub enum ImportedBuffer  { Fixed { buffer: BufferId, version: VersionCell }, Varying(ImageVarying) }
impl PassSetBuilder {
    pub fn new(contribution: ContributionId, rank: u16) -> Self;
    pub fn texture(&mut self, name: NameKey, desc: &DeclaredTextureDesc) -> DeclaredTexture;   // desc.extent: Extent
    pub fn buffer(&mut self, name: NameKey, desc: &DeclaredBufferDesc) -> DeclaredBuffer;
    pub fn history(&mut self, name: NameKey, desc: &DeclaredTextureDesc, layers: u8) -> DeclaredHistory;   // owned by the graph, rotated each image
    pub fn import_texture(&mut self, name: NameKey, from: ImportedTexture, enter: Use, leave: Use) -> DeclaredTexture;
    pub fn import_buffer(&mut self, name: NameKey, from: ImportedBuffer, enter: Use, leave: Use) -> DeclaredBuffer;
    pub fn import_set(&mut self, name: NameKey, set: BindlessSet, version: VersionCell) -> DeclaredSet;
    pub fn export_texture(&mut self, resource: DeclaredTexture, leave: Use) -> Result<(), RenderGraphError>;
    pub fn copied_outside(&mut self, resource: DeclaredTexture) -> Result<(), RenderGraphError>;   // an export a command may also copy: its use of the card, no pass
    pub fn export_buffer(&mut self, resource: DeclaredBuffer, leave: Use) -> Result<(), RenderGraphError>;
    pub fn image_block(&mut self, name: NameKey, bytes: u32) -> ImageBlockId;
    pub fn pass(&mut self, name: NameKey, record: Box<dyn PassRecord>) -> PassDecl<'_>;
    pub fn finish(self) -> Result<PassSet, RenderGraphError>;
}
pub struct PassDecl<'b> { /* the pass being declared */ }
impl PassDecl<'_> {
    pub fn sample(&mut self, tex: DeclaredTexture, stage: ReadStage, range: Option<SubresourceRange>) -> TextureRead;
    pub fn storage_read(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureRead;
    pub fn storage_write(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureWrite;
    pub fn storage_rw(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureReadWrite;
    pub fn storage_read_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferRead;
    pub fn storage_write_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferWrite;
    pub fn storage_rw_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferReadWrite;
    pub fn color(&mut self, tex: DeclaredTexture, load: LoadAction, store: StoreAction) -> TargetSlot;
    pub fn depth(&mut self, tex: DeclaredTexture, load: LoadAction, store: StoreAction, writes: bool) -> TargetSlot;
    pub fn local_read(&mut self, tex: DeclaredTexture) -> LocalRead;
    pub fn tile_dispatch(&mut self, groups: [u32; 2]) -> TilePhase;           // Metal tile shaders; elsewhere a compute pass after the chain
    pub fn previous(&mut self, history: DeclaredHistory, stage: ReadStage) -> TextureRead;
    pub fn current(&mut self, history: DeclaredHistory) -> TextureWrite;
    pub fn indirect_args(&mut self, buf: DeclaredBuffer) -> BufferRead;
    pub fn vertex_or_index(&mut self, buf: DeclaredBuffer) -> BufferRead;
    pub fn copy_from(&mut self, res: DeclaredResource) -> CopySource;
    pub fn copy_to(&mut self, res: DeclaredResource) -> CopyDest;
    pub fn reads_set(&mut self, set: DeclaredSet, stage: ReadStage) -> SetRead;
    pub fn accel_read(&mut self, accel: DeclaredAccel, stage: ReadStage) -> AccelRead;
    pub fn accel_build(&mut self, accel: DeclaredAccel) -> AccelWrite;
    pub fn pipeline(&mut self, pipeline: PipelineId) -> &mut Self;           // every pipeline the pass may set (D6, C-3)
    pub fn optional(&mut self) -> &mut Self;
    pub fn async_candidate(&mut self) -> &mut Self;
    pub fn splittable(&mut self, items: u32) -> &mut Self;
    pub fn keeps_output(&mut self) -> &mut Self;
    pub fn anchor_after(&mut self, pass: NameKey) -> &mut Self;              // order anchor, no data edge
    pub fn concurrent_writes(&mut self, with: NameKey) -> &mut Self;         // two writers of disjoint parts: no edge, no cut
    pub fn full_write(&mut self, token: UseToken) -> &mut Self;              // the write covers the whole resource: it initializes an aliased one
    pub fn keep_declared(&mut self, token: UseToken) -> &mut Self;
}
// tokens: Copy; each carries the rank of its pass and resolves only inside it; each has fn token(self) -> UseToken
pub struct UseToken(u32);
pub struct TextureRead(u32); pub struct TextureWrite(u32); pub struct TextureReadWrite(u32);
pub struct BufferRead(u32);  pub struct BufferWrite(u32);  pub struct BufferReadWrite(u32);
pub struct TargetSlot(u32);  pub struct LocalRead(u32);    pub struct TilePhase(u32);
pub struct CopySource(u32);  pub struct CopyDest(u32);     pub struct SetRead(u32);
pub struct AccelRead(u32);   pub struct AccelWrite(u32);

// recording (hot path: concrete types, no allocation)
pub trait PassRecord: Send + Sync + 'static {
    /// Not written: Stamp::ALWAYS, the pass records every image (the safe default, counted).
    fn stamp(&self, image: &ImageFacts) -> Stamp { let _ = image; Stamp::ALWAYS }
    /// Not written: every fault counts against the form (R5.6).
    fn blames(&self, code: ErrorCode) -> bool { let _ = code; true }
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
pub struct Stamp(pub u64);                                          // Stamp::ALWAYS: records every image
pub struct ImageFacts { /* image number, output extent, region, case of image in flight, history layer, the published step it reads; read only */ }
pub struct PassContext<'r> { /* the PassRecorder of 010-carte-graphique/001-gpu-sommaire-et-validation.md, the resolved table of this pass and image, the image blocks, the declared pipelines */ }
impl PassContext<'_> {
    pub fn recorder(&mut self) -> &mut PassRecorder<'_>;           // 010-carte-graphique/001-gpu-sommaire-et-validation.md §4; the cuts and the header are already set
    pub fn bind(&self, token: UseToken) -> BindIndex;              // the only way to an index of a graph resource; a removed token gives the neutral index, counted, and recompiles (§3.6)
    pub fn range(&self, token: BufferRead) -> BufferRange;
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), RenderGraphError>;   // refused if not declared by the pass (render_graph.undeclared_pipeline)
    pub fn upload(&mut self, to: CopyDest, bytes: usize, write: &mut dyn FnMut(&mut UploadBytes<'_>)) -> Result<(), RenderGraphError>;  // per-image bytes into the upload ring, copied by the pass
    pub fn image_block(&self, id: ImageBlockId) -> ImageBlockAddress;
    pub fn extent(&self) -> Extent2d;                              // the real extent of this image, under the capacity
    pub fn facts(&self) -> &ImageFacts;
}
pub struct RecordFault { pub code: ErrorCode }

// the image blocks, for present's lock node
pub struct ImageBlocks { /* cloneable view of the output's block table: Send + Sync */ }
pub struct ImageBlockAddress { pub region: u32, pub offset: u64 }
impl ImageBlocks { pub fn address(&self, id: ImageBlockId) -> Option<ImageBlockAddress>; }   // None before the image's PlanImageTask

// the nodes made by this crate (the four card nodes are 010-carte-graphique/001-gpu-sommaire-et-validation.md's)
pub struct PlanImageTask   { /* ExclusiveTask */ }
pub struct RecordPassesTask { /* FrameTask: plan = units to record this image */ }
pub struct GatherTapesTask { /* ExclusiveTask: take_for_new_image, push in submission order, waits, put back */ }

// the compiled form, readable by commands
pub struct CompiledRenderGraph { /* order, queues, chains, encoder groups, cuts per boundary, placement and arena generation, record plan, tables */ }
pub enum PolicyChoice { Measured { gain_permille: i32 }, Forced, Unmeasured }
pub struct MeasuredPolicy { /* per device: cuts (precise | coarse), fusion (per chain shape), async (per pass-name pair), arena scope (device | image): each a PolicyChoice and its date */ }

pub enum RenderGraphError { /* each with its code, render_graph.* */ }
```

`NameKey`, `ErrorCode`, `define_handle!` viennent de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; `NodeSpec`, `BoundGraph`,
`FrameTask`, `ExclusiveTask`, `BlockOutput` d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; `ImageAccess`, `ImageTapesSlot`,
`PassRecorder`, `UploadBytes`, `SyncCut`, `TextureId`, `BufferId`, `PipelineId`, `BindIndex`,
`BufferRange`, `Extent2d` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; `OutputBoard` de `002-boucle-d-image/001-frame-sommaire-et-validation.md`. **`present` ne donne jamais
l'appareil** : il donne sa porte de l'image (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) ligne 2) ; le module monte la
référence de l'appareil seulement le temps de créer ses objets, au point de service, et la lâche avant
d'en sortir.


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.1** **Le code d'une passe se donne à la fin de sa déclaration.** Le §4 écrit
   `PassSetBuilder::pass(name, record: Box<dyn PassRecord>) -> PassDecl` : le code est fait avant
   les usages, si bien qu'il ne peut pas connaître les jetons que ses usages rendent, et le jeton est
   la seule voie vers un indice (§3.6). Le code écrit `pass(name) -> PassDecl<'_>`, puis
   `PassDecl::record(self, Box<dyn PassRecord>)`, qui clôt la déclaration ; une passe sans code est
   refusée par `finish` (`render_graph.pass_without_record`). Aucun générique public (D14).

**R1.2** **Le code d'une passe est partagé entre les formes.** Il est tenu en `Arc<dyn PassRecord>`
   (infrastructure du module, jamais une donnée du monde, D1) : une recompilation reçoit une copie des
   déclarations (§5) et la forme d'avant garde le sien jusqu'à l'échange. L'API publique reçoit
   toujours une `Box`.

**R1.3** **`PassContext::range` rend `Option<BufferRange>`** : un jeton étranger n'a pas de plage neutre ;
   il est compté comme pour `bind`, qui garde `&self` (compteur en `Cell`).

**R1.21** **Un jeton porte sa contribution** (écart à la constante du §9, « taille d'un jeton : 32 bits ») :
    `UseToken` tient l'identifiant de sa contribution (32 bits) et son mot (rang de passe sur 16,
    rang d'usage sur 16), soit 64 bits ; `ImageBlockId` tient aussi sa contribution. Sans elle, un
    jeton ou un bloc d'une autre contribution, aux mêmes rangs, se résolvait dans la passe (relecture
    complète du 2026-12-14). Un refus est compté (`tokens_refused`) et rend la texture neutre.

**R1.22** **`PassContext::texture(token)` et `PassContext::buffer(token)`** rendent l'objet de la carte
    d'un usage, pour une passe de copie (la copie de la mire de `present`) ; un refus est compté.

**R1.23** **`storage_read`, `storage_write`, `storage_rw` d'une texture prennent une plage**
    (`Option<SubresourceRange>`, comme `sample`) : un niveau d'une chaîne de niveaux s'écrit seul.
    Un accès non ordonné, lu ou écrit, prend la disposition générale (une vue de stockage la demande).

**R1.39** **Une passe sans usage** est une passe de calcul, jamais une copie ; **`PassKind` est celui de
    `t3dd_gpu`**, et la table de politique prend `Option` pour « par la table » (pas de type propre).

**R1.40** **Une plage sur une importation est refusée** (`render_graph.range_on_import`) : `import_texture`
    ne porte pas les niveaux et couches de l'importation (R1.5 (e)), si bien qu'une importation
    s'emploie entière, jusqu'à ce que sa déclaration les porte.

#### La sortie branchée sur `present` (R5.n)

Précision du 2026-12-21, lot `graphe-sortie` (spec 345). **État : VALIDÉ par l'agent qui conduit (2026-12-21, délégation du mainteneur).** Elle donne au graphe ce que la fenêtre lui demande ; le côté de la fenêtre est P1
([présentation, partie 024](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md)).
Là où ces règles disent autre chose que le §3.17 ou l'esquisse du §4, elles font foi.

```rust
// t3dd_render_graph
#[derive(Clone)] pub struct TextureCell { /* shared atomic words: texture, extent, format, publication count */ }
pub enum FirstEntry { AsDeclared, WithoutContent }
impl TextureCell {
    pub fn new(first: FirstEntry) -> Self;
    pub fn publish(&self, texture: Option<CurrentTexture>);         // any thread, one writer at a time; read at the next image
    pub fn read(&self) -> Option<CurrentTexture>;                   // the three words read as one
}
pub struct CurrentTexture { pub texture: TextureId, pub extent: [u32; EXTENT_AXES], pub format: TextureFormat }
pub enum ImportedTexture { Fixed { /* unchanged */ }, Varying(/* unchanged */), Current(TextureCell) }
pub struct CurrentTextures<'i> { /* what the plan read for this image */ }
impl CurrentTextures<'_> { pub fn get(&self, texture: DeclaredTexture) -> Option<CurrentTexture>; }
pub trait PassRecord {                                              // stamp and record unchanged
    fn due(&self, image: &ImageFacts, current: &CurrentTextures<'_>) -> bool { true }   // read for an optional pass only
}
impl PassContext<'_> { pub fn current(&self, token: UseToken) -> Option<CurrentTexture>; }
pub trait OutputHooks: Send + Sync {
    fn head(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec>;
    fn before_submit(&self, image: &Arc<OutputImage>) -> Option<NodeSpec>;
    fn after_submit(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec>;
}
impl OutputImage { pub fn content_slot(&self, import: NameKey) -> Option<ContentSlot>; pub fn holds_content(&self, slot: ContentSlot) -> bool; }
impl ContentSlot { pub const fn left(self) -> OutputLastWrite; }   // what the form leaves the import in: layout of its declared leaving use, stages and accesses of that use and of its writers (demande 133)
pub struct OutputDesc { /* unchanged, and */ pub owner: ServiceRequester }
#[derive(Clone)] pub struct OutputOutcome { /* shared by every form of one output */ }
pub struct ImageEnd { pub form: u64, pub lost: Option<ImageLoss> }
pub enum ImageLoss { NoReserve, DeviceEnded, TapesLost, LendRefused, Retaken, Incomplete, PassFault, Interrupted }
impl OutputOutcome { pub fn last(&self) -> ImageEnd; pub fn lost_images(&self) -> u32;
                     pub fn lacked_room(&self) -> bool; }   // a pass of the last image found no room in the upload ring
impl RenderGraphs {
    pub fn outcome_handle(&self, output: RenderOutputId) -> Result<OutputOutcome, RenderGraphError>;
    pub fn graph_in_force(&mut self, output: RenderOutputId) -> Result<(), RenderGraphError>;
    pub fn graph_refused(&mut self, output: RenderOutputId, code: ErrorCode) -> Result<(), RenderGraphError>;
    pub fn form_proved(&mut self, output: RenderOutputId, form: u64) -> Result<(), RenderGraphError>;
    pub fn graph_before(&mut self, output: RenderOutputId, form: u64, compiler: &GraphCompiler) -> Result<GraphBefore, RenderGraphError>;
    pub fn set_period(&mut self, output: RenderOutputId, period: NanoDuration) -> Result<(), RenderGraphError>;
}
pub enum GraphBefore { Graph(BoundGraph), NoFormBefore, AlreadyRejected, NotOnTrial }
// t3dd_gpu
#[derive(Clone)] pub struct ImageTapesReport { /* the last ImageTapesOutcome, shared by the cases made with it */ }
impl ImageTapesSlot { pub fn reporting(access: &ImageAccess, kept_places: u32, report: &ImageTapesReport) -> Result<Self, GpuError>; }
```

**R5.1** **Une importation courante** (`ImportedTexture::Current`) est une texture que son possesseur
   change quand il veut : l'image de sortie refaite à un changement de taille, l'image donnée à montrer.
   (a) La **déclaration** ne tient que la cellule : le mot de contenu prend le numéro de la cellule, jamais
   la texture. (b) `PlanImageTask` lit chaque cellule **une fois par image**, en un nombre borné
   d'essais, comme `PublishedTexture` aujourd'hui (`CONSISTENT_READS`), que cette cellule remplace ; `due`, les coupures,
   l'en-tête, les cibles et `PassContext` voient cette seule lecture. (c) Les tables liées gardent une place
   vide pour elle. Une unité qui la touche recopie ses coupures, ses accès et ses cibles dans une place à
   elle (`BlockOutput`, à la taille connue à la compilation), puis y écrit la texture : ni allocation, ni
   verrou, et rien pour les autres passes. (d) Sa **version** est son compte de publications : une
   publication fait tourner de nouveau les passes qui la touchent, lues ou écrites. Elles s'enregistrent si la
   texture, sa taille ou son format change ; la même texture publiée de nouveau reprend leur bande (§3.13,
   la clé d'encodage, précision du 2026-12-22). (e) Usages permis : copie
   (source, destination) et cible de couleur. Un usage par un shader est refusé à la compilation
   (`render_graph.current_import_use`, la passe et la ressource nommées) : il demande une vue, que la
   cellule ne porte pas. (f) `FirstEntry::WithoutContent` : la première image d'une texture part d'une
   disposition indéfinie. Le rassemblement note la texture dans la cellule ; le plan suivant, de cette forme
   ou d'une autre, la confirme si l'image est bien partie. La bande de cette première image ne se garde pas

**R5.2** **Une passe facultative dit elle-même si elle est due** (`PassRecord::due`) : c'est la règle du §3.13
   (« une passe `optional` que son auteur éteint pour cette image »), sans réalisation jusqu'ici. Non due,
   elle est sautée avec son groupe (`skipped_not_due`). Une passe non facultative qui touche une cellule vide
   est sautée (`skipped_import_absent`), sans faute et sans événement

**R5.3** **Les crochets reçoivent l'image de la forme** (`&Arc<OutputImage>`). Le nœud du verrou y résout son
   bloc (`block_slot`, R1.37) et l'avis y lit si l'importation écrite a un contenu juste (`holds_content`) :
   sa dernière passe est enregistrée, reprise, ou sautée parce qu'inchangée. Avant, un crochet n'avait aucune
   voie vers la forme qui le porte

**R5.4** **Le résultat d'une image, par sortie** (`OutputOutcome`). Le plan écrit d'abord le numéro de la forme et
   « commencée » ; chaque perte du plan et du rassemblement écrit sa cause avant `EndRun`. Le prêt et la
   reprise écrivent dans l'`ImageTapesReport` commun aux cases de toutes les formes de la sortie. `last` lit
   les deux ; une image commencée que rien ne finit est `Interrupted`. Une seule image d'une sortie tourne à
   la fois, et l'échange attend son retour (F1.5) : aucun mot n'a deux écrivains. `take_for_new_image` qui ne
   rend rien se dit `DeviceEnded` si la porte est fermée, `TapesLost` sinon. Une perte est `Retaken` dans deux cas. Dans le premier,
   deux conditions tiennent : (1) la passe qui échoue touche elle-même une cellule publiée de nouveau depuis la
   lecture du plan ; (2) la couche graphique refuse un objet qui n'existe plus (`gpu.stale_handle`), ou détruit et
   pas encore retiré (`gpu.use_after_destroy`) : pour la personne, c'est le même cas. Dans le second, la
   passe dit que sa faute n'accuse pas la forme (`PassRecord::blames`, 2026-12-22). Une passe à qui l'anneau d'envoi refuse la place, tant qu'il peut
   grandir, perd son image par `NoReserve` (2026-12-25, partie 002). Tout autre refus
   est `PassFault`, et une seule faute de cette sorte suffit dans l'image. Un producteur qui publie à chaque image
   ne cache donc pas une forme fautive (essai `a_publication_at_each_image_never_hides_a_fault`).
   **Une image incomplète** (`Incomplete`) va à son terme, mais la carte n'a pas tout reçu : un objet a été détruit entre
   l'enregistrement et l'encodage, et ses commandes sont sautées ; ou la carte a refusé l'image. Elle ne prouve pas la
   forme et ne compte pas contre elle. L'image suivante enregistre tout. `holds_content` ne change pas : la fenêtre montre
   l'image, sans les commandes sautées, car un objet détruit pour de bon ne doit pas figer la fenêtre. La reprise des bandes le lit dans `ImageTapesReport::shortfall`, deux mots atomiques (essai
   `an_image_the_card_skipped_proves_no_form`). Les autres commandes sautées et l'objet détruit pour toujours : R5.12 (p)

**R5.5** **Le propriétaire est réveillé** (`OutputDesc::owner`) quand un graphe est prêt, quand une compilation est
   refusée, et quand une forme en place prend le code d'un dépôt. Avant, rien ne lui disait de revenir

**R5.6** **Les formes tenues, et l'essai.** `take_ready_graph` **ne rend plus** les objets de la forme remplacée : un
   échange attend l'image dehors, si bien que l'ancien graphe dessine encore après cette prise. (a) *Prise* :
   la forme neuve est en dépôt ; une forme plus récente attend derrière. (b) `graph_in_force` : elle est à
   l'essai ; une forme en vigueur jamais éprouvée qu'elle remplace rend ses objets ; la dernière éprouvée
   reste. (c) `graph_refused` : ses objets sont rendus, la forme d'avant redevient la forme en place, ses mots
   sont notés comme refusés. (d) `form_proved` : la forme d'avant est rendue ; un numéro qui n'est plus en
   vigueur ne fait rien. (e) `graph_before` : rend un graphe neuf de la dernière forme éprouvée (ses objets et
   sa liaison gardés, une case de bandes neuve, l'étape 12 seule, ses plages reprises par une coupure
   d'alias). Sans graphe, la réponse dit pourquoi : `NoFormBefore` (rejetée, aucune forme éprouvée avant elle : la
   sortie échoue), `AlreadyRejected` (un appel d'avant l'a rejetée et a déjà répondu), `NotOnTrial` (ce numéro n'est
   pas à l'essai : rien n'est rejeté). La forme rejetée est tenue jusqu'à la réponse, puis rendue ; ses mots ne se reposent
   que sur une contribution. Quatre formes au plus : l'éprouvée,
   celle à l'essai, celle en dépôt, celle qui est prête. Une forme tenue garde les tas de son réservoir, comme un
   passage (`in_passage`). Le retrait de mémoire (`memory.trim`, la pression) lâche la forme éprouvée : il n'y
   a alors plus de retour. **Réglage neuf** `render_graph.trial.lost_images` : entier, défaut 2, bornes 1 à
   60, unité image. Raison : une perte isolée peut venir d'une liste pleine ; deux de suite viennent de la
   forme ; à 60 Hz, la fenêtre reste figée deux périodes. Origine `reasoning:`, sources `project, platform,
   user, session`, `writer = author`, portée globale, effet immédiat, aucune valeur par niveau de rendu

**R5.7** **Une forme sans ressource relative à l'étendue** (`Extent::OutputScaled`) a une capacité sans borne, et
   l'étendue n'entre pas dans ses mots : elle ne se recompile jamais pour une taille

**R5.8** **L'anneau des temps** a `render_graph.stats.history_ms` divisé par la période de la sortie la plus rapide,
   jamais moins de `render_graph.stats.history_images` (la promesse du §3.15). `set_period` change la période ;
   si la taille change, l'image de la forme est refaite sans compiler, par la voie de `take_code`

**R5.9** **Un réservoir appartient à une porte, non à un numéro.** Le module `gpu` donne toujours le numéro 0 à son
   appareil : un appareil rouvert retrouverait le réservoir du mort, ses tas et sa porte fermée. `arena_of`
   compare aussi la porte ; un réservoir dont la porte est fermée est oublié sans rien rendre à la carte, et
   les compilations d'une sortie fermée suivent R3.4 (f)

**R5.10** **Commandes, événement, codes.** `render_graph.status`, par sortie : `trial` (`none`, `waiting`, `on_trial`,
   `proved`), `lost_images`, `images_without_room`, `pass_without_room`, `forms_held`. `render_graph.stats.read` : `forms_rejected`. Événement neuf
   `render_graph.form_rejected {output, generation, lost, form_before}`. Codes neufs :
   `render_graph.current_import_use`, `render_graph.form_rejected`. Les décisions neuves se lisent par
   `render_graph.pass.list`

**R5.11** **G6 ne retient pas ce lot.** Sans l'empreinte d'une ressource, une forme qui tient une transitoire est
   refusée (R1.5 (a)). La forme de la fenêtre ne tient que deux importations : elle passe. **G6 retient la
   première forme du renderer** (la profondeur est une transitoire), et aucune ligne du plan ne le porte au
   2026-12-21. Les essais de ce lot qui demandent deux formes emploient des importations

**R5.12** **Précisions de réalisation du temps 1** (2026-12-21, écrites avec le code ; la conformité les relit).
   (a) *Lecture d'une cellule* (R5.1) : les mots s'écrivent entre deux valeurs d'un compte, impaire pendant
   l'écriture. Une lecture qui trouve une écriture à chaque essai rend une cellule vide pour cette image.
   (b) *Première entrée* : le premier des passes **qui tournent** à cette image la porte. Elle part d'une
   disposition indéfinie, même si l'importation entre déjà dans la disposition que la passe demande (une
   coupure s'ajoute, sa place est réservée). Une API sans disposition n'a pas de première entrée, et garde
   la bande. Une cellule appartient à une seule sortie. (c) *Cellule vide* (R5.2) : ce qui lit une transitoire
   qu'une passe sautée aurait écrite est sauté aussi, avec le même mot. Ces sauts sont dans `skipped`, jamais
   dans l'événement `render_graph.pass_skipped`. (d) *`holds_content`* (R5.3) : une passe éteinte ou non due
   laisse la réponse à la passe qui écrit l'importation avant elle. (e) *Image perdue* : ce que son plan a noté
   ne prouve rien ; l'image suivante de la forme enregistre tout. Sans cela, une passe `keeps_output` serait
   sautée comme inchangée sans avoir jamais atteint la carte. (f) *Pertes comptées* (R5.4, R5.6) :
   `lost_images` compte de suite `PassFault` et `Interrupted` ; une perte passagère ne compte pas et ne rompt
   pas la suite ; une image partie, ou une autre forme, la remet à zéro. `OutputOutcome::gives_up` compare ce
   compte à `render_graph.trial.lost_images` : le réglage a un seul lecteur. Un second `graph_before` pour la même
   forme ne compte pas de second rejet et rend `AlreadyRejected`. Une erreur de `graph_before` laisse la forme rejetée :
   la sortie échoue. `render_graph.status` ne compte pas une image encore en cours. (g) *Numéro de forme* : chaque
   graphe fait en porte un, celui de `graph_before` et celui d'un code repris aussi. (h) *Un seul dépôt* :
   `take_ready_graph` rend `None` tant que ni `graph_in_force` ni `graph_refused` n'a répondu. (i) *Mots
   rejetés* : ils sont gardés jusqu'à la contribution suivante, tous, pour qu'une capacité qui change deux
   fois ne ramène pas une forme rejetée. (j) *Capacité sans borne* (R5.7) : `render_graph.status` montre le plus
   grand nombre. (k) *Couche graphique* : `ImageTapesReport` gagne `begin_image`, `last`, `shortfall` et `take_code` ; `ImageAccess`
   gagne `same_gate`, que R5.9 demande ; deux aides n'existent que sous l'option des essais

   Avec le temps 2 : (l) *`RenderGraphs::form_in_force(id)`* rend le numéro de la forme dont le graphe est en
   vigueur, celle à l'essai ou l'éprouvée ; le possesseur y compare la forme qu'il abandonne. (m)
   *`OutputOutcome::gives_up_after(forme, échecs)`* compare à la borne le plus grand de deux comptes : les pertes de
   cette forme et ses images dont le tour du graphe a échoué (`ImageReport::failed`), que seul l'étage connaît. Les
   pertes d'une autre forme ne comptent pas. (n)
   *Option `test-support`* de la crate : `test_support::image_of_currents` fait l'image d'une contribution sans
   hôte, et `OutputImage::lose_tapes_for_tests` retire la liste des bandes. Les deux n'existent que dans un
   essai ou sous l'option avec les assertions de débogage. `RenderGraphs::faults` et `OutputOutcome::gathered_for_tests` jouent les
   fautes, aux mêmes conditions. (o) *`ImageEnd::begun`* est le nombre d'images commencées, et `OutputOutcome::bound` la
   borne en vigueur : une image qui finit avant son plan ne laisse aucun mot, et le possesseur le voit à ce nombre.
   (p) *Commandes sautées* : une image a une seule cause, la première de cette liste.

   | Ce que la carte n'a pas reçu (`ImageShortfall`) | Perte | Forme à l'essai |
   |---|---|---|
   | toute l'image (`Refused`) | `Incomplete` | ne prouve rien, ne compte pas |
   | un objet détruit (`ObjectGone`) | `Incomplete` | ne prouve rien ; abandonnée au bout de la borne, voir plus bas |
   | une ressource pas encore résidente (`NotResidentYet`) | `NotResidentYet` | ne prouve rien, ne compte pas |
   | une commande fautive d'elle-même (`Faulty`) | `CommandFault` | compte comme une faute de passe : elle revient à chaque image |
   | une commande que cette carte n'encode pas (`PathBlocked`) | `PathBlocked` | ne prouve rien, ne compte pas ; l'image suivante ne réenregistre pas tout |

   Un objet détruit passe avant une commande fautive, car il peut la causer : une coupure sautée laisse un usage non
   déclaré. *Objet détruit pour toujours* (`names_gone_objects`) : la forme à l'essai est abandonnée quand
   `render_graph.trial.lost_images` images de suite, avant la dernière, ont nommé un objet détruit, et la dernière aussi.
   Au défaut, c'est la troisième image. Une image ne compte pas si une texture que son plan a lue a été remplacée **et**
   n'existe plus : c'est un glissé de fenêtre. Une texture remplacée mais encore là n'explique rien : un producteur qui
   publie à chaque image ne cache donc pas la faute. Une forme éprouvée n'est jamais abandonnée pour cela. Limite : un
   possesseur qui détruit et remplace sa texture à chaque image retarde l'abandon jusqu'à la fin de ce changement.
   (q) *`RenderGraphs::loss_code(id, forme)`* rend le code de la passe en faute, ou de la première commande sautée,
   lu avant `graph_before` ; `None` quand la perte n'a pas d'autre cause connue de la crate. La perte lue est celle
   que le possesseur note par `OutputOutcome::give_up` quand il abandonne la forme : une image demandée ensuite par
   le système, en cours ou perdue autrement, ne la cache pas. `give_up` prend aussitôt le code de la commande
   sautée (`take_code`), car l'image suivante écrit le sien ; `given_up_by(forme)` rend la perte notée. La
   première perte compte seule, jusqu'à une image dessinée, que le possesseur dit par `drew`. Chaque possesseur
   appelle `give_up` avant de dire la forme abandonnée. (r)
   *`OutputImage::texture_read(place)`* rend la texture que le plan a lue pour une importation. (s) *Compilation qui finit
   sans forme* (interrompue, annulée par une commande, refusée pour de bon par l'ordonnanceur) : `failure` rend
   `render_graph.compile_interrupted`, le possesseur est réveillé et `render_graph.compile_failed` part. La forme en place
   reste. Le module ne le dit pas quand il annule lui-même pour une demande plus neuve, ni quand la fenêtre de chargement
   relance la compilation (R2.4). (t) *L'étendue écrite* (`OutputExtent::write`) demande le service du module si elle
   change : sans cela, une fenêtre agrandie garderait la capacité d'avant jusqu'à une autre demande.
   (u) *Panique d'un nœud* (2026-12-22, demande 111) : chaque nœud du graphe d'une image arrête sa panique
   (`t3dd_tasks::NodeCatch`). Laissée au nœud, elle le suspendrait pour toujours, et la fenêtre resterait figée
   sans un mot.

   | Où | Ce que devient la panique | Perte |
   |---|---|---|
   | le code d'une passe, à l'enregistrement | faute de la passe, `render_graph.pass_panicked` | `PassFault` |
   | le plan (`stamp` et `due` compris), le rassemblement | le tour échoue, `render_graph.node_panicked` | `Interrupted` |
   | le prêt, l'encodage, la soumission, la reprise | le tour échoue, `gpu.node_panicked` | `Interrupted` |

   Chacune compte contre la forme. L'état du plan, la liste des bandes et la région de l'anneau d'envoi reviennent à leur place : l'image
   suivante tourne. La liste revient aussi : l'image d'une autre sortie tourne. Une forme neuve reprend les octets
   de la forme d'avant à une image **partie** seulement : une image perdue après le rassemblement laisse la
   reprise à faire. La reprise ne tourne pas après une panique : elle ne lit donc jamais le résultat de l'image
   d'avant. `loss_code` rend le code de la passe ; pour un nœud, `frame.stage_failed` dit le code et le journal
   (canal `task`) dit le texte, une fois par série. Essai `a_panic_of_a_pass_loses_its_images_alone`

**L'import posé par-dessus** (précision du 2026-12-22, pour le panneau de mesures, spec des mires §3.15).
`PassSetBuilder::overlay_texture` nomme la cellule d'une texture qu'une contribution de rang plus bas dessine déjà.

1. Les deux déclarations deviennent un seul import du graphe : le dernier de cette cellule déclaré avant. La passe posée
   par-dessus suit donc ses écrivains, avec les bons changements de disposition. Sans ce lien, deux imports d'une même cellule
   n'ont ni ordre ni barrière entre eux.
2. Une passe qui écrit cet import ne dit jamais à elle seule que la texture porte une image : `holds_content` laisse le mot à la
   passe d'avant. Une fenêtre vide avec un panneau reste une fenêtre vide.
3. Une contribution qui n'emploie pas cette fonction compile comme avant.

Essai `a_pass_laid_over_follows_the_writer_and_says_no_content`.
