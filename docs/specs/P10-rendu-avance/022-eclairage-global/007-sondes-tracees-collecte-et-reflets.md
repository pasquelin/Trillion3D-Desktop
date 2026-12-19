# Éclairage global — 3.19 à 3.27 : sondes tracées, collecte d'écran, reflets tracés, translucide, lointain, précalcul (partie 3/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

### 3.19 Les sondes de `370` mises à jour par rayons (retard 1, EX-15, LUM-F1)

**Ce qui change.** La passe `probe_trace` remplace la capture et le rallumage de `370` §3.13 et §3.14
comme **source** d'une sonde. Tout le reste est celui de `370` : réseau, cascades, volumes, codage,
intégration (`probe_integrate`, un seul estimateur), mélange dans le temps, visibilité, sondes
enterrées et dormantes, bits de lecture.

**Une mise à jour.** Pour une sonde de la liste : `gi.probes.rays` rayons (64 au niveau moyen), en
directions octaédriques stratifiées, tournées d'une mise à jour à l'autre par une rotation tirée de
la suite déterministe du socle (Philox, lot `socle-philox-slang`). Chaque rayon : `trace_closest` ; à
l'impact, `gi_hit_radiance` (§3.17) ; sans impact, le ciel. La distance d'impact alimente la carte de
visibilité de `370` §3.16 (moyenne et moyenne du carré), comme la capture le faisait. Les texels
« face arrière » comptent pour les sondes enterrées de `370`.

**Les objets mobiles entrent.** La scène tracée les contient (§3.16) : une sonde voit le véhicule et
renvoie sa couleur. C'est le retard 1 de `370`, fermé.

**Quelles sondes, combien.** La liste de priorité de `370` §3.14 (sources changées, lues, proches,
âge), plus une source neuve : la **version des briques ou des instances** dans la portée de la sonde.
Au plus `gi.probes.traces_per_image` sondes par image (par niveau). Objectif : toute sonde lue
retracée en `gi.probes.trace_images` images (8). Le temps de suivi mesuré est publié par
`indirect.probes.status` de `370` (champ `source = rays`) et par B-eg-5.

**Le mélange.** Celui de `370` (`indirect.probes.blend`, relevé par `indirect.probes.change_threshold`).
C'est une moyenne glissante de lumière, aucun compteur ni choix gardé (DEC-149, brevet
US 10,614,613 évité : ni hachage, ni compteur, ni moyenne par compte).

**La capture reste** pour un volume `captured` dont la capture précalculée existe et qu'aucune
version de géométrie n'a sali : le rallumage de `370` y coûte moins qu'un tracé. `gi.probes.prefer_capture`
(vrai) garde ce choix ; B-eg-2 publie la différence.

### 3.20 La collecte d'écran : le détail entre les sondes (retard 3)

**Ce que c'est.** Des **sondes d'écran**, une par tuile de `gi.gather.probe_px` pixels (16), posées
sur la surface du pixel central de la tuile, plus des sondes de complément là où la profondeur ou la
normale de la tuile varient trop (au plus `gi.gather.extra_per_tile`, 2). Chaque sonde d'écran tire
`gi.gather.rays` rayons (32 au niveau haut) dans son hémisphère.

**Étape 1 : le tracé d'écran court.** Chaque rayon marche d'abord dans l'écran, sur la **profondeur
de l'image courante** (pyramide des profondeurs minimales de `015`). Il fait au plus
`gi.gather.screen_steps` pas (16), sur au plus `gi.gather.screen_max_px` pixels (64 au niveau haut).
Un point d'écran compte comme impact si le rayon passe derrière lui de moins de
`gi.gather.screen_thickness_m` (0,25 m). À l'impact d'écran : la couleur éclairée de l'image d'avant,
reprojetée par le mouvement ; le rayon s'arrête là. Ce tracé rend ce que la scène tracée n'a pas :
- le détail fin plus petit qu'une brique du champ ;
- les objets exclus de la scène tracée (`TraceProxy` absent, §3.16) ;
- le feuillage à masque, tel que l'image le montre ;
- les personnages en vrai, là où le chemin logiciel n'a que des capsules (§3.16) ;
- le rebond proche, que l'occlusion d'écran de `370` §3.22 ne fait qu'assombrir.

`gi.gather.screen_trace` (vrai dès le niveau moyen) l'allume par niveau. B-eg-1 le mesure sur la
mire foule (`mires-gi-foule`) : écart à la référence, avec et sans. B-eg-2 publie son temps.

**Étape 2 : le tracé du monde.** Sans impact d'écran, le rayon repart du point où l'écran l'a quitté.
Il fait `trace_closest` jusqu'à sa **portée propre**. À l'impact : `gi_hit_radiance`. Sans impact :
le rayon lit l'irradiance directionnelle des sondes de `370` à son point de fin, dans sa direction.

**La portée d'un rayon est propre à sa direction.** Elle vaut la **distance de visibilité** de la
sonde de `370` la plus proche, lue dans la direction du rayon (moyenne de la carte des moments de
`370` §3.16), × `gi.gather.range_visibility_scale` (1). Un tirage par rayon (Philox du socle) la
module de ± `gi.gather.range_jitter` (0,25). Elle reste entre `gi.gather.range_min_m` (0,1 m) et
`gi.gather.range_max_m` (50 m). Deux directions ont donc deux portées différentes. Aucune portée ne
vient de l'espacement des sondes.

**Pourquoi ce choix (brevet US 12,354,210, étude `003` §7).** La revendication 1 demande un rayon de
**même longueur** dans chaque direction, une longueur **tirée de l'écart des sondes**, puis un tracé
complet seulement après un impact. Ici, la longueur change par direction et vient de la visibilité.
Un impact d'écran arrête le rayon au lieu de lancer un tracé ; un rayon sans impact d'écran continue
seul. Le conducteur fait relire cette conception par un conseil avant L5 (risque §13.3).

**Le guidage.** Les directions sont tirées selon l'irradiance directionnelle des sondes du **monde**
au point (ZH3 de `370`), mêlée à un tirage en cosinus (`gi.gather.guide_mix`, 0,5). Le guidage ne lit
aucune mémoire par pixel ni aucun point d'une image d'avant (brevet US 12,423,906 évité).

**La résolution.** Chaque sonde d'écran intègre ses rayons en ZH3 (même code que `370` §3.15). Chaque
pixel lit les sondes d'écran de sa tuile et des tuiles voisines, pondérées par plan (distance au plan
de la sonde) et normale : c'est un filtre, aucun échantillon n'est choisi ni échangé (DEC-149). La
sortie est l'**irradiance démodulée** (sans albédo), plus :

| Sortie | Usage |
|--------|-------|
| irradiance diffuse | remplace la lecture des sondes au pixel (§3.3) |
| visibilité (part des rayons sans impact, écran ou monde, avant leur portée, pondérée par le cosinus) | occlusion du diffus et cône de l'occlusion spéculaire |
| normale courbée | direction de lecture, cône du ciel |
| confiance | nombre de sondes valides lues ; fond le résultat avec la lecture des sondes de `370` |

**L'occlusion.** Quand `gi.gather.replaces_screen_occlusion` est vrai, la visibilité de la collecte
prend la place de l'occlusion d'écran de `370` §3.22 (qui ne tourne plus pour cette vue). Elle voit ce
que l'écran ne voit pas (derrière les objets, hors champ). L'occlusion des personnages de `370` reste,
par le minimum (`370` §3.23).

**Le temps.** La collecte n'a **aucun historique à elle** : son bruit est la tâche du débruiteur
(§3.28), mode `diffuse`, qui accumule la couleur. **Gel** : vue immobile, versions de la portée
inchangées, historique du débruiteur convergé → aucune passe ; la dernière sortie sert.

**Coût annoncé** (calcul, mesuré par B-eg-2) : 1440p, tuiles de 16 → 14 400 sondes ; 32 rayons →
0,46 M rayons par image au niveau haut.

### 3.21 Les reflets tracés (retard 2, EX-23, REF-F1, REF-F2)

**Qui trace.** Les pixels dont la rugosité est sous `gi.reflections.max_roughness` (0,5 au niveau
haut). Au-delà, la chaîne de `370` §3.26 lit les sondes de reflets puis le ciel, en poids continus
autour du seuil (`gi.reflections.roughness_fade`) : aucun raccord franc.

**Combien.** `gi.reflections.rays_per_pixel` (1), **fixé par niveau**, jamais croissant avec la
rugosité (brevet US 10,621,774 évité, étude `003` §7). Résolution `gi.reflections.resolution`
(demi au niveau haut, pleine au niveau sans plafond).

**La direction.** Tirée selon les normales visibles du lobe (Heitz 2018), comme `370` §3.25.

**Le tri.** Avec réordonnancement matériel : la carte trie. Sans lui : une passe trie les rayons par
direction quantifiée et origine (code de Morton) avant le tracé, si B-eg-3 le montre gagnant
(`gi.reflections.sort`, défaut `measured`).

**Le tracé.** `trace_closest`, portée `gi.reflections.max_distance_m` ; au-delà ou sans impact : le
cube du ciel × visibilité du ciel de la sonde au point. À l'impact : `gi_hit_radiance` dans le mode
`gi.reflections.hit_mode` (§3.17 : `full` aux niveaux haut et sans plafond, `cached` ailleurs). Ce
réglage est distinct de `gi.hit.mode`, qui sert les sondes et la collecte. L'intensité d'un rayon est bornée par
`gi.reflections.max_ray_luminance` (EX-23).

**La reconstruction.** Le reflet d'un pixel mêle son rayon et ceux de `gi.reflections.reuse_neighbors`
voisins (4), **repondérés pour le pixel** : direction recalculée du pixel vers l'impact du voisin,
poids = lobe du pixel sur cette direction divisé par la densité du rayon d'origine (Stachowiak 2015).
Un voisin est **rejeté** si sa profondeur ou sa normale s'écarte au-delà de
`gi.reflections.reuse_max_depth_ratio` et `gi.reflections.reuse_max_normal_deg`, ou si la distance
d'impact du voisin dépasse `gi.reflections.reuse_max_hit_ratio` × celle du pixel (REF-F2) ; les rejets
sont comptés (`gi.cost`). C'est un filtre : rien n'est gardé d'une image à l'autre (DEC-149).

**La confiance** : 1 pour un pixel tracé, fondue au seuil de rugosité et nulle pour un pixel non tracé.
Elle place le reflet tracé dans la chaîne (§3.3).

**Le temps.** Mode `reflections` du débruiteur (§3.30), reprojection par le point reflété.

**Rebonds** (niveau sans plafond) : `gi.reflections.bounces` (1 par défaut, 2 au niveau sans plafond).
Un second rebond trace depuis l'impact d'un miroir, en mode `cached`.

### 3.22 Les sondes de reflets de `370`, rallumées par rayons

Une sonde de reflets `dynamic` ou `captured` de `370` §3.24 garde sa page, son filtrage et sa
normalisation. Avec traceur, ses texels se remplissent par `trace_closest` depuis son centre (même
code que §3.19), sous `indirect.reflections.relight_texels_per_image` de `370`. Les objets mobiles y
entrent. Rien d'autre ne change.

### 3.23 Le translucide et les volumes

| Cas | Ce que fait P10 |
|-----|-----------------|
| diffus d'un translucide, du brouillard, des particules | rien de neuf : ils lisent les sondes de `370` (`indirect_volume_irradiance`), désormais tracées |
| reflet d'une surface translucide (vitre, eau) | aux niveaux haut et sans plafond : un rayon de reflet par pixel translucide, tracé **dans** la passe translucide de `024` par la bibliothèque (requête de rayons ou champ) ; drapeau `TRANSLUCENT_TRACED` neuf de `IndirectQuery` (R-EG-1, R-EG-8) ; réglage `gi.reflections.translucent` |
| réfraction tracée | niveau sans plafond seulement, même passe, un rayon de réfraction, impact en mode `cached` ; réglage `gi.reflections.refraction` (faux sauf sans plafond) |

### 3.24 Les reflets sur les plans

`370` garde ses plans. Quand un plan est couvert par les reflets tracés (rugosité sous le seuil, terme
actif) et que `gi.reflections.replaces_mirror_view` est vrai, sa vue miroir n'est plus rendue : le
reflet tracé la remplace, sans seconde scène. La méthode `projected` reste (elle coûte une passe de
calcul).

### 3.25 Le champ lointain (LUM-F12, CL-4)

**Où il commence.** Au-delà du dernier clipmap du champ et de la portée de la scène tracée proche
(`gi.scene.near_distance_m`). Il s'arrête à `gi.far.distance_m`. Au-delà : les briques précalculées
de `370`, puis le ciel.

**Chemin matériel.** Les coupes HLOD des cellules du monde (`372-monde-ouvert`, demande R-EG-10)
entrent dans une structure de haut niveau à part. Elle se construit au chargement de la cellule,
jamais par image.

**Chemin logiciel : un champ épars par cellule HLOD.** Le mécanisme a quatre parties :
1. Au chargement d'une cellule, une passe de calcul voxelise sa coupe HLOD en briques 8³, comme
   §3.13. Le pas du voxel vaut `gi.far.voxel_m` (2 m). Les briques de matière (§3.14) suivent.
2. Chaque cellule garde sa liste de briques dans un atlas à part, sous `gi.far.memory_mib` (64 Mio).
   Une cellule déchargée rend ses briques.
3. Une grille grossière de cellules, une entrée par cellule chargée, pointe vers sa liste. Le rayon
   y saute de cellule en cellule, puis marche dans les briques de la cellule touchée.
4. À l'impact : `gi_hit_radiance` en mode `cached` (§3.17), sur les briques de matière de la cellule.

La construction se fait sous le budget de chargement de cellule (`cell_load_builds_under_budget`).
Elle peut aussi se faire à la cuisson du monde : `gi.far.build` = `load` ou `cook` (défaut `load`).
Aucune passe ne tourne par image.

**Réglages.** `gi.far.enabled` (vrai aux niveaux haut et sans plafond), `gi.far.distance_m`,
`gi.far.voxel_m`, `gi.far.memory_mib`, `gi.far.build`.

**Mesure.** B-eg-1 le mesure sur la mire vallée (`mires-gi-vallee`, 4 km) : écart à la référence
du lointain, avec et sans. B-eg-2 publie la mémoire, le temps de construction par cellule et le
temps de tracé. Unreal éteint son champ lointain par défaut et le réserve aux rayons matériels. Le
gain « champ lointain au chemin logiciel » ne vaut qu'avec ce mécanisme et ces deux mesures.

### 3.26 Le précalcul par rayons

L'outil `indirect.bake` de `370` §3.20 gagne une source : `indirect.bake.source` = `capture` (défaut
sans traceur) ou `rays` (défaut avec traceur), demande R-EG-4. Même placement en briques, même
convergence, même empreinte, **même fichier**. Avec `rays`, les objets marqués « rares » entrent ; les
mobiles jamais. Essai `bake_by_rays_rebuilds_only_changed_bricks` ; B-eg-7 compare les deux sources
(durée, écart à la référence tracée).

### 3.27 Rien ne change, rien ne coûte (EX-1, EX-17, D16, T-RND-29)

| Travail | Il tourne seulement si |
|---------|------------------------|
| construction et remise en forme des structures | une coupe, une pose ou un placement a changé |
| structure de haut niveau | une instance a bougé, est apparue ou partie (partition touchée seulement, si portée) |
| briques du champ | une brique est sale, ou la caméra a franchi une cellule d'un clipmap |
| sondes tracées | une source de la sonde a changé de version (lumière, ciel, briques ou instances de sa portée, échelles de la zone), ou elle n'a pas convergé (`indirect.probes.converged_threshold` de `370`) |
| collecte d'écran, reflets tracés | la vue, la profondeur ou une version de la portée a changé, ou l'historique du débruiteur n'a pas convergé |
| débruiteur | un de ses modes a reçu une entrée neuve |

Quand rien de cela n'arrive, **aucune passe** de ce design n'est enregistrée. Essais
`still_scene_traces_no_ray`, `still_scene_rebuilds_no_tlas`. B-eg-2 publie : zéro passe, zéro octet
écrit, zéro rayon.

La version publiée par ce design (`gi_version`) = hachage de la version de la scène tracée et de celle
du champ ; elle entre dans `ambient_version` de `370` (R-EG-1).
