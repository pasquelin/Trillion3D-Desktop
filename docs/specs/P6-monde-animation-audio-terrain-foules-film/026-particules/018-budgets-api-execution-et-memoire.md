# Particules — 3.46 à 3.51 Budgets, niveaux et mise à l'échelle ; 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire (partie 7/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.46 Le budget en millisecondes, sur le processeur et sur la carte

DEC-297 (2) : budget actif par défaut, mesuré en millisecondes sur le processeur et sur la carte,
dégradation progressive. T-EFX-24 : temps de la carte mesuré par horodatage, jamais un nombre de
particules. EX-8 : dégrader naissances, fréquence, lumières, avant de couper. Unreal : budget global
éteint par défaut, qui ne regarde que le fil de jeu et le fil de rendu (PTC-F6, `001` §15).

**Deux budgets, chacun déjà nommé dans le dépôt :**

| Budget | Réglage | Défaut | Mesure |
|--------|---------|--------|--------|
| processeur | `frame.family.effects_sim.budget_permille` (déclaré par `frame` ; ce design donne le défaut par `KeyDefault`) | 80 ‰ de la période de l'image, à mesurer | durée des nœuds de la famille `effects_sim`, relevée par l'ordonnanceur |
| carte | `effects.gpu_budget_permille` (famille réservée de `reglages`) | 150 ‰ de la période, par profil de plateforme, à mesurer | portées de temps de `010` §3.21 autour de chaque passe de ce design, par sortie |

À 120 images par seconde, 150 ‰ font 1,25 ms. Les défauts sont **à trancher par la mesure**
(`prep-budget-effets` : stabilité du temps d'image, nombre de bascules, sur la scène d'essai des effets),
avec la règle de DEC-223 : défaut posé, banc nommé, règle écrite.

**Le coût d'une instance.** Les passes sont par famille, pour toutes les instances : le temps d'une
passe se répartit entre les instances au prorata de leurs tranches traitées (simulation) ou de leurs
pixels estimés (dessin, §3.32). C'est une estimation, publiée comme telle. Le coût exact par instance
s'obtient en diagnostic (`effects.cost.read { exact: true }`), qui isole l'instance dans un lancement à
part pendant une image : jamais en jeu livré.

**L'usage lissé.** `usage = max(mesure de l'image, usage précédent × e^(−Δt/τ))` : il monte tout de
suite et descend avec la constante `effects.budget.decay_ms` (500 ms, à mesurer). Le retard de la mesure
de la carte (`L` images, §3.18) est connu ; l'usage prévu de l'image courante ajoute le coût estimé des
instances nées depuis.

**Le régulateur, au point de service.** Si `usage > budget`, il descend d'un niveau (§3.47) les
instances de plus faible **valeur** (importance divisée par coût), au plus
`effects.budget.max_changes_per_image` (8) par image, jusqu'à ce que le coût prévu passe sous le budget.
Il remonte une instance seulement quand `usage < effects.budget.recover_ratio × budget` (0,85) depuis
`effects.lod.up_delay_ms` (500 ms) : la bande évite le va-et-vient. L'**importance** est l'aire à l'écran
(somme sur les vues) × le poids du profil (§3.48) × `effects.budget.owner_weight` (4) pour un effet
attaché au joueur local.

### 3.46 bis Le régulateur pas à pas

Au point de service de l'image `k`, sur un worker du lot de service, sans allocation :

1. lire les temps de l'image `k − L` (portées de temps de la carte, durée des nœuds `effects_sim`) ;
2. calculer l'usage lissé de chaque côté, puis l'usage prévu : usage lissé, plus le coût estimé des
   instances nées depuis `k − L`, moins celui des instances finies ;
3. si l'usage prévu dépasse le budget sur un côté : trier les instances **actives de ce côté** par
   valeur croissante (tri partiel des `effects.budget.max_changes_per_image` premières, dans un tableau
   réservé au chargement) ; descendre chacune d'un niveau ; retirer son gain estimé du prévu ; s'arrêter
   sous le budget ou au plafond de changements ;
4. sinon, si l'usage lissé est sous `recover_ratio × budget` depuis `up_delay_ms` : remonter d'un niveau
   les instances de plus forte valeur, une à la fois, au plus le plafond de changements ;
5. écrire les niveaux dans les fiches d'instance (envoyées seulement si elles changent) ;
6. publier l'usage, le budget, les changements (`effects.budget.status`).

**Gain estimé d'une descente** : niveau 0 vers 1, la moitié du coût de simulation et de dessin de
l'instance ; 1 vers 2, les trois quarts du coût de dessin restant ; 2 vers 3, tout le coût moins celui
d'une planche ; vers le sommeil, tout. Les rapports sont des estimations, recalées par la mesure des
images suivantes ; **à mesurer** par `prep-budget-effets`.

**Exemple** (calcul, valeurs d'essai) : à 120 images par seconde, budget de la carte 1,25 ms ; une
explosion coûte 0,9 ms, la fumée de fond 0,6 ms. Usage prévu 1,5 ms. La fumée de fond a la plus faible
valeur (petite à l'écran) : elle passe au niveau 1 (gain estimé 0,3 ms). Prévu 1,2 ms : le régulateur
s'arrête. Deux images plus tard, la mesure confirme 1,18 ms. L'explosion reste entière.

**Ce que le régulateur ne fait jamais** : couper un effet sans le dire ; descendre un effet épinglé par
`effects.lod.force` ; changer un effet en film (`lockstep`), où le niveau est fixé par la commande et les
réglages, pour que le rendu image par image ne dépende pas de la machine.

## 3.47 L'échelle de dégradation : quatre niveaux, puis le sommeil

DEC-202 : quatre niveaux de détail par défaut, réglables (plein, demi-débit, demi-résolution, planche).
DEC-297 : naissances, fréquence, lumières avant de couper. Les deux s'accordent ainsi :

| Niveau | Nom | Ce qui change | Ce que voit la personne |
|:---:|-----|---------------|-------------------------|
| 0 | `full` | rien | l'effet entier |
| 1 | `half_rate` | naissances × `effects.lod.l1_birth_ratio` (0,5) par éclaircie déterministe ; simulation à demi-cadence (§3.16) ; lumières de l'effet seulement en grappes (§3.35) ; éclairage par particule une image sur deux | moins de particules, même forme |
| 2 | `half_res` | niveau 1, plus : dessin dans la couche à demi-définition (§3.32) ; éclairage une image sur quatre ; grilles : le niveau 0 n'est plus simulé, le niveau 1 tient la place | un effet un peu plus doux |
| 3 | `flipbook` | l'effet est remplacé par sa planche cuite ou son cache (§3.37), s'il en déclare ; sinon il reste au niveau 2 | une planche à la place de la simulation |
| — | sommeil | la réaction du profil (§3.48) | l'effet s'arrête, dit |

**L'éclaircie déterministe.** Une naissance est gardée si `unit(draw(graine, indice, K_THIN)) <
rapport` : les mêmes naissances restent d'une exécution à l'autre, et l'effet garde sa répartition
(aucune naissance « une sur deux » qui ferait des rangées). `K_THIN` est un rang de tirage réservé.

**Le choix du niveau** se fait par deux règles, le plus haut l'emporte :

1. **la taille à l'écran**, par les seuils du profil (`lod_screen_px` : sous 64, 16, 4 pixels de côté
   pour les niveaux 1, 2, 3, à mesurer), avec une hystérésis de `effects.lod.screen_hysteresis_permille`
   (200 ‰) ;
2. **le budget** (§3.46).

Le niveau se lit par `effects.get` et se force par `effects.lod.force` (essai, film, agent). Chaque
changement émet `effects.budget_degraded { instance, from, to, reason }`. Les quatre niveaux et leurs
valeurs sont des réglages par niveau de rendu (partie 019) : un projet peut en retirer un.

**Comparaison.** Unreal offre un échelonnement des naissances par émetteur et des niveaux de qualité par
plateforme, mais le moteur ne l'applique pas lui-même : ce sont les modules qui le lisent (`001` §16),
et rien n'agit sans configuration (PTC-F6). Trillion3D multiplie le débit par une part par niveau, 1
partout par défaut (`006` §5.2). Ici, la dégradation est automatique et mesurée.

## 3.48 Les profils de mise à l'échelle

EX-10 : un effet sans réglage a un profil par défaut raisonnable. Unreal : aucun type d'effet par défaut,
vérification à la naissance seulement, 50 instances mises à jour par image au plus (`001` §4 flux C).

**Un profil** (`ScalingProfile`, asset de type `effect_scaling`) :

| Champ | Défaut du profil `default` | Sens |
|-------|----------------------------|------|
| `max_distance_m` | aucune | distance au-delà de laquelle l'effet dort |
| `min_screen_px` | 2 | taille à l'écran sous laquelle il dort |
| `hidden_reaction` | `drain` pour un effet de durée finie, `release` pour un effet en boucle | réaction quand il est hors de vue ou trop petit |
| `hidden_delay_ms` | 250 | temps hors de vue avant la réaction |
| `max_instances` | 256 | instances vivantes de ce profil |
| `instance_overflow` | `evict_least_important` | quand le plafond est atteint : refuser la neuve, ou endormir la moins importante |
| `weight` | 1 | poids d'importance |
| `lod_screen_px` | 64, 16, 4 | seuils des niveaux 1, 2, 3 |
| `background` | faux | effet de fond (§3.20) |
| `simulate_hidden` | faux | simuler même hors de vue (une fumée dont la forme doit rester juste au retour) |

Les valeurs du profil `default` sont **à mesurer** sur la scène d'essai des effets ; aucune ne vient de
l'app de référence ni de la part de Trillion3D d'origine tierce (`007` §9.2 : durée hors vue de 1 s,
réaction par défaut).

**Les trois réactions** (proposition EX-12 de Trillion3D, nos noms) :

| Réaction | Hors de vue | Retour en vue |
|----------|-------------|---------------|
| `drain` | plus de naissance ; les vivantes finissent leur vie, simulées au niveau 1, non dessinées | reprend l'émission |
| `release` | particules effacées, pages rendues à la réserve, aucune émission | repart de son début, préchauffage compris |
| `freeze` | état gardé, aucune simulation, aucun dessin | repart tel quel |

**La vérification se fait sur la carte, à chaque image.** `effects_render_prep` teste chaque instance
contre les vues (tronc, distance, taille projetée) par sa boîte exacte du pas (§3.18). Une instance
invisible dont le profil dit `freeze` ou `release`, ou `drain` sans vivantes, ne simule pas **dans la
même image** : son compte de tranches dans les arguments indirects est nul. Le processeur apprend la
visibilité `L` images plus tard pour ses propres décisions (réaction, naissance, budget). Aucune limite
de 50 instances par image.

### 3.48 bis Des profils d'exemple

Livrés avec le module, comme assets ordinaires ; un projet les copie.

| Profil | Pour | Champs qui changent du `default` |
|--------|------|----------------------------------|
| `impact` | étincelles, poussière d'impact, effets courts et fréquents | `max_instances` 512 ; `instance_overflow = evict_least_important` ; `hidden_reaction = drain` ; `lod_screen_px` 32, 8, 2 |
| `ambient` | poussière d'ambiance, insectes, braises de fond | `background = vrai` ; `hidden_reaction = release` ; `weight` 0,5 |
| `hero` | explosion scénarisée, feu principal | `weight` 4 ; `simulate_hidden = vrai` ; `max_instances` 16 ; `hidden_reaction = freeze` |
| `weather` | pluie et neige proches | `hidden_reaction = drain` ; jamais au niveau 3 (aucune planche n'imite une pluie proche) |
| `film` | rendu image par image | budget ignoré ; niveau 0 forcé ; `simulate_hidden = vrai` |

### 3.48 ter La visibilité par la carte, en détail

`effects_render_prep` lit, pour chaque instance non déclarée : sa boîte du pas (exacte), les troncs et
les places des vues de la sortie (`ViewResources` de `014`), le profil. Il écrit, par instance, un mot :
visible dans au moins une vue, taille projetée maximale (pixels), aire estimée en écrans (§3.32),
distance minimale. Ce mot sert dans la même image à :

- mettre à zéro les tranches d'une instance qui ne doit pas simuler (arguments indirects) ;
- choisir le chemin de rendu (§3.32) ;
- nourrir l'importance du régulateur, lue `L` images plus tard par le processeur.

Coût : un test de boîte contre six plans par vue et par instance, quelques microsecondes pour 16 384
instances (estimation, **à mesurer** dans `bench/particules`).

**Ne pas démarrer ce qui sera coupé** (EX-10). À la naissance, le processeur teste l'instance contre les
vues de l'image d'avant (boîte analytique, ou boîte de naissance). Si elle est invisible et que la
réaction n'est pas `simulate_hidden`, elle naît **déclarée** : aucune page, aucune fiche ; elle se réveille
selon sa réaction.

## 3.49 Hors champ, immobile, figé : ce qui ne coûte rien

EX-9, D16, C-5. Chaque cas, et ce qu'il coûte :

| Cas | Processeur | Carte |
|-----|------------|-------|
| aucune instance | rien : le module ne déclare aucune passe ; aucun système n'a de travail | rien |
| instance déclarée (née invisible, endormie `release`) | une ligne lue par le test de réveil, à chaque image | rien |
| instance finie, en attente de rendre ses pages | rien après le point de service suivant | rien |
| émetteur sans état visible, temps qui passe | rien par particule | dessin seulement |
| émetteur sans état, jeu en pause | rien | rien si les faits de la vue n'ont pas bougé |
| instance `freeze` ou en pause | rien | aucune simulation ; dessin seulement si la vue change |
| vue immobile, effets en pause | rien | aucune passe de ce design (`effects_version` inchangé, `014` §3.17) |

**Essais** : `still_effect_submits_nothing` (aucune passe soumise sur 600 images d'une scène d'effets en
pause, caméra fixe) ; `absent_module_costs_nothing` ; `declared_instance_holds_no_page` ; C-5 relevé
par `bench/particules` (scène immobile avec 1 000 instances).

## 3.50 Les plafonds, toujours dits

EX-23 et T-NON-40 : un plafond atteint n'est jamais silencieux. Unreal tronque les naissances processeur
sans rien dire jusqu'à son plafond d'allocation, ignore les retours en surplus, jette des sons (INV-3,
CL-10, CL-11).

| Plafond | Ce qui arrive | Compte (dans `effects.status` et `effects.get`) | Événement (au plus un par instance et par seconde) |
|---------|---------------|--------------------------------------------------|-----------------------------------------------------|
| capacité d'un émetteur | naissance refusée | `dropped_births` | `effects.capacity_reached` |
| réserve des particules | instance refusée ou moins importante endormie (profil) | `pool_refused` | `effects.pool_full` |
| instances d'un profil | même chose | `profile_refused` | `effects.profile_full` |
| liste d'événements | événement perdu | `dropped_events` | `effects.events_dropped` |
| anneau de retour | élément perdu | `feedback_lost` | `effects.feedback_lost` |
| sons par image | demande perdue | `sounds_dropped` | `effects.sounds_dropped` |
| lumières de particules | candidate perdue après fusion | `lights_dropped` | `effects.lights_dropped` |
| décalcomanies passagères | la plus vieille remplacée | `decals_replaced` | — (comportement voulu, compté) |
| briques de grille | panache tronqué | `grid_bricks_refused` | `effects.grid_truncated` |
| pas d'effet par image | temps abandonné | `time_dropped_ms` | celui de `frame` |
| collision sans source | `Unknown` | `collision_unknown` | — (compté) |
| plafond de la plateforme | refus à la compilation | — | `effects.capacity_over_platform` (validation) |

Le panneau de l'éditeur montre chaque compte non nul en couleur d'avertissement, avec sa raison.

## 3.51 Pas de réserve de composants

Q-15 de la spec : « une réserve de composants est-elle utile quand les effets sont des données dans un
monde d'entités ? » **Non.**

- **Un effet est une entité** à composant `effects.instance` (`ecs` §3.22.5) plus une plage de pages de la
  réserve. Le créer coûte une commande différée de l'ECS (appliquée par lots au point de service,
  `07-conventions-rust.md`) et une prise de pages en `O(log pages)`. Rien n'est détruit en jeu : les pages
  reviennent à la réserve, l'entité est rendue à l'ECS comme toute entité.
- **Un effet court et fréquent** (impact, étincelle de tir) se lance par l'événement de présentation daté :
  le module crée ses instances par lots, au point de service. Unreal garde des composants invisibles
  180 s et les nettoie toutes les 30 s (`001` §7) : ici, aucune mémoire n'est gardée pour rien.
- **Un composant par particule** (rendeur de composants d'Unreal, 15 par émetteur, CL-22) n'existe pas :
  le jeu lit les retours (§3.23) et crée lui-même les entités qu'il veut, sous son autorité.
- **Mesure** : `bench/particules`, série « impacts » : 1 000 effets courts par seconde ; temps processeur
  par création, aucune allocation (`effects_spawn_allocates_nothing`).

### 3.51 bis Essais de cette partie

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `budget_is_on_by_default` | un projet neuf a les deux budgets actifs ; aucun réglage à poser |
| `budget_degrades_before_cutting` | sous une charge qui double, les instances passent par les niveaux 1, 2, 3 avant le sommeil, et chaque passage est dit |
| `budget_never_oscillates` | sous une charge constante juste au budget, au plus deux changements par seconde (bande de `recover_ratio`) |
| `thinning_is_deterministic` | au niveau 1, les naissances gardées sont les mêmes d'une exécution à l'autre |
| `film_ignores_budget` | en `lockstep`, aucun changement de niveau sans commande |
| `default_profile_culls_hidden_effect` | une instance du profil `default` hors de vue réagit après `hidden_delay_ms` et le dit |
| `hidden_instance_simulates_nothing_same_image` | une instance `freeze` hors de vue a zéro tranche lancée dans la même image (lecture des arguments en essai) |
| `declared_instance_holds_no_page` | une instance née hors de vue ne prend aucune page |
| `still_effect_submits_nothing` | §3.49 |
| `every_cap_is_said` | chaque ligne de la table du §3.50 est provoquée, comptée, et son événement émis |
| `owner_weight_keeps_player_effect` | sous charge, l'effet du joueur local descend après les autres de même taille |

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique dans une API publique entre crates
(D14) : types concrets, traits objets aux frontières froides. Les erreurs portent un code stable
`effects.*` (PIL-6).

### 4.1 `t3dd_effects_lang` (couche 3, bibliothèque)

```text
// authoring model (§3.7, §3.8), reflected
#[derive(Reflect)] pub struct EffectDoc { pub params: Vec<ParamDecl>, pub emitters: Vec<EmitterDoc>,
                                          pub scaling: Option<AssetRef>, pub fallbacks: FallbackRefs }
#[derive(Reflect)] pub struct EmitterDoc { pub name: NameKey, pub modules: Vec<ModuleDoc>, pub renderers: Vec<RendererDoc>,
                                           pub events: Vec<EventDecl>, pub capacity: CapacityRule, pub feedback: FeedbackDecl }
#[derive(Reflect)] pub struct ModuleDoc { pub kind: ModuleKind, pub enabled: bool, pub fields: Vec<FieldValue> }
// author stages (§3.10 bis): data, compiled to tables, played by the fixed kernels effects_stage and effects_neighbor_build
#[derive(Reflect)] pub struct StageDoc { pub name: NameKey, pub domain: StageDomain, pub place: StagePlace, pub iterations: u8,
                                        pub body: Vec<StageAssign>, pub neighbor_radius_m: Option<f32> }
pub enum StageDomain { Particles, Grid2d(AuthorGridDecl), Grid3d(AuthorGridDecl) }
pub struct AuthorGridDecl { pub cells: [u16; 3], pub cell_m: f32, pub channels: Vec<GridChannelDecl>, pub follow_anchor: bool }
pub enum StagePlace { BeforeForces, AfterIntegrate }
pub struct StageAssign { pub target: StageTarget, pub value: ExprDoc }   // target: particle attribute or grid channel
// EmitterDoc gains `pub stages: Vec<StageDoc>` (at most effects.stages.max_per_emitter)
pub enum ModuleKind { /* §3.8 table: SteadyRate, RateCurve, Burst, DistanceRate, OnEventSpawn, AtPoint, InBox, ..., Distortion */ }
pub enum FieldValue { Const(f32x4), Range(f32x4, f32x4), Curve(SceneCurveRef), Expr(ExprDoc) }
// SceneCurveRef: a keyed curve of t3dd_scene (DEC-349), evaluated by t3dd_scene::evaluate_curve; no curve type here
pub enum CapacityRule { Computed, Fixed(u32) }

// compilation (§3.9)
pub struct CompileTarget { pub platform_caps: PlatformCaps, pub layout_policy: LayoutPolicy, pub hot_stacks: Vec<StackKey> }
pub fn compile(doc: &EffectDoc, target: &CompileTarget) -> Result<(CompiledEffect, CompileReport), EffectLangError>;
pub fn validate(doc: &EffectDoc, target: &CompileTarget) -> ValidationReport;
pub struct CompiledEffect { /* rkyv: header (EFFECT_FORMAT_VERSION, doc hash), per-emitter tables */ }
pub struct CompileReport { pub emitters: Vec<EmitterReport> }   // layout, capacity, reach kind, stateless?, table bytes, folded ops
pub enum StateLayout { Stateless, Minimal, Standard, Wide }
pub enum ReachKind { Analytic { half_extent_m: [f32; 3] }, Measured }

// the one instruction set and the reference interpreter (§3.9, §3.19); transcendentals and draws come from t3dd_math
pub mod isa { pub struct Op(u32); pub const EXPR_STACK_DEPTH: usize = 8; /* opcode table */ }
pub struct EffectStepInput { pub step: u64, pub dt: f32, pub time: f64, pub emitter_prev: PlacementF32, pub emitter_now: PlacementF32 }
pub struct Slice<'a> { /* 64 places, word planes of the layout */ }
pub fn run_slice(effect: &CompiledEffect, emitter: u16, slice: &mut Slice<'_>, input: &EffectStepInput, out: &mut SliceOut);
pub fn run_reference(effect: &CompiledEffect, emitter: u16, state: &mut ReferenceState, input: &EffectStepInput);
pub enum EffectLangError { /* one per validation code of §3.12, with its path in the document */ }
```

### 4.2 `t3dd_effects` (couche 4, module `effects`)

```text
pub struct EffectsModule { /* per world: instance table, page allocators per device, spawn planner, budget regulator,
                              played-key ledger, feedback reader; installed by the module host (core) */ }

// the ECS side: the component of ecs §3.22.5 is reused; this design adds its runtime-only companions
#[derive(Component, Reflect)] pub struct EffectParams { /* overrides by name, versioned */ }
#[derive(Component, Reflect)] pub struct EffectOwner { pub entity: EntityRef }      // optional: attach to an entity
// no collider component: the scene colliders are physics.effects_colliders of 027 (§3.24); these shapes live inside an effect asset only
pub enum EffectShape { Plane { normal: [f32; 3], offset_m: f32 }, Box { half_m: [f32; 3] }, Sphere { radius_m: f32 },
                         Capsule { radius_m: f32, half_height_m: f32 } }

// identities
define_handle! { pub struct InstanceId; }          // generational; stale ids refused (effects.unknown_instance)
pub struct EffectSlot(u32);                         // place in the GPU instance records; u32::MAX = declared, no pages (not t3dd_renderer::InstanceSlot)

// commands of §9 call these; systems call them by deferred commands
impl EffectsModule {
    pub fn spawn(&mut self, req: &SpawnRequest) -> Result<InstanceId, EffectsError>;        // at the service point
    pub fn stop(&mut self, id: InstanceId, mode: StopMode) -> Result<(), EffectsError>;     // Finish | Clear
    pub fn set_param(&mut self, id: InstanceId, name: NameKey, value: ParamValue) -> Result<(), EffectsError>;
    pub fn burst(&mut self, id: InstanceId, emitter: Option<u16>, count: u32) -> Result<(), EffectsError>;
    pub fn advance(&mut self, id: InstanceId, seconds: f64) -> Result<(), EffectsError>;
    pub fn restart(&mut self, id: InstanceId) -> Result<(), EffectsError>;
    pub fn status(&self) -> EffectsStatus;
    pub fn instance(&self, id: InstanceId) -> Result<InstanceStatus, EffectsError>;
}
pub struct SpawnRequest { pub asset: AssetHandle, pub at: WorldPlacement, pub seed: Option<u64>, pub params: ParamSet,
                          pub owner: Option<EntityRef>, pub key: Option<PresentationKey> }   // key: ecs §3.22.5, replay-safe
pub struct InstanceStatus { pub state: InstanceState, pub alive_upper: u32, pub alive_exact: Option<(u32, u8 /* lag images */)>,
                            pub bounds: (WorldAabb, BoundsKind), pub level: LodLevel, pub cost: CostEstimate, pub counters: Counters }
pub enum InstanceState { Declared, Warming, Active, Draining, Frozen, Finished }
pub enum LodLevel { Full, HalfRate, HalfRes, Flipbook, Asleep }

// events to the game (§3.23), read through a world query or PIL-12 subscriptions
#[derive(Event)] pub struct EffectEvent { pub instance: InstanceId, pub kind: NameKey, pub birth_index: u32,
                                          pub position: WorldPosition, pub payload: f32, pub step: u64 }

// data channels (§3.23 bis): the game writes thousands of dated points; one reader effect spawns on the card
define_handle! { pub struct ChannelId; }
#[derive(Reflect)] pub struct ChannelDecl { pub name: NameKey, pub fields: Vec<ChannelField>, pub capacity: Option<u32> } // asset `effect_channel`
pub struct ChannelField { pub name: NameKey, pub kind: ChannelFieldKind }
pub enum ChannelFieldKind { F32, U32, Vec3F16, ColorUnorm8 }
pub struct ChannelRecord<'a> { pub at: WorldPosition, pub time_in_step: f32, pub words: &'a [u32] }
pub struct ChannelWriter { /* per worker, append-only in the image arena, no lock; handed out by the task context */ }
impl ChannelWriter {
    pub fn write(&mut self, channel: ChannelId, records: &[ChannelRecord<'_>]) -> Result<u32 /* accepted */, EffectsError>;
}
impl EffectsModule {
    pub fn channel(&self, name: NameKey) -> Result<ChannelId, EffectsError>;          // effects.channel_unknown
    pub fn channel_status(&self, id: ChannelId) -> Result<ChannelStatus, EffectsError>;
    pub fn channel_clear(&mut self, id: ChannelId) -> Result<(), EffectsError>;       // at the service point
}
pub struct ChannelStatus { pub written: u32, pub culled: u32, pub dropped: u32, pub spawned: u32, pub readers: u16, pub capacity: u32 }

// the two-version node (§3.20): ordonnanceur gpu_variant; the GPU side records into the image contribution
pub struct EffectsSimNode;     // family effects_sim; Determinism::Free

// film (§3.21 bis): one FilmCheckpoint of 367 per module with state on the card; read and written outside real time
pub struct EffectsFilmCheckpoint;      // effects: live pool pages, instance records and state, clocks, played-key ledger, GPU-written decals
// t3dd_effects_grid: EffectsGridFilmCheckpoint; t3dd_effects_fluid: EffectsFluidFilmCheckpoint
pub struct ParticlePool { /* per device: buffers, buddy allocator over 64-place pages, fragmentation */ }
pub enum EffectsError { /* effects.unknown_instance, effects.pool_full, effects.asset_not_effect, effects.param_unknown,
                           effects.channel_unknown, effects.channel_field_unknown, … */ }
```

### 4.3 `t3dd_effects_render` (couche 4, module `effects_render`)

```text
pub struct EffectsRenderModule { /* per device: section hooks, render recipes, light/decal transient ranges, debug views */ }
// registered once with the renderer of 014; no generic
pub struct EffectsSceneHook;       // ViewSection::Scene: uploads, view-free simulation passes
pub struct EffectsAtmosphereHook;  // ViewSection::Atmosphere: view-reading simulation, density deposits
pub struct EffectsTranslucentHook; // ViewSection::Translucent: render prep, particle lighting, extinction deposits, draws
pub enum DebugView { Bounds, Counts, Level, CollisionSource, LightingRate, Transmittance, Overdraw }
impl EffectsRenderModule { pub fn set_debug_view(&mut self, view: ViewOutputId, mode: Option<DebugView>) -> Result<(), EffectsError>; }
```

### 4.4 `t3dd_effects_grid`, `t3dd_effects_fluid`, `t3dd_effects_cache`, `t3dd_effects_tools`

```text
// grid (§3.38 to §3.42)
pub enum GridPath { Clipmap, Bricks, CpuReduced }
pub struct GridDomainDesc { pub levels: u8, pub dim: [u16; 3], pub cell_m: f32, pub follow: GridFollow, pub path: GridPathChoice }
pub enum GridFollow { Effect, Camera }
pub enum GridPathChoice { Auto, Force(GridPath) }

// fluid (§3.43)
pub struct FluidDomainDesc { pub max_particles: u32, pub substeps: u8, pub fixed_point_scale_log2: u8 }

// cache (§3.44): readable without deserialization
pub struct EffectCacheView<'c> { /* header, keyframe index, frames */ }
pub fn read_cache(bytes: &AssetBytes) -> Result<EffectCacheView<'_>, CacheError>;
pub struct CacheDecoder { /* keyframe + deltas → decoded frame in a caller-owned buffer; no allocation per frame */ }
impl CacheDecoder { pub fn decode_frame(&mut self, view: &EffectCacheView<'_>, frame: u32, out: &mut DecodedFrame) -> Result<(), CacheError>; }
pub struct CacheWriter { /* tool side only, behind the option `write` */ }

// tools (§3.45), editor host only
pub fn bake_flipbook(effect: &CompiledEffect, settings: &BakeSettings, sink: &mut dyn BakeSink) -> Result<BakeReport, ToolError>;
pub fn capture_cache(instance: InstanceId, range: TimeRange, rate_hz: Rational, sink: &mut dyn CacheSink) -> Result<JobId, ToolError>;
```

### 4.5 Ce que ce design ajoute aux API des voisins (demandes, partie 019)

| Voisin | Ajout demandé | Forme |
|--------|---------------|-------|
| `t3dd_transparency` (`024`) | une variante `ExtinctionGrid` de la liste des méthodes (`TR/src/methods.rs`) | accordée (`024/019` §13.2 bis) ; une ligne ; le code est dans nos fichiers |
| `t3dd_lighting` (`015`) | `LightTable::reserve_gpu_written`, `release_gpu_written` et la même forme sur `DecalTable` (§3.35, §3.36) | **accordée** (`015/021` lignes 181 à 185) ; `light_upload` saute ces places |
| `t3dd_renderer` (`014`) | une source d'instances extérieures pour le tramage de la visibilité | un tampon de fiches d'instance et un compte écrits par la carte |
| `t3dd_gpu_kernels` (`010`) | une somme préfixe segmentée sans attente active | variante de noyau, même interface |
| bibliothèque Slang du socle | le miroir de `t3dd_math::draw` (R-TV-10 de `030`) et celui des fonctions transcendantes déterministes de `t3dd_math` (R-PTC-13) | **accordées** par DEC-360 : un lot neuf du socle les porte |
| `t3dd_scene` (lot de `019`) | la version Slang de `evaluate_curve` (R-PTC-9 (c)) | une fonction Slang, un seul propriétaire |

### 4.6 Les formats sur la carte

Ces formats sont écrits **une fois**, dans un fichier Slang de `t3dd_effects` (`shaders/core/effects_records.slang`),
et les types Rust en sont générés au build des shaders (même règle que `014` pour `scene.slang`) : une
seule source de la disposition.

**La fiche d'instance** (64 octets, écrite par le processeur quand elle change) :

| Champ | Taille | Sens |
|-------|--------|------|
| indice de l'effet, émetteur | 4 + 2 | tables |
| niveau, réaction, drapeaux (figée, en pause, épinglée, déclarée) | 2 | §3.47, §3.48 |
| début du bloc de pages, capacité | 4 + 4 | réserve |
| époque de naissance | 4 | haut du compteur de Philox |
| graine | 8 | clé de Philox |
| ancre relative à la caméra, partie haute et basse (`f32` × 3 × 2) | 24 | §3.13 |
| fenêtre de position (min et max en `f16` × 6) | 12 | quantification |
| réserve | 0 | — |

**L'état d'instance** (32 octets, écrit par la carte à chaque pas) :

| Champ | Taille |
|-------|--------|
| vivantes | 4 |
| boîte quantifiée (min et max `u16` × 6) | 12 |
| pas de la dernière écriture | 4 |
| naissances refusées, événements perdus | 4 + 4 |
| `Unknown` de collision | 4 |

**La fiche de naissance** : §3.15 (48 octets). **L'événement** : §3.22 (16 octets). **L'élément de
retour** : §3.23 (32 octets).

**Les liaisons d'une passe de simulation** (toutes par la table sans emplacement de `010`) :

| Liaison | Accès |
|---------|-------|
| tables des effets | lecture |
| fiches d'instance | lecture |
| fiches de naissance de l'image | lecture |
| plans de mots de la réserve | lecture et écriture |
| listes (deux exemplaires) | lecture d'un, écriture de l'autre |
| état d'instance | écriture (compaction) |
| listes d'événements | écriture (update), lecture (events) |
| arguments indirects | écriture (compaction, render prep) |
| champs du monde (`024`), profondeur, carte du dessus | lecture |

### 4.7 Les erreurs et leurs codes

| Code | Quand |
|------|-------|
| `effects.unknown_instance` | poignée périmée ou inconnue |
| `effects.asset_not_effect` | l'asset donné n'est pas du type `effect` |
| `effects.param_unknown`, `effects.param_out_of_range` | paramètre absent ; valeur hors de ses bornes (la plage est dans le message) |
| `effects.pool_full`, `effects.profile_full` | §3.50 |
| `effects.module_absent` | sous-module non pris |
| `effects.export_unsupported` | §8 (tête) : un effet sans aucune forme exportable |
| `effects.not_in_tool_host` | une commande d'outil (cuisson, capture) dans un hôte qui n'a pas `effects_tools` |

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| plan des naissances, fiches d'instance, horloge | point de service (lot de service de `frame`) | une fois par image, avant `PlanImageTask` | aucune ; ce qu'il écrit part dans l'anneau d'envoi de l'image |
| création et fin d'instances, pages | point de service | aux commandes différées | possession exclusive de l'allocateur par le lot de service |
| régulateur du budget, niveaux | point de service | une fois par image | lit l'usage de l'image `k − L` |
| lecture des retours, sons, événements vers le jeu | point de service | quand une case de l'anneau de lecture est prête | aucune attente : une case pas prête attend l'image suivante |
| simulation processeur (tranches) | workers de l'image, famille `effects_sim` | pas d'effet dus | tâches indépendantes par tranches ; somme préfixe des comptes par instance à la fin du nœud |
| simulation sur la carte, sans lecture de vue | contribution de la sortie, section `Scene` | pas dus | graphe de `012` ; file asynchrone si `MeasuredPolicy` le dit |
| simulation sur la carte, avec lecture de vue | section `Atmosphere` de la vue principale | pas dus | ordre par usages (profondeur, carte du dessus) |
| culture, éclairage, transparence, dessin | section `Translucent`, par vue | vue non immobile | ordre par usages |
| choix et fusion des lumières de particules | section `Scene`, une fois par sortie (précision ci-dessous) | rendeurs `light` présents | avant `light_tree_build` de `015` de la même image |
| grilles de fumée | section `Scene` | pas dus | `async_candidate` |
| effets de fond | file `Background` de `010` | après l'image | `GpuJob` ; résultat lu à l'image suivante |
| compilation d'un effet, cuisson, capture | worker de fond, outil | à la demande | jamais dans une image |
| décodage d'un cache | tâches de `017` | en avance de l'image | anneau de 4 images décodées |

**Précision sur les lumières de particules.** L'arbre de lumières de `015` se construit dans la section
`Scene` (`light_tree_build`, après `light_upload`), donc avant `Lighting` et `Translucent`. Les lumières passagères d'un émetteur doivent donc être choisies **avant**
`light_tree_build` : la passe `effects_lights_select` est déclarée dans la section `Scene` (une fois par sortie), ordonnée avant lui par l'usage des enregistrements,
à partir de l'état du pas de cette image pour les émetteurs simulés en `Scene`, et la culture contre
les troncs des vues s'y fait sur les troncs connus de l'image. Un émetteur à rendeur `light` qui lit la
profondeur de la vue (simulé en `Atmosphere`, après la construction de l'arbre) donne ses lumières **à partir de l'état
de l'image d'avant** : ses lumières ont une image de retard sur ses particules, et seulement elles. Le
rapport de compilation le dit (`light_lag_images: 1`) ; l'auteur peut retirer la profondeur des sources
de collision pour l'éviter.

**Ce qui ne s'arrête jamais.** Aucune passe n'attend une lecture de la carte (DEC-173) ; aucun pipeline
n'est attendu (§3.12) ; aucun fichier n'est lu dans une image (§3.44). Une passe qui échoue laisse la vue
sans effets, comptée et dite (`render.view_section_failed` de `014`), jamais sans image.

**Ce que coûte un pas sur la carte** (nombre de lancements, quel que soit le nombre d'instances) :
spawn 1, update 1 (plus un par variante chaude présente), compact 1 plus les passes de la somme préfixe
(2 ou 3), events 1, soit **6 à 7 lancements indirects par pas** pour tous les effets avec état. Trillion3D
en compte 4 par arène et par ensemble de modules (`006` §3.2) ; Unreal un shader par émetteur, plus ses
étapes de simulation (`001` §4 flux B).

## 6. Mémoire

| Donnée | Disposition | Durée de vie | Budget par image |
|--------|-------------|--------------|------------------|
| état des particules | plans de mots par instance dans la réserve (§3.13) | celle de l'instance | 0 allocation |
| listes (deux exemplaires) | deux mots par place | idem | 0 |
| tables des effets | une arène par appareil | celle de l'effet chargé | 0 en jeu ; envoi d'une plage au chargement |
| fiches d'instance (64 o), état d'instance (32 o) | tableaux de `effects.instances.max` | celle du module | envoi des seules fiches changées |
| fiches de naissance (48 o) | anneau par image en vol | une image | 48 o × instances qui naissent |
| événements (16 o), retours (32 o) | listes et anneaux déclarés | une image ; `L` images pour les retours | 0 |
| éclairage par particule (8 o) | passager de la vue ; gardé pour les instances à cadence réduite | une image ou gardé | 0 |
| grille d'extinction | passagère du graphe (alias permis) | une image | 0 |
| grille d'auto-ombrage | historique du graphe, 3 × 512 Kio | celle du module | 0 |
| domaines de fumée | 6 Mio par domaine (voie A) ; réserve de briques (voie B) | celle du domaine | 0 |
| caches | anneau de 4 images décodées | celle de la lecture | 0 |
| canaux de données (24 o + 4 o par champ) | zones par worker dans l'arène de l'image ; anneau de `effects.channel.ring_images` images sur la carte (§3.23 bis) | une image ; l'anneau, celle du module | une plage par canal non vide |
| grilles de l'auteur | denses, déclarées par l'étape, au plus `effects.stages.grid_max_cells` cellules (§3.10 bis) | celle de l'instance | 0 |
| grille de voisinage | passagère du graphe : une clé et un indice par particule, une table de `effects.stages.hash_cells` comptes | un pas | 0 |
| processeur : arènes de tâche | arènes du socle | une tâche | remises à zéro |

**Allocation sur le chemin chaud : zéro**, prouvée par `effects_step_allocates_nothing`,
`cpu_step_allocates_nothing`, `effects_spawn_allocates_nothing` (allocateur qui compte de `core`).

**Quand rien ne change** : aucun envoi, aucune passe (§3.49).

**Exemples de ce que la règle donne** (calcul, pas mesure) : 10⁶ particules `Standard` = 36 Mo listes
comprises ; un domaine de fumée par défaut = 7,5 Mo ; la grille d'extinction à 1440p = 15 Mo, à 4K =
34 Mo (480 × 270 tuiles × 32 tranches × 4 octets × 2).
