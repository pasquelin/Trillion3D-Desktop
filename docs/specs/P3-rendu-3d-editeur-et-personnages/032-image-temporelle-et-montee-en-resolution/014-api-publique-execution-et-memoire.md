# Image temporelle — 4. API publique, 5. Modèle d'exécution, 6. Mémoire (partie 7/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures, en anglais comme le code. **Aucun générique public entre crates** (D14) :
types concrets, un trait objet (`Upscaler`) appelé hors de l'image pour déclarer, et des passes
(`PassRecord` de `012`) pour enregistrer. Les noms de types de `012`, `013` et `014` sont repris tels
quels ; ce design n'en redéfinit aucun.

```rust
// t3dd_upscale — kind = "module", module `upscale` (hosts: game, editor), requires render, render_graph, shader

// ---- the contract (§3.5) -------------------------------------------------------------------
pub struct UpscalerId(NameKey);                       // "accumulate", "learned", "simple", "edge_antialias", "metalfx", "metalfx_spatial", "dlss", "fsr", "xess"; "off" is no upscaler (§3.6)
pub struct HistoryIdentity { pub name: NameKey, pub format_version: u16, pub layout_bits: u16 }
pub struct FractionBounds { pub min_steps: u16, pub max_steps: u16 }   // in steps of 1/D; D = upscale.fraction.step_denominator (4 to 64)
pub enum UpscalerInput { Colour, Translucency, TranslucencyMotion, Depth, Motion, Masks, Visibility, Exposure }
pub struct InputSet(u8);                              // bit per UpscalerInput; ignored inputs cost nothing
pub enum MethodRefusal { ModuleNotChosen, CapabilityMissing { capability: NameKey }, LicenceNotAccepted,
                   ViewKind, OutOfBounds, VendorFailed { code: ErrorCode }, VendorOverBudget,
                   EditorProcess }   // DEC-340: never a vendor SDK in the editor process

/// One upscaler behind the one contract. Called off the image only.
pub trait Upscaler: Send + Sync + 'static {
    fn id(&self) -> UpscalerId;
    fn history(&self) -> Option<HistoryIdentity>;                 // None: no history (simple)
    fn bounds(&self, device: &DeviceFacts) -> FractionBounds;      // read on the device when it depends on it
    fn reads(&self) -> InputSet;
    fn admits(&self, view: &ViewFacts, device: &DeviceFacts) -> Result<(), MethodRefusal>;
    fn admits_freeze(&self) -> bool;                               // false for vendor adapters in P3 (§3.45)
    /// Declares its passes in section Resolve, in the output's own builder (014 SectionHook).
    fn declare(&self, view: &ViewFacts, inputs: &UpscaleInputs, set: &mut PassSetBuilder) -> Result<UpscaleOutputs, RenderError>;
    fn memory(&self) -> VendorMemory;                              // §3.45; graph-owned memory is counted by the graph
    fn flush(&mut self, shutdown: bool) -> Result<FlushReport, UpscaleError>;   // releases with the SDK's free-memory hint; shutdown frees its cache too
}
pub struct UpscaleInputs { /* DeclaredTexture/DeclaredBuffer handles from 014 ViewResources + this design's histories */ }
pub struct UpscaleOutputs { pub view_colour: TextureWrite, pub previous_resolved: DeclaredHistory, pub counters: DeclaredBuffer }
pub struct VendorMemory { pub bytes: u64, pub source: MemorySource, pub quality_mode: NameKey, pub follows_quality: bool }
pub struct FlushReport { pub bytes_before: u64, pub bytes_after: u64, pub source: MemorySource }
pub enum MemorySource { Global, SdkQuery, DeviceDelta, Graph, None }   // Global: the SDK's total, all instances and cache (§3.45)

/// The safe seam over a vendor SDK (§12, lot L6). Each bridge crate implements it; all unsafe stays there.
/// Adapters speak only to this trait; VendorDouble implements it in safe Rust for the tests.
pub trait VendorSdk: Send + Sync + 'static {
    fn create(&mut self, desc: &VendorInstanceDesc) -> Result<VendorInstanceId, UpscaleError>;   // off the image
    fn evaluate(&self, instance: VendorInstanceId, pass: &mut PassContext<'_>, inputs: &VendorInputs) -> Result<(), UpscaleError>;
    fn memory(&self) -> VendorMemory;                                                            // Global for DLSS (§3.45)
    fn release(&mut self, instance: VendorInstanceId, free_memory_hint: bool) -> Result<(), UpscaleError>;
    fn shutdown(&mut self) -> Result<(), UpscaleError>;                                          // frees the SDK's cache
}
pub struct VendorInstanceDesc { /* render and output capacity, quality mode, flags converted from the contract */ }
pub struct VendorInstanceId(u32);
pub struct VendorInputs { /* bind indices of the converted inputs, jitter, scales, pre-exposure, reset */ }

// ---- registry and the per-view resolution (§3.6) --------------------------------------------
pub struct UpscaleModule { /* registered upscalers, per-view state, jitter plans, controllers, cut serials */ }
impl UpscaleModule {
    pub fn register(&mut self, upscaler: Box<dyn Upscaler>) -> Result<(), UpscaleError>;   // a vendor module at its load
    pub fn unregister(&mut self, id: UpscalerId) -> Result<(), UpscaleError>;
    pub fn effective_method(&self, view: ViewOutputId) -> Option<EffectiveMethod>;           // read by commands, never in the image
}
pub struct EffectiveMethod { pub id: UpscalerId, pub refused: [Option<(UpscalerId, MethodRefusal)>; 8] }   // up to 8 refusals: the wanted method and the fallback list (at most 7, §9)

// ---- values handed to other designs (§3.10 bis) ---------------------------------------------
pub struct ViewUpscaleFacts {                         // computed at the service point, Copy, read by 014 before PlanImageTask
    pub jitter_px: [f32; 2], pub jitter_index: u32, pub jitter_length: u32,
    pub fraction: Fraction, pub render_extent: Extent2d, pub output_extent: Extent2d,
    pub mip_bias_scale: f32,                          // 2^bias, multiplies the exact derivatives (§3.12)
    pub jitter_frozen: bool, pub cut: Option<CutCause>, pub cut_serial: u64,
}
pub struct Fraction { pub steps: u16, pub denominator: u16 }  // exact rational (§3.37)
impl UpscaleModule { pub fn view_facts(&self, view: ViewOutputId) -> ViewUpscaleFacts; }   // no allocation, no lock (read of a published copy)

// ---- jitter (§3.11) ---------------------------------------------------------------------------
pub enum JitterSequence { Halton23, R2 }
pub struct JitterPlan { /* sequence, samples per pixel, index, length, optional override */ }
impl JitterPlan {
    pub fn length_for(&self, fraction: Fraction) -> u32;          // odd, ≥ s × max(1, 1/f²)
    pub fn offset(&self, index: u32) -> [f32; 2];                 // render pixels, in [-0.5, 0.5)
    pub fn offset_for_key(sequence: JitterSequence, image: u64, sample: u32, seed: u64) -> [f32; 2];   // pure, no state, no counter; the two fields of 367 SampleKey passed as plain numbers (no dependency on the film crate)
    pub fn sequence(&self) -> JitterSequence;                     // also read by 014's reference mode
    pub fn override_sequence(&mut self, offsets: &'static [[f32; 2]]); // a vendor's own sequence (§3.50 ter)
}

// ---- cuts (§3.15) -----------------------------------------------------------------------------
pub enum CutCause { FirstImage, Requested, CameraJump, MassRejection, FormatChanged, MethodChanged, ResourceLost }
impl UpscaleModule { pub fn request_cut(&mut self, view: ViewOutputId) -> Result<(), UpscaleError>; }  // what the command calls

// ---- profile declared to the test charts (§3.20 ter) ------------------------------------------
pub struct TemporalProfile { pub history_images: u32, pub follow_images: u32, pub forget_images: u32, pub freeze_after_images: u32 }

// ---- dynamic resolution (§3.38): a replaceable policy (EX-10) ---------------------------------
/// The policy that turns measures into a fraction. Registered by name; chosen by
/// upscale.dynamic.policy. Called at the service point; must not allocate (checked by test).
pub trait FractionPolicy: Send + Sync + 'static {
    fn name(&self) -> NameKey;
    fn reset(&mut self);
    fn step(&mut self, measures: &[MeasuredImage], budget_ns: u64, bounds: FractionBounds,
            now_ns: u64, current: Fraction) -> Option<FractionChange>;
}
impl UpscaleModule {
    pub fn register_fraction_policy(&mut self, make: fn() -> Box<dyn FractionPolicy>) -> Result<(), UpscaleError>;  // off the image; a game or module may add its own
}
pub struct FractionController { /* a, b, covariance, last applied, panic count, hold start, change times, counters: fixed size */ }
// FractionController implements FractionPolicy under the name "measured" (the default); step is pure, no allocation
pub struct MeasuredImage { pub image: u64, pub gpu_ns: u64, pub render_pixels: u64 }
pub struct FractionChange { pub to: Fraction, pub reason: FractionReason }
pub enum FractionReason { Dynamic, Panic, Setting, Forced, Bounds }
// the module, not the policy, enforces the bounds and the frequency limit (§3.38 bis): a policy cannot break them

// ---- generation of images (§3.51) ---------------------------------------------------------------
pub struct FrameGenInputs { /* handles only: view_colour, previous_resolved, depth, dilated_motion, facts; creates nothing */ }
impl UpscaleModule { pub fn frame_gen_inputs(&self, view: ViewOutputId) -> Option<FrameGenInputs>; }

pub enum UpscaleError { /* each with its code, upscale.* */ }
```

```rust
// t3dd_upscale_learned — kind = "module", module `upscale_learned`, requires upscale
pub enum LearnedSize { S, M, L }
pub enum MultiplyPath { Matrix, Int8Dot, Plain }
pub struct LearnedWeights { /* bytes read whole, aligned; checked view: header, layers, scales, hash, provenance */ }
pub fn read_weights(bytes: &WeightBytes) -> Result<LearnedWeights, UpscaleError>;     // once, off the image
pub struct LearnedDecider { /* weights per device, chosen path and size */ }          // implements Upscaler with id "learned"
pub struct Calibration { pub path: MultiplyPath, pub size: LearnedSize, pub median_ns: [[u64; 3]; 3] }
```

```rust
// t3dd_upscale_metalfx, t3dd_upscale_dlss, t3dd_upscale_fsr, t3dd_upscale_xess — kind = "module", each requires upscale
pub struct MetalFxUpscaler { /* the bridge handle of t3dd_metal_bridge */ }   // implements Upscaler
// the three others alike, each over its own bridge crate (t3dd_dlss_bridge, t3dd_fsr_bridge, t3dd_xess_bridge)
```

```rust
// t3dd_upscale_train — kind = "tool": never in a game
pub struct DatasetReader { /* sequences of the capture: planes, descriptions */ }
pub struct TrainRun { /* protocol, model size, losses, quantization-aware step, export to the weights format */ }
```

#### Règles de réalisation

Chaque règle porte un identifiant stable `U4.n`, cité par les lots.

**U4.1** **Le `SectionHook` de `Resolve` est unique.** Le module `upscale` enregistre un seul crochet
(`014` `add_section_hook`) ; il appelle `declare` de la méthode effective de la vue. Un module de
fabricant n'enregistre aucun crochet : il s'enregistre comme `Upscaler` auprès de `upscale`.

**U4.2** **`declare` ne crée rien hors du graphe**, sauf l'objet d'un SDK, créé avant, au point de
service, et gardé par l'adaptateur. Un `declare` qui échoue laisse la vue sans `Resolve` pour cette
contribution : `014` compte `render.view_section_failed` ; ce design passe la vue à sa méthode de repli
et redemande la contribution (aucune image sans couleur de vue : `simple` passe toujours).

**U4.3** **`ViewUpscaleFacts` est publié par copie** dans une case par vue, échangée atomiquement au
point de service (`t3dd_collections`, la forme des cases publiées de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). `014` la lit sans
verrou. Aucun `Arc` dans les données du monde (D1) ; la case est de l'infrastructure du module.

**U4.4** **La gigue s'écrit une fois.** Le renderer copie `jitter_px` dans le bloc de caméra ; aucune
autre passe ne la recalcule. Le mode de référence de `014` appelle `JitterPlan::offset` pour ses `N`
échantillons.

**U4.5** **Le biais de détail voyage comme `mip_bias_scale`**, déjà élevé à la puissance : la
bibliothèque de reconstruction ne calcule aucun logarithme.

**U4.6** **Les historiques se déclarent par `history(name, desc, 2)`** dans la contribution de la vue ;
leurs noms sont préfixés `upscale.` ; leur étendue est `Extent::OutputFixed` à la capacité de sortie
(couleur, poids) ou la forme de R-U1 à la capacité de rendu (`nearest_depth`). Aucun historique n'est
une importation (règle 1 de `014` §3.17 : sinon la vue ne s'éteindrait pas).

**U4.7** **Les passes sont `optional`** et prennent l'interrupteur de vue de `014` ; leur repli déclaré
est la sortie gardée de la vue. La passe d'un SDK l'est aussi, mais ne s'éteint pas par le gel
(`admits_freeze` faux).

**U4.8** **Chaque passe déclare tous ses pipelines** (`PassDecl::pipeline`, `012`) : toutes les valeurs
d'axes que la vue peut prendre sans recompiler la contribution (D6, C-3).

**U4.9** **Le compteur de rejet** est un tampon de deux mots par vue, `DeclaredBuffer` à deux cases
(image courante, image d'avant) tournant comme un historique ; la passe lit la case d'avant en tête,
remet la case courante à zéro au premier groupe (ordre garanti par une passe de remise à zéro de
quatre octets, fusionnable par le graphe), et l'additionne.

**U4.10** **`FractionPolicy::step` est pure** (pour `FractionController` comme pour toute politique enregistrée) : aucune horloge lue dedans, aucun réglage lu
dedans ; ce qu'elle lit lui est passé. Elle est donc rejouable et testable sans carte.

**U4.11** **Aucun générique public.** `Upscaler` est un trait objet ; les tableaux de taille fixe de
`EffectiveMethod` évitent un `Vec` dans une valeur lue par les commandes.

**U4.12** **Les codes d'erreur** (`UpscaleError`, `upscale.*`) :

| Code | Quand |
|------|-------|
| `upscale.unknown_view` | une vue inconnue ou d'une génération périmée |
| `upscale.method_unavailable` | méthode demandée refusée ; le corps porte la `MethodRefusal` |
| `upscale.fraction_out_of_bounds` | fraction forcée hors de `[f_min, f_max]` |
| `upscale.vendor_contract_broken` | sortie d'une autre étendue ou d'un autre format, appel du SDK en échec |
| `upscale.weights_invalid` | fichier de poids illisible, version inconnue, forme incohérente |
| `upscale.capture_busy` | une capture de données tourne déjà |
| `upscale.dynamic_blocked` | mode `dynamic` sans mesure de temps ou sans R-U1 ; le corps dit laquelle |
| `upscale.dev_only` | commande de développement appelée dans un build livré |

**Ce que les autres designs appellent.** `014` : `UpscaleModule::view_facts` (avant `PlanImageTask`,
pour le bloc de caméra et l'interrupteur de vue) et le `SectionHook` de la section `Resolve`. `024` :
le transitoire `dilated_motion` (flou de mouvement), l'ancre `before_upscale` (B7), et l'entrée de la
vitesse de la couche transparente (R-OCI-12). `lumiere-indirecte` (P10, reflets d'écran), seul lecteur : la poignée
`previous_resolved` (la passe `shading_rate` de `015` ne lit jamais l'image d'avant). Le
module de T-RND-11 : `frame_gen_inputs`. `niveaux-de-rendu` : le compteur `fraction_pinned_low_ms`
par `upscale.status`.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| résoudre la méthode, la fraction, la gigue, la coupure, le gel de chaque vue | nœud du point de service du module, avant `PlanImageTask` | chaque image demandée | aucune : écrit une copie publiée de `ViewUpscaleFacts` par vue, lue par `014` sans verrou |
| la boucle de résolution dynamique | même nœud | chaque image demandée, si des mesures sont arrivées | aucune ; lit les temps publiés par `presentation` |
| refaire la contribution (changer de méthode, de niveau, de format) | hors de l'image : demande au renderer (`014` §3.9), compilation en fond par le graphe | à un changement de réglage ou de méthode | échange de forme par le graphe |
| lire un fichier de poids | travail de fond du module (`ModuleOpener::spawn_background` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | au chargement, à `upscale.learned.load` | rendu au point de service |
| calibration de l'étage 2 | travail de fond, puis lancements hors de l'image | premier lancement sur un appareil | aucune avec l'image |
| créer, détruire l'objet d'un SDK | point de service, hors de l'image | à la première demande, à `flush`, au budget | aucune |
| `upscale_prepare` | carte, file de calcul si la politique mesurée le dit (`async_candidate`), sinon file principale | section `Resolve`, après `AfterGeometry` ; peut recouvrir `Lighting` à `Translucent` | barrières du graphe |
| `upscale_decide` (étage 2) | carte, file principale | après `upscale_prepare` | barrières du graphe |
| `upscale_accumulate` | carte, file principale | après les deux, et après la couche transparente | barrières du graphe |
| la coupure par la carte | dans `upscale_accumulate`, lecture du compteur de l'image d'avant en tête de passe | chaque image | aucune ; le processeur relit le compteur plus tard (lecture différée de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| écrire la capture de données | travail de fond | à `upscale.dataset.capture` | lectures différées de la carte, jamais attendues |

**L'ordre dans le nœud du point de service**, pour chaque vue, avant `PlanImageTask` :

1. lire les réglages résolus (une copie, aucune recherche par nom : REG-8) ;
2. lire les faits de vue de `014` et les faits de `015` et `024` (gel) ;
3. prendre les mesures de temps arrivées ; faire avancer la boucle (§3.38) ;
4. résoudre la méthode effective (§3.6) ; si elle change, demander la contribution neuve (hors image) ;
5. décider la coupure : demandée, saut de caméra, format, méthode, ressource (§3.15) ;
6. décider le gel ou le réveil (§3.19) ;
7. avancer l'indice de gigue si la vue n'est pas figée ; calculer la gigue et le biais ;
8. publier `ViewUpscaleFacts` ;
9. émettre les événements de l'image (coupure, fraction, gel, réveil, refus) dans la file bornée des
   événements du module ; une file pleine compte les pertes, ne bloque jamais.

**La frise d'une image, sur la carte** (une vue, étage 1, couche transparente présente, calcul
asynchrone retenu par la politique mesurée) :

```text
file principale  [Geometry][AfterGeometry: velocity][Lighting][Atmosphere][Translucent]   [accumulate][Helpers][Export]
file de calcul                                    [prepare]───────────────────────────────┘
                 ▲ fin de la vitesse                        ▲ prepare doit finir avant accumulate
```

Sans calcul asynchrone (repli `main_queue`, le cas par défaut tant que la politique ne mesure pas de
gain : « le calcul asynchrone n'est jamais présumé », `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), `prepare` se place sur la file principale juste avant
`accumulate` ; l'ordre logique ne change pas.

**Aucun fil créé.** Tout passe par l'ordonnanceur et ses travaux de fond. **Aucune attente dans une
image** : aucune lecture de la carte n'est attendue ; aucune compilation dans l'image (C-3) ; aucun
fichier lu dans l'image. **Pipelining** (D3) : la décision du processeur pour l'image N lit les mesures
des images N−2 et avant ; la carte de l'image N lit le compteur de rejet de N−1 sur la carte même.

**Ce qui ne peut pas être parallèle.** L'accumulation de l'image N lit l'historique de N−1 : aucune
superposition de deux images d'une même vue sur la carte (même contrainte que la spec §6). Deux vues
différentes n'ont aucune dépendance entre elles.

## 6. Mémoire

**Sur la carte** : les tables du §3.27 (étage 1) ; pour l'étage 2, le transitoire `upscale.decisions`
(5 octets par pixel de rendu) et les activations des couches (transitoires du graphe, aliasées : à 4K
de sortie et fraction 0,5, la plus grande, à ½ de rendu en taille M, 518 400 × 24 octets en 8 bits
≈ 12,4 Mo ; calcul) ; les poids (moins de 100 Ko en taille L, §3.31, calcul).

**Sur le processeur.**

| Donnée | Taille | Durée de vie | Allocation |
|--------|--------|--------------|------------|
| état de module (`UpscaleModule`) | quelques Ko | celle du module | à l'ouverture |
| état par vue (`ViewUpscaleFacts` publiés, `JitterPlan`, `FractionController`, compteurs) | moins de 1 Ko par vue | celle de la vue | à l'ouverture de la vue, hors de l'image |
| suites de gigue précalculées | `L` max × 8 octets (au plus 1 Ko pour `f = 0,25`, `s = 8` : `L` = 129) | celle de la vue | à l'ouverture et quand `L` max change, hors de l'image |
| poids de l'étage 2 | le fichier, lu entier | celle du module | travail de fond |
| file des mesures arrivées | capacité fixe (`upscale.dynamic.window_images`) | celle de la vue | à l'ouverture |

**Budget d'allocation par image : zéro** sur le chemin de l'image (nœud du point de service compris).
Essai `service_node_allocates_nothing` (sous `allocations_of!`, C-2).

**Quand rien ne change.** Vue figée : aucune passe, aucun octet envoyé, aucune mémoire transitoire
placée pour la vue ; seules les couches gardées des historiques restent (§3.27).

**Mémoire de carte par vue, exemples de calcul** (historique persistant seulement ; une couche
vivante entre deux images) :

| Sortie | Fraction | `accum_color` + `accum_weight` | `nearest_depth` | Total |
|--------|----------|--------------------------------|-----------------|-------|
| 1920 × 1080 | 11/16 (0,6875) | 10,4 Mo | 3,9 Mo | 14,3 Mo |
| 2560 × 1440 | 11/16 | 18,4 Mo | 7,0 Mo | 25,4 Mo |
| 3840 × 2160 | 11/16 | 41,5 Mo | 15,7 Mo | 57,2 Mo |
| 3840 × 2160 | 8/16 (0,5) | 41,5 Mo | 8,3 Mo | 49,8 Mo |
| 7680 × 4320 | 8/16 | 165,9 Mo | 33,2 Mo | 199,1 Mo |

En RGBA16F (niveau « sans plafond »), la colonne `accum_color` double. B17 mesure les octets réels
(`render_graph.stats`, mémoire par ressource) et publie l'écart au calcul.

**Trafic mémoire de l'étage 1, par image** (calcul ; sortie 3840 × 2160, fraction 0,5, couche
transparente présente, lectures en mémoire partagée comptées une fois) :

| Passe | Lu | Écrit | Total |
|-------|----|-------|-------|
| `prepare` (2,07 M pixels de rendu) | profondeur 4, mouvement et delta 6, masques 1, transmittance 2, `nearest_depth` d'avant 4 : 17 o/px → 35 Mo | `dilated_motion` 4, `prep_flags` 2, `nearest_depth` 4 : 10 o/px → 21 Mo | 56 Mo |
| `accumulate` (8,29 M pixels de sortie) | tuile de rendu (couleur 8, drapeaux 2, mouvement 4, sur 2,07 M px) : 29 Mo ; historique de couleur, bicubique : environ 4 o/px utiles (les cinq lectures se recouvrent dans le cache) → 33 Mo ; poids 1 o/px → 8 Mo ; couche transparente sur 2,07 M px : 17 Mo | `accum_color` 4, `accum_weight` 1, `view_colour` 8 : 13 o/px → 108 Mo | 195 Mo |
| **total** | | | **environ 250 Mo par image** |

À 120 images par seconde, cela fait environ 30 Go/s, une part de la bande passante de toute carte de
la gamme visée ; le temps réel se mesure (B2). Ce chiffre est le **plancher** de l'algorithme ; les
caches de la carte le font baisser. L'app de référence lit et écrit en plus un guide, un moiré, une
couverture, des tranches de résurrection et un historique à 200 % au niveau Epic (spec §7) : aucun
chiffre n'est calculé ici pour elle, faute de connaître ses lectures exactes ; B2 compare les temps.

**Ce qui est rendu quand on éteint.**

| Action | Mémoire de carte rendue | Mémoire du processeur rendue | Quand |
|--------|-------------------------|------------------------------|-------|
| `module.disable upscale` | tous les historiques de toutes les vues (le graphe les rend à la recompilation) | états par vue, poids | au point de service suivant, hors de l'image |
| `upscale.method` passe d'un fabricant à `accumulate` | l'objet du SDK (après la dernière image qui l'emploie, quand la carte l'a fini) | l'adaptateur garde son état vide | idem |
| `upscale.vendor.flush` | l'objet du SDK | — | idem |
| une vue se ferme | ses historiques | son état | idem |
| `upscale_learned` éteint | rien sur la carte hors des transitoires ; les poids | les poids | idem |

Essai `everything_is_given_back_when_turned_off` : mémoire de carte et du processeur revenues à leur
valeur d'avant l'ouverture, à la tolérance de mesure près.

**Mémoire de l'objet d'un SDK.** Elle n'entre pas dans ces tables : elle n'est pas au moteur. Elle est
**mesurée et affichée** (§3.45, DEC-331), jamais imposée. Les tables ci-dessus comparent donc notre
accumulateur à l'historique de l'app de référence, pas aux fabricants ; B17 publie les deux mesures
côte à côte quand un fabricant est mesurable sur la machine (MetalFX).
