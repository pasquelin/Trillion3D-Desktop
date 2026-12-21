# Lumière indirecte — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire (partie 4/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

## 4. API publique

Crate `t3dd_indirect`. Esquisse ; les noms sont ceux du code. Aucun générique dans l'API publique.

```rust
// ---- components (ECS data, posed by component.set, animatable by 367 tracks where marked) -------

#[derive(Component, Reflect)]                                   // module indirect_probes
pub struct LightProbeVolume {
    pub half_extent_m: Vec3, pub spacing_m: f32, pub priority: i32, pub fade_m: f32,
    pub mode: ProbeMode, pub capture_size: Option<u16>,          // None: indirect.probes.capture_size
    pub baked: Option<AssetRef>,                                 // the bricks written by indirect.bake
}
pub enum ProbeMode { Dynamic, Captured, Baked }

#[derive(Component, Reflect)]                                   // module indirect_reflections
pub struct ReflectionProbe {
    pub influence: ProbeShape, pub parallax: Option<ProbeShape>, pub size_px: u16,
    pub mode: ProbeMode, pub priority: i32, pub fade_m: f32, pub baked: Option<AssetRef>,
}
pub enum ProbeShape { Sphere { radius_m: f32 }, Box { half_extent_m: Vec3 } }

#[derive(Component, Reflect, Animatable)]                       // module indirect_planar
pub struct PlanarReflector {
    pub half_size_m: Vec2, pub method: PlanarMethod, pub distance_fade_m: [f32; 2],
    pub angle_fade_deg: [f32; 2], pub normal_distortion: f32, pub resolution_fraction: f32,
}
pub enum PlanarMethod { Projected, MirrorView }

#[derive(Component, Reflect)]                                   // module indirect_body_occlusion
pub struct BodyOccluders { pub shapes: Vec<BodyShape> }          // bounded by indirect.body.max_shapes, filled off the image
pub struct BodyShape { pub bone: BoneIndex, pub kind: BodyShapeKind, pub offset_m: Vec3 }
pub enum BodyShapeKind { Sphere { radius_m: f32 }, Capsule { radius_m: f32, half_length_m: f32 } }

// ---- the module ---------------------------------------------------------------------------------

pub struct IndirectModule { /* pools, cascade sets, plans, budget state, versions */ }
impl IndirectModule {
    pub fn status(&self) -> IndirectStatus;                      // indirect.status
    pub fn cost(&self) -> IndirectCost;                          // indirect.cost (timestamps of N-2)
    pub fn request_recapture(&mut self, scope: RecaptureScope) -> CaptureTicket;
    pub fn debug_view(&mut self, view: ViewOutputId, mode: IndirectDebugView) -> Result<(), IndirectError>;
}
pub struct IndirectProvider { /* implements t3dd_lighting::AmbientProvider (015 §4) */ }
pub enum RecaptureScope { All, Volume(Entity), Probe(Entity), Box { centre: DVec3, half_extent_m: Vec3 } }

pub struct IndirectStatus { pub terms: [TermStatus; TERM_COUNT], pub provider_version: u64, pub notes: NoteList }
pub struct TermStatus { pub wanted: u8, pub effective: u8, pub lowered_by: LoweredBy, pub refused: Option<CapabilityRef> }
pub enum LoweredBy { Nothing, Zone(Entity), Budget { step: u8 }, Device(CapabilityRef) }

// ---- the bake tool (module indirect_bake, editor and headless process only) -------------------

pub struct BakeRequest { pub volumes: BakeScope, pub settings_profile: Option<NameKey> }
pub enum BakeScope { World, Cell(CellId), Volume(Entity) }
pub struct BakeJob { /* handle; progress by indirect.bake.status, events indirect.bake_progress / bake_done */ }

pub enum IndirectError { /* each with its code, indirect.* */ }
```

**Bibliothèque Slang publique** (une seule écriture, importée par qui en a besoin) :

| Bibliothèque | Ce qu'elle donne | Qui l'importe |
|--------------|------------------|---------------|
| `shaders/indirect.slang` | `IndirectQuery`, `IndirectSample`, `indirect_light`, `indirect_volume_irradiance`, et leur variante neutre (zéro) | `015` (`shade`), `024` (translucide, brouillard), `026` (particules) |
| `shaders/body_direct_shadow.slang` | `body_direct_shadow(position, light, cone)` et sa variante neutre (1) | `024` (`shadow_visibility`, R-LI-13) |
| `shaders/baked_shadows.slang` | lecture de l'ombre figée d'une lumière fixe, variante neutre (aucune carte) | `024` (méthode fournie, R-LI-12) |

`AmbientProvider`, `SurfaceNeed`, `LightingModule` viennent de `015` ; `SkyAmbientOutputs` et
`ShadowQuery` de `024` ; `ViewOutputId`, `SectionHook`, `ViewFacts` de `012` et `014` ; `AssetRef`,
`Component`, `Reflect` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; `BoneIndex` de `019` ; `CapabilityRef` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`. `t3dd_indirect`
dépend de `t3dd_lighting`, `t3dd_sky`, `t3dd_shadows`, `t3dd_upscale` (types seulement) ; aucune de
ces crates ne dépend de lui : aucun cycle.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| extraction des composants, grille des versions de géométrie | systèmes du module, workers de la piste, par blocs | publication du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | canaux du module, une valeur par ligne ; aucun verrou |
| planification : sondes à capturer, à rallumer, à réveiller ; budget | nœud du point de service, une tâche courte | chaque image où une version a bougé | lit les faits de N−1 et les temps de N−2 ; aucune attente |
| captures, rallumages, filtrage | carte, section `Scene` ; file asynchrone si le graphe la choisit | sous budget | barrières du graphe |
| occlusion, reflets d'écran, plans projetés | carte, section `AfterGeometry` | si la vue bouge ou n'a pas convergé | idem |
| lecture | dans `shade` de `015` | chaque pixel éclairé | aucune |
| bits de lecture des sondes | écrits par la carte à l'image N, lus par la planification à N+1 par une copie asynchrone, jamais attendue | chaque image | `012` (lecture différée) |
| précalcul | tâche de fond de l'éditeur sous budget, ou processus sans fenêtre | à la commande | indépendant de l'image |
| chargement des briques | I/O asynchrone, avec la cellule du monde | streaming de P6 | porte de chargement (`328`) |

**Ce qui ne peut pas être parallèle.** Le rallumage d'une sonde lit la couche d'avant de la réserve :
deux rallumages d'une même image ne dépendent jamais l'un de l'autre. Les reflets d'écran dépendent de
l'image d'avant (INV-6 gardé, voulu).

## 6. Mémoire

Valeurs au niveau moyen, calculées (B-li-2 et B-li-7 publient la mesure) :

| Ressource | Forme | Taille |
|-----------|-------|--------|
| irradiance des sondes, deux couches | ZH3, demi-flottants, 32 octets par sonde et par couche | 5 cascades × 4 000 sondes × 64 o ≈ 1,3 Mo |
| visibilité | 8² × 2 demi-flottants | 20 000 × 256 o ≈ 5,1 Mo |
| état des sondes (décalage, drapeaux, versions, cône du ciel) | 16 octets | 0,3 Mo |
| réserve des captures | 12² × 12 o par sonde | `indirect.probes.capture_cache_mib` (défaut 48 Mio : 20 000 sondes et une marge de 40 %) |
| sondes de reflets | pages R11G11B10 avec niveaux ; captures 12 o par texel si rallumables | `indirect.reflections.pool_mib` (défaut 64 Mio) |
| occlusion d'écran | demi-résolution : 8 + 16 + 32 bits par pixel, historique deux couches | 1440p : ≈ 7 Mo |
| reflets d'écran | demi-résolution RGBA16F, historique deux couches | 1440p : ≈ 15 Mo |
| briques précalculées | par cellule chargée | `indirect.bake.memory_mib` (défaut 64 Mio) |

**Allocations.** Toutes les réserves se dimensionnent au chargement et grandissent hors de l'image ;
zéro allocation par image sur le processeur (`indirect_service_allocates_nothing`). Les listes de
travail par image vivent dans l'arène de l'image. Aucune réserve n'est par objet mobile.

**Quand rien ne change.** Aucune écriture de la carte ; les réserves gardent leur contenu ; la mémoire
ne bouge pas.
