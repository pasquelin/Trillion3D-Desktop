# Lumière indirecte — 3. Architecture : contrat, ordre de l'image, qualité, budget, frontières (partie 1/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

### 3.1 Vue d'ensemble

Le terme indirect d'un pixel se compose de cinq sources, toutes lues dans la passe de lumière de
`015` par une seule fonction Slang, `indirect_light` :

| Source | Ce qu'elle donne | Échelle | Où |
|--------|------------------|---------|----|
| sondes d'éclairage | irradiance diffuse, occlusion locale du ciel, cône de visibilité du ciel | grande et moyenne (0,25 m à plusieurs km) | §3.12 à §3.21 |
| occlusion à l'écran | occlusion de contact, normale courbée, rebond proche | petite (quelques cm à l'espacement des sondes) | §3.22 |
| occlusion des personnages | occlusion de l'indirect par les corps, même hors de l'écran | moyenne | §3.23 |
| sondes de reflets et plans | spéculaire préfiltré local, parallaxe corrigée | locale | §3.24, §3.27 |
| reflets d'écran | spéculaire de ce qui est visible à l'écran | écran | §3.25 |
| ciel de `024` | harmoniques et cube filtré du ciel lointain | infinie | lu par les sondes et en dernier repli |

Les quatre premières sources préparent leurs données **avant** la passe de lumière, dans leurs
propres passes de calcul, sous budget. Aucune passe n'écrit dans la couleur de scène.

```text
image N :
  piste (processeur)  : extraction des composants → planification (captures, rallumages, sondes de reflets)
  carte, section Scene : captures du lot (tramage, §3.13) ; rallumage du lot (§3.14) ; filtrage des reflets (§3.24)
  carte, AfterGeometry : image des surfaces (015, si demandée) → occlusion à l'écran (§3.22) ; reflets d'écran (§3.25)
  carte, Lighting      : shade (015) appelle indirect_light(IndirectQuery) → couleur de scène, une écriture
```

### 3.2 Ce qui existe et que ce design réutilise

| Existant | Où | Usage ici |
|----------|----|-----------|
| interface `AmbientProvider`, fait `ambient_version`, `SurfaceNeed` | `015` §3.29, §4 | ce design est le fournisseur ; il demande l'image des surfaces |
| `lighting_sample.slang` (`sample_lights`) | `015` §4 | lumière directe au rallumage des surfaces capturées |
| `shadow_visibility(ShadowQuery)` | `024` §3.10 | ombre de la lumière directe au rallumage |
| `SkyAmbientOutputs { sh, cube, version }`, événement `sky.ambient_captured` | `024` §3.30, §4 | ciel des directions qui s'échappent ; dernier repli spéculaire |
| état d'exposition (16 octets) | `032` §3.5, `024` §3.58 | pré-exposition de tout ce qui est lu par `015` ; rapport d'exposition des reflets d'écran |
| `previous_resolved`, causes de coupure | `032` §3.14, §3.15 | reflets d'écran ; coupure des historiques d'écran |
| pyramide de profondeur, vitesse, vues, niveaux de détail, dessins indirects | `014` | reflets d'écran ; captures ; vue miroir |
| historiques et ressources du graphe | `012` | historiques d'occlusion et de reflets |
| `ImageZone` et son mélange | `024` §3.72 | plafonds de qualité et échelles artistiques par zone (demande R-LI-4) |
| table de calibration (FLIP, tracé de chemins) | T-RND-28 | référence de B-li-1 |

### 3.3 La frontière avec `P10/022`

| Sujet | P3, ce design | `P10/022` |
|-------|---------------|-----------|
| source de la lumière des sondes | capture des surfaces par tramage, puis rallumage (aucun rayon) | rayons (matériels, ou logiciels sur le champ de distance de DEC-349) ; la capture reste un repli des appareils sans traceur |
| objets mobiles | reçoivent l'indirect (volume lu par pixel) ; rebond **proche et à l'écran** seulement | rebondissent partout |
| reflets hors de l'écran | sondes de reflets, plans, ciel | rayons ; reflets des surfaces hors de l'écran |
| interface | `AmbientProvider`, `IndirectQuery`, `indirect_light` | les mêmes ; un fournisseur P10 remplace ou complète les termes de P3 (sources ajoutées dans la chaîne de repli, §3.26) |
| précalcul | outil `indirect.bake` ; format des briques | le même format ; P10 peut cuire par rayons, même fichier |
| débruitage | historiques courts des termes d'écran seulement | débruitage joint (T-RND-19) |
| occlusion à l'écran | masque de visibilité | gardée ou remplacée par rayons courts, par réglage |
| brevets | aucun repli par rayon (US 10,621,774) | relit les revendications d'EA avant un repli par rayon |

**Ce que `P10/022` ne refait pas.** Les composants, les réserves de sondes, le codage, la visibilité,
les sondes de reflets, les plans, l'occlusion des personnages, le précalcul et les commandes de ce
design restent. P10 ajoute une source de mise à jour et des termes. Une sonde ne sait pas qui l'a
mise à jour : elle porte de la lumière (DEC-149).

### 3.4 Qui possède quoi

| Chose | Propriétaire | Lecteurs |
|-------|--------------|----------|
| `indirect_light`, `indirect_volume_irradiance`, `IndirectQuery` (Slang) | ce design (`shaders/indirect.slang`) | `015` (`shade`), `024` (translucide, brouillard), `026` (particules) |
| réserves de sondes, sondes de reflets, briques précalculées | ce design | lui seul (lecture par la bibliothèque Slang) |
| textures d'occlusion à l'écran et de reflets d'écran | ce design, par vue | `indirect_light` |
| ciel lointain | `024` | ce design |
| lumière directe, matières, image des surfaces | `015` | ce design |
| couleur résolue d'avant | `032` | ce design (seul lecteur, EX-13) |
| pose des os | `019` | l'occlusion des personnages |

### 3.5 Modules au choix (DEC-101)

Un module non pris est absent du jeu livré ; éteint, il ne coûte rien.

| Module | Contenu | Défaut d'un projet neuf | Dépend de |
|--------|---------|:---:|-----------|
| `indirect` | fournisseur, contrat, budget, qualité, état, ciel seul (repli sans sonde) | pris | `lighting` (015), `sky` (024) si pris |
| `indirect_probes` | sondes d'éclairage, capture, rallumage, lecture | pris | `indirect` |
| `indirect_bake` | outil de précalcul (éditeur et processus sans fenêtre) ; le **chargement** des briques est dans `indirect_probes` | pris dans l'éditeur, jamais dans le jeu livré | `indirect_probes` |
| `indirect_screen_occlusion` | occlusion à l'écran et rebond proche | pris | `indirect` |
| `indirect_body_occlusion` | sphères et capsules des personnages : occlusion de l'indirect et ombre directe douce (§3.23) | pris si `animation` est pris | `indirect`, `animation` (019) |
| `indirect_baked_shadows` | ombres directes figées des lumières fixes (§3.20 bis) | non pris ; pris par défaut aux projets mobiles et web | `indirect_bake`, `shadows` (024) |
| `indirect_reflections` | sondes de reflets | pris | `indirect` |
| `indirect_screen_reflections` | reflets d'écran | pris | `indirect`, `upscale` (032) |
| `indirect_planar` | plans de réflexion | non pris | `indirect` ; `indirect_screen_reflections` pour la méthode projetée |
| `indirect_diag` | vues de diagnostic, comptes détaillés | pris en développement, absent d'une sortie « production » (DEC-113) | `indirect` |

Sans `indirect`, `AmbientProvider` n'a pas de fournisseur : le terme vaut zéro, dit par
`lighting.status` (`015`). Avec `indirect` seul, le terme est le ciel de `024`, sans occlusion, dit
par `indirect.status` (« sondes : module absent »).

### 3.6 Le contrat unique : `IndirectQuery` et `indirect_light`

`015` réserve `indirect_light(p, n, v, roughness) -> IndirectSample { diffuse, specular_prefiltered }`.
Ce design en fixe la forme complète, sur le modèle de `ShadowQuery` de `024` (demande R-LI-2 à
`015`, qui reprend la forme dans son texte) :

```slang
struct IndirectQuery {
    float3 position_rel_camera;   // 014 convention, camera-relative, metres
    float3 normal;                // shading normal
    float3 view;                  // unit vector towards the eye
    float  roughness;             // perceptual roughness of the specular lobe
    float3 diffuse_albedo;        // for the multi-bounce occlusion term (§3.22)
    float3 f0;                    // for the specular occlusion and the split-sum lookup
    float  material_occlusion;    // occlusion baked in the material (015 §3.19), 1 if none
    uint2  pixel;                 // screen pixel, when SCREEN_PIXEL is set
    uint   flags;                 // SCREEN_PIXEL, NO_SCREEN_TERMS, TRANSLUCENT, PARTICLE
};
struct IndirectSample { float3 diffuse; float3 specular_prefiltered; float specular_occlusion; };
IndirectSample indirect_light(IndirectQuery q);
float3 indirect_volume_irradiance(float3 position_rel_camera, float3 direction); // fog, particles
```

**Ce que fait `indirect_light`**, dans cet ordre, sans boucle sur les sondes de reflets au-delà de
la liste de la case (§3.24) :

1. **Diffus.** Irradiance des sondes au point (§3.17), dans la direction de la normale courbée si
   l'occlusion d'écran la donne. Sans sonde : harmoniques du ciel de `024`.
2. **Occlusion du diffus** = min(occlusion d'écran, occlusion des corps) × occlusion de la matière,
   passée par le terme à rebonds multiples selon l'albédo (§3.22). Le rebond proche de l'écran
   s'ajoute ensuite, borné par la part occluse (il remplace ce que l'occlusion a ôté, jamais plus).
3. **Spéculaire.** La chaîne de repli du §3.26 : reflet d'écran (poids = sa confiance), puis plan,
   puis sondes de reflets (normalisées par l'irradiance, §3.24), puis cube du ciel × visibilité du
   ciel de la sonde.
4. **Occlusion spéculaire** : intersection du cône de visibilité (normale courbée et ouverture) et du
   cône du lobe (Jimenez et coll. 2016), rendue dans `specular_occlusion` ; `015` applique sa
   fonction de matière (split-sum) et multiplie.
5. **Pré-exposition** : rien à faire ici ; `015` multiplie toute écriture par la pré-exposition
   courante (§3.29 de `015`). Les sources stockées en valeurs absolues (sondes) le restent ; les
   reflets d'écran corrigent le rapport d'exposition (§3.25).

**Ce qui n'est jamais touché** : la lumière directe et l'émission. L'occlusion entre au point 2 et au
point 4 seulement (EX-5). Essai `occlusion_never_darkens_direct_or_emission` : une matière émissive
dans un coin reste à sa valeur, une lumière directe dans un trou garde sa valeur.

**La version.** `ambient_version` = hachage des versions des sources prises (réserve de sondes, ciel,
sondes de reflets, réglages qui changent l'image). Les termes d'écran n'y entrent pas : ils sont
propres à la vue et suivent la caméra (§3.19).

**Les drapeaux.** `NO_SCREEN_TERMS` : le translucide, le brouillard, les particules et les captures
lisent seulement les termes du monde. `TRANSLUCENT` : aucun reflet d'écran (la couleur d'avant n'a
que l'opaque, `032` §3.14).

### 3.7 L'ordre dans l'image

| Étape | Section (`014`) | Passe | Lit | Écrit |
|-------|-----------------|-------|-----|-------|
| 1 | piste | `indirect_extract`, `indirect_plan` | composants, versions, faits de N−1 | listes de capture et de rallumage, budget |
| 2 | `Scene` | `probe_capture` (dessins indirects, §3.13) | scène de `014`, niveaux de détail grossiers | atlas de capture |
| 3 | `Scene` | `probe_relight`, `probe_integrate` (§3.14, §3.15) | capture, `sample_lights`, `shadow_visibility`, ciel, sondes d'avant | réserve de sondes (couche courante) |
| 4 | `Scene` | `reflection_capture`, `reflection_relight`, `reflection_filter` (§3.24) | idem | atlas des sondes de reflets |
| 5 | `AfterGeometry` | `screen_occlusion` (§3.22) | profondeur, normales de l'image des surfaces ou reconstruites, couleur d'avant (rebond proche) | occlusion, normale courbée, rebond proche |
| 6 | `AfterGeometry` | `screen_reflections_trace`, `screen_reflections_resolve` (§3.25) | pyramide de profondeur, image des surfaces, `previous_resolved`, vitesse | reflet d'écran et confiance |
| 7 | `AfterGeometry` | `planar_project` ou vue miroir (§3.27) | profondeur, couleur d'avant | reflet de plan |
| 8 | `Lighting` | `shade` de `015` | tout ce qui précède, par `indirect_light` | couleur de scène, une seule écriture |

Les étapes 2 à 4 ne dépendent pas de la vue : elles vont en file de calcul asynchrone quand le graphe
le décide (`012`), et se recouvrent avec la géométrie. Les étapes 5 à 7 vont en file asynchrone
seulement si B-li-2 le montre gagnant (réglage `indirect.screen.async`, défaut `measured`).

**L'image des surfaces avant la lumière.** Les étapes 5 et 6 lisent normale et rugosité du pixel.
Elles demandent l'image des surfaces de `015` par `SurfaceNeed { before_lighting: true }` (demande
R-LI-1). Sans elle (chemin `fused` pour cette vue) : l'occlusion reconstruit ses normales depuis la
profondeur (méthode de XeGTAO) ; les reflets d'écran prennent une rugosité constante
`indirect.screen_reflections.fallback_roughness` et le disent dans `indirect.status`. B-li-5 mesure ce
que coûte l'image des surfaces dans ce cas.

### 3.8 La qualité : un réglage par terme, une zone qui ne fait que baisser (DEC-364, LIN-F4)

| Terme | Réglage voulu | Niveaux |
|-------|---------------|---------|
| sondes d'éclairage | `indirect.probes.quality` | 0 à 4 (cinq niveaux, DEC-348) ; 4 sans plafond (DEC-146) |
| occlusion à l'écran | `indirect.screen_occlusion.quality` | 0 (éteinte) à 4 |
| reflets d'écran | `indirect.screen_reflections.quality` | 0 (éteints) à 4 |
| sondes de reflets | `indirect.reflections.quality` | 0 à 4 |
| plans | `indirect.planar.quality` | 0 à 4 |
| occlusion des personnages | `indirect.body.quality` | 0 à 4 |

**La règle.** Qualité effective d'un terme = min(voulue, plafond de la zone, plafond du budget). La
zone (`ImageZone` de `024`, famille « lumière indirecte », demande R-LI-4) ne peut que **baisser** ;
elle ne monte jamais une qualité. Le budget peut baisser (§3.9). La valeur effective, et **qui** l'a
baissée (zone, budget, appareil), se lit par `indirect.status` et s'affiche dans le panneau. Une
qualité voulue que l'appareil refuse (capacité absente) est dite avec la capacité.

**Les échelles artistiques de la zone** (intensité du diffus indirect, du spéculaire indirect, force
et rayon de l'occlusion) multiplient ; elles ne changent pas de méthode. Elles sont mêlées comme les
autres champs de la zone (`024` §3.72, en linéaire).

Essai `effective_quality_is_reported_per_term` : une zone qui plafonne l'occlusion à 1 sous une
voulue à 3 donne `effective = 1, lowered_by = zone(<entité>)` ; une zone qui pose 4 sous une voulue
à 2 donne 2.

### 3.9 Le budget et le repli ordonné (EX-2, EX-10)

Un budget de temps de carte, `indirect.budget_ms` (par niveau, §9), couvre tous les termes. Les temps
viennent des horodatages par passe de l'image N−2 (`012`), jamais attendus.

**Repli ordonné** quand la somme dépasse le budget sur `indirect.budget.window_s` secondes, dans
cet ordre, une étape à la fois, avec hystérésis (`indirect.budget.hysteresis`) :

1. moins de rallumages par image (les sondes gardent leur lumière ; le temps de suivi s'allonge, dit) ;
2. moins de captures par image ;
3. moins de rayons de reflets d'écran par pixel, puis demi-résolution ;
4. occlusion d'écran en demi-résolution ;
5. qualité d'un niveau en moins pour le terme le plus coûteux, dite.

Chaque étape émet `indirect.budget_step` (étape, terme, cause). Rien ne disparaît sans être dit
(DEC-294 (1), même règle que les ombres). Le budget ne coupe jamais un terme à zéro : la plus basse
étape garde la qualité 1.

### 3.10 La table des chemins (DEC-142, DEC-148)

| Capacité lue au démarrage | Chemin avec | Chemin sans | État sur la machine de mesure |
|---------------------------|-------------|-------------|-------------------------------|
| calcul asynchrone (file séparée) | étapes 2 à 4 en file asynchrone | même travail en file graphique | M2 Max : à mesurer (B-li-2) |
| dessins indirects avec compte écrit par la carte (T-GPU-11) | captures en un lancement par lot | un dessin indirect par sonde du lot | mesuré par `014` |
| sortie en couches (rendu dans plusieurs tranches d'un tableau en une passe) | un lot de sondes en une passe | une passe par sonde du lot | à mesurer |
| atomiques 32 bits sur la mémoire partagée du groupe | intégration ZH3 en un groupe par sonde | réduction en deux passes | partout |
| demi-flottants (G-U1 de `032`) | réserve en demi-flottants | flottants 32 bits, mémoire ×2, dite | M2 Max : présent |
| rayons matériels | **non utilisés en P3** | — | — |
| mémoire de carte basse (lue, `369`) | réserves dimensionnées par le niveau | — | lue |

Aucun chemin ne suppose la mémoire unifiée : les réserves vivent sur la carte ; le processeur ne lit
jamais une sonde.

### 3.11 Plusieurs vues

| Chose | Partagée ou par vue | Règle |
|-------|---------------------|-------|
| volumes locaux, briques précalculées, sondes de reflets | partagés par monde | une seule réserve |
| cascades autour de la caméra | un **jeu** par groupe de vues proches | deux vues dont les caméras sont à moins de `indirect.probes.cascade_share_m` partagent le jeu ; sinon un jeu de plus, au plus `indirect.probes.max_cascade_sets` (2), au-delà la vue lit le jeu le plus proche et le dit |
| occlusion et reflets d'écran | par vue | historiques propres, coupés par les causes de `032` |
| vue miroir d'un plan | par plan et par vue qui le voit | budget commun (§3.27) |
| vues de capture (sondes, plans) | aucune sonde ni reflet d'écran pour elles | `NO_SCREEN_TERMS` ; elles lisent la couche **d'avant** de la réserve, jamais celle qu'elles alimentent |

Un écran partagé (deux joueurs éloignés) a deux jeux de cascades ; l'éditeur et le jeu dans le même
monde partagent le jeu tant qu'ils sont proches.
