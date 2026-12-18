# Terrain et végétation — 3.46 à 3.55 L'herbe générée sur la carte
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

**Les choix de ce chapitre face à Unreal**

| Unreal fait (`001`, flux D) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| cartes d'herbe rendues sur la carte et relues par le processeur ; positions calculées par des tâches du processeur ; un composant créé par image, quatre tâches (TVG-F3) | semis sur la carte à chaque image où il doit changer, aucune relecture, aucun état | aucun brin en retard à 30 m/s, aucune image sans herbe | `bench/herbe`, régime « très vite » |
| boucle de mise à jour sur tous les composants à chaque image (TVG-F2) | étages sautés si vue, vent, pousseurs et sol sont immobiles | 0 passe à l'arrêt | B-herbe-9 |
| touffes en copies d'un maillage ; coupe, niveau et occlusion par grappe sur le processeur (TVG-F19) | tri par brin sur la carte : champ, distance, orientation, occlusion | jusqu'à 75 % de brins écartés sans perte visible (Jahrmann et Wimmer 2017, matériel de 2013 : à mesurer) | B-herbe-1 |
| densité par carré de 10 m, une variété par couche, Halton cumulé par variété (TVG-F24) | espèces par entrée de palette, tirage Philox par espèce, jamais cumulé | changer une espèce ne déplace aucun autre brin | `species_change_moves_no_other_blade` |
| facteur de qualité qui change seulement densité et distance (TVG-F19, `001` §16.2) | valeurs par niveau de rendu : densité, portée, segments, ombres, lumière | un niveau change aussi l'image, pas seulement le compte | EX-44, B-herbe-10 |
| aucune interaction (TVG-F20) | champ de contact daté en temps du monde | herbe couchée dans le sens du pas | B-herbe-7 |
| échelle uniforme par axe, sans touffe (TVG-F21) | lois de taille par espèce, touffes, pente, altitude, saison | réalisme de la taille (EX-57 à EX-61) | `blade_height_matches_law` |

### 3.46 Ce qu'est l'herbe ici (DEC-299 (2), Q-6)

L'herbe est **générée sur la carte à partir des données du sol**, sans carte stockée ni mémoire par brin (DEC-299 (2), option
(a) de Q-6). Elle couvre l'herbe, les fleurs, le trèfle, la mousse et les plantes très basses ; les buissons sont des plantes
(§3.37). Ses entrées :

| Entrée | Où | Rôle |
|---|---|---|
| hauteur et normale du sol | atlas des tuiles (§3.14, §3.19), écarts compris | pose du brin (EX-36 : 16 bits par tuile) |
| indice de matière | atlas (§3.17) | espèces et poids par entrée de palette (champ `grass`) |
| couche de densité par espèce | `grass/<espèce>/<x>_<z>.bin` (8 bits à 1 m), cuite en section de la tuile | peinture non destructive (EX-46) |
| couche de facteur de hauteur par espèce | même fichier, 8 bits à 1 m | tonte, chemin, herbe écrasée (EX-59) |
| zones sans herbe | volumes de `grass.exclusion.*` | exclusions |
| densité maximale par bloc | calculée à l'installation de la tuile : par bloc de 4 × 4 m, la plus grande densité possible (palette × couches) | rejet d'une tuile d'herbe vide avant tout brin |
| vent | `wind_at` de `024` | flexion |
| contact | champ de `terrain_contact` | flexion, coupe |
| neige et humidité | `024` (`wetness_at`, épaisseur de neige par sa requête, DEC-351, `R-TV-19`) | herbe couchée sous la neige, assombrie mouillée |

### 3.47 Le semis : un tirage Philox par position (EX-27, EX-35, EX-64, TVG-F24)

**La grille de semis** est ancrée au monde : des cases carrées de `1 / sqrt(grass.density_near)` mètres de côté (0,11 m à
80 brins par m²), indexées par leurs coordonnées entières dans la cellule (§3.20 : aucune précision perdue loin de l'origine).
Une case est un **candidat**.

**Le tirage** : pour une case et une espèce, un bloc de Philox 4 × 32-10, le générateur unique du socle (`t3dd_math::draw`,
`core.md` §3.16), avec la clé de la graine du monde et le compteur (cellule, case, espèce). Le bloc donne quatre mots de
32 bits : décalage x et z dans la case (16 bits chacun), seuil de garde (16 bits), seuil de niveau (16 bits) ; un second bloc
(compteur +1) donne la hauteur, la largeur, l'orientation, la courbure et la touffe. La version Slang est le **miroir** de
`draw.rs`, unique et partagé avec `026` (`R-TV-10`) ; l'essai commun `gpu_draw_matches_cpu_draw` compare les bits.

**Pourquoi Philox et pas un hachage plus léger.** L'étude conseillait PCG 32 bits (JCGT 2020, étude `012`) ; deux générateurs
seraient un doublon (T-MON-7 : « un générateur à compteur, identique sur toutes les architectures »). Un bloc de Philox coûte
dix tours de deux produits 32 × 32 bits : de l'ordre de 10⁷ opérations pour 4 × 10⁵ candidats, quelques dizaines de
microsecondes sur une carte de bureau (calcul). Le banc `prep-herbe-seuil` le mesure ; s'il coûte plus que le seuil de son
budget, la densité de candidats baisse (moins de cases, brins plus larges) : réponse du mainteneur, DEC-351. Jamais un second
générateur.

**La garde** : la case garde un brin de l'espèce e si `seuil < densité(e, point) × amincissement(distance)`, où la densité
vient du poids de l'espèce dans l'entrée de palette (bilinéaire sur les quatre indices), de la couche de densité peinte, des
zones sans herbe, des trous et de la pente permise de l'espèce. Les espèces d'une case sont tirées dans l'ordre de leur rang
dans la palette ; chacune a son propre compteur : **ajouter, retirer ou régler une espèce ne déplace aucun brin d'une autre**
(EX-64, et l'inverse du piège TVG-F24). Willmott (Spore, 2007, https://www.cs.cmu.edu/~ajw/s2007/0312-ObjectDistribution.pdf)
rejette par « D(Hᵢ) < i/N » sur une suite de Halton ; notre seuil par case donne le même emboîtement sans motif de tuile.

**Aucun motif répété** (EX-27) : chaque case du monde a son tirage ; deux endroits n'ont jamais le même semis ; un même endroit
donne le même brin d'une image à l'autre, quel que soit le déplacement de la caméra. **Aucun état** : l'herbe d'une image ne
dépend pas de l'image d'avant (EX-20 : jamais de trou à la repousse).

### 3.48 Deux passes de calcul, un dessin par groupe (EX-28, EX-29, EX-40, Q-16, TVG-F19)

**Passe 1, les tuiles d'herbe** (`grass_tiles`, phase 2 de `014`) : la portée est pavée de tuiles de `grass.tile_m` (4 m) ;
un fil par tuile teste : distance (≤ portée de l'espèce la plus haute), champ de vision (boîte : bornes du sol plus hauteur
maximale), densité maximale du bloc (vide : rejet), occlusion contre la pyramide de l'image courante. Sortie : tuiles gardées
et arguments du lancement suivant.

**Passe 2, les brins** (`grass_blades`) : un fil par case des tuiles gardées. Dans l'ordre (forme de Ghost of Tsushima, GDC
2021 : « abandon des voies sans herbe avant tout calcul de forme », étude `018` §2.1) : garde (§3.47), distance, champ de vision
avec la marge `grass.cull.edge_margin`, orientation (un brin vu par la tranche, `grass.cull.orientation`), occlusion du brin
(sa boîte contre la pyramide). Le brin gardé reçoit son niveau (§3.49), écrit sa **fiche** dans la liste du niveau et compte
pour son paquet.

**La fiche de brin** (`BladeRecord`, 24 o, transitoire de l'image) : position dans la cellule (3 × 16 bits), case (32 bits,
pour retirer le tirage), espèce (8 bits), niveau (8 bits), couleur du sol à la racine (sRGB 8 bits × 3) et occlusion de base
(8 bits), contact lu (flexion x, z, force, coupe : 4 × 8 bits), phase du vent (32 bits).

**Les paquets de brins** : un paquet groupe autant de brins d'un même niveau que 128 triangles le permettent (niveau à 5
segments : 9 triangles, 14 brins ; 3 segments : 5 triangles, 25 brins ; 1 segment : 1 triangle, 128 brins). La passe 2 écrit
les entrées de la liste visible de `014` (`source = grass`, champ d'instance = premier brin, champ de paquet = niveau et
nombre de brins), par un atomique **par groupe** de fils (pas par brin). Le tramage, le tri par groupe et les dessins sont ceux
de `014` : **opaque à deux faces**, aucun test d'alpha, aucune écriture de profondeur dans le fragment.

**Les paquets de brins, en chiffres** (format de paquet de `014` : 128 triangles au plus)

| Niveau | Segments | Sommets par brin | Triangles par brin | Brins par paquet | Distance (niveau `moyen`) |
|---|---|---|---|---|---|
| près | 5 | 11 | 9 | 14 | 0 à `grass.full_density_m` (12 m) |
| milieu | 3 | 7 | 5 | 25 | jusqu'à 40 % de la portée |
| loin | 1 | 3 | 1 | 128 | jusqu'à la portée (100 m) |

Un brin de `s` segments a `2s + 1` sommets (deux par anneau, un à la pointe) et `2s − 1` triangles (le dernier segment est un
triangle). Les triangles en trop d'un paquet incomplet sont écartés par le sommet (règle du chemin `instances` de `014`). Le
triangle `t` d'un paquet donne le brin `t / triangles_par_brin` et son rang dans le brin : aucune table.

**La phase 1** n'a pas d'herbe : l'herbe cache peu et se cache beaucoup (règle du plan web, étude `016` §12.5 bis : « l'herbe
ne cache rien du reste, elle est seulement cachée par lui ») ; elle est testée contre la pyramide fraîche.

**Les chemins** (EX-40, Q-16, DEC-142) : la passe 2 et le dessin suivent `RenderPolicy` de `014` (`instances`, `indices`,
`mesh`). Un chemin « maillage » qui fabrique les brins sans liste n'est adopté sur un matériel que si B-herbe-2 le montre plus
rapide (aucun banc publié ne le prouve : étude `010` §3.2) ; sur Apple8, le dessin de maillage indirect manque (bloqué, visible).
Les graphes de travail sont suivis, jamais la base. `grass.path` force un chemin ; un chemin non porté est refusé avec sa raison.

**Le plafond** : `grass.max_blades` (par niveau) dimensionne les listes (D4) ; au-delà, les brins les plus lointains sont
refusés, comptés, et l'événement `grass.cap_reached` part au point de service (EX-42, EX-52).

### 3.49 Le brin et ses lois de taille (EX-30, EX-38, EX-57 à EX-61)

**La forme** : une courbe de Bézier quadratique à trois points de contrôle (AMD GPUOpen, 2024-03-20,
http://gpuopen.com/learn/mesh_shaders/mesh_shaders-procedural_grass_rendering : trois points, huit sommets, normale mêlée à 25 %
vers le haut, lu par l'étude `012`). La longueur se garde quand le brin se plie (le point de pointe est replacé pour garder la
longueur de la courbe, forme de la même source). La largeur s'effile vers la pointe (`taper`) ; la normale est inclinée sur la
largeur (brin rond avec peu de sommets), puis fondue vers celle de la touffe avec la distance (`grass.light.normal_blend_far_m`).
Le cubique de Ghost of Tsushima n'a pas de source primaire (étude `019` §7) : il n'est pas pris.

**Les niveaux** : `grass.lod.segments` (5, 3, 1 au niveau `moyen`) selon la distance, chaque brin ayant un **bruit de bascule
stable** (seuil de niveau du tirage × `grass.lod.jitter`) : la frontière d'un niveau n'est pas une ligne.

**La couverture constante** (EX-30) : au loin, l'amincissement garde moins de brins (le seuil de garde est le même : ce sont
toujours les **mêmes** brins qui partent) et élargit les gardés de `1 / amincissement` ; le dernier brin d'une case est à
largeur fractionnaire (AMD, même source) ; un brin plus fin que `grass.coverage.min_width_px` est élargi à ce minimum et gardé
avec une probabilité égale à sa largeur (plan web, étude `016` §12.5 bis ; **non prouvé** pour la stabilité : B-herbe-4).

**L'invariant de taille** (EX-61) : la **hauteur monde** d'un brin ne dépend jamais de la distance, du niveau de rendu, du
niveau de détail ni de la cadence. Seuls changent le nombre de brins, la largeur de couverture, les segments et la lumière.
Essai `blade_height_independent_of_distance_and_level` : un même brin mesuré à 2, 20 et 80 m, sous les cinq niveaux, même
hauteur à la quantification près.

**Les lois d'une espèce** (`GrassSpecies`, EX-57, EX-58) :

| Champ | Unité | Défaut (prairie, cible d'aspect à fixer par banc) | Bornes |
|---|---|---|---|
| hauteur min, max | m | 0,25 ; 0,6 | 0,005 à 3 |
| loi de hauteur | choix | normale tronquée | uniforme, triangulaire, normale tronquée, log-normale |
| largeur à la base min, max | mm | 4 ; 9 | 0,5 à 40 |
| effilement | ratio | 0 (pointe fine) | 0 à 1 |
| courbure au repos | degrés | 25 | 0 à 90 |
| inclinaison de repos | degrés | 8 | 0 à 60 |
| torsion | degrés | 15 | 0 à 180 |
| raideur | ratio | 0,5 | 0 à 1 |
| part commune de la touffe | ratio | 0,6 | 0 à 1 |
| taille de touffe | m | 0,25 | 0,05 à 2 |
| variation lente (amplitude, échelle) | ratio ; m | 0,2 ; 40 | 0 à 1 ; 1 à 500 |
| hauteur selon pente, altitude, humidité, poids de matière | courbes | plates | — |
| hauteur réduite avec la densité | ratio | 0,5 | 0 à 1 |
| couleurs racine, pointe, sèche | sRGB | vert, vert clair, jaune paille | — |
| sécheresse, variation lente | ratio | 0 ; 0,2 | 0 à 1 |
| saison (EX-60) | courbe de couleur et de raideur par jour de l'année | éteinte | — |
| réponse au vent, aux pas, à la coupe | ratios | 1 ; 1 ; 1 | 0 à 4 |
| portée propre | m | celle du niveau | 1 à 1 000 |

Les ordres de grandeur réels (pelouse tondue de 5 à 10 cm, grandes herbes de prairie de 0,8 à 2 m, largeurs de 1,5 à 13 mm)
viennent des sources de la spec `001` (EX-57) ; les défauts de la prairie sont des cibles d'aspect, **pas des mesures**. La
**touffe** : les brins d'une même cellule de Voronoï procédural (centre tiré de Philox sur une grille de `taille de touffe`)
partagent une part de leur hauteur, de leur orientation et de leur courbure (Ghost of Tsushima, touffes de Voronoï, GDC 2021,
diapositives lues par l'étude `018`). **La saison** suit la date de `024` (`R-TV-4` (3)) : MSFS 2024 et AC Shadows la font
(EX-60 corrigé).

### 3.50 La lumière : la classe `thin_foliage` (EX-32, T-RND-38)

L'herbe et les feuilles écrivent dans le tampon de visibilité ; leur matière est évaluée par `015` dans la classe
**`thin_foliage`**, déclarée par ce design (`ShadingClassDecl`, `R-TV-3`) :

- traits : diffus, spéculaire léger, **transmission** ;
- extension : épaisseur (8 bits), couleur de transmission rangée en racine carrée (précision dans les sombres : forme relevée
  dans l'éclairage du feuillage de l'app de référence par la spec `001` §13 ; le rangement est un principe général) ;
- lobe de transmission : la lumière du **soleil** (`024` possède le soleil, DEC-349) passe à travers le brin selon
  `max(0, −n·l)` enveloppé, multiplié par une **ombre de transmission** tirée de l'épaisseur, et par la visibilité de l'ombre
  (`shadow_visibility`) ; la famille « translucidité par épaisseur locale » est celle de GDC 2011 (EA DICE, citée par EX-32) ;
  le modèle exact est **à mesurer** (B-herbe-6) ;
- la lumière indirecte est celle de l'image (`022` quand il existe ; sinon la lumière du ciel de `024`) ; la base du brin prend
  la couleur du sol (fiche de brin, `grass.light.ground_tint`) et l'occlusion de base (`grass.light.root_darken`).

Le programme `grass_blade` (interface de `015` §3.20) reconstruit le brin par la fiche et le tirage, et rend le
`SurfaceSample`. Aucune passe d'éclairage à part.

### 3.51 La teinte de couvert : le retour à la couleur du sol (EX-31, Q-8)

Au-delà de la portée des brins, la couleur de l'herbe passe dans la matière du sol (EX-31, prouvé : « fondu de texture de
repli » de Ghost of Tsushima, imposteurs d'herbe cuits dans le sol de Yōtei, étude `018` §2.2). Le programme `terrain_ground`
(§3.25, point 5) calcule, au pixel, la couverture d'herbe attendue (poids des espèces × couches de densité × hauteur moyenne) et
mêle la couleur moyenne des espèces (racine et pointe, sécheresse, saison) à la couleur du sol, sur `grass.range.ground_fade_m`
avant la portée. Les brins disparaissent un à un par leur seuil pendant que la teinte monte : aucun bord. Portée de fait
illimitée pour un coût fixe par pixel de sol.

### 3.52 Les ombres de l'herbe (EX-33, Q-9, DEC-342)

| Distance | Ce qui fait l'ombre | Vent dans l'ombre |
|---|---|---|
| jusqu'à `grass.shadow.dynamic_m` (10 m au niveau `moyen`) | les brins, dans les vues `Shadow` de `024` (même semis, caméra principale) | oui |
| jusqu'à `grass.shadow.rest_m` (30 m) | les brins en pose de repos, région figée (`R-TV-4` (6)) | non |
| au-delà, jusqu'à la portée | **ombre de couvert** : le programme du sol assombrit selon la hauteur et la densité de l'herbe et l'élévation du soleil (fraction de lumière qui atteint le sol sous une couche), plus l'ombre de contact de `024` | — |
| au-delà de la portée | la même ombre de couvert, avec la teinte de couvert (§3.51) | — |

La dernière ligne est la réponse du mainteneur (DEC-342 : « texture d'ombre posée sur le sol au-delà de la portée des
brins »), à accorder avec `024` (`R-TV-4` (7)). **En quoi elle tient DEC-342** : l'ombre est bien **posée sur le sol**, au-delà
de la portée des brins, et c'est la matière du sol qui la porte, comme une texture d'ombre. **En quoi elle fait mieux** : au
lieu d'une texture cuite (l'« imposteur d'ombre » de Yōtei, GDC 2026), le programme du sol la **calcule** au pixel depuis les
données qu'il lit déjà (espèces de la palette, densité peinte, hauteur des brins, élévation du soleil de `024`) ; (1) aucune
mémoire en plus et aucune cuisson ; (2) elle suit le soleil qui bouge et une herbe coupée ou repeinte à l'image même, ce
qu'une texture cuite ne fait pas sans recuire ; (3) elle se raccorde sans couture à l'ombre des brins proches, parce qu'elle
part de la même densité. Si `024` préfère une texture (sa carte d'ombre lointaine), le même terme s'y écrit une fois par tuile :
la forme exacte se tranche avec `024`, la promesse de DEC-342 tient dans les deux cas. Banc B-herbe-5 (deux couches et couvert contre ombre complète : ms, pages
redessinées au vent).

**Plusieurs vues.** Chaque vue sème son herbe (passes 7 et 8 par vue) : deux joueurs en écran partagé ont chacun leur
portée. Les deux yeux d'une vue de réalité virtuelle partagent une liste de brins, semée depuis le centre des deux yeux
(`grass.shared_eye_views`), pour que l'herbe ne diffère pas d'un œil à l'autre. Une vue d'éditeur sème comme le jeu
(EX-56 : l'aperçu est le chemin du jeu).

**À l'export web** : mêmes deux passes et dessin indirect (WebGPU a le calcul et le dessin indirect) ; aucun maillage ;
plafond de brins ramené à ce que le moteur web tient ; dit par `terrain.export_web.check`.

### 3.53 L'interaction et la coupe (EX-34, EX-53, EX-59)

- **Flexion** : le brin lit le champ de contact (§3.34) à sa racine ; la flexion effective se calcule au temps du monde
  (`exp(−âge/τ)`, τ = `terrain.contact.relax_s` × réponse aux pas de l'espèce) ; le brin se couche **dans le sens du pousseur**.
  Aucun envoi par image du processeur : le champ est écrit par la carte, seulement quand un pousseur bouge.
- **Coupe en jeu** : `grass.cut.set` écrit le facteur de coupe du champ (présentation) ; il repousse sur `grass.cut.regrow_s`.
  Une coupe qui doit durer est la couche de facteur de hauteur (éditeur) ou un champ de l'écart de la cellule (jeu).
- **Pousseur d'essai** : `terrain.contact.pusher.add` (EX-53).

### 3.54 Les niveaux de rendu au lieu de profils à part (EX-41, EX-42, EX-44, Q-13, Q-18, DEC-348)

L'étude de l'herbe proposait six profils (`fast`, `game`, `high`, `cinema_live`, `cinema_frame`, `custom`). Un mécanisme de
profils à part des niveaux de rendu serait un **doublon** de REG-11 et de `t3dd_render_levels`. DEC-348 fixe **cinq niveaux dans
toutes les specs** (T-RND-40) : `minimal`, `bas`, `moyen`, `haut`, `sans plafond` (le niveau du film reste sans plafond,
DEC-146). Les valeurs de l'herbe sont donc des **valeurs par niveau** (partie 028) ; le rendu image par image d'un film
(chantier du séquenceur et du film, P6) pose sa couche de réglages (accumulation, flou de mouvement) par le même registre. `custom` = un réglage surchargé.

| Réglage | `minimal` | `bas` | `moyen` (défaut) | `haut` | `sans plafond` |
|---|---|---|---|---|---|
| `grass.density_near` (brins/m²) | 20 | 40 | 80 | 150 | 400 |
| `grass.range_m` | 40 | 60 | 100 | 150 | 250 |
| `grass.lod.segments` (près / milieu / loin) | 3/1/1 | 3/2/1 | 5/3/1 | 7/4/2 | 9/5/3 |
| `grass.max_blades` | 100 000 | 150 000 | 300 000 | 600 000 | 2 000 000 |
| `grass.budget_ms` | 0,5 | 0,8 | 1,5 | 2,5 | 6,0 |
| `grass.shadow.dynamic_m` | 0 | 0 | 10 | 15 | 40 |
| `grass.shadow.rest_m` | 0 | 0 | 30 | 50 | 100 |
| `terrain.contact.texel_m` | 0,30 | 0,30 | 0,15 | 0,10 | 0,05 |

Ces nombres sont les **points de départ** de l'étude `010` §5.1, ramenés aux cinq niveaux ; ils se fixent par banc sur une
machine de la classe du niveau (DEC-148), jamais sur la seule machine de mesure. La transmission, l'ombre de transmission,
l'ombre de contact et le vent restent actifs à tous les niveaux (EX-44).

### 3.55 Le budget, le régulateur, le repos (EX-39, EX-43, EX-50, EX-51, D16)

- **Budget** : `grass.budget_ms` par niveau ; le temps de la carte de l'herbe (passes 7 et 8, part du tramage et des ombres) se
  lit par les horodatages de la capacité `timing`, une à trois images plus tard, sans attente (`grass.stats.read`).
- **Régulateur** (EX-43, éteint par défaut : `grass.budget.adaptive`) : si le temps dépasse le budget deux images de suite, le
  facteur d'amincissement global baisse de `grass.budget.step` ; il remonte sous `grass.budget.release_ratio` du budget. Le
  facteur agit sur le seuil de garde : ce sont toujours les mêmes brins qui partent, sans saut. Quand il agit, l'événement
  `grass.regulating` part (EX-51). La **taille** des brins n'est jamais touchée (EX-61).
- **Repos** (D16, EX-39) : les passes 7 et 8 sont éteintes quand la vue a montré le dernier état (caméra, réglages,
  `terrain_version`, `grass_layer_version`), que `foliage_animated` est faux (vent nul dans la portée, aucun pousseur en
  mouvement, aucun relevé en cours : fait connu du processeur, partie 022 §3.9). La liste des brins d'une image n'est pas un
  historique : la vue éteinte relit son image gardée (`014` §3.17).

### 3.55 bis Ce que la règle donne au niveau `moyen` (calcul, à mesurer)

Forme du calcul de l'étude `010` §4, refaite avec nos valeurs de départ : densité au plus près `d0` = 80 brins/m² jusqu'à
`r0` = 12 m, puis densité en `(r0 / r)²` (couverture constante) jusqu'à `R` = 100 m.

| Grandeur | Formule | Valeur |
|---|---|---|
| brins du disque proche | π · d0 · r0² | ≈ 36 200 |
| brins de l'anneau | 2π · d0 · r0² · ln(R / r0) | ≈ 153 500 |
| total avant tri | somme | ≈ 190 000 |
| après le champ de vision (90°) | quart | ≈ 47 000 |
| après l'occlusion et l'orientation | part à mesurer (B-herbe-1 ; jusqu'à 75 % chez Jahrmann et Wimmer 2017) | 12 000 à 47 000 |
| candidats testés par la passe 2 | cases des tuiles gardées, toutes espèces | ≈ 4 × le total avant tri (densité maximale des cases) |
| triangles tramés | brins × 9 près, × 5 au milieu, × 1 loin | ≈ 2 × 10⁵ au plus |
| plafond `grass.max_blades` | — | 300 000 : marge pour la densité peinte au-dessus de la palette |

À titre de repère seulement (non comparables, étude `010` §4) : Ghost of Tsushima, ≈ 83 000 brins pour ≈ 2,5 ms sur une
console de l'époque (**rapporté**, non confirmé) ; le plan web estime 0,8 à 1,1 ms pour 300 000 à 350 000 brins sur une puce M
(**estimation**, aucune mesure). La cible de 1,5 ms au niveau `moyen` vient de l'étude (EX-41) ; seul `bench/herbe` la fixe.

**Ce qui peut mal tourner, et ce qui le voit**

| Cas | Ce qui se passe | Ce qui le voit |
|---|---|---|
| plafond de brins atteint | les plus lointains sont refusés ; la teinte de couvert les remplace | `grass.cap_reached`, compte `refused` de `grass.stats.read` |
| tuile de sol pas encore résidente au niveau fin | l'herbe se pose sur la tuile la plus fine résidente (hauteur du sol dessiné) : elle reste sur le sol vu | aucun cas d'erreur ; compte `coarse_ground` |
| faux rejet d'occlusion en caméra très rapide | la marge au bord et le test contre la pyramide de l'image **courante** (jamais celle d'avant) le limitent | régime « très vite » de B-herbe-1 (brins manquants comptés contre une référence sans occlusion) |
| espèce sans matière valide | ses brins prennent la matière neutre de `015`, comptés | `material.program_fallback` de `015` |
| chemin forcé non porté | refusé avec sa raison ; `auto` reste | `grass.path_unsupported` |
| vent absent (module `weather` non pris) | vent nul : herbe au repos, aucune animation, aucun coût de vent | `grass.status` dit « vent absent » |

**Les essais de ce chapitre**

| Essai | Ce qu'il vérifie |
|---|---|
| `gpu_draw_matches_cpu_draw` (commun avec `026`) | miroir Slang de Philox, mêmes bits |
| `species_change_moves_no_other_blade` | EX-64 |
| `same_place_same_blade` | une case donne le même brin quel que soit le chemin de la caméra |
| `blade_height_independent_of_distance_and_level` | EX-61 |
| `blade_height_matches_law` | histogramme tiré contre la loi (test du χ² au seuil du banc) |
| `thinning_is_nested` | les brins gardés à faible densité sont un sous-ensemble de ceux d'une densité plus forte |
| `grass_never_in_hole` | aucun brin dans une maille trouée |
| `grass_cap_is_counted` | plafond atteint : compte et événement |
| `grass_image_allocates_nothing` | C-2 |
| `still_grass_submits_nothing` | B-herbe-9 |
| `contact_relax_is_framerate_free` | B-herbe-7 |
| `regulator_never_changes_height` | le régulateur ne touche que la densité |
