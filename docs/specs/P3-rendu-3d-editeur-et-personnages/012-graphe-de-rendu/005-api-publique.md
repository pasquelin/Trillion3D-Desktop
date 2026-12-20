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
    pub access: ImageAccess,                                       // `010-carte-graphique/amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md`: the gate of the image; never an Arc<GpuDevice>
    pub tapes: ImageTapesSlot,                                     // `010-carte-graphique/amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md` line 4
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
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
pub struct Stamp(pub u64);                                          // Stamp::ALWAYS: records every image
pub struct ImageFacts { /* image number, output extent, region, case of image in flight, history layer, the published step it reads; read only */ }
pub struct PassContext<'r> { /* the PassRecorder of gpu.md, the resolved table of this pass and image, the image blocks, the declared pipelines */ }
impl PassContext<'_> {
    pub fn recorder(&mut self) -> &mut PassRecorder<'_>;           // gpu.md §4; the cuts and the header are already set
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

// the nodes made by this crate (the four card nodes are gpu.md's)
pub struct PlanImageTask   { /* ExclusiveTask */ }
pub struct RecordPassesTask { /* FrameTask: plan = units to record this image */ }
pub struct GatherTapesTask { /* ExclusiveTask: take_for_new_image, push in submission order, waits, put back */ }

// the compiled form, readable by commands
pub struct CompiledRenderGraph { /* order, queues, chains, encoder groups, cuts per boundary, placement and arena generation, record plan, tables */ }
pub enum PolicyChoice { Measured { gain_permille: i32 }, Forced, Unmeasured }
pub struct MeasuredPolicy { /* per device: cuts (precise | coarse), fusion (per chain shape), async (per pass-name pair), arena scope (device | image): each a PolicyChoice and its date */ }

pub enum RenderGraphError { /* each with its code, render_graph.* */ }
```

`NameKey`, `ErrorCode`, `define_handle!` viennent de `core.md` ; `NodeSpec`, `BoundGraph`,
`FrameTask`, `ExclusiveTask`, `BlockOutput` d'`ordonnanceur.md` ; `ImageAccess`, `ImageTapesSlot`,
`PassRecorder`, `UploadBytes`, `SyncCut`, `TextureId`, `BufferId`, `PipelineId`, `BindIndex`,
`BufferRange`, `Extent2d` de `gpu.md` ; `OutputBoard` de `frame.md`. **`present` ne donne jamais
l'appareil** : il donne sa porte de l'image (`gpu.md` amendement [`046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image.md) ligne 2) ; le module monte la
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
