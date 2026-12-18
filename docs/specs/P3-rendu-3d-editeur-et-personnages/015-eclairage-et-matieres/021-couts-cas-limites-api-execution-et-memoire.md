# Éclairage et matières — 3.33 et 3.34 Coûts lisibles, cas limites ; 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

### 3.33 Coûts lisibles et vues de débogage (DEC-325 Q-8)

Le mainteneur a répondu « 1 et 2 » : des compteurs lisibles par commande à tout moment, **et** des vues
de débogage.

**1. Les compteurs.** Écrits par les passes sur la carte dans un tampon de compteurs de la vue, lus en
différé par l'anneau de lecture de `gpu.md` §3.13 (jamais attendus), gardés sur
`render.stats.history_ms` (réglage de `014`), servis par commande :

| Compteur | Unité | Grain | Commande |
|----------|-------|-------|----------|
| temps de la carte de chaque passe de ce design | µs | par vue, par image | `lighting.cost.read`, `material.cost.read` |
| tuiles par classe, par mode de lumière, par clé | tuiles | par vue | `material.cost.read` |
| pixels ombrés par classe et par programme | pixels | par vue | `material.cost.read` |
| tuiles mixtes, pixels en repli de programme | tuiles, pixels | par vue | `material.cost.read` |
| entrées de la grille (lumières, décalcomanies), maximum et moyenne par case, cases pleines | entrées, cases | par vue | `lighting.grid.stats` |
| par lumière : cases touchées, pixels éclairés (somme des pixels des cases), coût estimé | cases, pixels, « unités d'évaluation » | par lumière, par vue | `lighting.cost.read {top}` |
| par matière : pixels ombrés | pixels | par matière, à la demande | `material.cost.read {top}` (module `lighting_diag`) |
| octets envoyés (matières, lumières, décalcomanies) | octets | par image | `material.status`, `lighting.status` |
| mémoire de la carte par ressource | octets | par vue et par appareil | `material.status`, `lighting.status` |

**Le coût par lumière.** Le temps d'une lumière ne se mesure pas seule sur la carte (toutes sont dans la
même boucle). Le compteur publie donc ce qui le détermine, exact : les pixels de ses cases, multipliés par
le coût de sa forme (une unité pour une ponctuelle, le coût mesuré de LTC pour une forme à surface, plus
une unité pour un profil, une texture, une fonction). Le coût mesuré de chaque forme vient de B-lum-2 et
s'écrit dans la table de politique. C'est une estimation dite comme telle ; le temps total de la passe,
lui, est mesuré.

**Le coût par matière.** Tenir un compte par matière à chaque image coûterait une atomique par pixel :
le module `lighting_diag` le fait **à la demande** (une passe d'histogramme par identifiant, sur une
image, réduite aux `top` premières). Les comptes par classe et par programme sont toujours tenus (une
atomique par tuile).

**2. Les vues de débogage** (`lighting.debug.view`, module `lighting_diag`) : une passe remplace la
section `Lighting` de la vue (même mécanisme que `014` §3.16).

| Mode | Ce qu'il montre |
|------|-----------------|
| `light_count` | lumières par case, échelle de couleur réglable, cases pleines en rouge |
| `grid_cells` | les cases et leurs tranches, au survol de la souris les listes |
| `tile_class` | la classe de chaque tuile, les tuiles mixtes marquées |
| `light_mode` | exact, sous-tuiles (avec le facteur), arbre |
| `material_id` | une couleur par identifiant de matière |
| `decal_count` | décalcomanies par case |
| `surface {canal}` | un canal de la surface (couleur de base, normale, rugosité, métal, occlusion, émission), qu'il vienne du chemin fusionné ou de l'image intermédiaire |
| `unlit` | la couleur de base sans lumière (leçon D-18 de Trillion3D) |
| `white_furnace` | toutes les matières en blanc sous un ciel blanc uniforme : l'écart à 1 en fausses couleurs |
| `energy_loss` | l'énergie perdue par pixel par rapport à la référence du four blanc |
| `shading_rate` | les carrés ombrés à un sur quatre |
| `cost` | l'estimation du coût par pixel (lumières × forme) |

**Ce que fait Unreal.** Ses compteurs passent par sa console de statistiques et des traces ; la grille ne
se voit que dans l'éditeur ; le coût de son mode stochastique a sa vue (spec §16). Ici, chaque compteur et
chaque vue sont des commandes : un agent, un script ou un banc les lisent sans interface.

**Essais.** `cost_counters_never_stall_the_image` ; `every_debug_view_is_captured` (chaque mode montré et
capturé par `render.view.capture`) ; `off_diag_module_declares_no_pass_and_no_setting`.

### 3.34 Les cas limites, un par un

Les cas limites de la spec `001` (§9) et ce que devient chacun ici.

| Cas de la spec | Ce qui se passe ici | Essai |
|----------------|---------------------|-------|
| CL-1 prépasse forcée complète | aucune prépasse : la profondeur vient du tampon de visibilité de `014` | — |
| CL-2 pyramide absente pour la grille | la grille lit les profondeurs des tuiles écrites par `material_classify`, toujours présentes | `grid_reads_tile_depths` |
| CL-3 dernière tranche étendue | tranches jusqu'à la plus lointaine profondeur visible, bornée par un réglage | B-lum-3 |
| CL-4 dépassement d'indices | index 16 ou 32 bits selon la vue, réserve qui grandit, repli sans perte | `grid_overflow_loses_no_light` |
| CL-5 plus d'une lumière directionnelle | jusqu'à `lighting.sun.capacity` soleils, tous évalués partout ; le brouillard et l'eau de `024` lisent la même table | `two_suns_light_everything` |
| CL-6 fonction hors de l'atlas | dernière image connue ou sans fonction, dit ; aucune passe de plus | `full_atlas_keeps_the_last_image` |
| CL-7 shader de lumière non précompilé | toutes les variantes au chargement ; variante à branchements en repli | `lighting_creates_no_pipeline_after_load` |
| CL-8 matériau non compilé | programme standard avec les paramètres de repli, dit | `program_not_ready_falls_back_and_is_said` |
| CL-9 pointeur de constantes périmé | aucun pointeur : des indices dans une table | revue ; `stale_material_id_is_refused` |
| CL-10 paramètre modifié plusieurs fois | la dernière valeur seule part ; aucune attente | `material_storm_keeps_frame_time` |
| CL-11 matières complexes, tuiles complexes | une passe par classe pour toutes les lumières | `dispatch_count_does_not_grow_with_lights_or_materials` |
| CL-12 ombres et ciel | ordre des sections : les ombres avant la lumière (§3.7) | `frame_order_is_the_same_for_every_option` |
| CL-13 résolution dynamique | grille et réserves dimensionnées sur l'étendue de capacité de la vue (`012`) ; l'étendue lue à chaque image | `dynamic_resolution_rebuilds_nothing` |
| CL-14 translucide dans et sous l'eau | `024` | — |
| CL-15 deux familles de formules | une seule | `white_furnace_holds_for_every_lobe` |
| CL-16 atlas refait chaque image | case redessinée au seul changement | `light_function_redraws_only_on_change` |
| CL-17 rectangle dessiné par une sphère | aucun dessin ; découpe par la forme et ses volets | `rect_light_touches_only_its_cells` |
| CL-18 ordre des cheveux et du verre | chantier des personnages et `024` | — |

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates (D14) : types concrets, et un
trait objet pour la déclaration d'une classe par un autre module. Les structures partagées avec les
shaders sont écrites en Slang et générées (`013` §3.7) ; ici n'en paraît que le nom et la taille.

```rust
// ── t3dd_material — module `material` ────────────────────────────────────────────────────────────
define_handle! { pub struct MaterialId; }          // generational on the CPU; only the index (u32) goes to the card
define_handle! { pub struct MaterialSetId; }       // its index is the 32-bit "material set" field of 014's InstanceRecord
pub struct SurfaceClass(pub u8);                   // 0 unlit, 1 standard, 2 coated, 3 anisotropic, 4 wet; others declared
pub struct SurfaceTraits(pub u32);                 // one bit per trait (32 at most)
pub struct ProgramId(pub u16);                     // 0 = the standard program

#[repr(C)] pub struct MaterialRecord { /* 128 bytes (§3.16), generated from shaders/material_record.slang */ }
#[repr(C)] pub struct MaterialSetHeader { /* 8 bytes: first slot, slot count, flags */ }
#[repr(C)] pub struct TileRecord { /* 16 bytes (§3.8), generated from shaders/tile.slang */ }

#[derive(Component, Reflect)]
pub struct MaterialParams { pub base: MaterialRef, pub values: ParamValues }   // an instance material: a copy plus named values
pub struct ParamValues { /* small inline map name → value, read by reflection; never allocated in the image */ }
pub enum ParamValue { Scalar(f32), Color([f32; 3]), Vec2([f32; 2]), Texture(AssetRef), Flag(bool) }

pub struct MaterialStore { /* per device: CPU copy (RangeBuffer), dirty bits, versions, sets, globals, programs, classes */ }
impl MaterialStore {
    pub fn create(&mut self, base: Option<MaterialId>, params: &MaterialParamsDesc) -> Result<MaterialId, MaterialError>;
    pub fn destroy(&mut self, id: MaterialId) -> Result<(), MaterialError>;     // released after its last owner and the images in flight
    pub fn set_param(&mut self, id: MaterialId, name: ParamName, value: ParamValue) -> Result<(), MaterialError>;  // O(1), no allocation
    pub fn param(&self, id: MaterialId, name: ParamName) -> Result<ParamValue, MaterialError>;
    pub fn create_set(&mut self, slots: &[MaterialId]) -> Result<MaterialSetId, MaterialError>;
    pub fn bind_slot(&mut self, set: MaterialSetId, slot: u16, id: MaterialId) -> Result<(), MaterialError>;
    pub fn set_global(&mut self, name: ParamName, value: [f32; 4]) -> Result<(), MaterialError>;
    pub fn version(&self) -> MaterialVersions;     // material_version, material_class_version, animated count
}
pub struct MaterialParamsDesc { /* every field of the surface model of §3.14, with the defaults of OpenPBR 1.1.2 */ }
pub struct ParamName(pub NameKey);

// the one OpenPBR translation (§3.21)
pub struct OpenPbrParams { /* the parameters of OpenPBR Surface 1.1, by name */ }
pub enum OpenPbrLoss { Fuzz, Subsurface, ThinFilm, Transmission, ThinWalled, PartialOpacity }
pub fn material_from_openpbr(params: &OpenPbrParams) -> (MaterialParamsDesc, Vec<OpenPbrLoss>);   // off the image

// a class declared by another module (personnages): off the image, at a service point
pub trait ShadingClassDecl: Send + Sync + 'static {
    fn name(&self) -> NameKey;
    fn traits(&self) -> SurfaceTraits;
    fn extension_layout(&self) -> Option<ExtensionLayout>;      // at most 16 bytes per pixel in the per-tile reserve
    fn lobe_library(&self) -> ShaderModuleRef;                  // Slang module: point light, area light, ambient
    fn cost_rank(&self) -> u16;                                 // replaced by the measured rank once known
}
pub struct ExtensionLayout { /* the four words and their fields, generated from Slang */ }
impl MaterialModule {
    pub fn declare_class(&mut self, decl: Box<dyn ShadingClassDecl>) -> Result<SurfaceClass, MaterialError>;
    pub fn register_program(&mut self, recipe: RecipeId, fallback: &MaterialParamsDesc) -> Result<ProgramId, MaterialError>;
}

// what another section asks of the surface image (§3.10)
pub struct SurfaceNeed { pub base: bool, pub extension: bool }
pub enum SurfacePath { Fused, FusedWithSurface, Split, TileSplit }

// ── t3dd_lighting — module `lighting` ─────────────────────────────────────────────────────────────
#[derive(Component, Reflect)]
pub struct LightSource { pub shape: LightShape, pub intensity: f32, pub unit: LightUnit, pub color: LightColor,
                         pub range: LightRange, pub channels: u8, pub diffuse_scale: f32, pub specular_scale: f32,
                         pub profile: Option<AssetRef>, pub cookie: Option<AssetRef>, pub function: Option<MaterialRef>,
                         pub shadow: ShadowRequest, pub volumetric_scale: f32, pub enabled: bool }
pub enum LightShape { Sun { angular_diameter_deg: f32 }, Point { radius_m: f32 },
                      Spot { radius_m: f32, inner_deg: f32, outer_deg: f32 },
                      Rect { width_m: f32, height_m: f32, barn_door_m: f32, barn_door_deg: f32, two_sided: bool },
                      Disk { radius_m: f32, two_sided: bool }, Tube { length_m: f32, radius_m: f32 } }
pub enum LightUnit { Candela, Lumen, Lux, Nit }
pub enum LightColor { Linear([f32; 3]), Temperature { kelvin: f32 } }
pub enum LightRange { Auto, Meters(f32) }
pub enum ShadowRequest { Auto, Always, Never }       // read by 024 only

#[derive(Component, Reflect)]
pub struct ProjectedDecal { pub material: MaterialRef, pub size_m: [f32; 3], pub order: i16, pub channels: DecalChannels,
                            pub angle_fade_deg: [f32; 2], pub distance_fade_m: Option<[f32; 2]>, pub layers: u32,
                            pub receivers: DecalReceivers }
pub struct DecalChannels(pub u8);                    // base, normal, roughness, metal, occlusion, emission
pub enum DecalReceivers { Accepting, All }

#[repr(C)] pub struct LightRecord { /* 64 bytes (§3.23) */ }
#[repr(C)] pub struct LightShapeRecord { /* 32 bytes */ }
#[repr(C)] pub struct ViewLight { /* 32 bytes (§3.24) */ }
#[repr(C)] pub struct DecalRecord { /* 96 bytes (§3.30) */ }
#[repr(C)] pub struct LightTreeNode { /* 32 bytes (§3.28) */ }
pub struct LightSlot(pub u32);                       // stable from add to remove; u32::MAX = none

pub struct LightTable { /* per device: slots, quarantine, entity → light slot, CPU copy, dirty bits, motion table, suns, version */ }
pub struct DecalTable { /* the same shape */ }
pub struct LightIntake { /* slot consumer (frame.md F-R3): LightDelta and DecalDelta channels, placement lanes; idempotent by step */ }

// what a view of the lighting module gives to the other sections (024 reads it)
pub struct LightingResources { /* DeclaredBuffer/DeclaredHistory handles: view lights, grid headers, index reserve,
                                   decal lists, suns, tree, tile records, light-mode bits, profile array, function atlas */ }
pub trait VisibilityProvider: Send + Sync + 'static {            // registered by 024's module
    fn module(&self) -> ShaderModuleRef;                         // defines light_visibility(...) (§3.29)
    fn declare_reads(&self, view: &ViewFacts, set: &mut PassSetBuilder) -> Result<(), LightingError>;
}
pub trait AmbientProvider: Send + Sync + 'static {               // 024 (sky), later P10/022 (indirect)
    fn module(&self) -> ShaderModuleRef;                         // defines sky_ambient(...)
    fn version(&self) -> u64;
}
impl LightingModule {
    pub fn set_visibility_provider(&mut self, p: Box<dyn VisibilityProvider>) -> Result<(), LightingError>;
    pub fn set_ambient_provider(&mut self, p: Box<dyn AmbientProvider>) -> Result<(), LightingError>;
    pub fn request_surface(&mut self, view: ViewOutputId, need: SurfaceNeed) -> Result<SurfaceHandle, LightingError>;
}

// the measured policy of the module (per device; same shape as render_graph's MeasuredPolicy)
pub enum PixelOrder { Tile, MaterialSorted }
pub enum DispatchEncoding { Level1, GpuEncoded }
pub enum GridBuild { LightCentric, CellCentric }
pub struct LightingPolicy { /* per device and per shade key: surface path, pixel order, dispatch encoding, grid build; dates */ }

// the two section hooks (014 §4): AfterGeometry (classification) and Lighting (everything else)
pub struct MaterialSectionHook { /* … */ }   // impl SectionHook
pub struct LightingSectionHook { /* … */ }   // impl SectionHook; facts(): material_version, light_version, decal_version, …

pub enum MaterialError { /* each with its code, material.* */ }
pub enum LightingError { /* each with its code, lighting.* */ }
```

`define_handle!`, `NameKey` viennent de `core.md` ; `Component`, `Reflect`, `AssetRef` d'`ecs.md` ;
`MaterialRef` est un `AssetRef` typé ; `PassSetBuilder`, `ViewFacts`, `ViewOutputId`, `SectionHook` de
`012` et `014` ; `RecipeId`, `ShaderModuleRef` de `013` ; `RangeBuffer` de `gpu.md`.
`SectionHook::facts` est la méthode demandée au texte de `014` (§3.13, §13.6).

**Les bibliothèques Slang publiques** (une seule écriture chacune, importées par qui en a besoin) :

| Bibliothèque | Crate | Ce qu'elle donne | Qui l'importe |
|--------------|-------|------------------|---------------|
| `shaders/material.slang` | `t3dd_material` | identifiant de matière d'un pixel, lecture de l'enregistrement, `material_alpha_test`, masques | nos passes ; `014` (`rendu-decoupe`) |
| `shaders/surface_model.slang` | `t3dd_material` | lobes de base, F82-tint, EON, compensation, tables | nos passes ; classes déclarées ; `024` (translucide) |
| `shaders/material_program.slang` | `t3dd_material` | interface d'un programme (§3.20) | programmes compilés (P8, P4) |
| `shaders/surface_image.slang` | `t3dd_material` | codage et décodage de l'image intermédiaire (§3.11) | nos passes ; lecteurs déclarés (personnages, `P10/022`, `024`) |
| `shaders/lighting_loop.slang` | `t3dd_lighting` | parcours de case, évaluation d'une lumière, LTC | nos passes ; `024` (translucide, brouillard) ; effets |
| `shaders/decals.slang` | `t3dd_lighting` | application des décalcomanies | nos passes |

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| extraction de `LightSource`, `ProjectedDecal`, `MaterialParams` | systèmes des modules, workers de la piste, par blocs | publication du pas (nœud 9 de `frame.md`) | canaux du module (`PublishChannel`), une valeur par ligne |
| `LightIntake`, prise des changements de matières | workers de frame, appelés par la tête de `present` avant `PlanImageTask` (consommateurs des emplacements, F-R3) | en tête de l'image | prise par échange ; seuls écrivains de leurs tables ; idempotents par le numéro de pas |
| `material_upload`, `light_upload`, `decal_upload` | unités de passes de copie découpables, section `Scene` de `014` | seulement s'il y a des bits sales | chaque unité possède ses blocs |
| conversion des unités, portée, couleur des températures, construction de l'arbre, tri des décalcomanies par clé | point de service du module | au changement | hors image |
| déclaration d'une classe, enregistrement d'un programme, croissance des tables et réserves, lecture différée des compteurs | point de service | hors image | lectures jamais attendues (`gpu.md` §3.13) |
| construction des contributions (nos sections) | point de service, par `014` | à l'ouverture d'une vue, à un changement de forme | `ContributionSink::deposit` de `012` |
| interrupteurs | `PlanImageTask` | dans l'image | faits du processeur, aucune attente |
| tout le reste (classement, grille, listes, ombrage, reconstruction, arbre) | la carte | image N-1 vue du processeur | coupures du graphe |

**Ce que fait encore le processeur** : prendre les changements (une écriture par champ changé), convertir
les unités au changement, construire l'arbre à l'ajout ou au retrait d'une lumière, enregistrer une fois
les lancements fixes (gardés). **Il ne fait plus** : ni tri des lumières, ni empaquetage par vue, ni
grille, ni requête de visibilité de bacs, ni enregistrement par bac (spec §6, §10).

**Une image côté processeur, pas à pas.**

1. Tête de `present` : `LightIntake` et la prise des matières prennent leurs canaux par échange (aucun
   octet copié), écrivent les enregistrements changés dans leurs copies, lèvent les bits, montent les
   versions. Sans changement : un mot lu par canal.
2. `PlanImageTask` (`012`) : lit nos faits et ceux de `014`, éteint les passes qui n'ont rien à faire,
   garde les bandes des autres.
3. `RecordPassesTask` : enregistre les seules passes changées ; pour nos passes de vue, rien à
   réenregistrer tant que la forme ne change pas (les lancements sont fixes, leurs arguments écrits par la
   carte).
4. Les passes de copie (`material_upload`, `light_upload`, `decal_upload`) écrivent les zones sales dans
   l'anneau d'envoi, en parallèle par blocs.
5. Point de service, hors de l'image : conversions d'unités, arbre, croissance des réserves, lectures
   différées des compteurs et des débordements, événements regroupés.

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule le pas N+1, le lot d'image
prend les changements de l'image N et enregistre ce qui a changé ; la carte exécute l'image N-1. Ce
design n'ajoute aucune attente.

**Plusieurs vues.** Les passes de grille et d'ombrage sont par vue ; les tables (matières, lumières,
décalcomanies, profils, fonctions, arbre) sont une fois par appareil. Les vues d'une même sortie
partagent leurs envois.

## 6. Mémoire

| Donnée | Où, forme | Vie | Coût |
|--------|-----------|-----|------|
| table des matières | carte, `RangeBuffer` en blocs ; copie processeur | celle des matières | 128 o par matière ; 10⁴ matières : 1,25 Mio |
| fiches d'extension | idem | celle des matières qui en ont | 64 o par fiche |
| jeux de matières | carte, en-têtes et emplacements | celle des jeux | 8 o par jeu, 4 o par emplacement |
| paramètres globaux | carte | celle du module | `material.globals.capacity` × 16 o (défaut 64 : 1 Kio) |
| table des lumières, fiches de forme, table de mouvement | carte et copie processeur | celle des lumières | 64 o par lumière, 32 o par forme, 32 o par lumière mobile ; 10⁴ lumières : 640 Kio |
| table entité → place de lumière, de décalcomanie | processeur et carte | celle du monde | 4 o par entité de la capacité du monde, chacune |
| table des décalcomanies | carte et copie processeur | celle des décalcomanies | 96 o par décalcomanie |
| lumières de la vue | transitoire de la vue | une image (ou gardée) | 32 o par lumière gardée |
| grille : en-têtes de case | historique de la vue, deux couches | celle de la vue | 8 o par case (début, nombre de lumières, nombre de décalcomanies, drapeaux) ; 2 560 × 1 440 en tuiles de 32 et 32 tranches : 115 200 cases, 0,9 Mio par couche |
| grille : réserve d'index | historique de la vue, deux couches | celle de la vue | 2 o par entrée (index empaquetés) ; règle : cases × 16 ; l'exemple : 3,5 Mio par couche |
| enregistrements de tuile | transitoire de la vue | une image | 16 o par tuile ; l'exemple : 3 600 tuiles, 56 Kio |
| listes de tuiles, paquets de pixels, arguments | transitoires de la vue | une image | 4 o par tuile par clé ; paquets : 4 o par pixel des tuiles à programme, au plus |
| image intermédiaire (chemin `split` seulement) | transitoire de la vue, aliasée (`012`) | une image | 16 o par pixel ; 2 560 × 1 440 : 56 Mio ; 0 en `fused` et en `tile_split` |
| réserve d'extension par tuile | transitoire de la vue | une image | 16 Kio par tuile de classe étendue ; capacité : 250 ‰ des tuiles (défaut) |
| lumière démodulée des sous-tuiles | transitoire de la vue, réserve par tuile | une image | 16 o par pixel des tuiles hors du mode exact |
| arbre de lumières | carte | celle des lumières | 32 o par nœud, environ deux nœuds par lumière |
| profils | tableau de textures | celle des profils | 256 × 64 × 2 o = 32 Kio par profil au défaut |
| atlas des fonctions | texture | celle du module | 128² × 4 o = 64 Kio par case au défaut ; 64 cases : 4 Mio |
| tables LTC et d'énergie | textures | celle du module | 64 × 64 × 8 o × 2 + 3 tables de 32 × 32 × 2 o : 70 Kio |

**L'exemple face à Unreal**, à 2 560 × 1 440 de rendu (exemple seulement, DEC-148) : Unreal écrit pour
tout l'écran 20 octets par pixel au format « blendable », 80 au format adaptatif (spec §7) : 70 à 281 Mio ;
sa grille porte des index de 32 bits sur Metal. Ici : 0 octet par pixel sur les tuiles fusionnées, 56 Mio
en chemin `split` ; grille d'environ 4,4 Mio par couche, index de 16 bits partout.

**Budget d'allocation par image : zéro** sur tout le chemin (extraction, prise, envois, passes), une fois
les capacités chaudes ; prouvé par `lighting_allocates_nothing_once_warm` et
`material_change_allocates_nothing` (allocateur qui compte, `core.md`), y compris avec 10³ lumières qui
bougent et 10⁴ paramètres changés par image. La croissance a lieu au point de service, par blocs.

**Quand rien ne change** : aucune écriture, aucun envoi, aucune passe ; la mémoire ne bouge pas.

**Plafonds** : chaque capacité est déduite du budget de mémoire lu (`gpu.memory.budget_bytes`) ; un
refus de croissance au-delà du budget garde la dernière capacité, prend le repli dit (liste de la vue,
chemin fusionné, dernière image connue), et l'événement du module le dit.
