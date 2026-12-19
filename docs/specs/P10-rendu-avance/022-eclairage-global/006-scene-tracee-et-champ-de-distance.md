# Éclairage global — 3.11 à 3.18 : la scène tracée et le champ de distance (partie 2/6)
Index : [Sommaire et validation](004-eclairage-global-sommaire-et-validation.md)

### 3.11 Une seule source : la coupe de triangles de chaque objet (EX-6, LUM-F5, CL-11)

**La règle.** Chaque objet donne aux rayons **une** coupe de triangles : un niveau de détail de
`014`, ou une coupe de la hiérarchie de grappes de `021` (§3.15). Les deux structures tracées en
dérivent : la structure matérielle (§3.12) et le champ épars (§3.13). Il n'existe ni carte de
surface, ni champ par maillage cuit, ni maillage de repli distinct.

**Le choix de la coupe.** Le niveau de détail tracé d'un objet est celui dont l'erreur d'écran, vue
depuis la caméra, reste sous `gi.scene.error_px` pixels, plus grossi de `gi.scene.lod_bias` niveaux.
Il change seulement quand l'objet franchit un seuil d'erreur, avec une hystérésis
(`gi.scene.lod_hysteresis`). Un changement de coupe est une mise à jour comme une autre (§3.12).

**Le biais de départ des rayons** vient de l'**erreur connue** de la coupe : décalage le long de la
normale = `gi.scene.bias_scale` × erreur géométrique de la coupe au point (en mètres, fournie par
`014` ou `021`). Aucune valeur par scène. Unreal empile des dizaines de biais pour accorder trois
représentations (CL-11) ; ici une seule erreur, une seule règle. Essai `ray_bias_follows_cut_error`.

**Le terrain et les brins entrent par la même règle.**

| Source | Sa coupe de triangles | Champ épars |
|--------|-----------------------|-------------|
| terrain (`030`) | les tuiles de hauteur à l'erreur `gi.scene.error_px`, triangulées par `030` comme pour l'image ; une tuile change de coupe comme un objet (hystérésis) | construit depuis les mêmes tuiles ; une tuile modifiée (sculpture, déformation) salit ses briques |
| végétation du terrain (`030`) | les instances de `030`, chacune avec sa coupe ; le feuillage garde son masque (§3.12) | idem, masque lu à la construction des briques |
| brins de cheveux et de poils (`371`) | au chemin matériel : la primitive de `371` (sphères balayées, courbes de Metal, sinon boîtes), avec moins de brins au loin (préfixe de `371`) ; sinon les cartes de brins de `371` à leur niveau lointain | jamais de brin dans les briques : la chevelure entre comme une forme de `BodyOccluders` (§3.16), d'albédo moyen ; aucun rayon dans le navigateur (`371`) |

Demande R-EG-16 à `030` et R-EG-17 à `371` : publier ces coupes à une erreur donnée (§13.2 de
`010`).

**Le composant `TraceProxy`** (§4) permet de forcer, par objet : exclu des rayons, coupe imposée,
« mobile » ou « rare », matière simplifiée. Défaut : tiré de l'objet, aucun réglage par objet.

### 3.12 Les structures d'accélération persistantes (EX-9, LUM-F7, LUM-F8)

**Bas niveau.** Une structure par coupe de géométrie, construite une fois, **compactée** par le cycle
sans attente de `010` §3.18, partagée par toutes les instances de la même coupe. Une géométrie
déformée (peau, morphose, déplacement) a une structure « mise à jour permise », **remise en forme**
seulement à l'image où sa pose a changé, sous budget.

**Haut niveau.** Une structure par monde et par appareil, **persistante d'une image à l'autre** :

| Capacité | Mise à jour |
|----------|-------------|
| structure partitionnée (Vulkan NV, aperçu Direct3D 12) | partitions par cellule du monde ; seules les partitions dont une instance a bougé, est apparue ou est partie se mettent à jour |
| sans elle | reconstruction **seulement** à une image où une instance a changé ; les instances mobiles vivent dans une structure de haut niveau à part, petite, reconstruite à chaque image où l'une bouge ; les deux sont lues en séquence par la bibliothèque (§3.18) |

Quand rien ne bouge, aucune des deux n'est touchée. Essai `still_scene_rebuilds_no_tlas`.

**Les budgets, toujours actifs** (Unreal les éteint par défaut, LUM-F8) : `gi.scene.build_triangles_per_image`
(constructions neuves) et `gi.scene.refit_triangles_per_image` (remises en forme), par niveau. Au-delà,
la file d'attente est ordonnée par taille à l'écran ; une instance en attente n'est pas tracée et le
dit (`gi.scene.status`). Une peau en attente garde sa forme d'avant.

**La mémoire.** Réserve `gi.scene.memory_mib` (par niveau et par plateforme). Pleine : les coupes
les plus loin passent au niveau plus grossier, puis sortent des rayons ; dit (`gi.scene_full`). Jamais
un rendu faux (LUM-F10).

**Les opacités découpées** (feuillage). La structure partagée garde **tous** les objets, feuillage
compris. Le test du masque d'opacité se fait par la capacité la plus rapide présente :

| Capacité | Ce qu'elle fait | Où |
|----------|-----------------|----|
| **micro-cartes d'opacité** | une carte de 2 ou 4 états par triangle découpé, construite à la cuisson (P4) ; la carte résout seule les parties pleines et vides, et n'appelle la fonction d'impact que pour les parties « inconnues » | DXR 1.2 (Direct3D 12), `VK_EXT_opacity_micromap` (ratifiée, promue en `VK_KHR_opacity_micromap`) ; lue par `010` §3.18 |
| sans elles | une fonction d'impact lit le masque d'opacité de la matière dans la table de `015` | partout, chemins « triangles en calcul » et logiciel compris |

Une seule fonction d'impact, aucune variante par matière. Réglage `gi.scene.opacity_micromaps`
(`auto`). B-eg-2 mesure le temps des rayons sur la mire feuillage, avec et sans.

**Masques par instance et par sorte de rayon.** Chaque instance porte quatre bits, un par sorte de
rayon : ombre, lumière globale, reflet, référence. Chaque lecteur trace avec le bit de sa sorte. Ainsi
`025` choisit les objets de ses ombres sans rien retirer de la structure. Les bits viennent de
`TraceProxy.ray_kinds` (tous posés par défaut) ; au chemin matériel, ce sont les bits du masque
d'instance de l'API ; aux deux autres chemins, un champ de la table d'instances. Essai
`ray_kind_mask_hides_without_removing`.

### 3.13 Le champ de distance épars (DEC-349, EX-7, LUM-F6, LUM-F12)

**Ce que c'est.** Une distance signée en **briques** de `gi.field.brick_voxels`³ voxels (8³), sur
`gi.field.levels` clipmaps emboîtés autour de la caméra (4), de pas `gi.field.voxel_m` ×
`gi.field.level_ratio`^k (0,1 m et 2 : 0,1 ; 0,2 ; 0,4 ; 0,8 m). Seules les briques qui contiennent une
surface existent (« épars ») : une table d'indirection par clipmap pointe vers une réserve commune.
Distance en 8 bits normés par la demi-diagonale de la brique.

**La construction, sur la carte.** Depuis les coupes de triangles (§3.11), par lot de triangles :
chaque triangle marque les briques qu'il touche ; chaque brique marquée calcule ses distances par
voxel (distance au triangle le plus proche parmi ceux de ses voisines), puis son signe par une
passe de remplissage depuis l'extérieur. Méthode écrite d'après l'article d'AMD (étude `003` §3),
sans lire son code.

**Incrémental.** Une **grille de versions** par brique (même idée que `370` §3.17) : un objet qui
bouge, apparaît ou change de coupe salit les briques de son ancienne et de sa nouvelle boîte. Seules
les briques sales se recalculent, sous `gi.field.bricks_per_image`. Quand la caméra franchit une
cellule, seule la tranche neuve d'un clipmap se construit. Rien ne change : rien ne tourne.

**Les objets mobiles dans le champ** (§3.16) : jamais écrits dans les briques du décor.

**Plein.** Réserve `gi.field.memory_mib`. Pleine : le clipmap le plus fin perd sa partie la plus
loin de la caméra ; un rayon y lit le clipmap suivant ; dit (`gi.field_full`). Essai
`full_field_falls_back_and_says_so`.

**Changer la taille.** La réserve neuve se construit en fond ; l'ancienne sert jusqu'à la fin (aucune
image sans champ). Essai `field_resize_keeps_tracing`.

**Le parcours.** Pas de sphère (la distance donne le pas), niveau le plus fin qui contient le point,
saut des briques vides par la table d'indirection. Impact quand la distance passe sous
`gi.field.hit_threshold` × pas du voxel. Normale = gradient de la distance.

**Les lecteurs.** `field_sample(position) -> FieldSample { distance, normal, level }` est publique
(§3.18) : les particules de `026` y font leurs collisions et leur éclairage de volume (DEC-349,
demande R-EG-9). Tant que P10 n'est pas là, `026` lit la profondeur d'écran (DEC-349).

### 3.14 Les briques de matière : un impact logiciel a une matière (Q-2)

À côté de chaque brique de distance, une brique de matière de `gi.field.material_voxels`³ (4³) :
albédo diffus (RGB 8 bits) et émission (RGB9E5). Elle se remplit **par la même passe** que la
distance : chaque voxel prend la matière du triangle le plus proche, lue dans la table unique des
matières de `015` (DEC-325) au point du triangle (texture d'albédo au niveau de mip qui couvre le
voxel). Aucune « carte de surface » ne se capture (Unreal : rasterise ses cartes dans un atlas,
LUM-F4). Un changement de matière salit les briques de l'objet.

Un métal (albédo diffus nul) garde son reflet par les rayons de reflets (§3.21), qui lisent la vraie
matière au chemin matériel et la couleur spéculaire moyenne de la table au chemin logiciel (champ
`f0` de la brique de matière, 4 octets de plus, réglage `gi.field.store_specular`, vrai par défaut
aux niveaux haut et sans plafond).

**Une matière plus fine près de la caméra.** Au clipmap le plus fin seulement, la brique de matière
prend `gi.field.material_voxels_near`³ voxels : 8³ (un voxel de matière par voxel de distance) aux
niveaux haut et sans plafond, 4³ ailleurs. Les reflets logiciels proches lisent ainsi la couleur au
pas de 0,1 m, pas 0,2 m. B-eg-1 mesure l'écart des reflets logiciels avec 4³ et 8³ sur les mires
miroir et rue ; il publie le niveau où 8³ gagne ≥ `gi.open.min_flip_gain` et fixe ce défaut. La
mémoire est comptée au §6 (`009`).

### 3.15 La géométrie à détail infini dans les rayons (Q-9)

**Avec grappes d'accélération** (aperçu Direct3D 12, Vulkan NV) : chaque grappe de `021` donne sa
structure de grappe à la cuisson ou au chargement de sa page ; la structure d'un objet assemble les
grappes de la coupe tracée. Changer de coupe change la liste, pas les grappes.

**Sans elles** : la coupe de la hiérarchie de `021` à l'erreur `gi.scene.error_px` est convertie en
triangles indexés dans une structure de bas niveau ordinaire, construite sous budget (§3.12). Les
bords verrouillés de `021` garantissent une coupe sans fissure. Le champ épars se construit depuis
la **même** coupe.

**Ce que `021` donne** (demande R-EG-7) : la coupe à une erreur donnée, sans dépendre de la vue de
tramage, et l'erreur géométrique de chaque grappe (pour le biais du §3.11).

### 3.16 Les objets mobiles (retard 1 de `370`, Q-LI-2)

| Genre | Chemin matériel | Chemin logiciel |
|-------|-----------------|-----------------|
| rigide (véhicule, porte qui bouge souvent) | instance dans la structure de haut niveau des mobiles (§3.12) | **champ d'objet** : un petit champ épars dans le repère de l'objet, construit une fois à sa première apparition, gardé en cache par coupe (`gi.field.object_cache_mib`) ; la bibliothèque le parcourt par la transformation inverse de l'instance ; une grille de cellules du monde (`gi.field.mobile_cell_m`) liste les mobiles par cellule |
| déformé (personnage) | structure remise en forme sous budget | **formes de `BodyOccluders` de `370`** (sphères et capsules sur les os), intersectées analytiquement ; leur couleur est l'albédo moyen de la coupe de l'objet |
| rare (seuil de `370` §3.17) | comme le décor | comme le décor : écrit dans les briques, qui se salissent à chaque déplacement publié |

Ainsi un véhicule rouge hors de l'écran teinte le mur, sur les deux chemins. Essai
`moving_object_bounces_off_screen` ; B-eg-1, scène « cour et véhicule ».

### 3.17 La lumière à un impact (EX-14, LUM-F13)

Une seule fonction Slang, `gi_hit_radiance(hit) -> float3`, pour tous les rayons (sondes, collecte,
reflets), en mode `gi.hit.mode` :

| Mode | Direct | Rebond | Usage |
|------|--------|--------|-------|
| `cached` | `gi.hit.light_samples` tirages (1) dans l'arbre de lumières de `015` (`sample_lights`, même code), plus les lumières directionnelles | albédo × irradiance des sondes de `370` au point, **couche d'avant** (tous les rebonds au fil des images, comme `370` §3.14) | sondes et collecte jusqu'au niveau haut ; reflets jusqu'au niveau moyen ; champ lointain toujours |
| `full` | idem, avec la matière complète de la table de `015` (rugosité, spéculaire) au lieu de l'albédo seul | idem | reflets aux niveaux haut et sans plafond ; sondes et collecte au niveau sans plafond |

**Deux réglages, une fonction.** `gi.hit.mode` choisit le mode pour les sondes (§3.19) et la collecte
(§3.20). `gi.reflections.hit_mode` le choisit pour les reflets tracés (§3.21, §3.22). Leurs défauts
par niveau suivent la table ci-dessus (§9 de `009`). Le champ lointain (§3.25) et le second rebond
d'un reflet restent en `cached`.

**L'ombre de la lumière tirée** (`gi.hit.shadows`) :

| Valeur | Ce qu'elle fait |
|--------|-----------------|
| `maps_then_rays` (défaut) | `shadow_visibility` de `024` en requête sans pixel (R-LI-7 de `370`) ; si le point est hors de la couverture des ombres (drapeau de sortie), un rayon d'ombre par la bibliothèque |
| `maps` | `024` seul, le hors-couverture rend la valeur de repli de `024`, compté |
| `rays` | un rayon d'ombre toujours |

Ainsi l'ombre aux impacts est celle de la vue là où elle existe (Unreal recalcule ses ombres à part,
LUM-F13). Essai `hit_shadow_reuses_view_shadows`.

**Le ciel.** Un rayon sans impact lit le cube filtré de `024` au niveau qui couvre son cône, multiplié
par la visibilité du ciel de la sonde la plus proche (`370` §3.18) seulement pour les rayons de la
collecte (une sonde tracée voit le ciel elle-même). Jamais de noir (leçon D-13). Essai
`exhausted_ray_reads_sky_never_black`.

**L'émission** des matières entre telle quelle (leçon D-32, `370` §3.14).

**Aucune permutation** : la matière se lit dans la table de `015` par indice ; aucun pipeline de rayons
par matière, aucun matériau noir de remplacement (LUM-F4).

### 3.18 La bibliothèque de tracé (Q-11)

`shaders/gi_trace.slang`, une seule écriture, importée par tout lecteur :

| Fonction | Ce qu'elle rend | Chemins |
|----------|-----------------|---------|
| `trace_closest(ray, mask) -> Hit { t, instance, primitive, barycentrics, normal, material, flags }` | premier impact | matériel (requête de rayons), triangles en calcul, logiciel (champ, champs d'objets, formes) |
| `trace_any(ray, mask) -> bool` | un blocage quelconque | idem |
| `field_sample(position) -> FieldSample` | distance, normale, niveau | logiciel ; au chemin matériel aussi si `gi_field` est pris |
| variante neutre | aucun impact, `false`, distance infinie | sans `gi_scene` |

**Les trois chemins de tracé.**

| Chemin | Structure | Où il sert |
|--------|-----------|------------|
| matériel | structures de l'API (requête de rayons, §3.12) | cartes à interface de rayons (`hardware`, `hardware_compute`) |
| **triangles en calcul** | notre hiérarchie de boîtes large, construite sur la carte par regroupement local ordonné (méthode H-PLOC, étude `003` §2), parcourue par une pile courte dans un shader de calcul ; même coupe de triangles (§3.11), mêmes instances, mêmes masques | WebGPU (export web de `374`) et cartes sans interface de rayons ; `025` y trace ses ombres exactes |
| logiciel | champ épars, champs d'objets, formes (§3.13, §3.16) | tout appareil ; plus rapide, moins exact |

Le chemin **triangles en calcul** est **exact** : il rend le même triangle que le chemin matériel.
`gi.tracer` gagne la valeur `compute_triangles`. La politique (§3.6) le classe par la mesure, comme
les autres. La structure se construit et se remet en forme sous les budgets du §3.12. Rien ne bouge :
rien ne se reconstruit. Essai `compute_triangles_match_hardware_hits` : sur une même scène, les deux
chemins rendent le même impact (instance, triangle, distance à `gi.trace.compare_epsilon_m` près).
Lot `eclairage-global-L13-triangles-en-calcul` (`010` §14).

**La configuration « référence » (pour `375`, tracé de chemins).** Une configuration à part de la
scène tracée, **construite à la demande** du traceur de `375` et **libérée à son arrêt** :
- la coupe de chaque objet est celle de l'erreur de la vue **sans biais** (`gi.scene.lod_bias` ignoré),
  ou la plus fine résidente si elle est plus grossière ;
- la matière simplifiée de `TraceProxy` est ignorée : la matière complète de `015` sert toujours ;
- aucun objet ne sort en silence : budget ou mémoire plein → l'objet attend et `gi.scene.status` le
  nomme ; l'image de référence attend aussi, jamais un rendu faux.

Elle a ses propres structures ; celles du temps réel restent intactes. Le traceur de `375` appelle
`trace_closest` et `trace_any` de cette bibliothèque, sur ses trois chemins. Commande
`gi.scene.reference` (`build`, `release`, `status`). Essai `reference_scene_drops_no_object`.

**Masques** : décor, mobiles, personnages, transparent, « invisible aux rayons » (`TraceProxy`), plus
les quatre bits de sorte de rayon (§3.12) : ombre, lumière globale, reflet, référence.

**Lecteurs** (§3.4) : `025` y trace ses ombres ; `020` y lit l'acoustique ; `026` y lit le champ ;
`375` (tracé de chemins) y trace sur la configuration « référence ». Aucun lecteur ne construit sa propre structure (Q-11). La table de
haut niveau, ses instances et ses masques sont publiés par `GiSceneResources` (§4).
