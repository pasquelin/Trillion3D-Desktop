# Éclairage global — 3.1 à 3.10 : emboîtement avec `370`, contrat, niveaux, bascule, budget, chemins (partie 1/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

### 3.1 Vue d'ensemble

`370` est l'étage du dessous. Il possède la lumière gardée (sondes), le contrat (`indirect_light`),
la qualité par terme, le budget et le précalcul. Ce design ajoute un **traceur** et ce qui s'en sert.
Il ne garde aucune lumière à lui : la lumière du monde reste dans les sondes de `370` (DEC-149 : une
sonde porte de la lumière, pas des choix).

| Brique P10 | Ce qu'elle fait | Lit | Écrit |
|------------|-----------------|-----|-------|
| scène tracée (§3.12) | structures d'accélération persistantes | coupe de triangles de chaque objet (§3.11) | structures de bas et de haut niveau |
| champ épars (§3.13, §3.14) | distance signée en briques, plus albédo et émission | même coupe | réserve de briques |
| bibliothèque de tracé (§3.18) | `trace_closest`, `trace_any`, `field_sample` | les deux structures | — |
| sondes tracées (§3.19) | rayons depuis les sondes de `370` | bibliothèque de tracé, lumière aux impacts (§3.17) | réserve de sondes de `370` (couche courante) |
| collecte d'écran (§3.20) | rayons depuis les pixels ; leur fin lit les sondes | profondeur, image des surfaces, sondes | diffus fin et occlusion par pixel |
| reflets tracés (§3.21) | un rayon par pixel brillant | idem | reflet tracé et sa confiance |
| débruiteur commun (§3.28) | couleur accumulée, filtre spatial | sorties bruitées, mouvement, profondeur | sorties débruitées |

Toutes les sorties par pixel entrent dans `indirect_light` de `370`. Aucune passe n'écrit la couleur
de scène : la composition reste dans `shade` de `015`, une seule écriture (`370` §3.6).

### 3.2 Ce que P10 ajoute, remplace et garde de `370`

| Partie de `370` | Sur un appareil avec traceur | Sans traceur (ou niveau qui ne le prend pas) |
|-----------------|------------------------------|---------------------------------------------|
| composants `LightProbeVolume`, `ReflectionProbe`, `PlanarReflector`, `BodyOccluders` | **gardés** | gardés |
| réserves de sondes, codage ZH3 et ordre 2, visibilité, cascades, sondes enterrées et dormantes, lecture par pixel (§3.12, §3.15 à §3.17) | **gardés** | gardés |
| capture des sondes par tramage (§3.13) | **remplacée** comme source par les rayons (§3.19) ; gardée pour un volume `captured` dont la capture précalculée existe, et pour le ciel local d'un volume figé | chemin unique |
| rallumage des captures (§3.14) | **remplacé** par l'éclairage des impacts (§3.17) pour les sondes tracées | chemin unique |
| occlusion d'écran par masque de visibilité (§3.22) | **gardée** aux niveaux sans collecte ; **remplacée** par l'occlusion de la collecte quand `gi.gather.replaces_screen_occlusion` est vrai (niveaux haut et sans plafond) | chemin unique |
| occlusion des personnages (§3.23) | **gardée** (hors de l'écran, coût analytique) ; ses formes entrent aussi dans le champ épars (§3.16) | gardée |
| sondes de reflets (§3.24) | **gardées** : elles servent au-delà du seuil de rugosité des rayons et en repli ; leur rallumage passe par l'éclairage des impacts | gardées |
| reflets d'écran (§3.25) | **gardés**, premiers dans la chaîne | gardés |
| plans de réflexion (§3.27) | **gardés** ; la méthode `mirror_view` cède aux reflets tracés quand le plan est couvert par eux (`gi.reflections.replaces_mirror_view`) | gardés |
| chaîne de repli du spéculaire (§3.26) | **complétée** : les reflets tracés s'insèrent entre l'écran et les plans | inchangée |
| précalcul `indirect.bake` (§3.20) | **complété** : source « rayons », même format de briques, même empreinte | inchangé |
| qualité par terme, zone qui baisse, budget et repli ordonné (§3.8, §3.9) | **gardés** ; P10 y ajoute ses termes et ses étapes de repli (§3.8) | inchangés |
| commandes et réglages `indirect.*` (§9) | **gardés** ; P10 ajoute `gi.*` sans doublon | inchangés |

**La règle sans doublon.** Une chose que `370` fait, P10 ne l'écrit pas une seconde fois. P10 change
la **source** d'une donnée de `370`, ou ajoute un **terme** à sa chaîne. Une sonde ne sait pas qui l'a
remplie (`370` §3.3).

### 3.3 Le contrat : celui de `370`, complété

`IndirectQuery`, `IndirectSample`, `indirect_light`, `indirect_volume_irradiance` restent ceux de
`370` §3.6. Ce design ajoute à `shaders/indirect.slang` de `370` **une ligne d'import** par terme
(demande R-EG-1) :

| Ajout | Où dans `indirect_light` | Forme |
|-------|--------------------------|-------|
| diffus de la collecte | étape 1 de `370` §3.6 : si la collecte a une valeur pour le pixel, elle remplace la lecture des sondes au point, fondue par sa confiance | `gi_gather_diffuse(q) -> GatherSample { diffuse, visibility, bent_normal, confidence }` |
| occlusion de la collecte | étape 2 : `visibility` de la collecte prend la place de l'occlusion d'écran quand elle la remplace ; le minimum avec l'occlusion des corps reste | même structure |
| reflet tracé | étape 3 : entre `c_écran` et `c_plan` dans la chaîne de `370` §3.26 | `gi_traced_reflection(q) -> TracedReflection { radiance, confidence }` |

**La chaîne complétée** (seul changement de la formule de `370` §3.26) :

```text
spec = c_écran × reflet_écran
     + (1 − c_écran) × ( c_tracé × reflet_tracé
     + (1 − c_tracé) × ( c_plan × reflet_plan
     + (1 − c_plan) × ( w_sondes × sondes_de_reflets
     + (1 − w_sondes) × cube_du_ciel × visibilité_du_ciel(sonde) ) ) )
```

Sans module P10, `gi_traced_reflection` est la variante neutre (`confidence = 0`) : la formule de
`370` se retrouve à l'identique. Essai `neutral_gi_matches_370_exactly`.

**La version.** `ambient_version` de `370` entre déjà les versions des sources. P10 y ajoute la
version de la scène tracée et celle du champ (§3.27). Les termes d'écran (collecte, reflets tracés)
n'y entrent pas : ils suivent la vue.

### 3.4 Qui possède quoi

| Chose | Propriétaire | Lecteurs |
|-------|--------------|----------|
| scène tracée (structures matérielles, table des instances) | ce design | lui ; `025` (ombres tracées) ; `026` (collisions de particules, si pris) ; `020` (audio) ; `375` (tracé de chemins, configuration « référence ») |
| champ épars et briques de matière | ce design (DEC-349) | lui ; `026` (particules, R-EG-9) ; `024` (brouillard, s'il le demande) |
| bibliothèque `shaders/gi_trace.slang` | ce design | tous les lecteurs ci-dessus |
| cadre commun de débruitage | ce design (DEC-303 (4)) | ce design ; `025` (mode `shadows`) ; `015` (mode `direct`, au choix) |
| réserves de sondes, contrat, qualité, budget | `370` | ce design écrit la couche courante des sondes tracées, par la même passe d'intégration |
| arbre de lumières, table des matières, image des surfaces | `015` | ce design aux impacts |
| `shadow_visibility`, ciel lointain | `024` | ce design aux impacts et aux rayons échappés |
| coupe de la hiérarchie de grappes | `021` | ce design (§3.15) |
| couleur résolue d'avant | `032` | `370` (reflets d'écran) ; ce design ne la lit pas |

### 3.5 Modules au choix (DEC-101) et niveaux de rendu

| Module | Contenu | Défaut d'un projet neuf | Dépend de |
|--------|---------|:---:|-----------|
| `gi_scene` | scène tracée, bibliothèque de tracé, table des chemins | pris | `indirect` (370), `gpu` (rayons ou calcul) |
| `gi_field` | champ épars, briques de matière, `field_sample` | pris | `gi_scene` |
| `gi_probes` | sondes de `370` mises à jour par rayons | pris | `gi_scene`, `indirect_probes` (370) |
| `gi_gather` | collecte d'écran | pris | `gi_probes` |
| `gi_reflections` | reflets tracés | pris | `gi_scene`, `indirect` (370) |
| `gi_denoise` | cadre commun de débruitage, crate partagée `t3dd_denoise` (§3.28) ; modes `diffuse`, `reflections`, `shadows`, `direct`, `path_traced` | pris | `upscale` (032) pour le mouvement |
| `gi_denoise_system` | outils de débruitage des fabricants (MetalFX, DLSS Ray Reconstruction, FSR Ray Regeneration), table de politique unique (§3.33) | non pris | `gi_denoise`, `upscale` |
| `gi_diag` | vues de diagnostic, comptes détaillés | pris en développement, absent d'une sortie « production » (DEC-113) | `gi_scene` |

Un module non pris est absent du jeu livré ; éteint, il ne coûte rien. Sans `gi_scene`, `370` tourne
seul, à l'identique.

**Par niveau de rendu** (`369`, cinq niveaux, DEC-348). Le réglage clé est `gi.tracer`.

| Niveau | `gi.tracer` | Ce qui tourne |
|--------|-------------|---------------|
| 0 `minimal` | `off` | `370` seul |
| 1 `bas` | `off` | `370` seul |
| 2 `moyen` | `auto` | sondes tracées si la table de politique l'ouvre pour l'appareil (§3.6) ; collecte et reflets tracés éteints |
| 3 `haut` | `auto` | sondes tracées, collecte, reflets tracés ; collecte remplace l'occlusion d'écran |
| 4 `sans plafond` | `auto` | idem, plus de rayons, rebonds de reflets, translucide tracé, champ lointain (DEC-146) |

`auto` prend `hardware` là où l'unité dédiée existe, sinon le chemin que la table de politique a
retenu par banc pour cet appareil (`hardware_compute`, `compute_triangles` ou `software`), sinon `off`
(§3.9).

### 3.6 La bascule : par niveau, sans saut, sans rien recalculer

**Ce qui ne bouge pas à une bascule.** Les réserves de sondes gardent leur lumière ; seule la
**source** des mises à jour change. Rien n'est vidé, rien n'est recréé dans l'état de rendu
(LUM-F11).

**Le fondu.** Les sondes neuves ou changées de source se mélangent sur `indirect.probes.blend_images`
de `370`. La collecte et les reflets tracés entrent par leur confiance, qui monte de 0 à sa valeur
sur `gi.switch.fade_images` images. Une bascule vers `off` fait l'inverse. Essai
`switching_tracer_keeps_probe_light` ; B-eg-3 publie la pire image pendant une bascule.

**L'ouverture par la mesure (règle du brief).** La table de politique de l'appareil (`010`) porte,
par terme P10, une clé « ouvert » écrite par B-eg-1 : le terme s'ouvre en `auto` seulement si son
écart FLIP à la référence baisse d'au moins `gi.open.min_flip_gain` sur les scènes du banc, pour un
coût sous le budget du niveau. Sinon `auto` reste `off` pour ce terme, et `gi.status` dit
« fermé par la mesure ». Un utilisateur peut forcer `software` ou `hardware` ; le statut le dit.

**Ce que la bascule ne fait jamais.** Recompiler (toutes les variantes sont prêtes, D6) ; attendre la
carte (D3) ; reconstruire une structure qui existe (le champ et la scène tracée restent construits
tant que leur module est pris, même traceur `off`, s'ils ont un autre lecteur ; sinon ils se
libèrent hors de l'image).

### 3.7 L'ordre dans l'image

| Étape | Section (`014`) | Passe | Lit | Écrit |
|-------|-----------------|-------|-----|-------|
| 1 | piste | `gi_extract`, `gi_plan` | composants, changements de placement, versions, faits de N−1 | listes de mise à jour des structures et des briques ; budget |
| 2 | `Scene` | `accel_update` (§3.12) | coupes de triangles, peaux | structures de bas niveau ; structure de haut niveau si changée |
| 3 | `Scene` | `field_update` (§3.13) | coupes, briques sales | réserve de briques |
| 4 | `Scene` | `probe_trace`, puis `probe_integrate` de `370` (§3.19) | bibliothèque de tracé, lumière aux impacts | réserve de sondes de `370`, couche courante |
| 5 | `Scene` | `reflection_probe_trace` (§3.19) | idem | atlas des sondes de reflets de `370` |
| 6 | `AfterGeometry` | `gi_gather_trace`, `gi_gather_resolve` (§3.20) | profondeur, image des surfaces, sondes | diffus fin bruité |
| 7 | `AfterGeometry` | `gi_reflect_trace`, `gi_reflect_resolve` (§3.21) | idem | reflet tracé bruité |
| 8 | `AfterGeometry` | `denoise_common`, puis un nœud par mode (§3.28) | sorties 6 et 7, mouvement, historiques | sorties débruitées |
| 9 | `Lighting` | `shade` de `015` | tout ce qui précède par `indirect_light` | couleur de scène, une écriture |

Les étapes 2 à 5 ne dépendent pas de la vue : elles vont en file asynchrone quand le graphe le
décide (`012`). Sous Metal, les passes de rayons sont séparées des passes « mesh » (`010` §3.18).

### 3.8 Qualité par terme et budget : ceux de `370`, prolongés

**Les termes neufs** entrent dans la table de `370` §3.8, avec la même règle (qualité effective =
min(voulue, plafond de la zone, plafond du budget) ; la zone ne fait que baisser) :

| Terme | Réglage voulu | Niveaux |
|-------|---------------|---------|
| sondes tracées | `gi.probes.quality` | 0 (capture de `370`) à 4 |
| collecte d'écran | `gi.gather.quality` | 0 (éteinte) à 4 |
| reflets tracés | `gi.reflections.quality` | 0 (éteints) à 4 |
| débruiteur | `gi.denoise.quality` | 1 à 4 (0 interdit tant qu'un terme bruité est actif) |

`TermStatus` de `370` gagne ces quatre lignes (demande R-EG-2). La zone `ImageZone` de `024` gagne
leurs plafonds (même famille « lumière indirecte », R-EG-3).

**Le budget** est celui de `370` (`indirect.budget_ms`, par niveau). Les étapes P10 s'insèrent
**avant** celles de `370`, du moins visible au plus visible, une à la fois, avec l'hystérésis de
`370` :

1. moins de rayons de sondes par image (le suivi s'allonge, dit) ;
2. moins de constructions et de remises en forme des structures par image (les objets mobiles
   gardent la forme d'avant une image de plus, dit) ;
3. collecte : moins de rayons par sonde d'écran, puis sondes d'écran plus espacées ;
4. reflets tracés : demi-résolution, puis seuil de rugosité abaissé ;
5. puis les étapes 1 à 5 de `370` §3.9.

Chaque étape émet `indirect.budget_step` (événement de `370`) avec un terme `gi.*`. Le budget ne coupe
jamais un terme à zéro.

### 3.9 La table des chemins (DEC-142, DEC-148)

Lue au démarrage sur les capacités de `010` §3.18, forçable par `gi.tracer` :

| Capacité lue | Chemin avec | Chemin sans | M2 Max (machine de mesure) |
|--------------|-------------|-------------|-----------------------------|
| requête de rayons dans un shader de calcul | `hardware` ou `hardware_compute` | `compute_triangles` ou `software`, par la politique | présente ; intersection en calcul : à mesurer (B-eg-1) |
| shaders de calcul seuls (WebGPU de `374`, cartes sans interface de rayons) | `compute_triangles` : notre hiérarchie de boîtes, parcours exact en calcul (`006` §3.18) | `software` | mesuré aussi sur M2 Max pour comparer (B-eg-2) |
| unité de rayons dédiée | `hardware` en tête de `auto` | `auto` lit la politique | absente ; famille 9 et plus (M3, A17 Pro) : conçu sans être mesuré |
| structure de haut niveau partitionnée | mise à jour des seules partitions changées | reconstruction de la structure de haut niveau **seulement** quand une instance change | absente : reconstruction au changement, à mesurer (B-eg-2) |
| grappes d'accélération | grappes de `021` tracées directement (§3.15) | coupe de la hiérarchie en triangles | absentes |
| micro-cartes d'opacité (DXR 1.2 ; `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap`) | feuillage découpé résolu par la carte ; fonction d'impact seulement pour les parties « inconnues » (`006` §3.12) | fonction d'impact sur un masque d'opacité | absentes de la machine de mesure : conçu sans être mesuré |
| bits de masque d'instance | quatre sortes de rayon (ombre, lumière globale, reflet, référence) par instance (`006` §3.12) | champ de la table d'instances, lu par les chemins en calcul | présents |
| réordonnancement de l'exécution | rayons de reflets triés par la carte | rayons triés par la passe de tri (§3.21) | absent |
| calcul asynchrone | étapes 2 à 5 en file asynchrone | file graphique | à mesurer (B-eg-2) |
| atomiques 64 bits | construction du champ en une passe | deux passes (plan B de DEC-146) | présentes |
| demi-flottants | briques de matière et historiques en demi-flottants | 32 bits, mémoire ×2, dit | présents |
| agrandisseur débruitant du système | option `gi_denoise_system` | débruiteur commun seul | MetalFX : à mesurer (B-eg-6) |
| mémoire de carte (lue, `369`) | réserves dimensionnées par niveau | — | lue |

Aucun chemin ne suppose la mémoire unifiée. Tous les chemins sont compilés et validés à chaque
contrôle avec des profils de capacités simulés (DEC-142 (3)). Essai `every_tracer_path_selects_from_simulated_caps`.

### 3.10 Plusieurs vues

| Chose | Partagée ou par vue | Règle |
|-------|---------------------|-------|
| scène tracée, champ épars | par monde et par appareil | une seule ; les clipmaps du champ suivent le **jeu de cascades** de `370` §3.11 (même règle de partage, `indirect.probes.cascade_share_m`) |
| sondes tracées | celles de `370` | règles de `370` §3.11 |
| collecte d'écran, reflets tracés, historiques du débruiteur | par vue | coupés par les causes de `032` §3.15 |
| vues de capture de `370`, vues miroir | aucune collecte ni reflet tracé | drapeau `NO_SCREEN_TERMS` de `370` |
| plusieurs GPU (T-GPU-15) | la scène tracée vit sur l'appareil qui trace | aucun partage implicite ; module éteint par défaut |
