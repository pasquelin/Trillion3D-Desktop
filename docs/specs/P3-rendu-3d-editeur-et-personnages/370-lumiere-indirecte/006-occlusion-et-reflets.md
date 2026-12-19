# Lumière indirecte — 3.22 à 3.28 : l'occlusion et les reflets (partie 3/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

### 3.22 L'occlusion à l'écran et le rebond proche (Q-9, LIN-F14)

**Une méthode : le masque de visibilité** (Therrien, Levesque, Gilet 2023 ; étude `002` §4). Pour
chaque pixel, `indirect.screen_occlusion.slices` tranches de l'hémisphère (2 au niveau moyen, tournées
d'une image à l'autre) ; dans chaque tranche, `indirect.screen_occlusion.steps` pas dans la profondeur
(8). Chaque échantillon couvre un intervalle d'angles, de son avant à son arrière, l'arrière à
`indirect.screen_occlusion.thickness_m` (0,25 m) derrière lui. Les secteurs couverts lèvent leurs
bits dans un masque de `indirect.screen_occlusion.sectors` bits (32). La lumière passe derrière une
surface fine : un poteau devant un mur n'obscurcit pas tout le mur.

**Ce que la passe donne, en une fois :**

| Sortie | Format | Usage |
|--------|--------|-------|
| visibilité (part des secteurs libres, pondérée par le cosinus) | 8 bits | occlusion du diffus indirect |
| normale courbée (direction moyenne libre) | octaédrique 2 × 8 bits | direction de lecture des sondes ; cône de visibilité |
| rebond proche (lumière des secteurs couverts, lue dans `previous_resolved` au point touché) | R11G11B10 | ajouté au diffus, borné par la part occluse |

**Les rebonds multiples** : la visibilité passe par le terme selon l'albédo de Jimenez et coll. (2016),
qui éclaircit l'occlusion sur les surfaces claires. **L'occlusion spéculaire** : intersection du cône
(normale courbée, ouverture tirée de la visibilité) et du lobe (§3.6).

**Ce qui n'est pas fait** (brevet US 8,878,849, actif jusqu'au 2032-02-02) : jamais un terme
d'occlusion d'horizon et un terme d'occlusion de normale calculés à part puis combinés. Le masque
compte des secteurs. Le conseil relit ce point avant la vente (§13.3).

**L'échelle.** Le rayon de recherche vaut `indirect.screen_occlusion.radius_cells` × l'espacement de
la cascade la plus fine au point (1 par défaut, borné par `indirect.screen_occlusion.radius_max_m`) :
l'écran couvre le contact, les sondes couvrent le reste, sans compter deux fois (leçon EX-34 de
Trillion3D).

**Résolution et historique.** Demi-résolution aux niveaux 1 et 2, pleine aux niveaux 3 et 4 ; un
historique du graphe de deux couches, `indirect.screen_occlusion.history_images` images (6), puis un
filtre spatial guidé par la profondeur et la normale. L'historique est **coupé** par toute cause de
`032` §3.15 (coupure de caméra, téléportation) et ne garde rien d'un pixel au mouvement inconnu (bit 5
du masque de `015`). Il est à la taille de rendu : à un pas de résolution dynamique, il est rééchantillonné,
pas vidé (leçon D-37). **Gel** : vue immobile, profondeur inchangée et historique convergé → la passe
n'est plus enregistrée ; la dernière sortie sert.

**Les normales.** Image des surfaces de `015` quand elle existe avant la lumière (R-LI-1) ; sinon
reconstruites depuis la profondeur. Essai `occlusion_without_surface_image_is_said`.

### 3.23 L'occlusion des personnages (Q-10)

**Ce que c'est.** Un personnage cache la lumière indirecte autour de lui, même hors de l'écran : le
sol sous ses pieds, le mur contre lequel il s'appuie. L'occlusion à l'écran ne voit pas ce qui est
hors champ ; les sondes ne voient pas les objets mobiles. Ce terme comble ce trou.

**Le composant** `BodyOccluders` (§4) : une liste de sphères et de capsules attachées aux os, tirée
du squelette à l'import (P4) et retouchable dans l'éditeur. La pose vient de `019` (demande R-LI-9),
publiée au pas : aucun calcul de pose ici.

**Comment.** Une passe range les formes visibles (vue plus `indirect.body.range_m`) par tuile de
`lighting.tile_px` (`015` §3.8), au plus `indirect.body.max_per_tile` (16) par tuile, les plus proches
d'abord, le dépassement compté. Dans `indirect_light`, pour chaque forme de la tuile :

1. occlusion ambiante analytique (part de l'hémisphère cachée par la sphère, ou par la capsule prise
   comme sphère au point le plus proche) (Iwanicki 2013) ;
2. occlusion directionnelle : intersection du cône vers la direction principale de l'indirect (normale
   courbée de la sonde au point) et du cône de la forme ; ouverture `indirect.body.cone_deg` (règle la
   pénombre) ;
3. portée bornée : poids à zéro au-delà de `indirect.body.range_scale` × rayon.

Le résultat multiplie le diffus et le spéculaire indirects. Avec l'occlusion d'écran, on prend le
**minimum**, pas le produit : un pied à l'écran n'est pas obscurci deux fois. Essai
`body_and_screen_occlusion_never_double_darken`.

**L'ombre directe par capsules** (possédée ici, Q-10). Les mêmes formes donnent une ombre directe
douce pour les `indirect.body.direct_lights_max` lumières les plus fortes qui touchent la tuile (le
soleil d'abord) : intersection du cône vers la lumière, d'ouverture tirée du diamètre de la source,
et de chaque forme. La fonction Slang `body_direct_shadow(position, light, cone)` est publique ;
`shadow_visibility` de `024` la multiplie (demande R-LI-13). Réglage `indirect.body.direct_shadows` :
`off`, `beyond_maps` (défaut : seulement là où la méthode d'ombre de `024` ne tient pas le personnage,
au-delà de sa distance ou avec les ombres figées du §3.20 bis), `always`. Essai
`body_direct_shadow_only_beyond_shadow_maps`.

**Coût.** Par tuile qui contient des formes seulement ; zéro sans personnage. B-li-8 publie le coût à
1, 10 et 100 personnages, occlusion et ombre directe à part.

### 3.24 Les sondes de reflets (EX-8, LIN-F7, Q-4)

**Le composant** `ReflectionProbe` (§4) : une forme d'influence (sphère ou boîte), une forme de
parallaxe (par défaut la même), une taille propre `size_px` (32 à 1 024, défaut 128), un mode
(`dynamic`, `captured`, `baked`, comme §3.12), une priorité, un fondu au bord.

**La réserve.** Un atlas octaédrique en pages de taille puissance de deux ; chaque sonde prend une
page de **sa** taille, avec ses niveaux de rugosité. Capacité : `indirect.reflections.pool_mib` (par
niveau). Aucun nombre maximal fixe : au-delà de la capacité, la sonde de plus basse priorité, puis la
plus loin de la caméra, n'est pas chargée, et c'est dit (`indirect.reflections.status`). Ajouter une
sonde prend une page ; rien n'est recopié (LIN-F7, CL-6).

**Capture et rallumage.** Comme une sonde d'éclairage (§3.13, §3.14), à la taille de la sonde : la
capture garde les surfaces (12 octets par texel, modes `dynamic` et `captured`) ; le rallumage calcule
la radiance de chaque texel (lumière directe, ombre, émission, diffus des sondes d'éclairage au point,
ciel). Puis le **filtrage** par rugosité en deux passes (Manson et Sloan 2016) vers les niveaux de la
page. Mode `baked` : seule la radiance filtrée est gardée.

**Formats et mémoire.** Radiance filtrée en R11G11B10 flottant (4 octets par texel) ; une page de 128²
avec ses niveaux pèse environ 85 Kio ; la capture d'une sonde rallumable ajoute 192 Kio. À même finesse
d'angle, une sonde figée pèse **2 à 3 fois moins** qu'un cube de demi-flottants à quatre canaux
(calcul : format deux fois plus petit, texels octaédriques plus réguliers) ; une petite sonde ne paie
pas la taille de la plus grande (l'app de référence impose un côté à toutes, 256 Mio par sonde à 2 048,
`001` §7). B-li-7 publie la mesure.

**La lecture par pixel.** Une passe range les sondes par tuile d'écran, avec l'intervalle de
profondeur de la tuile ; au plus `indirect.reflections.max_per_tile` (8). Dans `indirect_light`, les
sondes de la tuile sont prises par **priorité décroissante, puis volume croissant** ; chacune ajoute
son poids (fondu au bord × parallaxe valide) jusqu'à un total de 1. Parallaxe corrigée par boîte ou par
sphère (Lagarde et Zanuttini 2012). Cuites et en direct suivent **la même règle** : aucun mode du projet
ne les exclut (EX-8, INV-4 abandonné).

**La normalisation par l'irradiance.** La radiance lue est multipliée par le rapport de l'irradiance
des sondes au pixel à celle au point de capture (gardée avec la sonde), borné dans
[`indirect.reflections.normalize_min`, `indirect.reflections.normalize_max`] (0,25 ; 2). Une sonde
capturée au soleil ne fait pas briller un coin sombre (CL-7 de l'app de référence, faite sans cartes
de lumière).

**Les rafraîchissements.** Une sonde `dynamic` ou `captured` se rallume quand ses versions changent
(§3.19), sous `indirect.reflections.relight_texels_per_image` ; se recapture quand sa géométrie change,
sous `indirect.reflections.captures_per_image`. Le résultat neuf se fond sur
`indirect.reflections.blend_images`. À une téléportation, aucune rafale : les sondes neuves se fondent
depuis le diffus des sondes d'éclairage (l'app de référence en rend trois d'un coup et retire les
autres sans fondu, `001` §4.4).

### 3.25 Les reflets d'écran (Q-3, EX-7, LIN-F6, DEC-364)

**La source** : `previous_resolved` de `032` (§3.14 de `032`), la couleur opaque résolue de l'image
d'avant, pré-exposée. Le retard d'une image est réduit par la **reprojection du point touché** :
position du point → vitesse du pixel touché (`014`) → coordonnées de l'image d'avant.

**Le tracé.** Dans une pyramide de la profondeur la plus proche, parcourue niveau par niveau (étude
`002` §5.1). La pyramide de `014` sert si elle garde la borne utile ; sinon une passe de réduction en
une seule passe la construit ici (comptée dans `indirect.cost`). Direction tirée selon les normales
visibles du lobe (Heitz 2018). Rayons par pixel, pas maximaux et cadence par niveau :

| Niveau | Rayons par pixel | Pas maximaux | Cadence | Rugosité au-delà de laquelle on ne trace plus |
|:---:|:---:|:---:|---------|:---:|
| 0 | — | — | éteints | — |
| 1 | 1 | 16 | quart de résolution | 0,3 |
| 2 | 1 | 32 | demi-résolution ; quart pour les surfaces floues | 0,5 |
| 3 | 1 | 64 | pleine pour les miroirs, demie pour les floues | 0,6 |
| 4 | 2 | 128 | pleine | 0,8 |

Chaque cellule est un réglage (§9) ; les valeurs sont « à mesurer » par B-li-6.

**La résolution.** Le reflet d'un pixel est la moyenne, pondérée par le lobe, des points touchés par
ses rayons et ceux de ses voisins (`indirect.screen_reflections.neighbor_rays`, 4). C'est un filtre :
aucun point n'est choisi ni gardé d'une image à l'autre (DEC-149). Puis un historique du graphe,
reprojeté par la parallaxe du point réfléchi.

**La confiance** (0 à 1), par pixel : fondu au bord de l'écran
(`indirect.screen_reflections.edge_fade`), rayon sans impact, impact derrière une surface plus épaisse
que l'épaisseur supposée, face arrière, rugosité au-delà du seuil, pixel transparent. Elle pondère le
reflet dans la chaîne du §3.26.

**L'exposition.** Le reflet lu est multiplié par (pré-exposition courante ÷ pré-exposition d'avant),
tirées de l'état d'exposition (`032` §3.5). Essai `reflection_follows_an_exposure_jump`.

**Les rejets** (EX-7) : historique coupé par toute cause de `032` §3.15 ; un pixel au mouvement
inconnu (bit 5 du masque) ne lit pas son historique ; un impact sur un pixel au mouvement inconnu perd
sa confiance.

**Gel** comme l'occlusion (§3.22). **Repli** jamais vers un rayon dans la scène en P3 (brevets d'EA,
étude `002` §5.1).

### 3.26 La chaîne de repli du spéculaire (EX-6)

Pour chaque pixel, dans `indirect_light`, en poids continus :

```text
spec = c_écran × reflet_écran
     + (1 − c_écran) × ( c_plan × reflet_plan
     + (1 − c_plan) × ( w_sondes × sondes_de_reflets
     + (1 − w_sondes) × cube_du_ciel × visibilité_du_ciel(sonde) ) )
```

`c_écran` vient du §3.25, `c_plan` du §3.27, `w_sondes` de la somme des poids du §3.24. Aucun choix
tout ou rien, aucune coupure franche à la sortie de l'écran (LIN-F6). La vue de diagnostic `source`
colore chaque pixel par sa part de chaque source. `P10/022` insère ses reflets par rayons entre l'écran
et les plans, par la même forme.

### 3.27 Les plans de réflexion (Q-5, LIN-F8)

**Le composant** `PlanarReflector` (§4) : un rectangle du monde, une méthode, des fondus (distance au
plan, angle), une distorsion par la normale, une fraction de résolution.

| Méthode | Ce qu'elle fait | Coût | Limite |
|---------|-----------------|------|--------|
| `projected` (défaut) | reflets projetés par pixel (Cichocki 2017) : chaque pixel de l'image d'avant est projeté par symétrie sur le plan ; les trous lisent les sondes | une passe de calcul, aucune scène rendue | ce que l'écran voit seulement ; miroir net, flou par la rugosité ensuite |
| `mirror_view` | une vue de capture de `014`, en miroir, avec plan de coupe oblique, à `indirect.planar.resolution_fraction` (0,5), anticrénelage `edge_antialias` de `032` | une vue de plus | coûteuse ; seulement quand elle change |

**Rien ne change, rien ne coûte.** Une vue miroir ne se rend que si la caméra, le plan, ou une version
de la scène dans son champ change ; sinon la dernière image sert (essai `still_mirror_renders_nothing`).
Au plus `indirect.planar.max_mirror_views` vues miroir par image (2), les plus grandes à l'écran
d'abord ; les autres prennent `projected` et c'est dit. Aucun nombre de vues figé (INV-7).

### 3.28 Les cas limites de la spec

| Cas (spec `001`) | Réponse |
|------------------|---------|
| CL-1 ciel statique, éclairage statique : rien n'éclaire avant le précalcul | un volume `baked` sans précalcul se comporte en `dynamic` et le dit ; jamais rien d'éteint en silence |
| CL-2 capture lourde au lancement | les captures précalculées arrivent avec les cellules ; à défaut, capture sous budget pendant la porte de chargement (`328`) |
| CL-3 changement de résolution en plein cycle | nos réserves sont dans le monde : aucun effet ; les historiques d'écran se rééchantillonnent |
| CL-4 cube fourni en 32 bits | le ciel fourni est le sujet de `024` |
| CL-5 plans de réflexion : fondus, champ, au-delà de deux vues | fondus et distorsion par plan ; vues en trop passées en `projected`, dit |
| CL-6 redimensionnement du tableau de cubes | aucun : pages de l'atlas |
| CL-7 mélange des sondes avec l'indirect diffus | normalisation par l'irradiance (§3.24) |
| CL-8 reflets d'écran sans anticrénelage temporel | `previous_resolved` existe avec toute méthode de `032` ; sans historique (`off`), confiance réduite par `indirect.screen_reflections.no_history_confidence`, dit |
| CL-9 qualité basse qui coupe le lobe | chaque niveau garde le tirage par le lobe |
| CL-10 composition sautée selon les matières | aucune passe de composition |
| CL-11 champ de distance | aucun en P3 |
| CL-12 briques au-delà du budget | même règle (§3.20) |
| CL-13 intensité du ciel baissée à 80 % | jamais : l'occlusion du ciel est dans les sondes |
| CL-14 particules absentes des captures | elles bougent : jamais capturées ; leurs lumières passent par la table des lumières de `015` (R-PTC-3 de `026`) et rallument donc les sondes ; le brouillard et les particules lisent le volume (`indirect_volume_irradiance`, demande R-LI-11) |
