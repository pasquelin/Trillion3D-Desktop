# Particules — 3.37 à 3.45 Fumée, feu, fluides d'effet, caches et planches (partie 6/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.37 Trois paliers de fumée et de feu

DEC-200 : fumée et feu en grille 3D creuse dès P6, version processeur à grille réduite, bloqué et
visible là où le matériel manque. DEC-341 : grilles emboîtées comme base, briques décidées par la carte
seule pour les grands panaches, grille dense réduite sur processeur. T-EFX-11 : trois paliers.

| Palier | Technique | Quand | Coût |
|--------|-----------|-------|------|
| bas | planche cuite avec vecteurs de mouvement et cartes de lumière à six directions (§3.28, §3.45) | effets de fond, niveau 3 de dégradation, export web | un sprite par bouffée |
| moyen | sprites éclairés par particule, densité déposée pour l'auto-ombrage et le volume de cases (§3.34) | fumées courantes | une lecture d'éclairage par particule |
| haut | simulation en grille, rendue par marche de rayon (§3.38 à §3.41) | feu, fumée dense, nuage de gadget, plans proches | une simulation et une marche par domaine |
| cuit | cache de volume rejoué (§3.44) | explosions « héros », film | lecture et décompression |

Un effet déclare son palier haut et son repli ; le niveau de détail choisit (§3.47). Unreal classe ses
fluides 3D parmi les gabarits « conçus pour le cinéma » et les 2D parmi ceux « optimisés pour les jeux »
(`009` §18.1, **source** documentation 5.6) ; le feu en grille en jeu est ici un objectif mesuré.

## 3.38 Les grilles emboîtées (voie de base)

**Source** : Lewin, « Vaporwave », GPC 2025 (`009` §18.1) : grilles de même nombre de cellules, chacune
deux fois plus grande que la précédente, accès en temps constant sans table, 1 ms pour 64×64×32×3 et
2,5 ms pour 128×128×64×3 « sur une console ».

**Un domaine de fumée** est créé par un module `grid_domain` d'un effet (ou par l'effet de fond de la
scène, autour du joueur) :

| Propriété | Défaut | Réglage |
|-----------|--------|---------|
| niveaux | 3 | `effects.grid.levels` (1 à 6) |
| cellules par niveau | 64 × 64 × 32 | `effects.grid.dim` ; valeur par niveau de rendu |
| taille d'une cellule au niveau 0 | 0,125 m | module (`cell_m`) |
| centre | l'ancre de l'effet ; `camera` pour le domaine de fond | module (`follow`) |
| pas de simulation | le pas d'effet (60 Hz) ; un niveau `i` est simulé un pas sur `2^i` si `effects.grid.coarse_rate_halving` | réglage |

**Une cellule** fait 16 octets : vitesse (3 × `f16`), **oxygène**, **combustible**, **température**,
**fumée** (4 × `f16`), 2 octets libres pour un module. Pression et divergence vivent dans des tampons
passagers du graphe (4 octets par cellule). Mémoire par défaut : 131 072 cellules × 16 octets × 3 niveaux
= **6 Mio**, plus 1,5 Mio passagers (calcul).

**Un pas de simulation** (`effects_grid_step`, section `Scene`, `async_candidate`) :

1. **sources** : les particules à module `grid_source` déposent combustible, température, fumée et
   vitesse dans leurs cellules, par addition entière en virgule fixe (ordre sans effet) ; les formes
   sources déposent directement ;
2. **advection** semi-lagrangienne avec correction MacCormack bornée (**source** : Selle, Fedkiw, Kim,
   Liu, Rossignac, « An Unconditionally Stable MacCormack Method », J. Sci. Comput. 35, 2008 ; référence
   **à vérifier** au lot `particules-grille-fumee`) ;
3. **combustion** (§3.40) ;
4. **forces** : poussée par la température, confinement de la vorticité (**source** : Fedkiw, Stam,
   Jensen, « Visual Simulation of Smoke », SIGGRAPH 2001), vent du monde aux bords par `wind_at` de `024` ;
5. **obstacles** : formes analytiques de l'effet, carte du dessus de `024`, champ de distance de la scène
   s'il existe (§3.24) ;
6. **projection** : multigrille en V sur les niveaux emboîtés (**source** : Martin et Cartwright, 1996,
   cité par Vaporwave, `009` §18.1), `effects.grid.pressure_cycles` cycles (2, à mesurer) ;
7. **dissipation** de la fumée et refroidissement, réglés par l'effet.

**La grille suit son centre sans copie.** Quand le centre bouge d'au moins une cellule, la grille glisse
d'un nombre **entier** de cellules (adressage circulaire : seul un décalage change) ; les cellules
entrantes sont mises à l'ambiance. Un raccord à la frontière entre niveaux masque le saut par une zone de
transition (`effects.grid.blend_cells`, 4) : **source** Vaporwave (« nombre de Courant entier », filtre
de suppression des sauts).

**Coût visé** : sous 1,5 ms par pas pour le domaine par défaut sur la machine de mesure ; **à mesurer**
par `prep-fumee-clipmap-briques` (ms par pas, octets par cellule, qualité contre la grille dense de même
détail).

## 3.39 Les briques décidées par la carte (grands panaches)

DEC-341 : « briques décidées par le GPU seul pour les grands panaches, hors US 9,940,689 ». La
revendication 1 de ce brevet exige un processeur qui prédit les briques d'une image future et une table
de **ressources en tuiles** (`008` §14.1). La voie B n'a ni l'un ni l'autre.

**Une brique** fait 8³ cellules de 16 octets (8 Kio). Un domaine à briques couvre un volume virtuel de
`effects.grid.virtual_cells` (1 024 cellules par axe au plus) ; seules les briques actives existent.

**La table des briques** est un **tampon ordinaire** de la carte : une table de hachage à adressage
ouvert (clé = coordonnées de la brique sur 3 × 10 bits, valeur = place dans la réserve), de
`2 × effects.grid.brick_pool` cases. Aucune hiérarchie de nœuds, aucune sous-cellule taillée selon le
matériel (US 12,651,098 et sa suite US 2026/0397691, `008` §14.1).

**À chaque pas, sur la carte** :

1. **activation** : une passe marque les briques dont la fumée, le combustible ou la vitesse dépassaient
   `effects.grid.active_epsilon` au pas **courant**, plus leurs 26 voisines, plus les briques touchées
   par une source ;
2. **attribution** : une somme préfixe sur les marques donne les places neuves dans la réserve, dans
   l'ordre des coordonnées (aucun atomique d'ordre) ; les briques éteintes rendent leur place ;
3. **simulation** : les mêmes étapes qu'au §3.38, une brique par groupe de travail, avec une rangée de
   cellules de bord lue chez les voisines ; projection par Gauss-Seidel rouge-noir dans la brique, plus
   une correction grossière (une valeur par brique), `effects.grid.pressure_cycles` cycles.

**Réserve pleine** (`effects.grid.brick_pool`, 4 096 briques = 32 Mio) : les briques de plus faible
densité ne s'activent pas ; le panache est tronqué, **compté et dit** (`grid_bricks_refused`). EmberGen 2
tronque aussi au plafond de tuiles (`009` §18.2) ; ici l'événement `effects.grid_truncated` le dit.

**Quand la voie B gagne.** Panache long (fumée d'incendie, traînée de fusée) dont la matière occupe une
faible part de la boîte. **À trancher par la mesure** : `prep-fumee-clipmap-briques` compare A, B et C
(ms par pas, octets par cellule active, taille de panache). La barre de mémoire est celle d'EmberGen 2 :
26 à 32 octets par voxel actif (`009` §18.1, estimation de l'éditeur) ; ici 16 octets plus la part de
table (inférence).

## 3.40 La combustion

**Source** : EmberGen 2 (`009` §18.1) : modèle à oxygène et suie, « la fumée est un gaz non brûlé »,
rayonnement du corps noir. Unreal : deux grandeurs principales, densité et température (`009` §18.1,
tutoriel comparatif).

**Le modèle**, par cellule et par pas :

- réaction là où la température dépasse `ignition_k` et où il y a combustible et oxygène :
  `r = taux × min(combustible, oxygène / rapport)` ;
- combustible −= `r·Δt` ; oxygène −= `rapport·r·Δt` ; température += `chaleur·r·Δt` ;
  fumée += `suie·r·Δt` (combustion incomplète) ;
- l'oxygène revient vers l'ambiance par diffusion aux bords et par l'air advecté ;
- la **flamme** n'est pas stockée : son émission se calcule au rendu par la loi du corps noir à la
  température de la cellule, pondérée par `r`.

Les constantes (`ignition_k`, `taux`, `rapport`, `chaleur`, `suie`) sont des champs du module `fire`,
avec des défauts **à mesurer** sur la mire « feu » contre un rendu de référence hors temps réel (C-11).
La couleur du corps noir vient d'une table de 256 températures calculée **au chargement** par la loi de
Planck et les fonctions colorimétriques CIE 1931 (aucune valeur figée à la main).

## 3.41 Le rendu des volumes

**Une marche de rayon par pixel** dans la boîte du domaine (section `Translucent`), de l'avant vers
l'arrière, pas = `effects.grid.march_step_cells` (1) cellule du niveau traversé, décalage de départ par
**bruit bleu par pixel** (l'agrandisseur s'en sert : leçon de Smolder, SIGGRAPH 2026).

| Étape | Comment |
|-------|---------|
| arrêt | quand la transmittance tombe sous `effects.grid.march_epsilon`, ou à la profondeur opaque, ou à la profondeur de transmittance nulle de la grille d'extinction (§3.30) : la marche s'arrête **avant** d'avoir fait le travail inutile, sans seaux de profondeur (US 10,580,198) |
| ombre du soleil | une grille de transmittance vers le soleil, calculée une fois par pas de simulation à la demi-définition du domaine (une marche courte par cellule), lue en trilinéaire |
| lumières locales | `sample_lights` de `015` (arbre de lumières, mode exact sous le seuil, DEC-350), à cadence réduite (ci-dessous) |
| ambiance | irradiance du volume de cases de `024`, ou lumière du ciel |
| émission | corps noir (§3.40) |
| auto-ombrage multiple | extinction « effective » colorée (**source** Vaporwave, `010` §24.5, Kubelka-Munk) |

**Éclairage à cadence réduite dans la vague** (**source** : Mueller, « Smolder », SIGGRAPH 2026 Advances ;
environ 50 % gagnés sur une fumée dense, Xbox Series S) : quand la transmittance de toute la vague passe
sous un seuil, les fils de la vague se partagent les évaluations de lumière (1/4 puis 1/16 des
échantillons), stockées en mémoire de groupe, puis interpolées par pixel avec un tirage de bruit bleu.
Seuils `effects.grid.light_share_thresholds` (0,5 ; 0,15), **à mesurer**.

**Composition** : le volume dépose son extinction dans la grille d'extinction (§3.30, passe 2) et ajoute
sa couleur dans la passe 4 : particules et volumes se composent dans n'importe quel ordre. Vitesse
écrite : celle du champ au point où la transmittance passe 0,5 (§3.33).

**Le rendu sans simulation** : un cache de volume (§3.44) se rend par la même marche.

## 3.42 La version processeur réduite

DEC-200 et DEC-341 : grille dense réduite sur processeur, bloquée et visible là où le matériel manque.

- Une grille dense **d'un niveau**, `effects.grid.cpu_dim` (32³ par défaut), mêmes étapes que le §3.38,
  en Rust vectorisé sur les tâches de la famille `effects_sim`, par plans de cellules.
- Prise quand la carte n'a pas le chemin (§3.5 : calcul absent, écriture de texture 3D absente), ou par
  épinglage (`offload.variant.set`).
- Le rendu se fait toujours sur la carte (marche de rayon), la grille envoyée par l'anneau d'envoi
  quand elle a changé (512 Kio par pas à 32³).
- Dite : `effects.status` donne `grid_path: cpu_reduced` et sa raison.

## 3.43 Les fluides d'effet

DEC-202 : MLS-MPM en sous-module éteint par défaut. T-EFX-14 : gouttes, éclaboussures, liquide dans un
récipient ; pas de grand océan (au terrain et à l'eau de P6) ; sans retour vers le jeu.

**La méthode.** MLS-MPM (**source** : Hu, Fang, Ge, Qu, Zhu, Pradhana, Jiang, « A Moving Least Squares
Material Point Method with Displacement Discontinuity and Two-Way Rigid Body Coupling », ACM TOG 37(4),
SIGGRAPH 2018). Particules de fluide (position `f32` relative à l'ancre, vitesse `f16`, matrice affine
`f16` × 9 : 36 octets) et une **grille plate** de blocs denses 4³ trouvés par une table de hachage (aucun
arbre, aucune sous-cellule : US 12,651,098 et sa suite, `008` §14.3 règle 4).

**Le transfert déterministe** (`009` §19, **inférence** à prouver) : le passage des particules vers la
grille ajoute masse et quantité de mouvement par **addition atomique entière en virgule fixe** (échelle
`effects.fluid.fixed_point_scale`, 2¹⁶) : l'addition entière est associative, le résultat ne dépend pas
de l'ordre des fils (DEC-201). Le risque est la précision : banc `prep-mpm-virgule-fixe` (écart entre
deux cartes, ms, erreur contre les flottants).

**Le pas** : `effects.fluid.substeps` sous-pas par pas d'effet (2, **source** : WebGPU-Ocean, deux pas
par image, `003` §3.7) ; limites par les formes, la carte du dessus et le champ de distance.

**Le rendu en espace écran** (**source** : Green, « Screen Space Fluid Rendering for Games », GDC 2010,
cité par `003` §3.7) : profondeur des sphères, lissage par filtre bilatéral à portée bornée, épaisseur
accumulée, normale tirée de la profondeur lissée ; ombrage par `015`, réfraction par la copie de couleur
de `024`.

**Chiffres publics** (`009` §19) : 98 010 particules en 0,424 ms par pas (Radeon RX 6950 XT, WebGPU) ;
131 072 particules en 0,575 ms par sous-pas en natif contre 1,085 ms en WebGPU (RTX 3080) ; environ
100 000 en temps réel sur une carte intégrée. Plafond par défaut : `effects.fluid.max_particles` (131 072
par domaine). **À mesurer** : `prep-fluide-mpm` (particules par ms, pas par image, version processeur).

**Version processeur** : même méthode, `effects.fluid.cpu_max_particles` (16 384), sur les tâches.

## 3.44 Les caches de simulation

DEC-341 Q-11 : format à nous, compressé par blocs, sans réseau ; barre : au moins 12 fois plus petit que
le VDB brut. EX-15 : rejouable à la vitesse du rendu, interpolation, rebasage, tolérance aux changements
de qualité. Unreal : blocs bruts sans compression, interpolation éteinte, 5 000 Mo de volumes (`001` §7).

**Un cache** (`EffectCache`, type `effect_cache` du contrat de `018`) contient des images à une cadence
fixe, groupées : une **image clé** toutes les `effects.cache.keyframe_interval` images (16), des images
**différences** entre deux.

**Images de particules.**

| Donnée | Codage |
|--------|--------|
| vivantes | la liste reste dans l'ordre de naissance (§3.17) : une image se code par un masque des morts depuis l'image d'avant et le nombre de naissances ; aucun indice stocké |
| position | `u16` × 3 dans la boîte de l'image ; dans une image différence, l'écart entre la position et sa prédiction `p + v·Δt`, sur 8 bits signés en général |
| vitesse | `f16` × 3, ou rien si l'effet la déduit |
| autres champs | seulement ceux qu'un rendeur lit |

**Images de volumes.** Briques de 8³ ; par brique et par canal, une plage (`min`, `max` en `f16`) et
des valeurs sur 8 bits ; dans une image différence, l'écart à la brique de l'image d'avant ; les briques
vides n'existent pas ; une brique réduite de 4³ par brique (un niveau de détail à 1/8 de la taille) pour
la tolérance aux changements de qualité. **Source** de l'idée de briques à plage : `009` §20
(inférence) ; brique de 8³ choisie par le banc.

**Codage entropique** : une trame zstd par image, décodée par le décodeur que le banc de `017` choisit
(DEC-329, DEC-336) ; aucun codeur de plus dans ce design.

**Lecture** : par le chargement par blocs de `017`, en fond ; un anneau de `effects.cache.ring_frames`
(4) images décodées et envoyées à la carte ; aucune lecture qui bloque l'image (D13). **Saut direct** à un
instant : image clé au plus proche avant, puis au plus 15 différences. **Interpolation** entre deux
images : Hermite par la vitesse pour les particules, linéaire pour les volumes. **Rebasage** : le cache est
relatif à son ancre ; l'instance le pose où elle veut.

**Barre et mesure.** Au moins 12 fois plus petit que le VDB brut (Unreal : 10,6 Go de VDB donnent
879 Mo, `009` §20). **À mesurer** : `prep-cache-volume` (taux, ms de décodage par image, erreur
FLIP-image contre la simulation d'origine).

**Capture** : `effects.cache.capture` enregistre une instance dans l'outil (`effects_tools`, jamais dans
un jeu livré), par l'anneau de lecture, sans arrêter l'image ; le séquenceur s'en sert (T-EFX-26).

**L'en-tête d'un cache** (128 octets, lu sans désérialisation) :

| Champ | Taille | Sens |
|-------|--------|------|
| signature, version `EFFECT_CACHE_VERSION` | 4 + 4 | constante de format |
| genre (particules, volume, les deux) | 4 | — |
| cadence (rationnel `num/den`) | 8 | `RationalTime` de `core` |
| nombre d'images, intervalle des images clés | 4 + 4 | — |
| boîte totale relative à l'ancre (`f32` × 6) | 24 | culture et rebasage |
| disposition des particules (champs gardés), taille des briques | 4 + 4 | — |
| décalage de l'index des images, décalage du dictionnaire zstd (facultatif) | 8 + 8 | — |
| empreinte BLAKE3 du contenu (tronquée) | 16 | contrôle à l'ouverture |
| effet d'origine et graine | 16 + 8 | rejouer ou recalculer |
| réserve | 12 | à zéro |

**L'index des images** : par image, le décalage et la taille de sa trame, et le numéro de l'image clé
dont elle dépend (16 octets par image). Une lecture lit l'index une fois, puis seulement les trames dues.

### 3.44 bis La grille d'une cellule et les tampons passagers

| Tampon | Format | Taille au défaut (64 × 64 × 32 × 3) |
|--------|--------|--------------------------------------|
| cellules (vitesse, oxygène, combustible, température, fumée) | 16 octets, deux exemplaires pendant l'advection | 6 Mio gardés, 6 Mio passagers |
| pression, divergence | `f16` × 2 | 1,5 Mio passagers |
| transmittance vers le soleil | `f16`, demi-définition | 0,1 Mio |
| marques d'activité (voie B) | un bit par brique | négligeable |
| table des briques (voie B) | 8 octets par case, `2 × effects.grid.brick_pool` cases | 64 Kio pour 4 096 briques |

Les tampons passagers sont des ressources du graphe de `012` : alias permis avec les autres passes de
l'image, aucune mémoire gardée entre deux pas.

### 3.44 ter Essais et mires de cette partie

| Essai ou mire | Ce qu'il prouve |
|---------------|-----------------|
| `grid_shift_keeps_content` | un glissement d'un nombre entier de cellules ne change pas les valeurs gardées |
| `grid_step_same_bits_twice` | deux exécutions du même domaine donnent les mêmes octets (dépôts entiers, aucun atomique flottant) |
| `bricks_decided_by_gpu_only` | aucune lecture de la carte par le processeur dans le chemin de l'activation (vérificateur strict) |
| `bricks_pool_full_is_said` | le panache tronqué est compté et dit |
| `grid_cpu_matches_gpu_coarse` | la version processeur 32³ suit la version carte à la même définition, à la tolérance publiée |
| mire « feu » | écart FLIP-image contre un rendu de référence hors temps réel du même domaine (C-11) |
| `mpm_fixed_point_same_bits` | transfert en virgule fixe identique entre deux exécutions |
| `cache_jump_reads_at_most_one_keyframe` | un saut lit une image clé et au plus 15 différences |
| `cache_play_never_blocks_image` | aucune image ne dépasse sa cible pendant la lecture d'un cache de 2 Go |
| `cache_ratio_beats_raw_vdb` | taux au moins 12 sur les volumes d'essai (DEC-341) |
| `bake_same_bytes_twice` | deux cuissons d'une planche donnent les mêmes octets |

## 3.45 Les planches cuites et l'import de volumes

**La cuisson des planches** (`effects.bake.flipbook`, outil `effects_tools`) : l'effet est simulé hors
image, au pas fixe, et rendu par une caméra orthographique en `frames` images rangées en grille :
couleur et opacité ; **six cartes de lumière** (six rendus éclairés chacun d'une direction, `010`
§24.4) ; **vecteurs de mouvement** tirés de la vitesse projetée. Défauts de cuisson (`bake.*`) : 64
images, 256 pixels par image, 30 images par seconde ; **à mesurer** par `prep-flipbook-mouvement`
(qualité FLIP-image contre la simulation, mémoire, coût du mélange). La cuisson est reproductible : mêmes
octets à chaque fois (DEC-328), puisque la simulation l'est (§3.21).

**L'import de volumes VDB** a lieu **dans l'importeur de `018`** seulement (processus à part) ; le moteur
ne lit jamais un VDB (`009` §20). Lecteur en Rust : `openvdb-rs` 0.1.0 (MIT, Rust sans C) d'abord, `vdb-rs` 0.6.0 (MIT, tire la bibliothèque C
`blosc-src`) ensuite, choisi au lot `particules-caches` après un essai de fidélité sur des fichiers
d'EmberGen et de Houdini et la lecture de leurs chaînes de licences (API de crates.io lue le 2026-12-18 ;
`nanovdb-rs` est refusé : MPL-2.0). Si aucun ne lit juste, la bibliothèque OpenVDB (Apache-2.0 depuis la
version 12.0) passe par un pont natif dans l'importeur (DEC-332), dossier de DEC-083 écrit en partie 019
(§10.2). L'importeur produit un cache de volume du §3.44.
