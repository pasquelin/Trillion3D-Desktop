# Géométrie à détail infini — 3.7 à 3.11 : matières programmables, objets déformés, feuillage, relief
Index : [010-geometrie-a-detail-infini-sommaire-et-validation.md](010-geometrie-a-detail-infini-sommaire-et-validation.md)

### 3.7 Matières programmables (`dense_programmable`)

**Le problème.** Une matière peut changer ce que le dessin voit : un masque (feuilles découpées), un
décalage de sommets (vent, vagues), un décalage de profondeur, deux faces. Unreal fait un bac de dessin
par matière qui déplace ses sommets ; le nombre de bacs suit le nombre de matières (`NAN-F5`,
`GDI-F4`). `014` envoie aujourd'hui ces paquets au circuit seul, un paquet à la fois, jamais l'objet
entier (`NAN-F7` déjà servi).

**Les classes de raster.** Chaque matière déclare sa **classe de raster** (demande `R-GDI-4` à 015).
Une classe est un ensemble de bits : `masked`, `vertex_offset`, `depth_offset`, `two_sided`. La
matière déclare aussi l'**amplitude maximale** de son décalage de sommets, en mètres. Une matière sans
bit est **fixe** : elle ne paie rien.

**Les recettes.** Le dessin a **une recette par classe et par chemin** (circuit, logiciel), pas une
par matière : seize classes au plus, déclarées au chargement. La partie qui dépend de la matière (le
masque, le décalage) est une **fonction de raster** compilée par 015 à partir du graphe de matière,
séparée de la fonction de surface. Les fonctions de raster de toutes les matières d'une classe vivent
dans une table ; la recette de la classe l'appelle par l'identifiant de matière du paquet (appel
indirect là où la plateforme l'a, sinon un aiguillage écrit au chargement). Le nombre de recettes reste
borné, quel que soit le nombre de matières. Essai `programmable_recipes_are_bounded`.

**La borne totale des recettes.** Les déformations et le relief ne multiplient pas les classes : ils
sont des **lecteurs de sommet** appelés par la même recette, choisis par des bits du paquet lus à
l'exécution (un branchement uniforme par paquet), jamais des permutations compilées. Une recette se
compte donc ainsi :

| Facteur | Valeurs | Pourquoi |
|---|---|---|
| classe de raster | 16 au plus | quatre bits (§3.7) |
| chemin | 2 (circuit, logiciel) | `014` |
| sorte de vue | 2 (couleur et visibilité ; profondeur seule pour 025) | §3.6 ter |
| peau, formes, courbe, relief | 1 | lecteurs choisis par bits du paquet, dans une seule recette |
| briques | 1 recette à part par chemin logiciel | marche dans la brique (§3.9.3) |

Borne : 16 × 2 × 2 + 1 = **65 recettes de dessin** au plus, plus les recettes de calcul comptées au
§9 (bornes, découpe, coupe de rayons, micro-cartes). Le nombre ne dépend ni du nombre de matières, ni
des déformations prises. Le banc `bench/rendu-dense` mesure le coût des branchements par paquet contre
une permutation dédiée ; une permutation ne s'ajoute que sur un gain mesuré, et la borne se réécrit
ici.

**Le tri.** Après la coupe, les paquets se rangent par classe (un compte et une somme préfixe sur la
carte, `noyaux-L1`). Chaque classe se dessine par un lancement indirect. Une classe vide ne lance
rien. Les paquets fixes restent dans le chemin de `014`, inchangé.

**Les bornes.** Un paquet à décalage de sommets voit ses bornes agrandies de l'amplitude déclarée.

**Les distances d'extinction.** Chaque bit coûteux s'éteint au loin, par matière, réglé en taille à
l'écran (pixels) :

| Bit | Réglage | Ce qui reste au-delà |
|---|---|---|
| `vertex_offset` | `render.dense.programmable.offset_fade_px` | positions de repos, en fondu |
| `masked` | `render.dense.programmable.mask_fade_px` | paquet plein ; la couverture du feuillage est tenue par l'aire gardée (§3.9.1) |
| `depth_offset` | `render.dense.programmable.depth_offset_fade_px` | profondeur du triangle |

Un paquet dont tous les bits sont éteints passe dans le chemin fixe de `014` : il ne paie plus rien.
Les rayons suivent les mêmes distances (§3.5.5). Une amplitude dépassée par le programme
est mesurée en essai et dite (`render.dense.material.cost` rend « amplitude dépassée »).

**Le coût dit à l'auteur (Q-10).** `render.dense.material.cost` rend, pour une matière, sa classe, le
temps mesuré par paquet de sa classe sur la carte courante (`bench/rendu-dense`), et un avertissement si
la classe coûte plus de `render.dense.programmable.warn_ratio` fois la classe fixe.

**Les vues d'ombre.** La classe vaut aussi dans les vues d'ombre de 025, sauf si la matière déclare
une ombre simplifiée (`T-RND-38`).

### 3.8 Objets déformés (`dense_deform`)

**Quatre étapes**, lues à la position d'un sommet, dans cet ordre : formes, peau, courbe, puis
**relief** (§3.10). Le relief se lit le long de la **normale déformée**, après les trois
déformations : une ride suit le visage qui bouge. Le décalage de sommets d'une matière (§3.7) vient
en dernier, après le relief.

#### 3.8.1 Peau par paquet

- **Construction** (`t3dd_geometry`). Chaque sommet de chaque niveau garde ses influences au format
  compact de 019 (§3.30 de 019 : huit influences au plus). Les poids des sommets simplifiés viennent
  de la simplification (moyenne pondérée des sommets fusionnés), puis se renormalisent. Chaque paquet
  garde la **liste de ses os** (`BoneSpan`), au plus `render.dense.deform.bones_per_meshlet` (défaut
  32, borne du format 255). Chaque nœud de la forêt garde la liste des os de ses descendants, au plus
  `render.dense.deform.bones_per_node` ; au-delà, le nœud prend la borne de l'instance entière, plus
  lâche, comptée. Un paquet qui dépasse son plafond est **découpé** à la construction, jamais tronqué.
- **Bornes sûres.** La boîte d'un paquet, pour une pose, est l'union de ses boîtes par os, calculées
  sur ses **sommets décodés** (leçon D-16 de Trillion3D), transformées par la matrice de l'os
  (Unterguggenberger et coll., 2021). Une passe par instance animée calcule ces bornes **seulement si
  sa pose a changé**. Essai `skinned_bounds_never_drop_a_visible_meshlet`.
- **Lecture.** Les deux dessins, la surface et les rayons lisent les matrices courantes et précédentes
  de 019 (§3.31 de 019). La matrice précédente donne le vecteur de vitesse exact (032).
- **Plafond de déformation.** Une déformation forte révèle des triangles aplatis aux niveaux
  grossiers. Le réglage de maillage `render.dense.deform.max_edge_m` borne la longueur d'arête à la
  simplification (défaut : aucune borne ; un personnage la reçoit de son modèle de cuisson).

#### 3.8.2 Formes de visage (Q-16)

Unreal reçoit les poids et ne les applique pas (`NAN-F12`). Ici :

- 019 calcule déjà, sur la carte, l'écart de chaque **sommet source** pour les poids non nuls (§3.32 de
  019 : formes factorisées ou creuses), seulement quand les poids changent.
- La construction donne à chaque sommet de la hiérarchie un **sommet source représentant** : lui-même
  au niveau fin ; au niveau grossier, le sommet source le plus proche parmi ceux que la simplification
  a fusionnés en lui. Coût : 4 octets par sommet, seulement pour un maillage à formes.
- À la lecture, un sommet ajoute l'écart de son représentant. Aux niveaux grossiers, l'écart de la
  forme est approché. L'erreur ajoutée est mesurée à la construction et **comptée dans l'erreur du
  groupe** (monotonie gardée) : le choix du détail reste juste.
- **Bornes.** Chaque paquet garde l'amplitude maximale de toutes ses formes (un flottant, somme des
  maxima, sûre car un poids est au plus 1). Un paquet sans forme garde 0 et ne paie rien.

Essai `morph_shows_on_dense_mesh`. Banc `bench/cmp-personnages-denses`.

#### 3.8.3 Courbes

Un maillage posé le long d'une courbe (tuyau, câble, route) reçoit par instance les points de la courbe
dans une table. La lecture d'un sommet le transporte le long de la courbe. Les bornes d'un paquet
suivent la portion de courbe qu'il couvre, agrandie de la courbure maximale. Essai
`curve_deformed_meshlet_bounds_hold`.

#### 3.8.4 Arrêt au loin

Une instance dont la taille à l'écran tombe sous `render.dense.deform.min_screen_px` cesse d'être
mise à jour pour cette vue. Unreal la redessine alors dans sa **pose de liaison** (`GDI-F2`) : un saut
visible. Ici, elle garde sa **dernière pose** : ses bornes, ses structures de rayons et sa peau ne se
recalculent plus, et l'image ne saute pas. Au retour sous le seuil, la pose reprend en fondu sur
`render.dense.deform.resume_ms`. Essai `far_instance_keeps_last_pose`. Le vent du monde (030) peut
garder les arbres animés plus loin : seuil propre `render.dense.foliage.wind_min_screen_px`.

### 3.9 Feuillage (`dense_foliage`)

**Le problème** (brief P10, Trillion3D D-4). Des milliers de feuilles disjointes, chacune sous l'erreur
d'un niveau grossier, ne partagent aucune arête. La simplification ne peut que les retirer. Au loin,
l'arbre devient clairsemé. Unreal y répond par trois parties expérimentales (étude `009` §2).

#### 3.9.1 Aire gardée (premier chemin, sans brevet connu)

- Un maillage se marque « feuillage » (`render.mesh.set_build`, réglage de maillage
  `render.dense.foliage.mode = area`). Défaut pour les modèles d'arbres de 030.
- À la simplification d'un groupe, une pièce disjointe retirée **rend son aire** aux pièces gardées
  voisines : leurs triangles s'agrandissent autour de leur centre, de l'aire perdue. L'erreur de la
  pièce retirée compte son aire (borne par l'aire, comme 014 point 4.1).
- La **couverture** d'un groupe (part de pixels couverts vus selon six directions) se calcule à la
  construction pour chaque niveau. Un niveau dont la couverture s'écarte de plus de
  `render.dense.foliage.coverage_tolerance` de celle de la source est refusé : le groupe garde un
  niveau plus fin (erreur relevée, comptée).
- Les feuilles à masque passent par la classe `masked` (§3.7). Au loin, la part masquée d'une feuille
  agrandie se corrige par un **seuil de masque ajusté au niveau** (la couverture moyenne gardée).

Banc `bench/feuillage-couverture` : écart de couverture au rendu de référence, de 1 m à 2 km.

#### 3.9.2 Pièces instanciées

- Un arbre se décrit par un **tronc** et des **pièces** (branches, feuilles), chacune un maillage dense
  posé N fois dans l'arbre par une transformation. Disque et mémoire : une pièce, N transformations.
- La forêt de l'arbre porte des nœuds « pièce » (`PartRef`) : transformation, maillage de la pièce,
  os qui la porte. Le parcours descend dans la pièce comme dans un maillage. Au loin, un niveau de
  l'arbre **fusionne** les pièces en un maillage simplifié (la hiérarchie de `014` au-dessus des pièces).
- Chaque pièce suit **son os** et ses propres poids (`GDI-F1` : Unreal les bouge en bloc dans la pose de
  liaison). Essai `assembly_parts_follow_their_bones`.
- Plafond de pièces par arbre : `render.dense.foliage.parts_max`, refus nommé au-delà.
- **Dans les rayons.** Par défaut, la coupe de rayons aplatit les pièces de la coupe dans la structure
  basse de l'arbre. **Évaluée** : `VK_AMDX_multi_level_acceleration_structure` (Vulkan, provisoire,
  révision 1 du 2026-11-01) ajoute jusqu'à deux niveaux d'instances ; une pièce y devient une
  structure posée N fois dans l'arbre, et l'arbre une instance du monde. Gain attendu : mémoire (une
  pièce, N poses) et mise à jour par pièce. Chemin `render.dense.rays.parts = auto | flatten | levels`,
  `levels` hors de `auto` tant que l'extension est provisoire ; `bench/rayons-coupe` (ligne
  « pièces ») mesure mémoire, temps de préparation et temps de tracé.

#### 3.9.3 Briques de voxels (après le conseil en brevets)

- **Condition** : le lot `geometrie-a-detail-infini-brevets` et l'avis du conseil (030 le demande
  déjà, `T-NON-34` est la même prudence). Sans avis, le sous-chemin est **bloqué et dit**.
- **Forme.** Au loin, quand l'erreur d'un groupe en briques est plus petite que celle de ses triangles,
  le niveau passe aux briques. Une brique couvre 4 × 4 × 4 voxels : 64 bits d'occupation, plus des
  attributs agrégés par brique (couverture selon la direction, couleur moyenne, distribution des
  normales ; Zhou et coll., 2025). Un paquet de briques en tient au plus `render.dense.foliage.bricks_per_meshlet`.
- **Dessin.** Le dessin logiciel de `014` trace les briques par une marche dans la brique, pixel par
  pixel, et écrit le tampon de visibilité avec l'identité (paquet, voxel). La surface lit les attributs
  agrégés. La peau déplace la brique par l'os de son centre.
- **Pour 372** (`R-MO-13`) : `t3dd_geometry::build_bricks` construit les briques d'un ensemble
  d'objets, appelable par `t3dd_world_build` pour la couche `bricks` du lointain.

#### 3.9.4 Vent

Le vent est le champ du monde de 030. Une passe lit le champ à la position des os d'arbre et écrit
leurs poses dans le tampon de 019, seulement pour les arbres au-dessus du seuil de vent. Rien n'est
importé à part (`GDI-F6`). Essai `wind_field_moves_dense_bones`.

### 3.10 Relief par la matière (`dense_displace`)

**Le problème.** Une matière déplace la surface le long de la normale (carte de hauteur, graphe de
matière). Unreal découpe à chaque image, sans rien garder ; il tronque au-delà de 2 Mi morceaux ; le
taux est unique ; la réduction au loin est une constante (`NAN-F14`, `GDI-F3`).

**Construction.** La matière déclare son amplitude (min et max le long de la normale, `R-GDI-4`).
Chaque paquet garde ses **bornes de relief** (`DisplaceBound`). Le parcours et l'occlusion de `014`
emploient les bornes agrandies.

**Relief cuit, en option.** Unreal offre un relief cuit à la construction : des cartes de
déplacement dans les réglages d'un maillage (étude `009` §6). Ce design le garde **en option** par
maillage : `render.dense.displace.bake = off | on` (réglage de maillage). `on` découpe et déplace le
maillage source à la construction, depuis une carte de hauteur, puis bâtit la hiérarchie dessus.
Aucun coût à l'image ; plus de disque et de mémoire ; ni animation du relief, ni réglage à chaud.
`render.mesh.get` rend la taille avant et après. C'est aussi la forme de l'export web (chemin 1).
Essai `baked_displacement_matches_runtime_dicing` (écart FLIP borné entre les deux chemins).

**Découpe à l'image.**

1. Pour chaque triangle d'un paquet à relief, le **facteur de chaque arête** est sa longueur à l'écran
   divisée par le taux de la matière (`render.dense.displace.dice_px`, par matière et par vue). Le
   facteur dépend **de l'arête seule** : deux triangles voisins le calculent pareil. **Aucune fissure.**
2. Un triangle trop grand se coupe récursivement en morceaux (file de travail sur la carte, réserve
   choisie par `bench/relief` entre une file simple et les arbres binaires concurrents de Benyoub et
   Dupuy, 2024). Un morceau assez petit se change en grille régulière de micro-triangles.
3. Les morceaux sont écartés par leurs bornes déplacées (tronc, occlusion à deux phases de `014`).
4. Les micro-triangles passent au dessin logiciel ou au circuit, comme les autres (`014`).
5. Au-delà d'une distance où l'amplitude vaut `render.dense.displace.fade_px` pixels, le relief s'éteint
   en fondu : la surface de base reprend. Le facteur de réduction au loin est
   `render.dense.displace.far_reduction`, par matière.

**Rien ne se refait à l'arrêt.** Une instance immobile, sous une vue immobile, garde ses
micro-triangles dans un **cache de relief**, sous budget (`render.dense.displace.cache_mib`, compté
dans le budget de `014`). La clé : instance, paquet, facteurs, version de la matière. Au mouvement, la
découpe se refait pour les paquets dont un facteur change. Essai `still_displaced_view_dices_nothing`.

**Instance animée.** Le cache garde la **topologie** de la découpe (morceaux et grilles), en
coordonnées de la surface de repos, pas les positions. La clé d'une instance animée : instance,
paquet, facteurs, version de la matière, **version de topologie** de la déformation (elle change
seulement si un os ou une forme sort de ses bornes de construction). Une nouvelle pose ne change pas
la clé : la passe de positions relit formes, peau, courbe et relief sur la topologie gardée, sans
redécouper. Les facteurs se calculent sur la pose courante ; un facteur qui change refait la découpe
du seul paquet. Essai `animated_relief_reuses_its_topology`.

**Jamais de troncature muette.** La file de morceaux grandit au point de service. Si elle déborde
dans une image, les morceaux restants se dessinent **sans relief** (surface de base, jamais un trou),
le débordement est compté et dit par `render.dense.displace.stats`. Essai
`patch_overflow_is_counted_never_silent`.

**Rayons.** Voir §3.5.5. **Ombres.** Les vues de 025 découpent à leur propre taux
(`render.dense.displace.shadow_dice_px`).

### 3.11 Ce qui reste aux niveaux de détail classiques

| Cas | Pourquoi | Ce qui est dit |
|---|---|---|
| maillage sous `render.dense.min_triangles` | `014` : le choix objet par objet suffit | `render.mesh.get` |
| matière translucide | ordre de dessin ; la transparence a son chemin (`T-RND-17`) | « translucide : chemin classique » |
| cheveux en brins, tissu simulé | 371, 376 | renvoi au module |
| déformation que la carte calcule par sommet hors de ce design (simulation, tissu) | les sommets changent tous à chaque image ; aucune hiérarchie ne tient | « déformation par sommet : chemin classique » |
| plateforme sans géométrie dense | `014` point 4.9 | `render.status` |

La frontière se décide **par paquet** et **sans lecture de la carte** : la classe de raster, les os et
le relief sont des données cuites ; les poses et les poids viennent de 019 sur la carte.
