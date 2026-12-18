# Particules — 3.28 à 3.36 Rendu, transparence et lumière (partie 5/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.28 Les rendeurs

Un émetteur porte un ou plusieurs rendeurs. Tous lisent l'état **en place** (aucune copie, EX-5) et la
liste des vivantes ; leurs arguments de dessin sont écrits par la carte (§3.17). Un rendeur est un
descripteur de 64 octets dans les tables de l'effet (§3.9).

| Rendeur | Ce qu'il dessine | Détails |
|---------|------------------|---------|
| `sprite` | un quadrilatère par particule | orientations : face à la caméra, étiré par la vitesse (longueur = vitesse vue × durée d'étirement), axe fixe, plan de l'effet ; douceur devant la profondeur opaque (`soft_distance`, défaut : la plus grande taille de l'émetteur, indice de Trillion3D d'origine non établie, à mesurer) ; planches (§ci-dessous) |
| `mesh` | un maillage de `014` par particule | opaque : instances données au tramage de la visibilité de `014` (R-PTC-1), donc éclairées par `015` et ombrées par `024` comme toute surface ; translucide : dessin instancié de ce design vers la transparence (§3.30) |
| `ribbon` | une bande à travers les particules d'un même ruban | voir ci-dessous |
| `light` | aucune géométrie ; une lumière passagère | §3.35 |
| `decal` | aucune géométrie ; une décalcomanie passagère | §3.36 |
| `volume_splat` | aucune géométrie ; de la densité dans une grille | §3.34, §3.41 |
| `distortion` | un décalage d'écran | §3.36 |

**Les planches** (images animées). Une planche est une texture en grille d'images, avec, au choix, une
**texture de vecteurs de mouvement** et des **cartes de lumière à six directions** (`010` §24.4,
**source** Unity, 2023-01-20). Modes : une fois sur la vie, cadence fixe en boucle, image tirée à la
naissance. Le passage d'une image à la suivante **déplace** les coordonnées de chacune par la texture de
mouvement, puis les mélange : la fumée reste lisse à faible cadence d'images (`003` §3.6, **source** :
fils d'artistes et shader de Godot cités). Les planches se cuisent par l'outil du §3.45.

**Le découpage du quadrilatère.** Un sprite dont la texture a de grandes zones transparentes est dessiné
par un polygone de 4 ou 8 sommets ajusté à la zone opaque, cuit à l'import de la texture ; il réduit les
pixels dessinés pour rien. **Source** : Persson, « Particle Trimming », humus.name, 2009 (technique
publique et ancienne ; page **à vérifier** au lot `particules-rendu`). Gain **à mesurer** par
`prep-rendu-adaptatif`.

**Les rubans** (T-EFX-18). Un ruban relie les particules d'un même **groupe de naissance** dans l'ordre
de leur indice de naissance. La compaction stable (§3.17) les laisse déjà dans cet ordre : **aucun tri**.
Une passe `effects_ribbon_build` (calcul) :

1. trouve, pour chaque vivante, sa voisine de ruban : la suivante dans la liste si elle a le même groupe ;
2. calcule l'abscisse cumulée par une somme préfixe segmentée par ruban (noyau de `010`) ;
3. oriente la bande par **transport parallèle** du repère le long de la courbe (aucune torsion
   brusque), tournée vers la vue si le ruban est « face à la caméra » ;
4. subdivise un segment en `1 .. effects.ribbon.max_subdiv` (8) morceaux par une courbe de
   Catmull-Rom quand son angle dépasse `effects.ribbon.subdiv_angle_deg` (10°) ;
5. écrit les sommets et les arguments de dessin.

Coordonnée de texture : abscisse cumulée, ou âge, au choix de l'effet. Unreal refait un tri par fusion,
une somme préfixe, une réduction de sommets et une tessellation lissée sur l'image d'avant, chaque image
(CL-21). Ici, l'étape 1 coûte une lecture. Mire de ruban (torsion, coude aigu, étirement) : essai
d'image de référence `ribbon_reference_image`.

**Le descripteur d'un rendeur** (64 octets dans les tables de l'effet, §3.9) :

| Champ | Taille | Sens |
|-------|--------|------|
| genre, orientation, mélange | 2 + 1 + 1 | §3.8 bis |
| indices de la planche, de sa texture de mouvement, de ses cartes de lumière | 4 × 3 | table de liaison sans emplacement de `010` |
| indice du maillage (`MeshId` de `014`) ou du groupe de ruban | 4 | — |
| champs de couleur, d'opacité, de taille (indices dans la table des champs) | 4 × 3 | courbes ou expressions lues à l'âge |
| douceur (m), étirement (s), taille d'une image de planche, nombre d'images | 4 × 4 | — |
| drapeaux : éclairé, ombre reçue, polygone ajusté, chemin permis (A, B, C) | 4 | — |
| réserve | 12 | à zéro |

## 3.29 La place dans l'image

EX-27 : planifié dans le graphe avec ses dépendances déclarées ; aucun point fixe. Q-9 : le translucide
lit toujours l'image courante.

**Ce que fait le processeur, au point de service** (avant `PlanImageTask`) : horloge (pas dus), fiches
de naissance, fiches d'instance changées, budget et niveaux, lecture des retours. Rien par particule.

**Ce que fait la carte, dans la contribution de la sortie** (sections de `014` §3.9) :

| Section | Passes de ce design | Condition |
|---------|---------------------|-----------|
| `Scene` (une fois par sortie) | envoi des fiches ; pour les émetteurs qui ne lisent aucune ressource de vue : `effects_spawn`, `effects_update`, `effects_compact`, `effects_events` (× pas dus) ; grilles de fumée sans collision de vue ; fluides ; choix et écriture des lumières de particules (`effects_lights_select`, avant `light_tree_build` de `015`) | une fiche, ou une instance vivante non figée ; `async_candidate` (file asynchrone si la politique mesurée de `012` le dit) |
| `Atmosphere` (vue principale) | mêmes passes pour les émetteurs qui lisent la profondeur ou la carte du dessus ; dépôt de densité vers le volume de cases de `024` et vers la grille d'auto-ombrage (§3.34) | après la carte du dessus (`Shadows`) et la profondeur ; avant l'injection du volume de `024` (ordre par usage) |
| `Translucent` (chaque vue) | `effects_render_prep` (culture par particule, chemin de rendu, arguments) ; éclairage par particule (§3.34) ; grille d'extinction (§3.30) ; distorsion (§3.36) ; dessins ; volumes (§3.41) | au moins un émetteur visible dans la vue (fait de vue) |
| `Finish`, ancre `screen_effects` de `024` | effets d'écran (§3.36 bis) | un effet d'écran actif |
| `Helpers` | vues de diagnostic | mode de diagnostic allumé |

Les sections sont des ancres ; à l'intérieur, l'ordre vient des usages (`012` §3.8). **Aucun point
fixe** : un émetteur sans lecture de vue tourne en `Scene`, sur la file asynchrone, en même temps que la
géométrie ; seul l'émetteur qui lit la profondeur attend l'opaque. Unreal place tout son calcul en trois
points fixes et range un émetteur qui lit la profondeur après l'opaque, avec, pour le translucide, le
choix d'une image de retard (PTC-F4, CL-6). Ici, le translucide lit l'état du pas de cette image.

**Plusieurs vues.** La simulation est par sortie, une fois. La culture, l'éclairage par particule et le
dessin sont par vue. Une vue `Shadow` ne dessine que les maillages opaques (par `014`) ; la fumée porte
ombre par le volume de `024` (§3.34). Une paire stéréo partage la culture (même tronc élargi).

**Les faits de vue** (`014` §3.17). Ce design ajoute `effects_version` : il change quand une instance
visible dans le tronc a simulé, est née ou est morte, ou qu'un paramètre de rendu a changé. Faute de
changement, la vue ne refait aucune passe de ce design (D16). Le fait est connu du processeur : nombre
d'instances non figées dans le tronc de la vue, par leurs boîtes analytiques ou mesurées (§3.18), donc
prudent (règle de `014` §3.17).

## 3.30 La transparence par grille d'extinction

DEC-341 : « une voie à nous, inspirée d'AVBOIT, hors de toute revendication ; WBOIT reste le repli
prêt ». EX-6 : un ordre global ou une transparence sans ordre, raccordée à l'image finale. PTC-F7 :
Unreal trie par rendeur et par vue, éteint par défaut ; sa transparence voxélisée est éteinte pour les
particules, réservée au bureau (`010` §22.2).

**Où vit le code.** La méthode `extinction_grid` est une méthode de plus du module `transparency` de
`024` (qui tient l'interface des méthodes, la couche transparente, WBOIT, le verre trié). Son code, ses
shaders et ses réglages `transparency.extinction.*` sont écrits par le lot
`particules-transparence-extinction`, en fichiers neufs de `t3dd_transparency` ; une ligne seulement
s'ajoute à la liste des méthodes de `024` (R-PTC-2 (a)). Elle sert **tous** les translucides qui la
choisissent, pas seulement les effets.

**L'idée** (inspirée des diapositives d'AVBOIT, `010` §22, sans en reprendre le détail) : la lumière
qu'un fragment transparent laisse passer dépend seulement de **l'extinction** devant lui. On range
d'abord l'extinction de tous les translucides dans une grille basse, on l'intègre en profondeur, puis
chaque fragment se dessine **dans n'importe quel ordre**, multiplié par la transmittance devant lui, et
s'ajoute aux autres.

**Les cinq passes** (section `Translucent`, par vue) :

| Passe | Ce qu'elle fait | Données |
|-------|-----------------|---------|
| 1. bornes des tuiles | chaque translucide (particule, volume, maillage) dépose sa profondeur proche et lointaine dans les tuiles qu'il couvre, par minimum et maximum atomiques entiers | une paire `u32` par tuile de `transparency.extinction.tile_px` (8) pixels |
| 2. dépôt de l'extinction | chaque translucide dépose son épaisseur optique (`σ × épaisseur × couverture`) dans les voxels de sa tuile, tranches réparties **exponentiellement entre les bornes de la tuile** (grille adaptée à chaque tuile) ; addition atomique **entière en virgule fixe** (ordre sans effet sur le résultat) | `transparency.extinction.slices` (32) mots de 32 bits par tuile ; en couleur, 3 × 10 bits (`transparency.extinction.color`) |
| 3. intégration | par colonne de tuile, une somme préfixe le long des tranches donne la transmittance à l'entrée de chaque tranche, écrite en place ; la **profondeur de transmittance nulle** de la tuile est la première tranche sous `transparency.extinction.epsilon` (1/255) | même tampon ; une profondeur `f32` par tuile |
| 4. dessin | chaque fragment, s'il est devant la profondeur opaque **et** la profondeur de transmittance nulle (test de profondeur : les fragments cachés sont écartés avant l'ombrage), écrit `couleur × α × T_devant`, `T_devant` lue dans la grille (trilinéaire), par **addition** dans la cible d'accumulation | cible RGBA16F de la vue |
| 5. résolution | la couche transparente au format de `024` et `032` : couleur prémultipliée accumulée, transmittance totale en A, lue dans la grille à la profondeur opaque | couche de `024` |

**La passe 2 en détail.** Un fil par particule translucide visible (liste de `effects_render_prep`) :

1. projeter la particule : rectangle d'écran, profondeurs proche et lointaine (sphère de rayon = taille) ;
2. pour chaque tuile touchée (au plus `transparency.extinction.max_tiles_per_particle` = 64 ; au-delà, la
   particule est rendue par le chemin C à définition réduite, §3.32, puis déposée à cette définition) :
   trouver les tranches entre ses deux profondeurs dans la répartition de la tuile ;
3. déposer `σ × épaisseur dans la tranche × couverture de la tuile` (couverture = aire de la particule dans
   la tuile sur l'aire de la tuile, opacité moyenne de la planche cuite à l'import) en virgule fixe
   (`transparency.extinction.fixed_point_scale`, 2²⁰ par unité d'épaisseur optique).

Les maillages translucides déposent par un tramage à la définition des tuiles ; les volumes, par
échantillon au centre des voxels.

**Mémoire à 1440p** (calcul) : 320 × 180 tuiles × 32 tranches × 4 octets = 7,4 Mio en extinction
scalaire ; 7,4 Mio de plus en couleur ; 0,2 Mio de bornes et de profondeurs. Les diapositives d'AVBOIT
publient 66,5 Mo à 1440p pour leur forme en couleur (`010` §22.1) ; ici l'intégration se fait **en
place**, sans second tampon.

**Volumes de fumée** (§3.41) : ils déposent leur extinction dans la passe 2 en lisant leur densité au
centre de chaque voxel de la grille d'extinction (un échantillon par voxel, à 1/64 des pixels) : fumée et
particules se composent juste l'une avec l'autre.

**Limites connues, dites.** Dans une même tranche d'une tuile, l'ordre est perdu (moyenne), comme pour
toute méthode à voxels (`003` §3.4 relève la même limite chez Unreal) ; la tranche est petite là où la
matière est, grâce aux bornes par tuile. Un fragment ne s'atténue pas lui-même : sa propre part est
retirée de `T_devant` par la moitié de son épaisseur optique dans la tranche (approximation, **à
mesurer** par l'erreur FLIP-image). La réfraction ne s'y mélange pas : elle passe par la distorsion
(§3.36) et le verre trié de `024`.

**Pourquoi c'est hors des brevets lus** (`008` §14.3) :

| Brevet | Ce qu'il revendique | Ce que nous faisons |
|--------|---------------------|---------------------|
| US 10,580,198 | briques triées en seaux de profondeur, rendues seau par seau, pixel écarté au seuil de transmittance | un seul dépôt, une seule intégration, un seul dessin dans n'importe quel ordre ; l'écart des fragments vient d'une profondeur calculée **avant** le dessin, comme test de profondeur, pas d'un seuil testé après chaque seau |
| US 9,646,412 | sous-ensemble non ordonné des k fragments les plus proches par pixel, trié puis mélangé | aucune liste de fragments par pixel, aucun tri |
| US 2010/0188416 (demande) | motif de pointillé choisi selon l'opacité | aucun pointillé |
| US 6,989,840 | pelage de la profondeur en plusieurs passes | aucun pelage |
| AVBOIT | aucun brevet trouvé (`008` §14.2 : recherches sans résultat, **pas une preuve**) | voie à nous ; le conseil la relit (DEC-199) |

**Repli.** Là où une capacité manque (atomiques entiers sur tampon : requis partout, §3.5 ; mémoire
insuffisante au niveau `minimal`), la méthode `wboit` de `024` prend la main, prête dès le départ
(DEC-162). Sur une carte à mémoire de tuile, le dessin (passe 4) se fait en tuile quand le graphe le
permet (`010` §3.16).

**Coût visé.** Repère publié : la sortie anticipée fait passer AVBOIT de 5,667 à 4,967 ms contre 4,4 ms
sans transparence sans ordre (PS5, 4K, `010` §22.1). **À mesurer** : `prep-oit-particules` (avec et
sans sortie anticipée, contre WBOIT et contre un tri exact ; ms, Mo, erreur FLIP-image sur une nappe de
fumée dense ; reprise du banc B7 de `024`).

## 3.31 Le tri seulement s'il est demandé

Avec la grille d'extinction, aucun effet n'a besoin d'un tri pour être juste. Le tri reste pour :

| Cas | Tri |
|-----|-----|
| effet marqué `ordered` (mélange non commutatif voulu par l'auteur : multiplication, soustraction) | paires (profondeur 16 ou 32 bits, place) par le tri par base stable de `t3dd_gpu_kernels` ; égalité départagée par l'indice de naissance |
| repli `sorted` de `024` sur une carte qui n'a ni grille ni WBOIT | même tri |
| rubans | aucun (§3.28) |

Sous `effects.sort.single_group_max` éléments (défaut par règle lue sur l'appareil : la mémoire de groupe
disponible, lue par `010`, divisée par 8 octets par paire ; 4 096 pour 32 Kio), le tri se fait dans un seul
groupe, en mémoire de groupe, en un lancement ;
au-delà, en passes séparées, **sans attente active entre groupes** (portable sur Apple, `009` §16.2 ;
**source** WebSplatter, arXiv 2602.03207). Les clés sont des paires, pas des clés seules (882 contre
4 131 millions de clés par seconde sur M4 Pro pour la forme à paires, `009` §16.2, **ordre de grandeur
seulement**). **À mesurer** : `prep-tri-gpu-apple`.

## 3.32 Dessiner moins de pixels

T-EFX-5 : trois chemins, choisis par effet d'après le recouvrement. Ce design les choisit **sur la
carte**, sans retard :

| Chemin | Quand | Comment |
|--------|-------|---------|
| A. sprites tramés | cas courant | dessin instancié indirect ; polygone ajusté ; douceur |
| B. infime en calcul | particule de moins de `effects.render.tiny_px` (2 pixels) de côté, mélange additif | `effects_render_prep` la range dans la liste « infime » ; un noyau ajoute sa couleur au pixel par **addition atomique entière en virgule fixe** (3 × `u32`) ; résultat indépendant de l'ordre ; **source** : blog du 2020-02-11, `010` §23.2 (31 à 350 % sur NVIDIA et AMD ; **non vérifié sur Apple**) |
| C. résolution réduite | un émetteur dont l'aire estimée dépasse `effects.render.half_res_screens` (1) écran, ou `effects.render.quarter_res_screens` (8) | l'aire est la somme des aires projetées des particules, calculée par `effects_render_prep` à cette image ; l'émetteur se dessine dans une couche à 1/2 ou 1/4 de la définition de la vue, avec la profondeur réduite, puis remonte à la pleine définition par un filtre qui compare les profondeurs (**source** GPU Gems 3, chapitre 23, 2007, `010` §23.1) |

La règle des seuils en écrans vient d'un petit moteur ouvert (`010` §23.1, pratique d'un moteur, pas d'un
jeu livré) ; les valeurs sont **à mesurer** par `prep-rendu-adaptatif` (ms, surdessin, erreur
FLIP-image). Sur Apple, le mélange se fait en mémoire de tuile : la réduction sert surtout le calcul des
fragments (`010` §23.1, inférence). Chaque chemin dépose son extinction dans la grille (§3.30) : la
composition reste juste.

## 3.33 Le mouvement pour l'agrandisseur

T-EFX-7 ; D-11 de Trillion3D (la fumée change d'aspect quand la caméra démarre ou s'arrête, faute de
vecteur de mouvement).

**Ce que ce design écrit.** La couche transparente de `024` porte la vitesse de la couche dominante
(`024` §3.54) ; ce design y écrit, pour chaque fragment de particule, la vitesse d'écran tirée de
`p − v·Δt` (position de l'image d'avant **déduite**, §3.13) et de la vitesse de la caméra. La réactivité
est **tirée** de la couche transparente par `032` (§3.24 de `032`) : rien de plus à écrire. Les couches
réduites (chemin C) n'écrivent pas de vitesse : elles posent le bit « mouvement inconnu » de `032`
(§3.5 de `032`), et l'historique suit la scène là où elles couvrent (la correction de Trillion3D, D-11).
Volumes : la vitesse du champ de vitesse de la grille au point d'opacité moyenne (§3.41).

**Mesure.** Mire `ghost-resolve` de `032` sur une fumée qui bouge, caméra fixe puis en marche :
résidu de traînée et écart FLIP-image. Essai `smoke_same_look_camera_moving_or_still`.

## 3.34 L'éclairage des particules

DEC-202 et T-EFX-9 : les particules sont éclairées par l'éclairage commun. DEC-346 et DEC-350 ont changé
cet éclairage : `015` n'écrit **aucune grille de lumières** ; l'**arbre de lumières** est son seul
chemin, avec un **mode exact** sans tri sous 16 lumières de vue (seuil fixé par le banc B-lum-2 de
`015`) et une descente de l'arbre au-dessus. Ce design ne refait rien de cela : il appelle la fonction de
`015`. Unreal : volume de translucidité de 2 cascades de 64³, coupé à 1 500 puis 5 000 unités (CL-17) ;
Trillion3D : aucun éclairage (`006` §4.2).

**Une passe d'éclairage par particule** (`effects_light_particles`, section `Translucent`, par vue), pour
les émetteurs dont la matière est éclairée :

| Terme | Lu chez | Comment |
|-------|---------|---------|
| lumière directe | `015` : `sample_lights(p, n, …)` de `shaders/lighting_sample.slang` (`015/020` ligne 344), sur l'arbre de la sortie | une évaluation au centre de la particule (plus des points le long de la vue pour une particule épaisse, `effects.lighting.thick_samples`) ; en mode exact, toutes les lumières, sans bruit ; en mode arbre, `effects.lighting.tree_samples` descentes par particule (4 par défaut, à mesurer) ; l'arbre sert aussi le translucide et le brouillard : aucune coupure à distance |
| ombre reçue | `024` : `shadow_visibility` | un échantillon par particule, jamais par pixel d'un grand sprite (la fumée est lisse, `003` §3.5) |
| ambiance | `024` : irradiance du volume de cases en harmoniques à 2 bandes s'il est pris ; sinon lumière du ciel (9 coefficients) | une lecture ; aucun calcul propre (**source** : DOOM: The Dark Ages, SIGGRAPH 2025, `010` §24.2) |
| auto-ombrage | ce design : grille de densité des effets | ci-dessous |

**Le bruit du mode arbre.** Au-dessus du seuil, une descente de l'arbre est un tirage : une particule
éclairée par peu de descentes est bruitée. Trois garde-fous : plusieurs descentes par particule ; un
tirage par particule (graine Philox de la particule), donc un bruit qui varie d'une particule à l'autre et
se moyenne dans une nappe ; à cadence réduite, la moyenne des tirages gardés. Erreur publiée par
`prep-lumiere-particules-grille` contre le mode exact.

**Le résultat** : 8 octets par particule éclairée (irradiance en `RGB9E5`, direction dominante en
octaèdre sur 16 bits, part directe sur 16 bits), dans un tampon de la vue rangé comme la liste des
vivantes. Le fragment le combine aux cartes de lumière à six directions d'une planche (§3.28), ou à un
modèle de diffusion simple.

**À cadence propre** (`010` §24.3 ; **source** DOOM 2016, Courrèges, 2016-09-09 ; 80.lv, 2017-05-25 :
« découpler l'éclairage du dessin ») : une instance petite à l'écran, lointaine ou lente se rééclaire une
image sur `k`, `k` puissance de deux entre 1 et `effects.lighting.max_rate_divisor` (4 par défaut),
choisi avec hystérésis par les seuils `effects.lighting.rate_half_px` et `effects.lighting.rate_quarter_px` ;
son tampon d'éclairage est alors **gardé** d'une image à l'autre (8 octets de plus par particule, comptés).
Une instance pleine se rééclaire à chaque image sans rien garder.

**Auto-ombrage sans marche de rayon** (`010` §24.5 ; **source** Lewin, Vaporwave, GPC 2025) : les
émetteurs à `volume_splat` déposent leur densité dans une **grille de densité des effets** emboîtée autour
de la caméra (`effects.selfshadow.levels` = 3 niveaux de `effects.selfshadow.dim` = 64³, demi-flottants,
512 Kio par niveau), par addition entière en virgule fixe. L'épaisseur optique autour d'un point est
approchée par une fonction linéaire de la direction, tirée des niveaux réduits ; la visibilité vers la
lumière et vers le ciel en découle **en forme fermée**. Une lecture par particule éclairée. **À mesurer**
contre une marche de rayon : `prep-lumiere-particules-grille` (ms, bruit, erreur). Brevet : aucun relevé
(**non vérifié**).

**Ombre portée par la fumée** : la même densité, écrite dans le volume transitoire « densité des effets »
de `024` à l'ancre `fog_effects_input`, avant `fog_inject` (accordé, `024/014` ligne 59), assombrit le
brouillard et ce qui est derrière ; les ombres sur les surfaces opaques sont celles que `024` tire de son
volume. Unreal : ombres des particules translucides cassées avec ses ombres virtuelles (`002` §5.1,
rapports d'utilisateurs).

## 3.35 Les lumières de particules

DEC-341 Q-12 : plafond réglable ; au-delà, fusion en lumières de grappe. EX-17, EX-24 : reliées à
l'éclairage commun, sans objet de scène. Unreal : une lumière simple par particule, sans ombre, sans
plafond, translucide éteint par défaut (CL-16).

**Les candidates.** Chaque particule d'un émetteur à rendeur `light` est une lumière candidate : couleur
et intensité lues à l'âge, rayon lu à l'âge, borné par `effects.lights.max_radius_m` (10 m).

**Le choix, sur la carte, sans tri** (`effects_lights_select`, section `Scene`, une fois par sortie,
avant `light_tree_build` de `015` : partie 018, §5) :

1. culture des candidates contre le tronc élargi des vues ;
2. importance = intensité × angle solide vu de la caméra ; un **histogramme** des importances sur
   `effects.lights.importance_bins` classes (256 par défaut : un octet de rang, à mesurer) ; le seuil est
   la classe au-dessus de laquelle tiennent au plus `effects.lights.max_individual` (12) candidates :
   elles deviennent des lumières individuelles, dans l'ordre de leur indice de naissance (aucun atomique
   d'ordre) ;
3. les autres sont **fusionnées** : chacune ajoute son flux (addition entière en virgule fixe) à une
   case d'une grille de hachage dont la taille de case croît avec la distance à la caméra
   (`effects.lights.fuse_cell_px` = 64 pixels projetés) ; une case devient une lumière de grappe (centre =
   barycentre du flux, rayon = rayon englobant borné) ; au plus `effects.lights.max_fused` (4) cases, par
   le même seuil d'histogramme ; le reste est compté (`lights_dropped`).

**Pourquoi des plafonds si bas.** Les lumières d'effets entrent dans la **même table** que les autres
(`015` §3.23) et comptent contre le seuil du mode exact (16 lumières de vue, DEC-350). Seize lumières
d'effets feraient passer seules une scène au mode arbre, bruité. Les défauts (12 et 4) laissent un effet
seul sous le seuil ; une scène qui a déjà des lumières passera au mode arbre de toute façon. La question
du §13.4 (partie 019) demande au mainteneur s'il veut un autre partage.

**L'écriture dans la table de `015`.** `015` offre `LightTable::add_transient(light, at, images, curve)`
(`015/020` lignes 104 à 106, `015/021` ligne 179) : une lumière sans entité, son `LightId`, une durée en
images et une courbe d'intensité. Ce design s'en sert ainsi :

- **tant qu'une instance à rendeur `light` vit**, il tient des places prises par `add_transient`, au plus
  `max_individual + max_fused` par sortie, rendues à la fin de la dernière telle instance ; ainsi le fait
  `light_count` de `015`, connu du processeur, ne compte les places d'effets que lorsqu'elles servent, et le
  mode exact reste possible sans effet lumineux ;
- **à chaque image**, `effects_lights_select` écrit, **sur la carte**, la position, la couleur,
  l'intensité et le rayon de ces places dans les enregistrements de la table, avant `light_tree_build` ;
  une place sans lumière ce jour a une intensité nulle.

Cette écriture par la carte n'existe pas dans `015` aujourd'hui : `add_transient` prend ses valeurs du
processeur. **Demande justifiée** (R-PTC-3 (a)) : un drapeau « enregistrement écrit par la carte » sur les
places réservées, que `light_upload` saute et que `light_tree_build` lit après notre passe ; tant qu'une de
ces places sert, le module lève `light_version` à chaque image où une lumière d'effet a été écrite, pour que
l'arbre se refasse (`015` ne le refait que si `light_version` bouge). Raison : les
lumières viennent de particules simulées sur la carte ; les passer par le processeur demanderait une
relecture, interdite dans la même image (DEC-173), donc `L` images de retard entre une étincelle et sa
lumière. **Repli tant que la demande n'est pas accordée** : le processeur relit le choix par l'anneau de
lecture et appelle `add_transient` chaque image avec ces valeurs ; les lumières ont `L` images de retard,
dit par `effects.status` (`light_lag_images`).

Sans ombre par défaut ; une lumière « héroïque » d'un effet (explosion) peut demander une ombre par
`LightShadow` de `024` (DEC-349), plafonnée par le budget d'ombres de `024`.

**À mesurer** : `prep-lumieres-effets` (milliers de candidates, ms du choix et de la fusion, erreur
d'image contre toutes les lumières individuelles, part d'images en mode arbre).

## 3.36 La distorsion et les décalques d'impact

**Distorsion** (T-EFX-8 ; `003` §3.13, **inférence**, aucune recherche aboutie). Un rendeur `distortion`
écrit un décalage d'écran (`RG16F`) dans un tampon de la vue, dans la section `Translucent`, **avant**
le dessin des transparents. Une passe applique le décalage en lisant la **copie de la couleur de scène**
de `024` (une copie par image au plus, partagée, accordée : `024` §3.56) : aucune seconde copie. La zone
distordue pose le bit « mouvement inconnu » de `032`. Un effet de distorsion ne se distord pas lui-même.
Essai d'image de référence `heat_haze_reference_image` ; coût de la passe publié par `bench/particules`.

**Décalques d'impact.** Un rendeur `decal` transforme un événement d'impact en **décalcomanie
passagère** de la table des décalcomanies de `015` (`DecalTable`, « même forme » que `LightTable`,
`015/021` ligne 181) : projection orientée par la normale du contact, taille et couleur lues à l'âge,
durée de vie, fondu ; appliquée par `015` pendant le calcul de la matière, sans dessin (DEC-325 Q-6).
Même procédé que les lumières : places réservées à l'installation, enregistrements écrits par la carte
(R-PTC-3 (b)) ; repli par le processeur avec `L` images de retard. Capacité
`effects.decals.max_transient` (2 048) ; au-delà, la plus vieille est remplacée, compté. Unreal crée un
objet de scène par particule, ajouté et retiré chaque image (CL-22). Aucune subdivision hiérarchique de la
vue (T-NON-33, US 12,064,688) : `015` range ses décalcomanies sur un seul niveau.

**Impacts sur un personnage.** Un impact qui touche un personnage animé n'est pas une décalcomanie de
`015` : ce design envoie un `DecalRequest` (entité, os, position et direction dans le repère de l'os,
taille, asset) ou la commande `anim.decal.add` à `019`, qui tient le décalque en espace UV (DEC-349,
`019/016` §3.35.7). L'os vient de la matière touchée (collisionneur de `027` lié à un os) ou, à défaut, de
l'os le plus proche, lu par `019`.

### 3.36 bis Les effets d'écran

T-EFX-22 : vignette de dégâts, gouttes sur l'objectif, givre, flash, onde de choc. `024` accorde une
ancre `screen_effects` dans sa section `Finish`, après `finish_apply` ; ce design y déclare ses passes ;
vide, aucun coût (`024/019` §13.2 bis, ligne R-PTC-2 (f)).

| Effet | Passe | Entrée |
|-------|-------|--------|
| vignette de dégâts, flash | une passe plein écran, couleur et force sur une courbe de temps | `effects.screen.play { kind, duration_s, strength }` |
| gouttes, givre | une passe qui lit une texture de gouttes ou de givre et la couleur de la vue | même commande ; la pluie de `024` peut la lancer (humidité de la caméra) |
| onde de choc | décalage radial de l'écran à partir d'un point projeté | même commande, avec une place dans le monde |

Au plus `effects.screen.max_active` (4) effets d'écran à la fois ; un cinquième remplace le plus ancien,
compté. Une passe ne tourne que pendant la durée de son effet. Coût publié par niveau de rendu par
`bench/particules`. Les effets d'écran sont des données (assets `effect_screen`) ; aucun code de jeu.
