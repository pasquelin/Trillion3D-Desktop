# Terrain et végétation — 3.37 à 3.45 La végétation : espèces, registre, placement, tri, représentations, imposteur, estampe, vent, collision, sol creusé
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

**Les choix de ce chapitre face à Unreal**

| Unreal fait (`001`) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| un composant d'instances par type et par cellule de 256 m, chacun avec son arbre de grappes (TVG-F5) | un registre par monde ; des cellules de 64 m, celles du monde (DEC-302 (2)) | une seule table, quel que soit le nombre d'espèces | `bench/vegetation` |
| ~128 octets d'édition par instance (position en double précision, deux rotations, identifiants) (TVG-F6) | 16 octets par plante posée ; 0 octet par plante générée | 8 fois moins pour les posées ; les générées ne pèsent rien sur le disque | `instance_record_is_16_bytes`, `bench/vegetation` (mémoire) |
| arbre de grappes parcouru par le processeur pour chaque vue et chaque image ; coupe par distance sur le processeur (TVG-F4, CL-8) | tri à étages sur la carte : cellule, plante, niveau ; rien sur le processeur | 0 µs de processeur par image à 10⁷ plantes (cible) | `bench/vegetation` |
| occlusion par requêtes matérielles, résultat de l'image d'avant, par grappe (flux E) | les deux phases de `014`, par plante et par paquet | aucune apparition tardive ; plantes cachées écartées | B-arbres-1 |
| fondu tramé entre niveaux (flux E, point 4) | bascule sous le pixel par la règle de `014` §3.12 ; aucun fondu | aucun double dessin pendant une transition | `prep-arbre-lointain` |
| placement procédural en tuiles de 100 m, dix tuiles uniques, graine 42, ordre d'itération (CL-9, TVG-F16) ; deux systèmes (feuillage procédural et graphe) | un graphe, un exécuteur ; hachage par cellule ; priorité tirée, indépendante de l'ordre | aucun motif répété ; voisin reconstruit sans effet | `placement_has_no_period`, `neighbor_rebuild_moves_nothing` |
| vent lu seulement par un format d'arbre ; ombres invalidées en continu par le vent (TVG-F7, TVG-F8) | `wind_at` pour toutes les plantes ; pose de repos figée dans les ombres au-delà d'un anneau de cellules | un seul vent ; ombres lointaines jamais invalidées par le vent | B-arbres-6, B-arbres-7 |
| par défaut, sculpter ne déplace pas les instances (CL-7, TVG-F15) | la plante est posée par sa hauteur au-dessus du sol dessiné | elle suit toute retouche, sans recollage | `tree_follows_sculpted_ground` |

### 3.37 Les espèces (EX-13, arbres EX-A8, EX-A9)

**La table d'espèces** (`SpeciesTable`, asset du projet, sorte `plant_species`) : une ligne par espèce (`PlantSpecies`),
au plus `vegetation.species.max` (4 096, plafond de la table de la carte). Un buisson est une espèce à plusieurs tiges ;
un rocher est une espèce sans vent.

| Champ | Type | Rôle |
|---|---|---|
| `name` | texte | nom affiché |
| `variants` | 1 à `vegetation.species.max_variants` (16) maillages (`AssetRef` de `014`) | modèles de base ; chaque instance en prend un par hachage |
| `impostor` | `AssetRef` (sorte `impostor`) | représentant lointain (§3.41), cuit depuis les variantes |
| `height_m` | médiane, 5ᵉ et 95ᵉ centiles | enveloppe de taille réelle ; contrôle de `vegetation.size.check` |
| `height_source` | texte, licence, mention | d'où vient l'enveloppe (Tallo, CC BY 4.0, si sa licence est relue : DEC-335 l'admet pour des données) ; « à renseigner » sinon, refusé à l'export |
| `trunk` | rayon (m), hauteur relative, booléen « collision » | capsule de collision (§3.44) |
| `wind` | raideur du tronc, fréquence propre (Hz), raideur des branches, tremblement des feuilles, couplage | réponse au vent (§3.43) |
| `low_plant` | booléen, hauteur maximale | estampée au loin (§3.42) |
| `season` | indice de table de couleurs, chute des feuilles (part de pièces retirées) | saisons (§3.43) |
| `shadow` | `full`, `simplified`, `proxy`, `none` | classe d'ombre de la matière (T-RND-38) |
| `far_color` | sRGB | couleur de l'estampe et du lointain |
| `scale_law` | uniforme, normale tronquée, log-normale ; bornes | tirage de l'échelle autour de la médiane |

**Le contrôle de taille réelle** : `vegetation.size.check` compare chaque modèle (hauteur de sa boîte à l'échelle 1) et
chaque instance (échelle tirée) à l'enveloppe de l'espèce ; hors du 5ᵉ au 95ᵉ centile : signalé ; `vegetation.size.guard`
(`off`, `warn`, `refuse`) décide à l'export. Un modèle importé déclare son échelle réelle. Personne ne contrôle la taille
réelle dans les outils lus par l'étude `005` §6.1 (inférence de l'étude) : c'est un gain d'outil.

### 3.38 Le registre : 16 octets par plante (EX-13, EX-17, TVG-F5, TVG-F6)

**La fiche** (`PlantRecord`, 16 octets, petit-boutiste, la même sur le disque, sur le processeur et sur la carte) :

| Octets | Champ |
|---|---|
| 0 à 1, 2 à 3 | x, z dans la cellule, en `côté / 65 536` (0,98 mm à 64 m) |
| 4 à 5 | hauteur au-dessus du sol en mm (signée, ± 32 m) ; si le drapeau `anchored`, hauteur absolue codée comme la tuile du §3.14 |
| 6 à 7 | lacet, en 2π / 65 536 |
| 8 | inclinaison x, en 0,25° (signée, ± 32°) |
| 9 | inclinaison z, idem |
| 10 à 11 | échelle, demi-flottant |
| 12 à 13 | espèce |
| 14 | variante (4 bits) ; drapeaux (4 bits) : `anchored`, `collides`, `painted`, `removed` |
| 15 | rang de la plante dans sa règle (8 bits hauts du rang ; les 8 bits bas viennent de l'ordre dans la cellule) |

**L'identité stable** (EX-17) : (cellule, rang). Une plante générée a l'identité de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1 (empreinte de graine,
clé de cellule, règle, rang) ; une plante posée a son rang dans le fichier de sa cellule. **L'aléa stable** : un bloc Philox
de clé (graine du monde) et de compteur (cellule, rang) ; il choisit la variante, la phase du vent, la teinte. **Le point de
mesure unique** (leçon D-12 de Trillion3D) : le centre de la boîte de la plante entière, pour la coupe, le niveau et les
ombres.

**Les cellules** : une cellule de plantes est la cellule du monde de niveau 0 (§3.13). Son fichier source
(`plants/<x>_<z>.bin`, §3.18) range les plantes posées ; la sorte cuite `vegetation_cell` range les posées et celles de la
règle lourde (§3.39). Les plantes de la règle légère ne sont nulle part sur le disque.

**Ce que n'est pas une plante** : une entité. Le monde n'en contient que la collision de sa cellule (§3.44) et, une fois
abattue, l'arbre qui tombe. Essai `vegetation_instances_are_not_entities`.

### 3.39 Le placement par règles : un graphe, un exécuteur (EX-18, EX-19, Q-10, DEC-342 Q-10, T-MON-7)

**Le graphe** (`PlacementRule`, asset, sorte `placement_rule`) : un graphe orienté de nœuds typés, en données. Aucun langage,
aucun script (D9).

| Famille | Nœuds |
|---|---|
| source | cellule, surface d'un maillage de la scène, spline (§3.35), masque peint (8 bits à 1 m) |
| semis | grille jitterée par hachage ; disque de Poisson par priorités tirées (ci-dessous) |
| filtres | pente, altitude, poids d'une matière du sol, distance à une spline ou à un objet, bruit du monde, volume d'exclusion, trou |
| opérations | densité par courbe, loi d'échelle, rotation, alignement sur la normale, inclinaison |
| choix | espèce par poids ; variante |
| sortie | ensemble de plantes (avec ou sans collision) ; **ensemble d'objets** (bâtiments, rochers, accessoires : assets de scène quelconques, ci-dessous) |

**Le disque de Poisson par priorités tirées.** Chaque point candidat d'une grille jitterée reçoit une priorité tirée de Philox
(graine, cellule, règle, rang). Un point est rejeté si un autre point, plus prioritaire, est à moins du rayon de la règle ;
les points des cellules voisines se recalculent par la même fonction. Le résultat ne dépend ni de l'ordre de chargement, ni
de l'ordre des fils, ni d'un voisin reconstruit : EX-18. C'est la propriété « points indépendants » que Trillion3D a tirée
de son dispersion (leçon D-15 : un hachage par adresse de cellule). Le banc `prep-herbe-seuil` mesure aussi ce semis contre
une tuile de bruit bleu (Stealthy Blue Noise, 2026-11-09, https://doi.org/10.1145/3842562).

**Un exécuteur, deux appels** (DEC-342 Q-10, T-MON-7). La même fonction Rust évalue le graphe sur le processeur :

| Appel | Quand | Nœuds en plus | Résultat |
|---|---|---|---|
| **lourd** | à la cuisson (`vegetation.rule.run executor=heavy`, ou la sorte `vegetation_cell`) | compétition entre espèces (ombre, âge, recouvrement), passes de croissance | fiches cuites dans la cellule |
| **léger** | à l'arrivée d'une cellule, dans l'étape `prepare` de `017` (tâche de fond) | aucun nœud de compétition | fiches envoyées à la carte, jamais écrites |

**Pourquoi pas sur la carte pour les arbres.** Une cellule de 64 m porte de l'ordre de 120 arbres à 300 arbres par hectare
(calcul de l'étude `004` §4) : le processeur la peuple en bien moins d'une milliseconde. Un second exécuteur en shader serait
un second code pour la même règle (doublon). L'herbe, des centaines de milliers de brins par image, est sur la carte (§3.46).

**Déterminisme** (T-MON-7) : entiers et `f64` sans contraction ; la pente et l'altitude se lisent dans les hauteurs
décodées exactes (§3.14) ; une plante qui a l'autorité (`collides`) est le même octet sur deux machines. Essai
`placement_same_bits_x86_arm`.

**Brevets US 8,115,765 et US 8,368,686 (Sony Online, dépôt 2004).** Revendication 1 lue par l'étude `019` §2 : des règles de
terrain procédurales en couches, avec limites, filtres, modificateurs et zone de mélange. **Notre voie** : le graphe ne
produit jamais le relief ni la matière du sol ; il produit des ensembles de points. La durée de vie de ces brevets n'est pas
vérifiée : ils vont au conseil (partie 029, §13.2).

**Les objets quelconques : qui les pose.** Un monde ouvert pose aussi des bâtiments, des rochers, des clôtures et
des accessoires par règles (le PCG d'Unreal le fait : un nœud qui fait naître maillages et acteurs, génération à
l'exécution autour de sources, https://dev.epicgames.com/documentation/unreal-engine/using-pcg-generation-modes-in-unreal-engine ;
module de la bibliothèque Biome Core, https://dev.epicgames.com/documentation/unreal-engine/procedural-content-generation-pcg-biome-core-and-sample-plugins-reference-guide-in-unreal-engine).
**Le partage** (EX-19 : un seul système de placement) :

| Ce qui est fait | Qui le fait |
|---|---|
| le graphe, ses nœuds, l'exécuteur lourd et léger, la sortie « ensemble d'objets » | **ce design** (`t3dd_vegetation`, lot `terrain-vegetation-placement`) |
| la fiche d'objet posé (`ObjectPlacement` : asset, placement relatif à la cellule, rang, graine, emprise, drapeau `interactive`) | **ce design** ; rangée dans la sorte cuite `vegetation_cell` (règle lourde) ou rendue à l'arrivée (règle légère) |
| l'emprise d'un objet comme volume d'exclusion pour les plantes de la même cellule | **ce design** : les sorties d'objets passent avant celles de plantes, dans l'ordre déclaré ; le filtre « distance à un objet » les lit |
| la naissance des objets : entité de scène (`interactive`), ou instance de `014` sans entité (décor immobile) ; leur sauvegarde dans l'écart de cellule | **spec et design « monde ouvert »** (P6, `t3dd_world`, DEC-360), **pas encore écrits** : renvoi suivi par la demande `R-TV-20` (partie 029, §13.3 bis) |

**Gain face à Unreal.** Un objet de décor immobile n'est pas une entité : il devient une instance de `014`, sans coût
par objet sur le processeur (comme une plante, §3.38). Les fiches sont déterministes par cellule (même règle de priorités
tirées) : un voisin rechargé ne déplace aucun bâtiment (`neighbor_rebuild_moves_nothing`). Essai à écrire :
`object_outputs_exclude_plants`. **Repli tant que « monde ouvert » n'existe pas** : la commande `vegetation.rule.run`
rend les fiches d'objets dans son rapport ; l'éditeur les pose comme entités de scène par les commandes de `scene`
(une transaction). Rien ne naît en jeu par ce repli.

**L'éclaircissement** : chaque plante porte un seuil tiré de Philox ; le réglage `vegetation.density_scale` (par niveau de
rendu) garde les plantes dont le seuil est sous la valeur. Les gardées à 0,5 sont un sous-ensemble des gardées à 0,8 :
aucune bande (leçon D-16), aucun saut quand le niveau change.

### 3.40 Le tri sur la carte (EX-4, TVG-F4, T-RND-1)

Trois étages, dans les deux phases de `014` :

1. **Cellules** (`vegetation_cull_cells`) : boîte de la cellule (bornes des plantes) contre le champ de vision, la distance
   maximale de l'espèce la plus grande, et la pyramide (phase 2). Sortie : cellules gardées, arguments indirects.
2. **Plantes** (`vegetation_cull_plants`), un fil par plante des cellules gardées : décode la fiche ; lit la hauteur du sol
   **dessiné** au point (§3.45) ; seuil d'éclaircissement ; champ de vision par la sphère ; choix de la représentation
   (§3.41) ; occlusion (phase 2) ; bit de visibilité de l'image d'avant (phase 1).
3. **Paquets** : une plante en maillage ajoute la plage de paquets de son niveau (somme préfixe et recherche dichotomique,
   noyaux de `333`, forme de `014` §3.10) ; une plante en imposteur ajoute un quad à la liste des imposteurs.

**L'entrée de la liste visible** (`R-TV-1`) : `source = plant` (le champ d'instance porte la place de la fiche dans le
registre de la carte, 29 bits), ou `source = impostor` (64 imposteurs par paquet : 128 triangles). Les bits de visibilité
(un par plante résidente) vivent dans un historique de la vue.

**Le niveau de détail** d'une plante en maillage : la règle de `014` §3.12, par la fonction `lod_pick` demandée par `R-TV-1`
(erreur projetée, `render.lod.error_px`, marge `render.lod.hysteresis`), avec le plus grand axe de l'échelle. Aucun seuil en
double.

### 3.41 Les représentations : maillage, imposteur (EX-16, Q-8, DEC-298 (4), DEC-342 Q-8)

**Les cinq versions lointaines de DEC-298 (4), pour les plantes** :

| Sorte de DEC-298 (4) | Pour les plantes | Où |
|---|---|---|
| instances | la plante est une instance de son maillage, à son niveau | ce chapitre |
| simplification | les niveaux du maillage, construits par le simplificateur de `t3dd_geometry` (`LodParams.thin_part_weight` garde les parties minces, EX-16) | `014` |
| volume | l'imposteur ré-éclairable | ce chapitre |
| fusion | l'estampe des plantes basses dans le sol | §3.42 |
| remplaçant à la main | une variante déclarée « lointaine » par l'auteur remplace l'imposteur | champ `impostor` de l'espèce |

**La bascule** maillage → imposteur se fait quand l'**erreur de l'imposteur** projetée passe sous `render.lod.error_px`, avec
la marge de `014` (§3.12). L'erreur de l'imposteur est cuite avec lui : l'écart maximal entre sa silhouette et la vraie, en
mètres, mesuré sur ses vues. Aucun fondu entre les deux : la bascule se fait sous le pixel et l'agrandisseur temporel la
cache (choix des systèmes à erreur sous le pixel, `014` §3.12). Le fondu tramé, venu de l'app de référence par Trillion3D
(`015` §8.2), n'est pas repris.

**L'imposteur** (sorte `impostor`, asset) : un atlas de `vegetation.impostor.views` × `vegetation.impostor.views` vues (8 × 8)
sur un hémisphère en octaèdre, chacune de `vegetation.impostor.texels` (128²) ; quatre couches : couleur de base et
couverture (BC7, ASTC), normale (BC5), profondeur relative et épaisseur (BC5), rugosité et occlusion de couronne (BC5). Il est
**ré-éclairé** par la classe `impostor_surface` (programme de `015`, `R-TV-3`) : la lumière, les ombres et la lumière indirecte
sont celles de l'image, pas cuites. La forme vient de MSFS (imposteurs 3D, un sommet par arbre, GDC 2022, étude `018` §3.2) et
des imposteurs ré-éclairables d'EGSR 2025 (https://doi.org/10.1111/cgf.70183, résumé seul : **rapporté**) ; le format est à nous.

**Le dessin** : un quad tourné vers la caméra, à la profondeur du centre de la plante. **Aucune écriture de profondeur dans
le fragment** (elle couperait l'élimination des surfaces cachées des cartes à tuiles, `014` §3.14) ; une option
`vegetation.impostor.depth_offset` (éteinte) l'écrit, mesurée par `prep-arbre-lointain`.

**La cuisson de l'imposteur** se fait sur le **processeur**, par un tramage logiciel à nous : la cuisson doit donner les
mêmes octets sur deux machines (DEC-328 Q-8) ; un tramage sur la carte ne le garantit pas d'un fabricant à l'autre.
Coût : ≈ 64 vues × 128² texels × nombre de triangles visibles par vue ; une espèce de 10⁵ triangles cuit en quelques secondes
sur plusieurs cœurs (calcul, à mesurer).

**Les feuilles** sont de la géométrie opaque par défaut (arbres EX-A1 ; groupe opaque à deux faces de `014`) ; une carte de
feuilles importée garde la découpe (groupe « découpé ») en repli. **Aucun alpha haché** (demande de brevet de NVIDIA relevée par
l'étude `005` §10.3).

**Les voxels de feuillage** (l'app de référence 5.7, expérimental) ne sont pas dans la première version : un brevet de son
éditeur n'a pas été cherché (étude `019` §2). Ils entrent au banc `prep-arbre-lointain` après le conseil.

### 3.42 L'estampe : les plantes basses lointaines dans le sol (DEC-342)

**Le principe** (NVIDIA, PACMCGIT 9(4), 2026-06-29, §8, https://dl.acm.org/doi/full/10.1145/3820021 ; Yōtei, GDC 2026) : au-delà
de `vegetation.stamp.distance_m` (150 m au niveau `moyen`), une plante basse (`low_plant`) n'est plus dessinée ; sa couleur et
sa couverture passent dans la matière du sol.

**La donnée** (`StampMap`, section de la tuile cuite, §3.18) : par texel de 1 m, l'espèce dominante (8 bits, rang dans une
table locale de la tuile de 255 espèces au plus), la couverture (8 bits) et la hauteur (8 bits, en 2 cm). La cuisson la remplit
depuis les plantes basses de la cellule, posées et lourdes : pour chaque texel, la plante la plus haute qui le couvre gagne
(composition par maximum : l'ordre des plantes ne compte pas). Les plantes de la règle légère y sont estampées par la même
fonction, à l'arrivée de la cellule, dans une couche de la carte. Une tuile sans plante basse n'a pas de section.

**La lecture** : le programme `terrain_ground` (§3.25, point 5) mêle la couleur `far_color` de l'espèce, pondérée par la
couverture, et assombrit la base par la hauteur ; le mélange entre plante dessinée et estampe se fait sur
`vegetation.stamp.fade_m` (20 m), par le seuil d'éclaircissement de chaque plante : les plantes disparaissent une à une pendant
que la couverture de l'estampe monte. Banc `prep-vegetation-estampe` (de 100 m à 2 km : mémoire, temps, silhouette).

### 3.43 Le vent des plantes et les saisons (EX-14, EX-37, Q-7, DEC-299 (1), DEC-342)

**Le champ** est celui de `024` (§3.41 de ce design-là, propriétaire de la météo, DEC-349) : `wind_at(position, temps)` en
Slang et sur le processeur ; les tourbillons sont des cellules `gust_vortex` dont `wind_at` doit porter l'effet (`R-TV-4` (1)).
Ce design n'écrit aucun champ.

**La réponse** (à nous) : trois niveaux de pivots par plante, **cuits** par la sorte `plant_species` : le tronc (deux modes à
la fréquence propre de l'espèce), les branches maîtresses (un pivot par branche, sa direction, sa raideur), les feuilles
(tremblement à phase tirée). Les pivots se tirent du squelette s'il existe, sinon des parties connexes du maillage et de leur
hauteur (**inférence**, qualité mesurée par la mire `foret`). Les pivots dans les attributs de sommets sont la forme de Book of
the Dead (Unity, vérifié par la spec `001` §13). Le sommet est déplacé dans le shader de sommets et dans `plant_triangle`
(reconstruction), au même temps : la vitesse est exacte (T-RND-43).

**La distance d'arrêt d'animation** (DEC-342, NVIDIA 2026 §8) : une plante est rigide quand le déplacement maximal de son vent,
projeté, passe sous `vegetation.wind.stop_error_px` (0,5) ; borne haute absolue `vegetation.wind.stop_distance_m` (réglable,
DEC-342). Le déplacement maximal se calcule par espèce depuis sa raideur et la force du vent de la tuile. Banc
`prep-vent-arret` (erreur en pixels).

**Les buissons** lisent aussi le champ de contact (§3.34) : un pousseur plie ses tiges.

**Les saisons** (EX-60, arbres EX-A10) : la valeur de saison vient de la date du ciel de `024` (`R-TV-4` (3)) ; sans module de
ciel, du réglage `vegetation.season.value`. L'espèce lit sa table de couleurs (forme d'AC Shadows, SIGGRAPH 2025 : table par
saison et alpha de feuilles tombées, étude `018` §1) et retire une part de ses pièces de feuilles (`season.leaf_fall`) par le
seuil de chaque pièce. Éteint par défaut (`vegetation.season.enabled`).

### 3.44 Les ombres, la collision et l'abattage (EX-15, Q-9, TVG-F8, demande `R-TV-7`)

**Les ombres en bandes** (vues `Shadow` de `024`, avec la caméra principale) :

| Bande | Ce qui projette | Vent dans l'ombre |
|---|---|---|
| jusqu'à `vegetation.shadow.dynamic_m` (40 m au niveau `moyen`) | maillages, au vent | oui |
| jusqu'à `vegetation.shadow.static_ring_cells` anneaux de cellules autour de la caméra (3 : ≈ 200 m) | maillages ou imposteurs en **pose de repos** | non : la région d'ombre est marquée figée (`R-TV-4` (6)) |
| au-delà | imposteurs en pose de repos, classe d'ombre `proxy` | non |

**Pourquoi des anneaux de cellules** : une plante change de bande quand la caméra change de cellule, pas à chaque image. La
région d'ombre d'une cellule n'est invalidée qu'à ce moment, et pour cette cellule. Unreal coupe le vent par niveau de cascade
avec un seuil quantifié (`001` CL-6) ; ce serait pareil et dépendrait du découpage des ombres. Vent nul : aucune invalidation.
Banc B-arbres-7 (ms d'ombre au vent, nombre de pages redessinées).

**La collision** (autorité de la cellule, T-MON-5) : à l'entrée datée d'une cellule (lot `Cell`), `vegetation_cell_authority`
crée **une** entité portant une forme statique composée des capsules des plantes `collides` de la cellule (`R-TV-7` (3)) ; la
fonction `project_vegetation_cell(source, delta)` est pure (`R-TV-8`). Une cellule de forêt dense pèse une entité, pas cent.

**L'abattage** (`vegetation.instance.remove mode=fell`, daté) : la plante reçoit le drapeau `removed` dans l'écart de la cellule ;
sa capsule sort de la forme composée (`027` refait la forme) ; une entité naît avec le maillage de la variante (`RenderedMesh`
de `014`) et un corps (`027`, `R-TV-7` (4)). Sans module de physique, la plante disparaît.

### 3.45 La plante sur un sol qui change (EX-25, Q-15, DEC-299 (4), DEC-342)

**Posée par sa hauteur au-dessus du sol dessiné.** Le tri (§3.40) lit, au point de la plante, la hauteur du sol **tel qu'il est
dessiné** (la même fonction que le sommet du sol, fondu compris : `terrain_height_at`). La plante suit toute retouche, toute
opération, tout niveau du sol, sans recollage. C'est mieux que recaler au chargement (MSFS) ou à la compilation (Tsushima) :
aucun saut quand le sol change de niveau (piège publié par MSFS 2022, étude `019` Q-15). Essai `tree_follows_sculpted_ground`.

**Dans l'éditeur** (DEC-299 (4)) : par défaut, une plante suit le sol sculpté. Le réglage `vegetation.edit.keep_absolute`
(faux) fait l'inverse : un trait convertit les plantes qu'il touche en plantes `anchored` (hauteur absolue).

**En jeu, sur un sol creusé** (DEC-342, réponse du mainteneur : « réglable par l'utilisateur, 1 ou 2 ») :

| `vegetation.dug_ground.mode` | Ce qui se passe |
|---|---|
| `follow` (défaut, réponse 1) | la plante suit le sol ; si le sol descend de plus de `vegetation.dug_ground.threshold_m` (0,5 m) sous sa base au pas d'une opération, elle passe à `vegetation.dug_ground.beyond` : `fall` (défaut : elle devient un corps qui tombe, comme un abattage) ou `vanish` (retirée) |
| `stay` (réponse 2) | la plante garde sa hauteur absolue au moment de l'opération (elle devient `anchored`) ; elle peut flotter |

La décision se prend au pas de l'opération, par `vegetation_ground_check` (partie 022, §5.1), sur le processeur, en entiers :
deux machines décident pareil ; le retour en arrière la refait. Le réglage a aussi une valeur par espèce (`PlantSpecies`
peut forcer `stay` pour un rocher). Essais : `dug_tree_falls_beyond_threshold`, `dug_tree_stays_when_stay`.

**Ce que la règle donne** (calcul de l'étude `004` §4, densité d'hypothèse, **pas une mesure**) : forêt à 300 arbres par
hectare, portée de 1 000 m pour le maillage et l'imposteur : ≈ 94 000 arbres dans le disque, ≈ 24 000 dans un champ de 90°,
de l'ordre de 5 000 à 10 000 en maillage après la distance et l'occlusion ; le reste en imposteurs (un quad chacun) jusqu'à
`vegetation.range_m`, puis l'estampe pour les plantes basses. Mémoire de la carte : 10⁶ plantes résidentes × 16 o = 16 Mo
de fiches, 125 Ko de bits de visibilité par vue. MSFS annonce 23 millions d'arbres générés dont 6,3 millions dans le champ
(GDC 2022, matériel non nommé) : repère d'échelle pour `bench/vegetation`, pas une cible dure.

**Ce qui peut mal tourner, et ce qui le voit**

| Cas | Ce qui se passe | Ce qui le voit |
|---|---|---|
| plafond de plantes atteint | les plus lointaines passent à l'imposteur, puis à l'estampe ou sont refusées | `vegetation.cap_reached` |
| imposteur pas encore résident | la plante reste en maillage au niveau le plus grossier ; aucun trou | compte `impostor_waiting` |
| cellule pas encore peuplée | rien n'est dessiné pour ses plantes générées ; ses plantes posées le sont dès leur fiche | compte `cells_pending` de `vegetation.cell.status` |
| espèce sans enveloppe sourcée | « à renseigner » ; export refusé en mode `refuse` | `vegetation.size_out_of_envelope` |
| règle invalide | refusée à la validation, nœud nommé | `vegetation.rule_invalid` |
| plante posée sur un trou | posée ; signalée par `vegetation.size.check` | rapport |

**Les essais de ce chapitre**

| Essai | Ce qu'il vérifie |
|---|---|
| `instance_record_is_16_bytes` | taille et ordre des champs ; miroir Slang généré |
| `vegetation_instances_are_not_entities` | aucune entité par plante non abattue |
| `placement_same_bits_x86_arm` | mêmes fiches sur deux architectures (CI) |
| `placement_has_no_period` | autocorrélation des points sur 10 km : aucun pic |
| `neighbor_rebuild_moves_nothing` | reconstruire une cellule ne déplace aucune plante voisine |
| `thinning_has_no_bands` | éclaircissement uniforme, emboîté |
| `trunk_and_crown_switch_together` | un point de mesure par plante |
| `far_forest_never_empty` | aucune cellule visible sans plante ni estampe, de 0 à 20 km |
| `impostor_bake_same_bytes` | cuisson d'imposteur reproductible |
| `wind_stops_below_error` | au-delà de la distance d'arrêt : aucune pose calculée |
| `still_forest_submits_nothing` | vent nul, caméra fixe : zéro passe (B-arbres-9) |
| `vegetation_image_allocates_nothing` | C-2 |
| `fell_creates_one_body` | abattage : une entité, une capsule retirée |
| `tree_follows_sculpted_ground`, `dug_tree_falls_beyond_threshold`, `dug_tree_stays_when_stay` | sol qui change |
| `size_guard_refuses_on_export` | taille hors enveloppe refusée en mode `refuse` |
