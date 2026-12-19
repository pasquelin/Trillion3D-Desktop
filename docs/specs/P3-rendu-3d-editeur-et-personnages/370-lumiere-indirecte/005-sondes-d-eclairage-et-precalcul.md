# Lumière indirecte — 3.12 à 3.21 : les sondes d'éclairage et le précalcul (partie 2/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

Une **sonde** est un point du monde qui garde la lumière qui y arrive de toutes les directions. Ce
design la remplit **sans tracer la scène** : il capture une fois les surfaces autour d'elle par
tramage, puis rallume ces surfaces par calcul aussi souvent que la lumière change (étude `002` §2.1).

### 3.12 Volumes et cascades

**Les cascades autour de la caméra.** Un jeu de `indirect.probes.cascade_count` grilles emboîtées
(5 au niveau moyen), centrées sur la caméra. La grille k a `indirect.probes.cascade_cells` cellules
(défaut 20 × 10 × 20, l'axe court est vertical) et un espacement `indirect.probes.spacing_m` ×
`indirect.probes.cascade_ratio`^k (défaut 0,5 m et 2 : 0,5 m, 1 m, 2 m, 4 m, 8 m ; la dernière couvre
160 m × 80 m × 160 m). Les sondes sont **aux nœuds d'un réseau fixé dans le monde** (multiples de
l'espacement en coordonnées `f64`) : quand la caméra franchit une cellule, la grille glisse d'une
tranche ; seules les sondes de la tranche neuve sont à remplir. Au-delà de la dernière cascade, le
diffus lit les briques précalculées si elles existent, sinon le ciel de `024`.

**Les volumes posés.** Le composant `LightProbeVolume` (§4) pose une boîte du monde avec son propre
espacement, une priorité et une largeur de fondu. Il sert aux intérieurs, aux lieux importants et au
précalcul. Dans sa boîte, il passe devant les cascades ; au bord, les deux se fondent sur `fade_m`
(courbe d'Hermite, comme `024` §3.72). Entre deux volumes, la priorité tranche, puis le plus fin.

**Les trois modes d'un volume** (EX-8, DEC-294 (7)) :

| Mode | Capture | Rallumage | Coût à l'exécution | Usage |
|------|---------|-----------|--------------------|-------|
| `dynamic` | à l'exécution, sous budget | à l'exécution, sous budget | capture + rallumage | éditeur, monde construit en jeu |
| `captured` | précalculée (§3.20), chargée avec la cellule du monde | à l'exécution, quand lumière ou ciel changent | rallumage seulement | défaut d'un jeu livré : l'heure et les lumières bougent, le décor non |
| `baked` | précalculée | précalculé, figé | lecture seulement | appareils modestes, web, scènes figées |

**Les « scénarios d'éclairage ».** L'app de référence cuit un jeu de données par ambiance (jour, nuit,
alarme) et bascule de l'un à l'autre. Le mode `captured` rend ce besoin presque inutile : une seule
capture se rallume pour toute ambiance ; seul `baked` en aurait besoin, et il se recuit par volume.

Les cascades sont toujours `dynamic`, mais elles **lisent d'abord** les captures précalculées qui
tombent sur leurs nœuds (même réseau, §3.20) : un jeu livré en mode `captured` ne capture presque
rien à l'exécution.

### 3.13 La capture des surfaces

**Ce qu'une capture garde.** Pour chaque sonde, une petite image octaédrique de
`indirect.probes.capture_size`² texels (12² au niveau moyen, 32² au précalcul). Chaque texel garde
la **première surface vue** dans sa direction, en 12 octets :

| Champ | Format | Octets |
|-------|--------|:---:|
| distance | demi-flottant, mètres | 2 |
| normale | octaédrique, 2 × 8 bits | 2 |
| albédo diffus | RGB 8 bits | 3 |
| drapeaux : ciel (rien touché), face arrière, surface mobile rare, transparente | 8 bits | 1 |
| émission | RGB9E5 | 4 |

Aucune lumière n'est stockée dans la capture : elle ne change pas quand la lumière change. La capture
ne garde que l'**albédo diffus** : un métal (albédo diffus nul) ne renvoie aucune lumière vers les
sondes. C'est l'approximation classique des sondes diffuses ; le reflet des métaux vient des sondes de
reflets et des reflets d'écran, et `P10/022` lève la limite.

**Comment.** Par le pipeline de `014`, en **vues de capture** groupées (demande R-LI-3) : un lot de
sondes = un lancement, six faces de `indirect.probes.capture_face_px` (8 au niveau moyen) par sonde,
en couches d'un tableau quand l'appareil le porte (§3.10), niveaux de détail grossis par
`indirect.probes.capture_lod_bias`, sans post-traitement, sans transparence (une surface transparente
marque son drapeau et laisse passer). Une passe de calcul rééchantillonne les six faces en texels
octaédriques. Les objets marqués « mobiles » par `014` ne sont pas capturés : ils reçoivent la lumière
(§3.17) mais ne la renvoient pas hors de l'écran (Q-LI-2).

**Quand.** Une sonde se capture :

1. quand elle naît (tranche neuve d'une cascade, volume posé) et qu'aucune capture précalculée ni
   gardée en cache ne tombe sur son nœud ;
2. quand la **version d'une case de géométrie** qui touche sa portée change (§3.17, « objets qui
   bougent rarement ») ;
3. par commande (`indirect.probes.recapture`).

**Sous budget.** Au plus `indirect.probes.captures_per_image` captures par image (64 au niveau
moyen), par priorité : sondes lues par l'image (bit de lecture écrit par `indirect_light`, lu à
l'image suivante), puis distance à la caméra, puis âge. Une sonde qui attend sa capture lit la
cascade plus grossière au même point (initialisation par interpolation) : jamais de noir, jamais de
saut (fondu sur `indirect.probes.blend_images`).

**Le cache des captures.** Les captures vivent dans une réserve sur la carte, indexée par (niveau du
réseau, coordonnées entières). Une sonde qui revient sur un nœud déjà capturé retrouve sa capture
sans retramer. Taille : `indirect.probes.capture_cache_mib` ; éviction de la plus ancienne non lue.

**Pourquoi c'est mieux qu'Unreal.** Unreal capture une sonde de reflets en six rendus complets de la
scène, dans une portée synchrone, avec deux lectures de la carte (`001` §4.2, LIN-F1). Ici une capture
coûte une fraction de vue sans lumière, en lot, sans attente.

### 3.14 Le rallumage

Une passe de calcul, `probe_relight`, traite les sondes de la liste de l'image (au plus
`indirect.probes.relights_per_image`, 2 048 au niveau moyen). Pour chaque texel de capture :

1. **ciel** (drapeau ciel) : radiance du cube filtré de `024` au niveau qui couvre l'angle solide du
   texel ;
2. **surface** : point = position de la sonde + direction × distance ;
   - lumière directe = `sample_lights` de `015` au point, normale du texel, matière diffuse
     (albédo) ; ombre = `shadow_visibility` de `024`, requête sans pixel (demande R-LI-7) ;
   - **rebond** = albédo × irradiance des sondes de la couche **d'avant** au point (§3.17), ce qui
     donne tous les rebonds au fil des images ; échelle `indirect.probes.bounce_scale` (1) ;
   - plus l'émission du texel (leçon D-32 de Trillion3D : un monde éclairé par la seule émission
     rebondit).
3. **intégration** (`probe_integrate`, §3.15) en coefficients, puis mélange avec la valeur gardée.

**Le mélange dans le temps.** valeur = mélange(ancienne, neuve, a), avec a =
`indirect.probes.blend` (0,15) relevé jusqu'à `indirect.probes.blend_fast` (0,6) quand l'écart dépasse
`indirect.probes.change_threshold` (25 % de luminance) : une lampe qu'on allume suit en quelques
images, une petite variation ne scintille pas. C'est une moyenne glissante de lumière : aucun
candidat n'est gardé ni choisi (DEC-149).

**Quelles sondes.** Liste par priorité : sondes dont une source a changé de version (lumière proche,
ciel, capture), sondes lues par l'image, proximité, âge du dernier rallumage. Objectif : chaque sonde
lue rallumée en `indirect.probes.relight_images` images (8). Le temps réel de suivi est publié par
`indirect.probes.status` et mesuré par B-li-10.

### 3.15 Le codage de l'irradiance (Q-8, EX-13)

| Codage | Coefficients | Octets par sonde | Niveaux | Source |
|--------|:---:|:---:|---------|--------|
| ZH3 avec axe de luminance commun | 15 | 30 (demi-flottants) | défaut, niveaux 1 à 3 | Roughton et coll., I3D 2024 |
| harmoniques d'ordre 2 | 27 | 54 | niveau 4, précalcul | Ramamoorthi et Hanrahan 2001 |
| ordre 1 « halluciné » (ZH3 déduit) | 12 | 24 | niveau 0 | Roughton et coll. 2024 |

Le codage est un axe `Constant` des passes (`013`) : toutes les variantes sont préparées au
chargement. Le banc B-li-1 compare les trois à la référence tracée et fixe les défauts.

**Un seul estimateur.** L'intégration se fait en flottants 32 bits dans la mémoire partagée du groupe,
pondérée par l'angle solide exact de chaque texel octaédrique ; le stockage est en demi-flottants,
pré-mis à l'échelle par `indirect.probes.storage_scale` (borne du demi-flottant, leçon D-33 de
Trillion3D). Le ciel entre par les mêmes texels : la lumière du ciel n'a qu'un estimateur, qu'elle
vienne d'un ciel capturé au seuil ou figé (EX-13, LIN-F12). Essai
`sky_irradiance_matches_one_estimator` : sous un ciel uniforme, une sonde sans obstacle rend
l'irradiance analytique à 0,5 % près.

**Le déringage.** Un soleil fort dans le ciel capturé peut faire sonner les harmoniques : la
fenêtre de déringage de Sloan (Activision, « Deringing Spherical Harmonics », cité par l'étude `002`)
s'applique à l'ordre 2 ; ZH3 la porte par construction (axe de luminance). Essai
`strong_sun_never_gives_negative_irradiance`.

### 3.16 Les fuites et les sondes enterrées (Q-1, leçons D-12, D-13)

**La visibilité par moments de distance.** Chaque sonde garde une carte octaédrique de
`indirect.probes.visibility_size`² texels (8²) : moyenne et moyenne du carré de la distance, tirées
**de la capture** (aucun rayon), filtrées par un lobe en puissance du cosinus. À la lecture, le poids
d'une sonde vers le point est la borne de Tchebychev quand le point est plus loin que la moyenne
(Majercik et coll. 2019). La demande de brevet qui la couvrait (US 2021/0012562) est abandonnée selon Google Patents
(étude `002` §2.2) ; ce statut est **à revérifier** dans Patent Center (dossier 16/926529) avant le lot L4.

**Le biais.** Le point de lecture est décalé de `indirect.probes.normal_bias` × espacement le long de
la normale et de `indirect.probes.view_bias` × espacement vers l'œil.

**Les sondes enterrées.** Une capture dont plus de `indirect.probes.buried_ratio` (25 %) des texels
voient une **face arrière** dit que la sonde est dans un mur. Elle se **déplace** dans sa cellule, au
plus de `indirect.probes.max_offset` (0,45 cellule), vers la direction la plus ouverte, puis se
recapture. Encore enterrée : elle s'**éteint** (poids zéro). Le critère est la distance et la face
vue, jamais l'enroulement des triangles (leçon D-12).

**La règle unique** (leçon D-13) : une sonde éteinte, en attente ou sans capture pèse **zéro** ; si
toutes les sondes d'un point pèsent zéro, le point lit la cascade plus grossière, puis le ciel.
Jamais de noir. Essai `dead_probe_weighs_zero_never_black`.

**Les sondes dormantes.** Une sonde dont la capture ne voit aucune surface à moins d'une cellule et
qu'aucun pixel ne lit depuis `indirect.probes.sleep_images` images n'est plus rallumée : elle garde
sa valeur. Elle se réveille au premier bit de lecture.

**Mesure.** B-li-4 : scène « murs fins » (murs de 10, 20 et 40 cm entre une pièce éclairée et une
pièce noire), lumière qui passe le mur, en pourcentage de l'éclairement de la pièce éclairée ; seuil
publié : sous 1 % pour un mur d'au moins une demi-cellule. Mire `mires-indirect-fuites`.

### 3.17 La lecture par pixel et les objets mobiles (EX-15, leçons D-30, D-31)

**Dans `indirect_light`.** Pour le point du pixel : choix de la source (volume posé de plus haute
priorité qui contient le point ; sinon la cascade la plus fine qui le contient avec une marge de
`indirect.probes.cascade_blend` cellules, fondue avec la suivante dans la marge). Puis les huit
sondes de la cellule, pondérées par : trilinéaire × visibilité (§3.16) × poids de côté (une sonde
**derrière** le plan de la surface pèse `indirect.probes.backside_weight`, 2⁻⁸ par défaut ; leçons
D-30, D-31) × poids de direction ((1 + cos)/2)². Les poids se normalisent. Chaque sonde lue lève son
bit de lecture (une écriture atomique par groupe de pixels, pas par pixel).

**Les objets mobiles** (personnages, véhicules) lisent le volume comme tout pixel. Aucun processeur
par objet, aucun cache par objet, aucun téléversement (LIN-F10). Ils ne sont pas dans les captures :
ils ne rebondissent pas hors de l'écran en P3. Le rebond proche à l'écran (§3.22) et l'occlusion des
corps (§3.23) font le lien local.

**Les objets qui bougent rarement** (portes, décor détruit, objets posés par l'éditeur). Ils restent
dans les captures. Une **grille de versions de géométrie** (cases de `indirect.probes.geometry_cell_m`,
4 m) monte la version des cases que leur boîte touche, à chaque changement de placement publié. Les
sondes dont la portée touche une case changée sont recapturées sous budget. Un objet qui bouge plus
souvent que `indirect.probes.rare_motion_images` images est traité comme mobile et le dit
(`indirect.probes.status`).

### 3.18 Le ciel local (EX-4, LIN-F3, R-OCI-13)

Le ciel de `024` est capturé une fois pour toute la scène, loin de tout objet. La **part du ciel qui
atteint un point** vient des sondes : les texels « ciel » d'une capture apportent la radiance du ciel,
les autres non. Un intérieur, un fond de vallée, une rue étroite reçoivent donc le ciel qu'ils voient,
sans réglage. Aucune intensité baissée à la main (l'app de référence baisse la sienne à 80 % quand
l'occlusion manque, CL-13).

**Le cône de visibilité du ciel.** Chaque sonde garde aussi une direction moyenne des texels ciel et
une ouverture (4 demi-flottants). La lecture du cube du ciel pour le spéculaire est multipliée par
l'intersection de ce cône et du lobe (§3.6, point 4). Un sol de grotte ne reflète pas le ciel.

**Brevet évité.** Aucune carte vue d'en haut ne stocke de lumière réfléchie (US 12,263,404,
demande R-OCI-13 de `024`) : nos sondes gardent des surfaces autour d'un point, en trois dimensions.

### 3.19 Rien ne change, rien ne coûte (EX-12, D16, T-RND-29)

| Terme | Il travaille seulement si |
|-------|---------------------------|
| capture | une sonde naît sans capture connue, ou une case de géométrie de sa portée change |
| rallumage | `light_version` (lumières proches de la sonde), version du ciel, version de capture, échelles de la zone, ou une sonde n'a pas convergé (écart > `indirect.probes.converged_threshold` sur les dernières images) |
| glissement des cascades | la caméra franchit une cellule |
| sondes de reflets | comme les sondes (§3.24) |
| occlusion et reflets d'écran | la vue ou la profondeur bouge ; gel après convergence (§3.22, §3.25) |

Quand rien de cela n'arrive, **aucune passe** de ce design n'est enregistrée : la réserve garde sa
valeur, `indirect_light` lit la même chose. Essai `still_scene_submits_no_indirect_pass` (même forme que
l'essai de `032`). B-li-2 publie le coût de la scène immobile : zéro passe, zéro octet écrit.

### 3.20 Le précalcul : le même code poussé à la convergence (DEC-364, Q-6, LIN-F9)

**Ce qui se calcule.** L'outil `indirect.bake` (module `indirect_bake`) fait tourner **la même**
capture (§3.13) et **le même** rallumage (§3.14), sur la carte graphique, sur des sondes plus denses,
plus grandes et plus nombreuses, jusqu'à convergence :

1. **placement adaptatif** en **briques** de 4 × 4 × 4 sondes, sur `indirect.bake.levels` niveaux
   (3), du plus grossier `indirect.bake.coarse_spacing_m` (4 m) au plus fin, rapport 4 (4 m, 1 m,
   0,25 m) ; une brique se subdivise là où la capture du niveau au-dessus voit de la géométrie à moins
   d'une cellule ; budget mémoire `indirect.bake.memory_mib`, les briques fines les plus loin de la
   géométrie partent d'abord ;
2. capture à `indirect.bake.capture_size`² (32²) ;
3. rallumage répété jusqu'à ce que le plus grand écart d'une passe soit sous
   `indirect.bake.convergence` (0,5 %) ou après `indirect.bake.max_bounces` (32) ;
4. écriture par cellule du monde (`P6`), en format lisible sans copie (rkyv).

**Ce qui s'écrit**, selon le mode du volume : `captured` → captures et visibilité ; `baked` → en plus
l'irradiance (ordre 2) et le cône du ciel, figés. Les deux modes viennent du même passage.

**Incrémental.** Chaque brique porte une empreinte : géométrie et matières de sa portée, lumières
prises, ciel (pour `baked`), réglages. Un recuit ne refait que les briques dont l'empreinte a changé
(D10). Essai `bake_rebuilds_only_changed_bricks`.

**Où il tourne.** En tâche de fond de l'éditeur, sous un budget de temps de carte
(`indirect.bake.editor_budget_ms`), ou dans un processus sans fenêtre lancé par la commande (`cook` de
P4 peut l'appeler : `indirect.bake.on_cook`). Sa chute n'emporte pas l'éditeur (D11). Toute carte
graphique du moteur le fait tourner, Mac compris (le bâtisseur matériel d'Unreal est expérimental et
pour Windows seulement, LIN-F9).

**Les lumières.** Une lumière entre dans le précalcul selon `LightSource.indirect_scale` de `015`
(demande R-LI-6 : 1 par défaut, 0 l'exclut). En mode `baked`, une lumière qui change après coup ne
change pas l'indirect du volume, et `indirect.status` le dit (« volume figé : N lumières ont changé
depuis le précalcul »).

**Mesure.** B-li-9 : durée du précalcul de la scène de comparaison sur la machine de mesure, contre
le bâtisseur processeur de l'app de référence sur la même machine ; mémoire des briques ; erreur à la
référence tracée.

### 3.20 bis Les ombres directes figées des lumières fixes (possédées ici)

**Ce que c'est.** L'app de référence range l'ombre de ses lumières fixes dans ses cartes de lumière,
surtout sur mobile. Ici, un module à nous, `indirect_baked_shadows`, la possède. L'outil
`indirect.bake` la calcule avec le reste : pour chaque lumière marquée `LightSource.bake_shadow`
(demande R-LI-6), une carte de profondeur du **décor fixe** vu de la lumière. Projecteur : une carte de
`indirect.baked_shadows.size_px` (512) de côté. Point : une carte octaédrique de même côté. Soleil : des
tuiles par cellule du monde, à `indirect.baked_shadows.sun_texel_m` (0,1 m) par texel ; elles ne
gardent **que** de la profondeur, aucune lumière (brevet US 12,263,404 évité, comme `024`). Budget
`indirect.baked_shadows.memory_mib`, chargé avec les cellules.

**Comment elle sert.** `024` la prend comme une méthode de son échelle par lumière et par distance
(demande R-LI-12) : le décor fixe lit la carte figée ; la carte vive de `024` ne dessine plus que les
objets mobiles ; la visibilité est le minimum des deux. Une lumière fixe qui bouge perd sa carte figée,
passe à l'ombre vive et le dit (`indirect.baked_shadows.status`).

**Mesure.** B-li-11 (`bench/indirect-ombres-figees`) : coût des ombres au niveau `bas` (ombre vive
complète contre figée plus objets mobiles), mémoire, écart à l'ombre vive. Essai
`baked_shadow_matches_live_shadow`.

### 3.21 Face à Unreal

| Unreal (spec `001`) | Ce design |
|---------------------|-----------|
| hors rayons : indirect cuit ou rien (§13) | indirect dynamique sans rayons, mode `captured` qui suit l'heure sans recuit |
| ciel capturé d'un point, un seul actif (LIN-F3, INV-1) | ciel local par sonde ; le ciel lointain reste un (`024`) |
| trois mécanismes pour les objets mobiles, dont un sur processeur (LIN-F10) | un seul, lu par pixel |
| bâtisseur matériel expérimental, Windows seulement ; cartes de lumière et 13 politiques (LIN-F9) | un code, toute carte, aucune carte de lumière (Q-LI-1) |
| volume à briques, 30 Mo, sans rallumage | briques à trois niveaux, budget réglable, mode `captured` rallumable |
| capture qui gèle (LIN-F1) | capture en lot, sous budget, fondue |
