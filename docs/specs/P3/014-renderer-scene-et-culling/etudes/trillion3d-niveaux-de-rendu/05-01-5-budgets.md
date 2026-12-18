# trillion3d-niveaux-de-rendu — 5. Budgets … 5.6 Mémoire des ombres
Index : [trillion3d-niveaux-de-rendu.md](../trillion3d-niveaux-de-rendu.md)

## 5. Budgets

### 5.1 Principes

Règles du dépôt (`CONTRIBUTING.md`, `AGENTS.md`) :

- **Aucune perte d'image** : jamais une résolution affichée ou une distance de dessin plus basse décidée par
  le moteur ; une image fixe converge vers le plein détail, le grossier est temporaire. Seuls les fluides
  peuvent baisser leur propre qualité pour tenir un budget (règle 1).
- **Budgets fixes, jamais lus de la machine** : la mémoire GPU totale n'est pas lue de l'appareil ; hors
  mémoire, un cran plus grossier, jamais un plantage ; un appareil perdu est reconstruit sans rechargement.
- **Borné par la vue**, pas par la taille du monde ; thread principal borné ; rien reconstruit à chaque image.

### 5.2 Budgets mémoire (`world.budget`)

| Budget | Défaut | Rôle |
|---|---|---|
| `gpu` | 2007 Mio (valeur calculée, voir sous le tableau) | tous les pools GPU, divisé par `split` ; non réglé il ne fait que diviser, rien ne le plafonne ; réglé, il plafonne les allocations |
| `cpu` | 256 Mio (cache de pages) | ce que le monde garde en mémoire du processeur |
| `geometryPool` | 512 Mio | emplacements de pages de 128 Kio, pages racines dans la région racine ; plafonné par `geometryPoolCeiling` |
| `texturePool` | 512 Mio | tuiles de textures virtuelles, queues résidentes ; plafonné par `texturePoolCeiling` |
| `canvas` | 3840 × 2160 | plus grand tampon de dessin ; les cibles d'effets sont réservées à cette taille |
| `physics` | `DEFAULT_PHYSICS_BUDGET` | 5.5 |

**2007 Mio n'est pas une constante** : c'est le total par défaut calculé pour le canevas par défaut (3840 × 2160), somme des parts fixes (ombres, sondes de rebond, cibles d'effets) et des deux pools à leurs défauts (`defaultGpuBudget`, `session/memory/memoryBudget.ts`). Un autre canevas ou un autre état de session donne un autre total.

Partage du total GPU : d'abord le pool d'ombres, les sondes de rebond et les cibles d'effets, puis la
géométrie et les textures jusqu'à leurs plafonds, à parts égales. Couverture racine et queues de textures
obligatoires. Le total non réglé finance l'image à pleine résolution avant les pools. Une écriture est bornée
par le plafond du pool et par ce que le total laisse, jamais sous les planchers ; deux écritures avant
l'image suivante donnent un seul rééquilibrage. Un canvas dessiné plus grand que celui déclaré n'est pas
réduit : le diagnostic `effect targets over budget` donne les octets au-delà. Plancher du pool de textures :
toutes les queues (une tuile par texture, 900 par couche) plus une tuile pour diffuser ; il grandit d'une
couche à la fois (`texture-pool-grown`).

### 5.3 Dépassement et refus

**Plus grossier, jamais refusé.** Ce qu'une vue demande au-delà d'un pool est dessiné plus grossier
(`coverageBudgetLimited`, `geometryPoolSaturated`) ; une valeur qui ne peut être tenue est bornée, avec la
raison dans `geometryPoolClamp` ou `texturePoolClamp` (`root-cover`, `scene`, `page-cap`, `minimum`,
`device-limit`, `ceiling`, ou nul). Refusés par nom :

| Code | Cas |
|---|---|
| `INVALID_GPU_BUDGET`, `INVALID_CPU_BUDGET`, `INVALID_GEOMETRY_POOL_BUDGET`, `INVALID_TEXTURE_POOL_BUDGET`, `INVALID_BUDGET_CANVAS` | pas des octets entiers au-dessus de 0, canvas pas en pixels entiers |
| `GPU_BUDGET_UNDER_MINIMUM`, `GPU_BUDGET_UNDER_SHADOW_POOL` | total sous les minima de couverture racine et de queues, ou sous la part fixe des ombres |
| `GEOMETRY_POOL_DEVICE_LIMIT`, `TEXTURE_POOL_DEVICE_LIMIT` | l'appareil ne tient pas la couverture racine ou les queues d'une voie |
| `WEBGPU_GEOMETRY_POOL_REFUSED`, `WEBGPU_TEXTURE_POOL_REFUSED`, `WEBGPU_FRAME_TARGETS_REFUSED` | l'appareil refuse un plancher ou les cibles d'image |
| `GPU_BUDGET_EXCEEDED` | allocation au-delà d'un total réglé : plus de nouvelle image, vidage et capture rejetés, terminal pour la session |
| `SURFACE_DEVICE_LIMIT` | limite de dimension de l'appareil |

**Mémoire insuffisante absorbée.** Aucune exception n'atteint la page : un pool refusé est refait à la moitié
de ses octets, jusqu'à son plancher ; une image qui attend un pool d'ombres est tenue ; des cibles d'une
nouvelle taille que le budget ne peut tenir laissent celles en place dessinées, la taille neuve redemandée
après une attente. `gpu-out-of-memory` nomme le pool, les octets demandés et accordés (`null` si même le
plancher est refusé). Pool d'ombres : moitié des pages, jusqu'à un huitième ; sinon les lumières ne lisent aucune
ombre, par nom, jusqu'au retour de la place. Un appareil perdu est récupéré sans rechargement ; un échec de
contenu est dit une fois (`content-refused`).

### 5.4 Budgets de temps et plafonds de travail

| Budget | Défaut | Application |
|---|---|---|
| Budget GPU de l'image (`dynamicResolutionFrameTimeBudgetMs`) | 0 : intervalle du plafond d'images, ou le visé | la résolution dynamique baisse l'échelle ; sur une échelle numérique, rien n'agit |
| Budget GPU du bord du cut (`cutEdgeScaleBudgetMs`) | 0 ; plancher `cutEdgeScaleMinPercent` 30 % | même historique, quand l'hôte en donne un |
| Dépôt de textures (`maxTextureUploadMsPerFrame`) | 1 ms | borne le temps de chargement de textures par image |
| Résolution dynamique des ombres | `shadowDynamicResolutionTimeBudgetMs` 0, `shadowDynamicResolutionLoadBudget` 0 | inactifs |
| Invalidation différée des ombres | `shadowDeferredInvalidationBudget` -1 | inactif |
| Sondes de rayonnement tracées par image | 100 (défaut du réglage) ; 100, 150, 350 aux niveaux `high`, `ultra`, `cinematic` | plafond par image |
| Cut : nœuds, clusters candidats, clusters visibles | 2 097 152 ; 16 777 216 ; 4 194 304 | au-delà, les clusters restants ne sont ni testés ni dessinés ; avertissement avec le haut-fond |
| Tessellation : patchs candidats et visibles | 2 097 152 chacun (plafond 134 217 727) | idem |
| Diffusion : demandes en attente, installations par image | 128, 128 | plafonds |
| Diffusion : demandes minimale et maximale | 65 536 à 1 048 576 | plage |
| Diffusion : nouvelles tentatives | 3 par URL et par session, puis `degraded` | jamais `fatal` |
| Diffusion : bande passante | -1 (aucune limite) | |
| Mesure du GPU | 3 s | 3.2 |

### 5.5 Budgets de la physique (`world.budget.physics`)

Une clé écrite qui diffère rouvre la session physique à cette taille, le monde reporté. Un dépassement lève
`PHYSICS_BUDGET` sur `world.physics.error` ; une valeur hors bornes lève `RangeError` à l'écriture.

| Clé | Défaut | Borne |
|---|---|---|
| `bodies` | 16 384 | 1 à 16 777 215 |
| `decorative` | 1024 | ≥ 0 |
| `ragdolls` | 8 (les plus proches de l'œil ; les autres sont relâchés) | ≥ 0 |
| `memoryBytes` | 128 Mio (la moitié pour la collision statique) | 32 Mio à 4 Gio |
| `bodyPairs` | 65 536 par pas | ≥ 1 |
| `contactConstraints` | 32 768 par pas | ≥ 1 |
| `contactEvents` | 4096 par pas ; au-delà, `stats.droppedEvents` | ≥ 1 |
| `threads` | 8 sur une page isolée entre origines (1 ailleurs), au plus les cœurs logiques moins ceux de la page | ≥ 1 |
| `softVertices` | 16 384 (quatre tissus de 64 × 64) | ≥ 0 |

### 5.6 Mémoire des ombres

Le pool d'ombres est de taille fixe (`shadowMaxPhysicalPages`, rangées de 128 pages, borné par la liaison de l'appareil) : il ne suit ni la vue ni son remplissage ; un pool plein augmente un biais global de résolution (`shadowResolutionBias`, dit, jamais caché ; au-dessus de 0 le mode référence refuse la capture, `REFERENCE_SHADOWS_REDUCED`). Un ensemble n'est fait que pour ce qui projette une ombre.

