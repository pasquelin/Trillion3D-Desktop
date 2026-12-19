# Terrain et végétation — 3.21 à 3.28 Le rendu du sol : nœuds, paquets, fondu, source, matière, texture virtuelle, horizon, repos
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

**Les choix de ce chapitre face à Unreal**

| Unreal fait (`001`) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| niveau continu par section, calculé sur le processeur et envoyé à chaque image, pour chaque vue (flux B, TVG-F1) | quadtree parcouru sur la carte, un lancement par niveau ; rien si la vue et le sol sont immobiles | 0 µs de processeur par image ; 0 passe à l'arrêt | `bench/terrain`, `still_terrain_submits_nothing` |
| élimination par tuile de 4 × 4 mailles, champ de vision seul, boîte de la hauteur de toute la section, coupée avec les ombres virtuelles (TVG-F22) | boîte par paquet de 8 × 8 mailles, deux phases d'occlusion de `014`, jamais coupées | triangles cachés derrière une colline écartés (≥ 30 %, à mesurer) | `bench/terrain` (« vallée ») |
| un dessin par niveau et par composant | les paquets du sol vont dans la liste visible ; quatre dessins par phase pour toute la scène | dessins indépendants de l'étendue | `draw_count_does_not_grow_with_instances` |
| fondu entre niveaux sur une bande au bord de chaque section (0,1 de la section) | fondu de chaque sommet vers la grille parente, par la distance (CDLOD) | aucune bande, aucune fissure | `seams_bit_exact_all_level_pairs` |
| terrain dessiné jusqu'à cinq fois (classique, grille fixe pour textures virtuelles, eau, éclairage global, géométrie virtualisée) (TVG-F17) | une seule représentation, pour l'image, les ombres, les rayons (`022`) | moins de dessins, aucune divergence | compte des passes |
| couches mélangées dans un graphe de l'auteur, une lecture par couche (CL-4) | indices de 16 bits, quatre voisins, mélange par hauteur ; texture virtuelle quand elle existe | coût de pixel constant | `prep-terrain-matiere` |
| ombres lointaines par cartes d'ombre seules | horizon cuit, lu par la tranche lointaine de `024` | ombre des montagnes jusqu'à 20 km pour un coût fixe | `B-terrain-horizon` |
| relief fin par subdivision, ombres tirées d'un maillage de repli (§3.25 bis) | niveaux sous le niveau 0, déplacement par la carte de hauteur de la matière, même surface pour l'image et les ombres | ombres justes, aucune fissure, triangles seulement où le relief se voit | `bench/terrain` (« relief fin »), `prep-terrain-deplacement` |

### 3.21 Le choix des nœuds sur la carte (EX-4, T-RND-1)

**Le nœud.** Une tuile de niveau k est découpée en nœuds de `terrain.lod.node_quads` × `terrain.lod.node_quads` mailles
(32 par défaut : 4 × 4 nœuds par tuile de 128 mailles). Un nœud de niveau k a pour côté `32 × pas × 2^k` (16 m au
niveau 0 à 0,5 m). Le quadtree des nœuds traverse les tuiles : les quatre enfants d'un nœud de niveau k+1 sont des
nœuds de niveau k, dans la même tuile ou dans l'une des quatre tuiles enfants.

**Les portées** (forme de CDLOD, Strugar, JGT 14(4), 2009, https://doi.org/10.1080/2151237X.2009.10129287 ; code public
https://github.com/fstrugar/CDLOD, lu le 2026-12-18) :

- l'angle d'un pixel de la vue : `θ = 2 · tan(fov_y / 2) / hauteur_en_pixels` ;
- la portée du niveau 0 : `R_0 = pas_0 / (terrain.lod.quad_px × θ)` (une maille du niveau 0 fait `quad_px` pixels à la
  distance `R_0`) ; exemple : pas de 0,5 m, 3 px, 60° sur 1 440 lignes → `R_0 ≈ 229 m` ;
- `R_k = R_0 × 2^k` ; le dernier niveau va jusqu'à `terrain.lod.view_distance_m` (20 km par défaut ; valeur par niveau
  de rendu).

**Le parcours**, un lancement de calcul par niveau (aucun fil persistant : la carte d'Apple ne garantit pas la
progression entre groupes avant Apple11, `014` §3.10) :

1. le niveau le plus haut place ses nœuds racines (ceux des tuiles de sommet résidentes) dans une liste ;
2. pour chaque nœud de la liste du niveau k : si la boîte du nœud (bornes du §3.15) est à moins de `R_{k−1}` du point
   de référence de la vue **et** si la tuile de ses enfants est résidente, il pousse ses quatre enfants dans la liste du
   niveau k−1 ; sinon il est **retenu** au niveau k ;
3. un nœud retenu passe le champ de vision (boîte) ; il écrit ses 16 paquets candidats dans la liste des candidats ;
4. la liste du niveau suivant est lancée en indirect (arguments écrits par le niveau courant).

**Le point de référence** est la caméra de la vue ; pour une vue `Shadow`, celui de la caméra principale
(`terrain.lod.shadow_follows_main`, §3.11). **La condition de grain** de CDLOD (« une seule transition par nœud ») :
`R_0 ≥ terrain.lod.min_range_nodes × diagonale d'un nœud du niveau 0`. Elle est vérifiée au chargement des réglages ; si
elle est fausse, `R_0` est relevé et la raison est dite (`terrain.lod_range_raised`), jamais une fissure possible. Le
démonstrateur de CDLOD fait de même : il avertit en mode de débogage.

**Coût** : de l'ordre de quelques milliers de nœuds visités par vue ; un lancement par niveau (≤ 16). Far Cry 5 annonce
≈ 0,1 ms pour son quadtree sur la carte (GDC 2018, matériel non nommé) : repère, pas une cible. Mesuré par `bench/terrain`.

**La taille de rendu** (DEC-349). `014` dessine chaque vue à une taille de rendu et à une taille de sortie (agrandisseur de
`032`). L'angle d'un pixel `θ` se prend sur la **taille de rendu** : c'est elle qui fixe la taille des triangles tramés. Une
résolution dynamique qui baisse la taille de rendu agrandit `θ`, donc les portées raccourcissent : le sol suit la charge sans
réglage de plus. Pour ne pas faire basculer les nœuds à chaque petite variation de la résolution dynamique, `θ` est
quantifié en paliers de `terrain.lod.theta_step` (5 %) avec une marge d'un palier (même idée que la marge de `014` §3.12).

**Exemple de ce que la règle donne** (calcul ; mesuré par `bench/terrain`) : pas de 0,5 m, 3 px par maille, 60° sur 1 440
lignes de rendu.

| Niveau k | Pas des mailles | Portée `R_k` | Côté d'un nœud | Nœuds dans l'anneau (ordre de grandeur) |
|---|---|---|---|---|
| 0 | 0,5 m | 229 m | 16 m | ≈ 650 |
| 1 | 1 m | 458 m | 32 m | ≈ 490 (anneau entre `R_0` et `R_1`) |
| 2 | 2 m | 916 m | 64 m | ≈ 490 |
| 4 | 8 m | 3,7 km | 256 m | ≈ 490 |
| 6 | 32 m | 14,7 km | 1 024 m | ≈ 490 |
| 7 | 64 m | 29,3 km | 2 048 m | jusqu'à la vue de 20 km |

Le nombre de nœuds par anneau est presque constant (portée et côté doublent ensemble : propriété de CDLOD). Avant le champ de
vision et l'occlusion, ≈ 4 000 nœuds, soit ≈ 64 000 paquets candidats et 8 × 10⁶ triangles ; un champ de 60° en garde de
l'ordre du sixième, l'occlusion en retire encore une part (à mesurer). Unreal dessine ses sections entières dans le champ, sans
occlusion (TVG-F22).

**Les valeurs par niveau de rendu du sol** (points de départ ; fixés par `bench/terrain` sur une machine de la classe) :

| Réglage | `minimal` | `bas` | `moyen` | `haut` | `sans plafond` |
|---|---|---|---|---|---|
| `terrain.lod.quad_px` | 4 | 4 | 3 | 3 | 2 |
| `terrain.lod.view_distance_m` | 4 000 | 8 000 | 20 000 | 40 000 | 100 000 |
| `terrain.horizon.enabled` | non | non | oui | oui | oui |
| occlusion (politique de `014`) | selon la carte | selon la carte | deux phases | deux phases | deux phases |
| texture virtuelle (si `031`) | non | oui | oui | oui | oui |

**Ce qui peut mal tourner, et ce qui le voit**

| Cas | Ce qui se passe | Ce qui le voit |
|---|---|---|
| tuile fine pas encore résidente | le nœud garde son niveau ; aucune fissure (la règle ne mélange jamais une tuile absente) | compte `refine_waiting` de `terrain.stats.read` |
| liste de candidats pleine | les paquets en trop ne sont pas tramés ; le nœud parent est tramé à leur place (réserve grossière, forme de `014` §3.10) | compte `overflow`, événement `render.cull_overflow` |
| condition de grain fausse | `R_0` relevé | événement `terrain.lod_range_raised` |
| tuile dont la somme de contrôle est fausse | refusée, la tuile parente reste dessinée | événement `terrain.tile_rejected` avec la clé |
| caméra qui saute de 10 km | la phase 1 est pauvre, la phase 2 trame tout ce qui est visible ; les tuiles fines arrivent dans les images suivantes | `bench/terrain-streaming` (saut) |

### 3.22 Le paquet de sol : 8 × 8 mailles (T-RND-2, `014` §3.7)

Un paquet de sol est un carré de 8 × 8 mailles d'un nœud : **128 triangles et 81 sommets**, dans les bornes du format de
`014` (au plus 128 triangles et 256 sommets). Un nœud a 16 paquets. Aucun paquet n'est stocké : sa géométrie se calcule
depuis la tuile.

- **Triangle t du paquet** (0 à 127) : maille `m = t / 2` ; ligne `m / 8`, colonne `m % 8` ; demi-maille `t % 2` ;
  diagonale du damier (§3.13).
- **Bornes** : à l'installation d'une tuile, une passe calcule, par paquet, les hauteurs minimale et maximale (deux
  demi-flottants relatifs au décalage de la tuile : 256 paquets × 4 o = 1 Ko par tuile). Le paquet passe le champ de
  vision et l'occlusion par sa boîte. Aucun cône de faces arrière : un sol vu par-dessous est rare et le test coûterait une
  table de plus (mesuré par `bench/terrain` ; le cône s'ajoute si le banc le montre utile).
- **Trous** : une maille trouée écarte ses deux triangles au sommet (§3.16).

**L'entrée de la liste visible** (demande `R-TV-1`) : `source = terrain` (3 bits) ; le champ d'instance porte la **place
de la tuile** dans l'atlas (14 bits : 16 384 tuiles résidentes au plus par terrain et par appareil, `terrain.atlas.max_tiles`)
; le champ de paquet porte le nœud (4 bits), le paquet dans le nœud (4 bits) et le niveau k (5 bits). Le reste est à
zéro.

### 3.23 Les deux phases d'occlusion (`014` §3.10, TVG-F22)

Le sol est le plus grand occulteur d'un monde ouvert : une colline cache une vallée. Il suit les deux phases de `014`.

1. **Phase 1** : les paquets retenus dont le bit de visibilité de l'image d'avant est levé sont tramés d'abord. Les bits
   vivent dans un historique de la vue, possédé par le graphe : un bit par paquet possible des tuiles résidentes (256 bits
   par tuile, 32 o).
2. **Pyramide** de `014`, sur la profondeur de la phase 1 (sol compris).
3. **Phase 2** : tous les paquets candidats sont testés contre la pyramide de l'image courante ; ceux qui passent et n'ont
   pas été tramés le sont ; chaque paquet reçoit son nouveau bit.

**Un changement de niveau** rend les bits du nœud caducs pour une image (comme `014` le fait pour une instance) : la
phase 1 prend alors tous les paquets du nœud s'il était visible. **Sur une carte à tuiles**, la politique de `014`
(`two_phase` contre `single`) s'applique aussi au sol : aucune règle à part.

### 3.24 Le fondu des sommets vers la grille parente (EX-2, D-1 de Trillion3D)

**Le fondu** (CDLOD, adapté) : chaque sommet d'un paquet de niveau k a un facteur `m` dans [0, 1] :

- `d` = distance du point de référence de la vue au point `(x, z, h_{k+1}(x, z))`, où `h_{k+1}` est la hauteur de la
  tuile **parente**, lue en bilinéaire au même (x, z) ;
- `m = clamp((d − R_k × (1 − f)) / (R_k × f), 0, 1)`, avec `f = terrain.lod.morph_fraction` (0,3 ; CDLOD conseille 15 à
  30 %).

**La position du sommet** : `(i, j)` ses indices dans la grille du niveau k ; `(i', j')` le sommet de la grille parente
vers lequel il glisse (un sommet d'indice impair glisse vers son voisin pair, règle de CDLOD) ;

- horizontale : `lerp((i, j), (i', j'), m)` mailles ;
- verticale : `lerp(h_k(i, j), h_{k+1}(i'/2, j'/2), m)`, où `h_{k+1}(i'/2, j'/2)` est un **échantillon** de la tuile parente
  (pas une interpolation : le sommet pair de la grille fine est un sommet de la grille parente, par la décimation du §3.15).

**Pourquoi c'est sans fissure, au bit près.**

1. Deux nœuds de même niveau partagent un sommet de bord : ils lisent la même hauteur de niveau k (règle des bords du
   §3.14), la même hauteur parente (même tuile, ou bord de deux tuiles parentes, identique par la même règle) et calculent
   le même `d` à partir des mêmes entrées : même `m`, même sommet.
2. Un nœud de niveau k touche un nœud de niveau k+1 seulement à la distance `R_k`, où `m = 1` du côté fin : ses sommets
   sont alors **exactement** ceux de la grille parente, hauteurs comprises (lues dans la tuile parente). Du côté grossier,
   à cette distance, `m = 0` (le fondu du niveau k+1 ne commence qu'à `R_{k+1} × (1 − f)`, plus loin, pour `f < 0,5`).
3. Aucun calcul ne dépend de l'ordre des fils ; les mêmes entrées donnent les mêmes bits.

**Les essais** : `seams_bit_exact_all_level_pairs` place une caméra sur une grille de positions et de hauteurs, rend le sol
en vue de référence, et compare les positions des sommets partagés, paire de niveaux par paire de niveaux (k, k) et
(k, k+1), pour tous les k ; tolérance : zéro bit. `no_crack_pixel` rend une vue rasante sur un ciel blanc et un sol noir :
aucun pixel blanc sous l'horizon du sol.

**La normale** suit la même règle : `lerp` entre la normale de la tuile de niveau k et celle de la tuile parente, puis
normalisée ; la normale de coin est la même pour les quatre tuiles d'un coin (calculée depuis les hauteurs de bord,
identiques). **La couture d'ombrage** de Trillion3D (D-1) disparaît : aucun côté n'a de normale propre.

**La vitesse** (`014` §3.15, T-RND-43) : la position d'avant d'un sommet est celle du `m` de l'image d'avant (point de
référence de l'image d'avant, matrices de la vue) : un sommet qui glisse a une vitesse vraie, l'agrandisseur ne la prend pas
pour un objet immobile.

### 3.25 La source de géométrie et la matière du sol (EX-9, Q-3, Q-4, DEC-342, TVG-F12, TVG-F17)

**La source `terrain`** (déclarée par `GeometrySourceDecl`, `R-TV-1`) donne à `014` :

| Fonction Slang | Ce qu'elle rend |
|---|---|
| `terrain_triangle(entry, tri)` | les trois positions relatives à la caméra (§3.20), après fondu |
| `terrain_previous_triangle(entry, tri)` | les mêmes à l'image d'avant (vitesse) |
| `terrain_surface_key(entry, tri)` | la clé de surface : classe `standard` (ou `wet` si `wetness_at` n'est pas nul, choix de `015`), programme `terrain_ground` |
| `terrain_raster_group()` | opaque, une face |

**La matière : le programme `terrain_ground`** (interface de `015` §3.20, `evaluate(SurfaceInput, record, params)`) :

1. lit les quatre échantillons d'indice qui entourent le pixel (grille du niveau dessiné, poids bilinéaires `w_i`) et, si
   la tuile l'a, le second indice et son poids ;
2. pour chaque indice distinct (quatre au plus), évalue la matière de `015` (`sample_material_texture` : couleur, normale,
   rugosité, métal, occlusion) en coordonnées du monde (projection sur trois plans si l'entrée de palette le demande et si
   la pente dépasse `terrain.material.triplanar_slope_deg`) ;
3. mélange par hauteur : `w_i' = w_i × max(ε, a_i + h_i − max_j(a_j + h_j) + b)`, avec `a_i` le relief de mélange
   (`height_blend`), `h_i` la carte de hauteur de la matière, `b = terrain.material.blend_band` ; puis normalise (forme
   publiée par Far Cry 5 : « quatre échantillons voisins, mélange par hauteur », GDC 2018 ; la formule exacte est à
   nous) ;
4. ajoute la teinte lente (`tint_variation` × bruit du monde, Philox, §3.47) ;
5. ajoute l'estampe des plantes basses (§3.42) et la teinte de couvert de l'herbe (§3.51) ;
6. rend un `SurfaceSample` de `015` ; l'humidité et les flaques sont appliquées par `015` (`wetness_at` de `024`).

**Coût** : quatre évaluations de matière au plus par pixel, chacune trois lectures (couleur, normale, rugosité) : douze
lectures dans le chemin direct, trente-six avec trois plans. C'est le chemin de départ. Le chemin par texture virtuelle
(§3.26) les remplace par deux à trois lectures. Aucun des deux ne dépend du nombre d'entrées de la palette : **un seul
programme, une seule recette, quelle que soit la palette** (EX-9, D6). Essai `palette_size_changes_no_recipe`.

**Ce que lit un sommet et ce que lit un pixel de sol** (le coût, ligne par ligne ; chemin direct)

| Étape | Lectures | Remarque |
|---|---|---|
| sommet : décodage de la place de la tuile et de son en-tête | 1 lecture de la table des tuiles (32 o) | partagée par les 81 sommets du paquet (cache) |
| sommet : hauteur au niveau k | 1 lecture R16 | décodage entier exact |
| sommet : hauteur parente (fondu) | 2 lectures (bilinéaire le long d'un bord, ou échantillon) | seulement si `m > 0` |
| sommet : écart | 1 lecture R16 signée | seulement si la tuile a une couche d'écart |
| sommet : trou | 1 bit (tampon de 32 bits partagé par 32 mailles) | — |
| pixel : reconstruction du triangle (`surface.slang`) | les mêmes, pour trois sommets | voir `014` §3.14 ; mise en commun par le cache |
| pixel : indices de matière | 4 lectures R16UI (une collecte `gather` là où l'API la porte) | + 4 si second indice |
| pixel : matières | 3 lectures par indice distinct (couleur, normale, rugosité), 1 à 4 indices | × 3 en projection sur trois plans |
| pixel : estampe, couvert | 1 lecture de l'estampe ; couvert calculé depuis la palette | seulement à la distance de l'estampe et de l'herbe |
| pixel : humidité | `wetness_at` de `024` | lu par `015` |

Le cas courant (un seul indice dans le voisinage, pas de projection sur trois plans) coûte trois lectures de matière, comme une
matière standard de `015` : le mélange ne coûte qu'aux transitions. `prep-terrain-matiere` publie la répartition réelle des
pixels par nombre d'indices distincts sur la mire `vallee`.

**Une surface comme une autre** (DEC-342 Q-4). Le sol est dans le même tampon de visibilité ; il reçoit ombres, lumière
indirecte, brouillard, agrandisseur ; il projette ses ombres par les vues `Shadow` de `024` (même source, même fondu) ;
il entre dans les structures de rayons de `022` par la même fonction de triangles (`R-TV-18`). Aucune « grille fixe »
de plus pour une capture, une carte d'eau ou un éclairage : TVG-F17 disparaît.

**Brevet US 12,263,404 (Take-Two)** : aucune carte du sol vue du dessus ne garde de la lumière ; la lumière rebondie du sol
est à `022` (DEC-334, demande de `024` `R-OCI-13`).

**Plusieurs terrains dans une scène.** Chaque terrain a sa palette et ses tuiles ; l'atlas est commun par appareil (la
place porte le terrain dans son en-tête). Deux terrains voisins se touchent par des cellules différentes : leurs bords ne se
partagent pas d'échantillon, donc la règle du §3.14 ne s'applique pas entre eux. L'auteur raccorde deux terrains par une
couche d'édition qui égale les bords (outil `flatten` sur la bande) ; `terrain.debug.view tiles` montre l'écart en couleur.
Le cas courant est un terrain par monde : un monde de la taille d'un pays tient dans une seule pyramide.

### 3.25 bis Le relief fin : le déplacement de la surface du sol

**Le besoin.** Galets, rochers, fissures, bords de chemin : un relief plus fin que la maille de la tuile
(0,5 m), en vrai volume. Il doit faire une silhouette, recevoir et projeter des ombres justes. Une carte de
normales seule ne le fait pas.

**Ce que fait Unreal** (Nanite Tessellation sur le terrain, depuis 5.4 ; lu le 2026-12-19). Ses ombres
viennent d'un maillage de repli, très différent du sol subdivisé : taches qui scintillent
(https://forums.unrealengine.com/t/landscape-nanite-tesselation-shadow-artifacts-make-it-unusable/2235635).
Les bords de composants se séparent aux mélanges de couches (UE-214889,
https://issues.unrealengine.com/issue/UE-214889). Le fondu du déplacement crée une arête d'ombre dure
(UE-363206, https://issues.unrealengine.com/issue/UE-363206). En 5.7.3, un déplacement multiplié dans la
matière laisse des fantômes de sol flottant (UE-370671, https://issues.unrealengine.com/issue/UE-370671).
Le forum demande s'il est « cassé depuis 5.6 » ; les réponses se contredisent selon la carte
(https://forums.unrealengine.com/t/is-nanite-tessellation-broken-on-terrain-since-5-6/2163989).

**Ce que nous faisons, et le gain.**

| Unreal fait | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| ombres tirées d'un maillage de repli | les vues `Shadow` lisent la même source, le même fondu et le même déplacement que la vue principale (§3.11, `terrain.lod.shadow_follows_main`) | ombre et surface identiques au bit ; aucun scintillement | `displaced_shadow_matches_main_view` |
| fissures aux bords de couches et de composants | déplacement fonction de la seule position du monde ; mêmes entrées, mêmes bits, des deux côtés d'un bord | aucune fissure | `displaced_seams_bit_exact` |
| fondu du déplacement qui coupe l'ombre | le fondu est celui des niveaux (CDLOD) ; ombre et surface glissent ensemble | aucune arête d'ombre | `displaced_shadow_matches_main_view` |
| subdivision de toute la surface déplacée | subdivision seulement là où le relief se voit à l'écran | triangles seulement où l'erreur dépasse le seuil | `bench/terrain`, scénario « relief fin » |

**La technique choisie : des niveaux sous le niveau 0.** Le quadtree du §3.21 continue sous le niveau 0, en
niveaux −1 à −`terrain.displacement.max_sub_levels` (3 par défaut). Un nœud de niveau −j a des mailles de
`pas_0 / 2^j` (0,0625 m à −3 pour un pas de 0,5 m). Ses paquets gardent le format du §3.22 : 8 × 8 mailles,
128 triangles. **Le format de `014` ne change pas.** Ces paquets sont calculés, jamais stockés. La hauteur
d'un sommet d'un niveau −j :

- **base** : la hauteur du niveau 0, lue en bilinéaire au point (x, z), écart compris (§3.32) ;
- **plus le déplacement** : `Σ_i w_i × (h_i(x, z) − mid_i) × amp_i`, sur les indices de matière qui
  entourent le point (même voisinage et mêmes poids `w_i` que l'étape 3 du programme `terrain_ground`) ;
  `h_i` est la carte de hauteur de la matière, déjà lue pour le mélange par hauteur : **aucune texture de
  plus** ; `amp_i` et `mid_i` viennent de l'entrée de palette (`displacement_m`, `displacement_mid`) ;
- **niveau de mip de la carte de hauteur** : fixé par le pas des mailles du niveau (`log2(pas_j / texel)`,
  entier) : le même pour deux voisins de même niveau.

**Le critère d'erreur d'écran.** Un nœud de niveau k ≤ 0 descend au niveau k−1 si les deux conditions
tiennent : (1) le nœud est à moins de `R_{k−1}` (règle du §3.21) ; (2) l'amplitude de déplacement de ses
paquets, vue à cette distance, dépasse `terrain.displacement.error_px` pixels (`amp_max / (d × θ)`). Une
matière plate (`displacement_m = 0`) ne descend jamais sous le niveau 0 : elle ne coûte rien. L'amplitude
maximale par paquet est calculée à l'installation de la tuile, à côté des bornes du §3.22 (un demi-flottant
de plus par paquet : 1,5 Ko par tuile au lieu de 1 Ko).

**Pourquoi c'est sans fissure.** Les trois preuves du §3.24 restent vraies. Le déplacement est une fonction
de la position du monde et du niveau seulement. Deux nœuds de même niveau calculent les mêmes bits à un
sommet partagé. À la frontière entre les niveaux −j et −j+1, `m = 1` du côté fin : ses sommets sont ceux
de la grille parente, déplacement du niveau parent compris.

**Les bornes et l'occlusion.** La boîte d'un paquet s'étend de l'amplitude de déplacement de ses
matières : aucun sommet ne sort de sa boîte (essai `displacement_bounds_hold`). Les deux phases
d'occlusion du §3.23 s'appliquent aux paquets des niveaux négatifs comme aux autres.

**Les ombres justes.** Une vue `Shadow` choisit ses nœuds depuis le point de référence de la caméra
principale (§3.11) : elle voit les mêmes niveaux, le même fondu, le même déplacement. Le pixel ombré et
l'ombre portée viennent de la même surface. Aucun maillage de repli n'existe.

**Ce qui pose dessus.** L'herbe (§3.46) et les plantes (§3.45) lisent la hauteur du sol **dessiné**, par la
fonction Slang `terrain_drawn_height(x, z)`, déplacement compris : rien ne flotte et rien ne s'enfonce.
Les traces et les cratères (§3.32, §3.34) s'ajoutent à la base, avant le déplacement.

**La collision.** `terrain.displacement.collision` choisit : `off` (la collision suit la base) ou
`coarse` (défaut : la collision ajoute le déplacement moyen sur chaque maille de 0,5 m). Le relief plus fin
qu'une maille reste visuel. `terrain.ground.get` dit l'écart entre sol dessiné et sol solide
(`drawn_minus_solid_m`).

**Coût visé** (calcul, à mesurer par `bench/terrain`) : avec 3 niveaux de plus, environ 3 anneaux de plus,
soit environ 1 500 nœuds et 24 000 paquets candidats avant le champ de vision ; environ 4 000 paquets
gardés, soit 0,5 × 10⁶ triangles, seulement là où une matière a un relief.

**La géométrie dense de P10 n'est pas une condition.** Le sol a sa propre source de paquets (§3.25) et son
propre niveau de détail. Il ne passe pas par la hiérarchie de clusters de la géométrie dense. Le
déplacement des maillages ordinaires (rochers, murs) reste à `P10-rendu-avance/021-geometrie-a-detail-infini`
(ligne « Relief ajouté » du brief de P10). **Une limite** : les structures de rayons de `022` (P10)
reçoivent les triangles de la base. Le déplacement leur sera donné jusqu'à
`terrain.displacement.rt_sub_levels` niveaux par la demande `R-TV-21`. D'ici là, l'écart d'une ombre par
rayons au sol dessiné est borné par l'amplitude et dit par `terrain.stats.read`.

**L'état de l'art, et pourquoi ce choix** (recherche du 2026-12-19, DEC-313).

| Technique | Source | Pourquoi pas comme défaut |
|---|---|---|
| arbres binaires concurrents (bissection adaptative persistante sur la carte, < 0,2 ms sur console) | Benyoub et Dupuy, « Concurrent Binary Trees for Large-Scale Game Components », 2024, https://arxiv.org/abs/2407.02215 | un second niveau de détail à côté de CDLOD : deux règles de fissure, deux fondus. Gardé au banc `prep-monde-terrain` (déjà comparé, partie 029 §12.2) |
| tessellation par mesh shaders | Raad et al., « Real-time procedural resurfacing using GPU mesh shader », Computer Graphics Forum, 2025, https://doi.org/10.1111/cgf.70075 | chemin matériel, pas le chemin portable de base (EX-40) ; gardé comme chemin matériel plus tard, même fonction de hauteur |
| tessellation incrémentale étanche des champs de hauteur | Cornel et al., TU Wien, 2022, https://www.cg.tuwien.ac.at/research/publications/2022/cornel-2022-wih/cornel-2022-wih-paper.pdf | même but ; nos niveaux CDLOD sont déjà étanches au bit |
| micro-maillages déplacés | brevets NVIDIA US 12,260,486 et US 12,249,022 | **évités** (DEC-332) : aucun format de micro-maillage ; le déplacement se lit dans la carte de hauteur de la matière |

**Défauts touchés.** D6 (aucune recette de plus : un réglage de niveau, la même source), D7 (niveaux choisis
sur la carte), D16 (vue et sol immobiles : rien, §3.28).

**Mesure.** `bench/terrain`, scénario « relief fin » (galets, rochers, falaise en vue rasante) : ms par
passe, paquets par niveau négatif, triangles. `prep-terrain-deplacement` : erreur en pixels contre une
référence subdivisée à 0,25 pixel ; écart de l'ombre contre une ombre par rayons sur le processeur.
`bench/cmp-terrain-vegetation` ajoute la même scène avec Nanite Tessellation sur le terrain d'Unreal.

### 3.26 La texture virtuelle du sol (T-RND-8, DEC-334, DEC-342)

**Unreal fait** une texture virtuelle rendue à l'exécution pour fondre terrain et objets (`001` §5), par une grille fixe
du terrain dessinée une fois de plus. **Nous faisons** : quand le module de texture virtuelle de `031` est pris, le sol est
un **producteur de pages** (`R-TV-17`). **Gain attendu** : deux à trois lectures par pixel au lieu de douze ; les routes et
décalques composés une fois par page (FC5). **Banc** : `prep-terrain-matiere` (chemin direct contre texture virtuelle).
Tranché le 2026-12-19 (DEC-367) : L'écart borné de 031 est accepté (DEC-367) : 4 lectures sur la bande de transition du filtrage trilinéaire, aux niveaux haut et sans plafond, sur le chemin à table. La promesse reste partout ailleurs.

- **Le contrat** : `031` demande une page (niveau de mip, tuile du monde) ; le sol la compose en un calcul (les étapes 1 à 5
  du programme, pour chaque texel de la page) dans les canaux de `015` (couleur et alpha en BC7 ou ASTC, normale en BC5,
  rugosité-métal-occlusion en BC7) ; `031` la range.
- **Le programme** lit la page quand elle est résidente, à son niveau ; sinon le niveau plus grossier résident ; sinon le
  chemin direct. Une image n'attend jamais une page.
- **Une retouche** du sol (opération, trait de pinceau) marque les pages de la région : `031` les recompose.
- **Sans `031`** : le chemin direct, toujours écrit, toujours juste. C'est l'état de la première version (la texture
  virtuelle est en P10).

### 3.27 L'horizon : l'ombre lointaine des montagnes (T-RND-39, DEC-342 Q-4)

**Unreal fait** des ombres lointaines par cartes d'ombre seules (étude `017` §3). **Nous faisons** un **horizon cuit** par
tuile de niveau ≥ `terrain.horizon.from_level` (3 : tuiles de 512 m), lu par la tranche lointaine de `024` (`R-TV-4` (4)).
**Gain attendu** : des montagnes qui ombrent la vallée jusqu'à 20 km, sans passe d'ombre, pour un coût fixe par pixel.
**Banc** : `B-terrain-horizon` (coût par pixel, écart à une ombre par rayons sur la même scène).

- **La donnée** : par texel (65 × 65 par tuile), l'angle d'élévation de l'horizon en fonction de l'azimut, codé par une série
  de Fourier tronquée à quatre coefficients en demi-flottants (8 o par texel ; 33 800 o par tuile). La forme vient de
  « Fast Planetary Shadows using Fourier-Compressed Horizon Maps » (DLR, HPG 2025, https://elib.dlr.de/216096/1/hpg20251171.pdf,
  résumé et diapositives lus par l'étude `017` §2.4) ; leur ordre de série exact n'est pas lu : quatre termes est **notre
  choix, à mesurer**.
- **La cuisson** : pour chaque texel, `terrain.horizon.directions` azimuts (32), une marche sur la pyramide jusqu'à
  `terrain.horizon.max_distance_m` (20 km), l'angle maximal ; puis l'ajustement des coefficients par moindres carrés, en
  `f64`, ordre fixe : mêmes octets sur deux machines.
- **La lecture** : `terrain_horizon_visibility(position, direction_du_soleil)` rend une visibilité douce (pénombre de
  `terrain.horizon.penumbra_deg`). `024` l'appelle au-delà de sa dernière tranche, et la multiplie avec sa tranche `far`
  dans la zone de raccord.
- **Rien ne bouge, rien ne coûte** : l'horizon est statique ; une retouche du sol le marque sale pour ses tuiles et leurs
  voisines dans la portée ; la cuisson incrémentale le refait.

### 3.28 Rien quand rien ne change (D16, EX-3, TVG-F1)

| Passe | Éteinte quand |
|---|---|
| `terrain_tile_upload`, `terrain_tile_normals` | aucune tuile arrivée, aucun écart changé |
| `terrain_select` (deux phases), niveaux négatifs compris (§3.25 bis) | la vue a montré le dernier `terrain_version` et ni sa caméra ni ses réglages n'ont bougé (interrupteur de `014` §3.17) |
| passes d'ombre du sol | `024` : version d'ombre de la région inchangée (une retouche écrit sa boîte dans `SceneChangeLog`, `R-TV-2`) |
| pages de texture virtuelle | aucune page marquée sale |
| horizon | aucune cuisson |

**L'essai** `still_terrain_submits_nothing` : un terrain de 16 km² chargé, caméra et vent immobiles, gigue figée : zéro passe
soumise pour la vue (compte de `render_graph.stats`), zéro octet envoyé ; puis un cratère par commande : la vue tourne à
nouveau, puis s'éteint quand l'image a montré le pas du cratère.

**Les essais de ce chapitre**

| Essai | Ce qu'il vérifie |
|---|---|
| `seams_bit_exact_all_level_pairs` | positions des sommets partagés identiques au bit, paires (k, k) et (k, k+1) |
| `no_crack_pixel` | aucun pixel de ciel sous le sol en vue rasante |
| `lod_range_raised_when_grain_fails` | condition de grain vérifiée, portée relevée et dite |
| `refine_waits_resident_tile` | un nœud ne s'affine pas sans sa tuile |
| `terrain_occludes_valley` | phase 2 : les paquets derrière une colline sont écartés (compte) |
| `terrain_velocity_while_morphing` | un sommet qui glisse a une vitesse non nulle |
| `palette_size_changes_no_recipe` | 4 ou 4 096 entrées de palette : mêmes recettes |
| `terrain_creates_no_pipeline_after_load` | C-3 |
| `terrain_image_allocates_nothing` | C-2, caméra en mouvement |
| `still_terrain_submits_nothing` | D16 |
| `horizon_same_bytes_two_machines` | cuisson de l'horizon reproductible |
| `theta_steps_do_not_flicker` | une résolution dynamique qui oscille de 2 % ne fait basculer aucun nœud |
| `shadow_view_uses_main_lod` | une vue `Shadow` choisit les mêmes nœuds et le même fondu que la vue principale |
| `tile_rejected_keeps_parent` | une tuile corrompue est refusée ; la parente reste dessinée ; l'événement part une fois |
| `two_terrains_share_no_cell` | `terrain.create` refuse un recouvrement (`terrain.overlap`) |
| `atlas_slot_reused_after_frames_in_flight` | une place rendue n'est réutilisée qu'après le compteur des images en vol |
| `displaced_seams_bit_exact` | niveaux négatifs : positions des sommets partagés identiques au bit, paires (k, k) et (k, k+1) pour k ≤ 0 |
| `displaced_shadow_matches_main_view` | une vue `Shadow` choisit les mêmes niveaux négatifs et rend la même surface que la vue principale |
| `displacement_bounds_hold` | aucun sommet déplacé hors de la boîte de son paquet |
| `flat_material_adds_no_sub_level` | une matière sans amplitude ne crée aucun paquet sous le niveau 0 |
| `displacement_off_costs_nothing` | `terrain.displacement.enabled` faux : mêmes passes et mêmes comptes que sans déplacement |
| `grass_sits_on_drawn_ground` | brins et plantes posés sur `terrain_drawn_height` |
| `horizon_matches_ray_reference` | écart de l'horizon à une visibilité par rayons sur le processeur, seuil fixé par le banc |
