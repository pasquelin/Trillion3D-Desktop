# Textures virtuelles — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages

Index : [003-textures-virtuelles-sommaire-et-validation.md](003-textures-virtuelles-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune générique dans l'API publique (D14) ; le producteur est un trait objet.

```rust
// crate t3dd_virtual_texture

pub struct VirtualTextureId { pub index: u32, pub generation: u32 }   // generational handle
pub struct ProducerId { pub index: u16, pub generation: u16 }
pub struct VtDescriptorIndex(pub u32);       // index in the resource table of t3dd_gpu; what a material stores

pub enum VtPath { Sparse, Table }             // chosen per format family at start, read by vt.status
pub enum ProducerFamily { Disk, GpuCompute, GpuDraw, Procedural, Written }
pub enum PageState { Absent, Busy, Pending, Ready }

pub struct PageKey { pub texture: VirtualTextureId, pub zone: u32, pub level: u8, pub x: u16, pub y: u16 }
pub struct TexelRect { pub min: [u64; 2], pub max: [u64; 2] }   // whole-surface texels: may exceed one zone

pub struct LayerDesc { pub format: TextureFormat, pub fallback: [f32; 4] }   // TextureFormat: t3dd_gpu
pub struct LevelRange { pub first: u8, pub last: u8, pub producer: ProducerId }
pub struct VtDesc {
    pub size: [u64; 2],                       // texels of level 0
    pub layers: RetainedVec<LayerDesc>,       // 1..=vt.layers.max ; RetainedVec from t3dd_core
    pub page_texels: u32, pub border_texels: u32,   // table path; the sparse path takes the API tile
    pub priority: u8,                         // class 0..=3
    pub adaptive: bool,
    pub producers: RetainedVec<LevelRange>,   // one range or more (§3.12.6)
}

pub struct ProducerDesc {
    pub family: ProducerFamily,
    pub cost_hint_ns_per_page: u64,           // first guess; replaced by the measured mean
    pub refresh_period_ms: Option<u32>,       // animated producer (§3.16)
}

pub trait PageProducer: Send + Sync {
    fn describe(&self) -> ProducerDesc;
    // disk family: the extents to read for a page; never reads itself (017 reads)
    fn extents(&self, _key: PageKey, _out: &mut dyn FnMut(ExtentSpan)) {}
    // GPU families: the program, created at load (C-3), and its bound data
    fn gpu_program(&self) -> Option<ProducerProgram> { None }
    fn page_state(&self, key: PageKey) -> PageState;
}

pub struct VirtualTextures { /* registry, pools, tables, lists: owned by the module */ }
impl VirtualTextures {
    pub fn register_producer(&mut self, producer: Box<dyn PageProducer>) -> Result<ProducerId, VtError>;
    pub fn register(&mut self, desc: &VtDesc) -> Result<VirtualTextureId, VtError>;   // published at its root (§3.18)
    pub fn unregister(&mut self, id: VirtualTextureId);                              // freed after the frames in flight
    pub fn descriptor(&self, id: VirtualTextureId) -> Option<VtDescriptorIndex>;
    pub fn invalidate(&mut self, id: VirtualTextureId, rect: TexelRect, priority: bool);
    pub fn prefetch(&mut self, id: VirtualTextureId, rect: TexelRect, level: u8);
    pub fn status(&self) -> VtStatus;
}

// ECS components declared by this module (§3.12.7)
pub struct VtFootprint { pub texture: VirtualTextureId, pub box_world: OrientedBox }   // OrientedBox: t3dd_math, f64 position
pub enum MainPass { Always, Never, WhenTextureAbsent }
pub struct VtWriter { pub writes_to: SmallList<VirtualTextureId>, pub main_pass: MainPass,
                      pub skip_coarse_levels: u8, pub min_texels: f32, pub write_order: i16 }

pub struct VtStatus { /* per family: path, pool target and used, free list, bias per class, pressure,
                         feedback (on, source, stride, capacity, lost), times of each pass, late pages */ }
pub enum VtError { ModuleAbsent, LayerLimit, FormatNotInFamily, SizeLimit, ProducerUnknown }
```

**Côté programme de la carte** (`shaders/virtual_texture.slang`, une seule fois) :

```slang
float4 vt_sample(VtDescriptor d, uint layer, float2 uv, float2 ddx, float2 ddy);   // material pass (§3.8.1)
float4 vt_sample_level(VtDescriptor d, uint layer, float2 uv, float level);        // compute, vertices, rays
float4 vt_sample_grad(VtDescriptor d, uint layer, float2 uv, float2 ddx, float2 ddy);
float4 vt_sample_world(VtDescriptor d, uint layer, int2 zone_origin, float2 local, float2 ddx, float2 ddy); // §3.4
float4 vt_sample_footprint(VtFootprintGpu f, uint layer, float3 world_rel, float3 ddx, float3 ddy); // §3.12.7: world position -> (zone, u, v)
```

`sample_material_texture` (015) les appelle quand l'indice porte le bit « virtuelle ».

## 5. Modèle d'exécution

| Travail | Où | Quand | Parallèle ? | Attente ? |
|---|---|---|---|---|
| époques, drapeau `feedback_on` | lot de service de 017, nœud `vt_epochs` | chaque point de service | non (quelques comparaisons) | non |
| lecture de l'anneau | nœud `vt_readback` | si une clôture est franchie | non (sondage) | jamais |
| demandes du disque | nœud parallèle `vt_disk_requests`, une tranche par worker | si l'anneau a rendu une liste | oui, par hachage de clé, sans verrou | non |
| `apply` des pages arrivées | nœud exclusif d'installation de 017 | sous `stream.install.budget_fraction` | non (enregistre des copies) | non |
| registre (enregistrer, retirer, propriétés) | commandes en file, appliquées au point de service | à la demande | non | non |
| choix du budget de la carte (`k`) | nœud `vt_epochs` | chaque point de service actif | non | non |
| `vt_produce`, `vt_table_update`, `vt_evict_select`, `vt_compact` | carte, passes du graphe (012) | images actives (§3.19) | sur la carte | non |
| lecture des tuiles, décodage | tâches de fond de 017 | en fond | oui | jamais dans une image |

- **Aucun verrou global** (`VTX-R9`). L'état mutable n'est écrit qu'au point de service. La
  préparation du rendu lit une **copie publiée** du registre (descripteurs, indices), versionnée, sans
  verrou.
- **Pipelining** (D3) : le processeur traite au service de N les demandes écrites par la carte à
  N−1 ; la carte produit à N les pages carte demandées à N−1 ; aucune étape n'attend l'autre.
- **Retrait d'une texture** : différé de `gpu.frames_in_flight` images (010), puis ses tuiles se
  délient (obligation de Metal) et ses pages rejoignent la liste libre.

## 6. Mémoire

| Structure | Forme | Taille | Durée de vie |
|---|---|---|---|
| réserve | blocs de `stream.gpu.heap_block_bytes` (017) ; tas éparse ou atlas placé | cible de 017 | grandit ou rend un bloc au service |
| tables de pages | `R32_UINT` par zone, avec niveaux | 4 o par page × 4/3 | de la création de la zone à son retrait |
| cartes de niveau | `R8_UINT` par zone éparse | 1 o par tuile du niveau 0 × 4/3 | idem |
| indirection de zone | `u32` par zone | 4 o par zone | de la texture |
| marques d'âge | `u32` par page physique ou tuile virtuelle | 4 o par page | de la réserve |
| comptes d'enfants | `u16` par page physique | 2 o par page | de la réserve |
| liste libre | anneau de `u32` sur la carte | 4 o par page de la réserve | de la réserve |
| tampons de demandes (carte, disque) | ajout de 12 o par demande | réservés jusqu'à `vt.feedback.capacity_max_mib` | du module |
| table de hachage de dédoublonnage | 2 × capacité, sur la carte | idem | du module |
| anneau de lecture | `vt.readback.depth` cases : compteurs + liste du disque + retraits du disque | réservé au départ | du module |
| table des pages en vol | `vt.requests.inflight_max` × 32 o | réservée au départ | du module |
| cibles de travail des producteurs, tampon d'encodage | ressources transitoires de 012 | une image | une image |

**Exemple de la règle** (pas une promesse) : une réserve de 512 Mio de pages BC7 de 136 × 136
texels (18 496 o) compte environ 29 000 pages ; ses marques, comptes et liste libre font environ
290 Kio.

**Par image** : aucune allocation (D4) ; listes et tables réservées au départ, gardées d'une image à
l'autre (`VTX-R4`). Essai `vt_service_allocates_nothing` (allocateur qui compte, comme les autres
modules).

**Quand rien ne change** : aucune écriture, aucune copie, aucune passe (§3.19).

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Toutes ces commandes passent par le registre de commandes
(terminal, MCP, UTCP). Les textures se nomment par l'identifiant de leur asset ou par
`VirtualTextureId`.

### 9.1 Lectures d'état

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `vt.status` | — | `VtStatus` : chemin par famille, réserves, cibles, pression, biais par classe, besoin, temps des passes | aucun | non | — |
| `vt.list` | filtre (producteur, classe, zone visible) | textures : taille, zones, pages résidentes, producteur, priorité, chemin | aucun | non | — |
| `vt.get` | texture | descripteur complet, propriétés, état de la racine | aucun | non | — |
| `vt.pool.list` | — | réserves : famille, blocs, pages, libres, racines | aucun | non | — |
| `vt.pool.usage` | réserve | pages par producteur et par texture | aucun | non | — |
| `vt.page.get` | texture, niveau, x, y | état de la page : servie par quel niveau, physique, âge, version | aucun | non | — |
| `vt.stats` | fenêtre en images | compteurs (demandes, perdues, en retard, produites, évincées, sautées) et temps | aucun | non | — |
| `vt.feedback.status` | — | source, pas, capacité, demandes par image, coût | aucun | non | — |
| `vt.producer.list` | — | producteurs : famille, coût moyen par page, pages en cours | aucun | non | — |
| `vt.dump` | format (`text`, `json`) | état entier (textures, zones, réserves, producteurs) | aucun | non | — |

### 9.2 Actions sur les pages et les réserves

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `vt.flush` | `--cold` (vide aussi le cache de fichiers du système, pour un démarrage à froid) | pages rendues | rend toutes les pages non racines au service suivant ; elles se redemandent | non (aucune donnée perdue) | `vt.flushed` |
| `vt.pool.rebuild` | famille | — | rend tous les blocs de la réserve et les reprend ; les racines se relient d'abord | non | `vt.pool_rebuilt` |
| `vt.invalidate` | texture, rectangle, priorité | pages marquées | §3.16 | non | — |
| `vt.prefetch` | texture, rectangle, niveau | pages demandées | classe « préchargement » | non | — |
| `vt.request_for_screen` | texture, taille en pixels à l'écran | pages demandées | demande le niveau qui donne cette taille (interface 016) | non | — |
| `vt.settle` | — | pages restantes | hors temps réel seulement (§3.11.6) | non | — |

### 9.3 Textures et producteurs

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `vt.set` | texture produite, propriété (taille, page, bordure, couches, priorité, adaptative, plages de producteurs), valeur | — | appliqué au service ; une page touchée devient périmée | non | `vt.texture_changed` |
| `vt.bake_low_levels` | texture produite, plage | tâche de 018 | cuit les niveaux grossiers sur disque (§3.12.6) | non | `job.*` |
| `vt.paint` | couche écrite, pinceau (centre, rayon, valeur, couche) | pages touchées | écrit dans la couche (§3.12.5) ; annulable par la transaction de l'éditeur | oui (annulable) | `vt.texture_changed` |
| `vt.capture_next_production` | — | capture | capture de la carte de la prochaine `vt_produce` (010 §3.21) | non | — |
| `vt.footprint.add` | texture produite (taille, page, couches), boîte orientée du monde | emprise | pose une emprise (§3.12.7) ; annulable | non | `vt.footprint_changed` |
| `vt.footprint.fit` | emprise, entité source (terrain ou sélection) | boîte | cale la boîte sur la source, puis sur les primitives qui écrivent ; annulable | non | `vt.footprint_changed` |
| `vt.footprint.set` | emprise, propriété (boîte, texture portée), valeur | — | change l'emprise ; les pages touchées deviennent périmées | non | `vt.footprint_changed` |
| `vt.footprint.list` | — | emprises, boîtes, textures | lecture | non | — |
| `vt.primitive.set` | primitive, option (`writes_to`, `main_pass`, `skip_coarse_levels`, `min_texels`, `write_order`), valeur | — | change les options d'écriture (§3.12.7) ; annulable | non | `vt.texture_changed` |
| `vt.primitive.get` | primitive | options d'écriture | lecture | non | — |

« Texture virtuelle ou non » d'un asset est le réglage de recette `cook.texture.virtual` (018), par
commande de recette : aucun accès réservé à l'éditeur.

### 9.4 Besoin et traces

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `vt.feedback.set` | `enabled`, `source` | — | coupe ou rétablit l'écriture du besoin ; choisit la source | non | — |
| `vt.produce.set` | `enabled` | — | coupe ou rétablit la production sur besoin (isoler un défaut) | non | — |
| `vt.trace.record` | nom | — | enregistre les demandes (§3.11.5) | non | — |
| `vt.trace.stop` | — | fichier de trace | écrit la trace | non | — |
| `vt.trace.replay` | fichier | pages demandées | précharge | non | — |

### 9.5 Vues de diagnostic

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `vt.debug.view` | `off`, `wanted_level`, `served_level`, `late`, `residency`, `borders`, `decode_errors`, `path` | — | surimpression de la vue 3D par 365 ; aucune page réécrite (les bordures se colorent dans la surimpression, pas dans les tuiles) | non | — |

### 9.6 Événements

| Événement | Quand | Charge |
|---|---|---|
| `vt.path_chosen` | au démarrage, par famille | famille, chemin, raison |
| `vt.texture_published` | racine résidente, texture publiée | texture |
| `vt.feedback_saturated` | demandes perdues dans l'image | perdues, capacité, pas |
| `vt.pool_pressure` | biais en hausse ou garde des racines | réserve, cause (`late`, `roots`) |
| `vt.bias_changed` | biais d'une classe changé | classe, biais |
| `vt.produce_failed` | page `Absent`, erreur de décodage | texture, page, cause |
| `vt.page_late` | une fois par seconde au plus | nombre de pages en retard |
| `vt.adaptive_resized` | zone grandie ou réduite | texture, zone, niveaux |
| `vt.footprint_changed` | emprise posée, calée ou changée | emprise, boîte |
| `vt.flushed`, `vt.pool_rebuilt`, `vt.texture_changed` | après l'action | — |

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Groupe des niveaux de rendu : `textures` (369 §3.4). Les
cinq niveaux : `minimal`, `bas`, `moyen`, `haut`, `sans plafond`.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|:---:|---|
| `vt.enabled` | booléen | vrai ; règle (module pris) | — | — | projet | immédiat | — |
| `vt.path` | `auto`, `sparse`, `table` | `auto` ; règle lue sur le matériel et le banc | — | — | plateforme | rechargement | — |
| `vt.zone.max_texels` | entier, puissance de deux | 16 384 ; plus petit côté maximal courant des appareils, à mesurer | 1 024 à 65 536 | texels | plateforme | rechargement | — |
| `vt.layers.max` | entier | 4 ; couches courantes de 015 | 1 à 8 | couches | projet | build | — |
| `vt.table.max_anisotropy` | entier | 4 ; égal à la bordure par défaut | 1 à 16 | — | plateforme | immédiat | 2, 2, 4, 4, 4 |
| `vt.table.fill_max_levels` | entier | 6 ; à mesurer (`prep-vt-production`) | 1 à 12 | niveaux | moteur | immédiat | — |
| `vt.filter.mode` | `trilinear`, `stochastic`, `bilinear` | par niveau | — | — | utilisateur | immédiat | `stochastic`, `stochastic`, `stochastic`, `trilinear`, `trilinear` |
| `vt.filter.trilinear_band` | réel | 0,25 ; à mesurer (`prep-vt-filtrage`, `prep-terrain-matiere`) | 0 à 1 (1 = trilinéaire entier) | niveaux | utilisateur | immédiat | —, —, —, 0,25, 0,25 |
| `vt.filter.capture_exact` | booléen | vrai ; règle | — | — | utilisateur | immédiat | — |
| `vt.feedback.source` | `shader`, `hardware`, `both` | `shader` ; à mesurer (`prep-retroaction`) | — | — | plateforme | immédiat | — |
| `vt.feedback.stride_px` | entier | par niveau ; à mesurer (`prep-retroaction`) | 1 à 32 | pixels | utilisateur | immédiat | 8, 8, 4, 4, 2 |
| `vt.feedback.capacity_fraction` | fraction | 1/8 ; à mesurer | 1/64 à 1 | — | moteur | rechargement | — |
| `vt.feedback.capacity_max_mib` | entier | 16 ; à mesurer | 1 à 256 | Mio | moteur | rechargement | — |
| `vt.feedback.hash_probes` | entier | 16 ; à mesurer | 4 à 64 | sondages | moteur | immédiat | — |
| `vt.feedback.from_rays` | booléen | faux ; règle (§3.8.3) | — | — | utilisateur | immédiat | faux, faux, faux, faux, vrai |
| `vt.feedback.from_dense_geometry` | booléen | faux ; règle (§3.10.4) | — | — | utilisateur | immédiat | faux, faux, faux, faux, faux |
| `vt.feedback.counter_threshold` | entier | 4 ; à mesurer | 1 à 1 024 | défauts de cache | plateforme | immédiat | — |
| `vt.readback.depth` | entier | 3 ; images en vol de 010 | 2 à 8 | cases | moteur | rechargement | — |
| `vt.requests.inflight_max` | entier | 4 096 ; à mesurer | 256 à 65 536 | pages | moteur | rechargement | — |
| `vt.request.max_jump` | entier | 2 ; à mesurer (`prep-vt-reaction`) | 1 à 8 | niveaux | moteur | immédiat | — |
| `vt.prefetch.floor_pages` | entier | 16 ; à mesurer | 1 à 1 024 | pages | moteur | immédiat | — |
| `vt.produce.gpu_budget_fraction` | fraction | par niveau ; forme de 017 | 1/256 à 1/4 | part de la période | utilisateur | immédiat | 1/64, 1/48, 1/32, 1/32, 1/16 |
| `vt.produce.gpu_loading_fraction` | fraction | 1/2 ; forme de 017 | 1/16 à 1 | part de la période | moteur | immédiat | — |
| `vt.produce.cost_smoothing` | réel | 0,1 ; règle | 0,01 à 1 | — | moteur | immédiat | — |
| `vt.encode.quality` | `fast`, `balanced`, `high` | par niveau ; à mesurer (`prep-vt-compression`) | — | — | utilisateur | immédiat | `fast`, `fast`, `balanced`, `balanced`, `high` |
| `vt.pool.max_mib` | entier | 0 = la cible de 017 seule ; règle | 0 à 16 384 (256 atlas de 64 Mio, forme de l'entrée) | Mio | utilisateur | immédiat | 0, 0, 0, 0, 0 |
| `vt.pool.free_reserve_fraction` | fraction | 1/64 ; à mesurer (`prep-vt-eviction`) | 1/1 024 à 1/8 | — | moteur | immédiat | — |
| `vt.evict.min_age_ms` | entier | 250 ; à mesurer | 0 à 10 000 | ms | moteur | immédiat | — |
| `vt.bias.raise_at` | fraction | 0,95 ; à mesurer | 0,5 à 1 | — | moteur | immédiat | — |
| `vt.bias.lower_at` | fraction | 0,80 ; à mesurer | 0,3 à 0,95 | — | moteur | immédiat | — |
| `vt.bias.step_levels` | réel | 0,25 ; règle (pas fin, sans saut) | 0,05 à 1 | niveaux | moteur | immédiat | — |
| `vt.bias.max_levels` | réel | 4 ; règle | 0 à 8 | niveaux | moteur | immédiat | — |
| `vt.bias.hold_ms` | entier | 1 000 ; hystérésis de 017 | 0 à 10 000 | ms | moteur | immédiat | — |
| `vt.bias.roots_guard` | fraction | 0,65 ; à mesurer | 0,3 à 0,95 | — | moteur | immédiat | — |
| `vt.invalidate.max_levels` | entier | 0 = tous les niveaux produits ; règle | 0 à 20 | niveaux | moteur | immédiat | — |
| `vt.invalidate.max_rects` | entier | 64 ; à mesurer | 1 à 4 096 | rectangles | moteur | rechargement | — |
| `vt.invalidate.evict_unseen_ms` | entier | 500 ; à mesurer | 0 à 60 000 | ms | moteur | immédiat | — |
| `vt.adaptive.step_levels` | entier | 2 ; à mesurer (`prep-vt-adaptative`) | 1 à 4 | niveaux | moteur | immédiat | — |
| `vt.adaptive.release_hold_ms` | entier | 5 000 ; à mesurer | 0 à 600 000 | ms | moteur | immédiat | — |
| `vt.adaptive.release_at` | fraction | 0,85 ; à mesurer | 0,5 à 1 | — | moteur | immédiat | — |
| `vt.writer.max_moving` | entier | 64 ; à mesurer (`prep-vt-production`) | 0 à 4 096 | primitives par image | moteur | immédiat | — |
| `vt.settle.max_frames` | entier | 64 ; règle | 1 à 4 096 | images | moteur | immédiat | — |
| `vt.debug.decode_error_color` | couleur | magenta ; règle (visible) | — | sRGB | utilisateur | immédiat | — |
| `vt.priority` | entier, par texture (recette ou `vt.set`) | 1 ; règle | 0 à 3 | classe | scène | immédiat | — |
| `cook.texture.vt_page_texels` | entier, par recette et profil (018) | 128 ; forme publiée | 32 à 512, puissance de deux | texels | projet | build | — |
| `cook.texture.vt_border_texels` | entier, par recette et profil (018) | 4 ; forme publiée | 0 à 16, multiple de 4 | texels | projet | build | — |
| `cook.texture.vt_max_size` | entier, par recette (018) | 2²⁰ ; règle (grille de zones) | 1 024 à 2²⁴ | texels | projet | build | — |

Les trois réglages `cook.texture.vt_*` se déclarent dans 018 (précision `R-VT-2`) ; ce design les
emploie.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|---|---|---|
| forme d'une demande | 3 × `u32` ; index 20 bits, niveau 5, famille 1, génération 6 ; page 16 + 16 | format partagé par le programme de la carte et le processeur ; le changer change le programme (format) |
| forme d'une entrée de table | atlas 8, x 8, y 8, niveau 5, drapeaux 3 | idem ; 256 atlas de 256 × 256 pages couvrent plus que toute réserve visée |
| page physique 0 | « non liée » | invariant INV-1 |
| carte de niveau entière | aucune part fractionnaire | brevet |
| 2¹⁶ pages par axe dans une zone | coordonnée de page sur 16 bits | forme de la demande ; une surface plus grande prend plus de zones |

### Dans l'éditeur

La table « Dans l'éditeur » est dans l'index (§9 de `003-…`).

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Pages de texture** | montrer les pages présentes et en attente | à la demande | personne | oui | tout | spec 031 (issue 331) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textures de peinture par objet** | permettre, choisir taille et compression | non | projet | oui | tout | spec 031 (issue 343) |
| **Textures en pages** | allumer cette technique | non | projet | oui | tout | spec 031 (issue 343) |
| **Taille d'une page** | choisir la taille et son bord | 128 et 4 | projet | oui | tout | spec 031 (issue 343) |
| **Import en pages** | employer les pages pour une grande texture importée | non | projet | oui | tout | spec 031 (issue 343) |
| **Lecture en biais** | choisir la qualité vue de biais | carte | projet | oui | tout | spec 031 (issue 343) |
| **Pages calculées pendant le jeu** | choisir ce qu'elles gardent : couleur, relief, hauteur | couleur et relief | projet | oui | tout | spec 031 (issue 343) |
| **Mémoire des pages** | choisir chaque réserve et sa croissance | auto | projet, plateforme | oui | tout | spec 031 (issue 343) |
| **Textures en pages, valeurs avancées** | choisir réserves, demandes par image et niveau de départ | auto | projet, plateforme | oui | tout | spec 031 (issue 343) |
