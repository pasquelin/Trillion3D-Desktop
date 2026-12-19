# Tracé de chemins — 3.1 à 3.12 : vue d'ensemble, même scène, front d'onde, échantillons, rebonds, volumes, sous la surface, spectre, modes, changements, lots, table des chemins
Index : [003-trace-de-chemins-sommaire-et-validation.md](003-trace-de-chemins-sommaire-et-validation.md)

### 3.1 Vue d'ensemble

Le traceur de chemins est un **module au choix du projet** (DEC-101) : `path_tracer`, crate
`t3dd_path_tracer`. Non choisi, il est absent du jeu livré. Choisi mais éteint, il ne coûte rien : aucune
passe, aucune mémoire réservée. Le débruitage n'a **qu'un cadre**, celui de `022` (crate
`t3dd_denoise`, propriétaire `022`, `022` §3.28). Ce design n'a pas de crate de débruitage : il ajoute
au cadre de `022` deux étapes hors temps réel, le réseau en U spatial et le filtre du film (`006` §3.16,
§3.17), et il emploie le mode `path_traced` du cadre pour l'aperçu (`006` §3.18).

Le traceur sert quatre usages, avec le même code :

| Usage | Qui le demande | Mode (§3.9) | Débruitage |
|-------|----------------|-------------|------------|
| vue de l'éditeur « tracé de chemins » | l'artiste | `preview` par défaut, `reference` au choix | mode `path_traced` du cadre de `022` ; réseau en U aux paliers quand la vue est immobile |
| comparaison au temps réel | l'artiste, un banc, un agent | `reference` | aucun (la comparaison juge l'image brute convergée) |
| sous-image du film | `367` | `reference` ou `film` | réseau en U spatial à l'étape `images`, puis filtre du film à l'étape `denoise` de `367` (`006` §3.17) |
| référence des bancs de lumière | `370`, `371`, `376`, `026`, `011` | `reference` | aucun |

Le flux d'une image tracée :

1. Le module lit la scène tracée de `022` dans sa configuration « référence » (D-022-4), la liste
   d'instances de `014`, les lumières et les matières de `015`, le ciel et la caméra de `024`. Il trace par
   `trace_closest` et `trace_any` de `shaders/gi_trace.slang` (`022` §3.18), sans envelopper la
   traversée : aucune traversée à lui.
2. Il produit les rayons primaires depuis la clé d'échantillon (§3.5).
3. Il avance tous les chemins d'un rebond par étape du front d'onde (§3.4).
4. Il ajoute chaque contribution aux plans d'accumulation, dans l'ordre des échantillons.
5. Il estime le bruit par les deux demi-plans (§3.5) et décide d'arrêter ou de continuer.
6. Le débruiteur passe selon l'usage (`006`).
7. L'image passe par la fin d'image de `024`, comme le rendu temps réel.

### 3.2 La même scène que le temps réel (EX-3)

**La règle.** Une différence entre l'image tracée et l'image temps réel doit venir de la lumière, jamais
d'une autre donnée. Le traceur ne garde donc **aucune copie** de la scène.

| Donnée | Source unique | Ce que le traceur en fait |
|--------|---------------|---------------------------|
| instances, transformations, visibilité, masques de rayons | liste d'instances de `014` | lit la même liste ; aucune liste à lui |
| géométrie | scène tracée de `022`, configuration « référence » (D-022-4) ; détail de `021` | coupe à l'erreur de la vue, sans biais, ou la plus fine résidente (D-021-1) ; construite à la demande du traceur ; aucune sortie silencieuse : un objet absent de la scène tracée est compté et dit |
| matière | code de matière de `015` | appelle la même fonction de matière, en forme « rayons » : évaluer, tirer une direction, densité (D-015-1) ; la matière simplifiée de la scène tracée de `022` est ignorée en « référence » ; le nœud de matière « qualité tracé » (M1, D-015-4) choisit sa branche par le mode |
| textures | pages résidentes de `031` ; niveau par cônes de rayons | ne bloque jamais ; une page absente prend le niveau résident et compte un manque (D-031-1) |
| lumières, profils, motifs, lumières à surface | `015` | la même description ; l'arbre de lumières se construit sur elle (§3.5) |
| ciel, atmosphère, nuages, brouillard | `024` | la forme volumique juste (D-024-1) |
| caméra, lentille, obturateur | `024`, `367` | rayon primaire depuis le point de pupille et l'instant de la clé ; projections perspective, orthographique et panoramique (équirectangulaire, cube, œil de poisson) lues de la caméra de `024` (D-024-3) |
| cheveux | `371` §3.19 | brins dans la scène tracée ; fonction de diffusion de `371` |
| fumée, feu, fluides | `026` | grilles de densité et de température lues comme volumes (D-026-1) |
| autocollants | `014` | évalués à l'impact, à toute rugosité (aucun seuil d'Unreal) |

**Deux réglages de comparaison** isolent les erreurs :

- `pathtrace.geometry` : `same_as_view` (défaut) trace la coupe de la vue, à son erreur, sans biais ;
  `full_detail` trace le détail le plus fin résident. Les deux sont des configurations de la scène
  tracée de `022` (D-022-4).
- `pathtrace.compare.isolate` : `lighting` (défaut) compare à géométrie égale ; `all` compare tout.

### 3.3 Fonctions couvertes (EX-1)

| Fonction | Unreal | Ce design |
|----------|:---:|-----------|
| surfaces opaques, métal, couches de matière | oui | oui, par `015` |
| verre, réfraction, absorption de Beer | oui | oui ; dispersion en mode spectral (§3.8) |
| sous la surface par marche aléatoire | oui | oui (§3.7) |
| cheveux et poils | oui | oui, par `371` |
| volumes hétérogènes, brouillard, nuages, atmosphère | oui | oui, en volume juste (§3.7) |
| autocollants | oui, sous 0,15 de rugosité | oui, à toute rugosité |
| lumières : point, spot, rectangle, disque, direction, ciel, émissif, profils, motifs | oui | oui ; émissif tiré par l'arbre de lumières |
| caustiques | approchées par défaut | justes en `reference` ; guidage en option (§3.5) |
| profondeur de champ, flou de mouvement exacts | éteints par défaut | toujours justes, par `024` et `367` |
| plusieurs cartes | oui | oui (§3.12) |
| échantillonnage adaptatif | expérimental | oui, par défaut en `film` (§3.5) |
| vue partagée | oui, sans chiffre | oui, avec HDR-FLIP (`006` §3.19) |
| passes de compositing | composantes | classes de chemins, groupes de lumières, identifiants (`006` §3.15) |
| traceur sans rayons matériels | non | oui, par la traversée exacte en calcul de `022` (§3.12) |
| mode spectral | non | oui, en option (§3.8) |
| objet découpé pour le compositing (il cache ce qui est derrière, l'alpha reste vide, ombres et reflets gardés au choix) | oui | oui ; drapeau d'instance de `014` (D-014-2) ; plan alpha du film |
| lumière visible ou non des rayons de caméra | oui (cachée par défaut) | oui, par lumière ; défaut : visible, comme un objet réel (D-015-5) |
| visibilité par objet : caméra, reflets, réfraction, ombres, lumière indirecte | oui | oui ; masques d'instance de `014` lus par `trace_closest` et `trace_any` (D-014-2) |
| liaison de lumière et d'ombre (une lumière éclaire ou ombre seulement certains objets) | oui, par canaux | oui ; même liaison que le temps réel, tenue par `015` (D-015-5) |
| particules en sprites et en rubans | `[à vérifier : traçage du traceur]` ; les deux rendus ont une forme de rayons | oui ; géométrie de rayons fournie par `026` (D-026-2) |
| caméras orthographique et panoramique | orthographique `[à vérifier]` ; panoramique par assemblage du film `[à vérifier]` | oui, rayon primaire direct (D-024-3) |
| nœud de matière « qualité tracé » (branche propre au traceur) | oui | oui (D-015-4) |
| cuisson de lumière par la carte (même noyau chez Unreal) | oui | **hors de ce design** : `370` §3.20 précalcule des sondes sur toute carte, sans carte de lumière |

### 3.4 Le front d'onde (D6, D7, D8)

Le traceur est écrit **en front d'onde** (Laine 2013, `002` §2). Chaque étape est un noyau de calcul,
lancé de façon indirecte par la carte sur le nombre exact de chemins vivants.

| Étape | Ce qu'elle fait | Entrée | Sortie |
|-------|-----------------|--------|--------|
| `generate` | rayons primaires d'un lot de pixels et d'échantillons | clés d'échantillon | file des rayons |
| `extend` | trouve la surface ou le volume touché, par `trace_closest` de `022` | file des rayons | file des impacts |
| `classify` | range les impacts par variante de matière (somme préfixe, `333`) | impacts | une file par variante |
| `shade[variante]` | évalue la matière, tire la lumière et la direction suivante, roulette russe | une file | rayons d'ombre, rayons suivants |
| `connect` | trace les rayons d'ombre par `trace_any` de `022`, ajoute les contributions | rayons d'ombre | plans d'accumulation |
| `resolve` | ferme les chemins finis, met à jour les demi-plans | chemins finis | plans d'accumulation |

**Pas d'explosion de permutations.** Chaque matière a **une** variante « rayons », compilée avec ses
autres variantes et inscrite à l'inventaire de `013`. Les options du traceur (adaptatif, spectral,
classes de chemins) sont des **données** lues par les noyaux, pas des permutations. Une option qui
changerait la forme d'un noyau prend une variante déclarée à l'inventaire ; l'allumer n'attend que
« prêt » (`013` §3.17). Aucune compilation après le chargement.

**Second chemin.** Là où la carte trie elle-même les rayons (DXR 1.2, Vulkan `VK_EXT_ray_tracing_invocation_reorder`),
un grand noyau avec tri peut mesurer mieux. La table des chemins (§3.12) le choisit par fait lu et par
banc. Le résultat est le même à l'octet sur un appareil (§3.5).

**Pilotage par la carte.** Aucune boucle par objet, par lumière ou par pixel sur le processeur. Le
processeur enregistre une fois le graphe des passes du traceur (`012`) ; la carte remplit les
arguments des lancements indirects.

### 3.5 Échantillons, lumières, déterminisme

**La suite d'un échantillon.** Chaque nombre tiré est une fonction pure de `(SampleKey, pixel, rebond,
dimension, graine du travail)`. La suite est une Sobol brouillée d'Owen par hachage (Burley 2020). L'ordre
des pixels suit un ordre hiérarchique qui répartit l'erreur en bruit bleu (Ahmed et Wonka 2020). Le
décalage sous le pixel vient de `JitterPlan::offset_for_key` (`032`) ; le point de pupille et l'instant,
de `024` et `367`. La suite est progressive : ajouter des échantillons ne déplace pas les premiers.
L'affinage de `367` reste exact.

**Ordre de somme.** Chaque pixel reçoit ses contributions dans l'ordre croissant de l'indice
d'échantillon, même si le front d'onde a réordonné les chemins. Le module écrit d'abord les
contributions d'un lot dans un tampon par échantillon, puis les ajoute dans l'ordre. Résultat : mêmes
octets sur un même appareil (essai `trace_is_deterministic_on_a_device`). Aucune promesse entre deux
familles de cartes (T-NON-41).

**Les deux demi-plans.** Le module garde deux sommes : échantillons pairs et impairs. Leur écart estime
le bruit restant, sans biais (Rousselle 2012). Cet écart sert à l'arrêt, à l'échantillonnage adaptatif,
au débruiteur et à la règle de comparaison (`006` §3.14). Coût : un plan de plus.

**Arrêt.** L'accumulation s'arrête au premier des deux seuils atteints :
- bruit : HDR-FLIP moyen entre les deux demi-images sous `pathtrace.stop.noise_flip` ;
- nombre : `pathtrace.samples.max` échantillons.

**Échantillonnage adaptatif.** Une pyramide de l'écart des demi-plans désigne les tuiles encore
bruitées. Le lot suivant ne trace que ces tuiles. Un pixel n'est jamais exclu avant
`pathtrace.adaptive.min_samples` échantillons. Actif par défaut en `film` et en `reference` ; éteint en
`preview` (le débruiteur y fait mieux).

**Lumières.** Le traceur n'a **pas d'arbre à lui**. Il lit l'arbre de lumières de `015` et tire par
`sample_lights` de `shaders/lighting_sample.slang` (`015` §3.24, §3.25 ; Conty Estevez et Kulla 2018 ; la
recherche de brevets de `015` n'en a trouvé aucun, 2026-12-18). Deux ajouts sont demandés à `015`
(D-015-3) : les **triangles émissifs** des matières entrent dans l'arbre, et l'arbre se **refait par
branche** quand une seule lumière change (aujourd'hui `015` refait l'arbre à chaque `light_version`, ou
seulement la réduction quand l'intensité change). Le ciel a sa propre carte d'importance en pyramide,
refaite à son changement. La lumière et la matière se pondèrent (heuristique de puissance), avec la
compensation du ciel (Karlík 2019). Aucun réservoir (DEC-149).

**Guidage.** En option (`pathtrace.guiding.enabled`, défaut faux jusqu'au banc), une structure de voxels
englobants apprend la lumière reçue et guide les directions diffuses (Lu 2024, `002` §4). Vérifié le
2026-12-19 dans l'article : la méthode seule n'emploie **aucun réservoir** ni aucune réutilisation
temporelle ; les auteurs la montrent aussi comme source de candidats pour ReSTIR GI, ce que ce design
**ne fait pas** (DEC-149). Sa mémoire est bornée par un réglage, sans allocation dynamique (Yalçıner
2024). Elle stocke de la lumière, jamais des réservoirs.

### 3.6 Rebonds, roulette russe, lucioles

**Aucune limite dure de rebonds en `reference`.** Après `pathtrace.rr.start_bounce` rebonds, la roulette
russe garde un chemin avec une probabilité tirée de son énergie restante. Un chemin faible meurt vite ; un
chemin fort dans un verre épais continue. Un plafond de sécurité (`pathtrace.bounces.safety_max`) arrête
un chemin pris dans une boucle ; quand il coupe, un compteur le dit dans `pathtrace.status`.

**Aucun plafond de luminance en `reference`.** Les lucioles se traitent par l'échantillonnage (arbre de
lumières, ciel, guidage) et disparaissent avec les échantillons. En `preview`, un plafond réglable existe
(`pathtrace.preview.clamp`). En `film`, la repondération des lucioles (Zirr 2018) est une option, éteinte
par défaut. Tout biais actif est écrit dans le statut et dans les métadonnées de l'image.

### 3.7 Volumes et sous la surface

**Volumes.** Le traceur suit les volumes par collisions nulles, avec une grille de majorants (Novák 2018,
Miller 2019). La grille se refait au changement du volume, jamais à chaque image (TDC-F12). La
transmittance des rayons d'ombre se calcule par suivi de rapport. Le milieu où se trouve la caméra se
trouve par un rayon, au début de l'image. L'atmosphère et les nuages de `024` sont des volumes justes
en `reference`, sans table approchée.

**Sous la surface.** Marche aléatoire dans le volume de la matière (Chiang 2016), réglée par les
paramètres de `015`. Le nombre de pas suit la roulette russe ; un plafond de sécurité réglable existe.
La lecture des brevets précède le code de ces deux parties (§2.8).

### 3.8 Le mode spectral

En option (`pathtrace.spectral`, défaut faux). Chaque chemin porte quatre longueurs d'onde : une tirée,
trois espacées (Wilkie 2014). Les couleurs RVB des matières passent au spectre par une table calculée par
nous (Jakob et Hanika 2019). Il apporte la dispersion du verre et les couleurs justes des sources
étroites. Il est **éteint pour la comparaison** au temps réel : le temps réel travaille en RVB, et la
comparaison juge la lumière, pas l'espace de couleur. Un banc publie l'écart entre RVB et spectral sur
les mires de couleur (`bench/trace-spectral`).

### 3.9 Les trois modes

| Mode | Pour qui | Ce qui change |
|------|----------|---------------|
| `reference` | comparaison, bancs, référence | aucun plafond, aucune approximation, géométrie selon `pathtrace.geometry`, arrêt au bruit |
| `film` | `367` | comme `reference` ; adaptatif actif ; réseau en U et filtre du film choisis par le travail (`006` §3.16, §3.17) ; options biaisées permises et dites |
| `preview` | vue de l'éditeur | plafond de luminance ; mode `path_traced` du cadre de débruitage de `022` ; réseau en U aux paliers quand la vue est immobile (`006` §3.18) |

Le mode est un réglage (`pathtrace.mode`). Le travail de film pose le sien à son étage.

### 3.10 Ce qui survit à un changement (EX-6, D16)

Unreal remet tout l'écran à zéro au moindre changement. Ce design classe le changement :

| Changement | Ce qui repart | Ce qui reste |
|------------|---------------|--------------|
| aucun, image convergée | rien ; **zéro passe de carte** | tout |
| vue (caméra, taille) | l'accumulation | l'arbre de lumières, la carte du ciel, les grilles de volumes, la structure de guidage |
| lumière (une ou plusieurs) | l'accumulation ; la branche de l'arbre | le reste de l'arbre, les volumes |
| matière, objet, volume | l'accumulation ; la structure touchée | le reste |
| réglage qui ne change pas l'image (vues de diagnostic) | rien | tout |

**L'image affichée ne revient jamais au bruit.** Pendant qu'une nouvelle accumulation monte, la vue
garde la dernière image débruitée, reprojetée par le mouvement exact si la caméra a bougé. Elle passe à
la nouvelle dès que celle-ci, débruitée, a un bruit estimé plus bas (`006` §3.18). Le film ne connaît pas
ce cas : chaque image repart de sa clé.

**Signal de changement.** Le module lit les compteurs de version de la scène (instances, lumières,
matières, volumes) publiés par `014` et `015`. Aucune liste d'appels de remise à zéro.

**Reprojection et validité.** Pour garder l'image d'avant pendant un geste, le module lit la
reprojection et la validité d'historique du nœud commun `denoise_common` de `022` (§3.28). Il ne les
recalcule pas.

### 3.11 Lots et délai du pilote

Le traceur découpe le travail d'une image en **lots** de rayons. La taille d'un lot vient d'un budget de
temps de carte (`pathtrace.batch.budget_ms`), mesuré par les portées de temps de `010`, jamais d'une
taille de tuile fixe. Dans la vue de l'éditeur, le budget laisse sa part à l'interface : l'éditeur reste
fluide (D15). Hors de la vue (film, banc), le budget sert seulement à rester sous le délai du pilote du
système, lu au démarrage quand le système le donne.

### 3.12 Table des chemins (DEC-142, DEC-148)

| Matériel ou plateforme | Chemin de traversée | Tri des rayons | État sur la machine de mesure |
|------------------------|---------------------|----------------|-------------------------------|
| Direct3D 12 avec rayons | `gi_trace.slang` de `022`, chemin matériel (requêtes de rayons) ; grand noyau trié si DXR 1.2 le porte et que le banc le choisit | carte ou `classify` | conçu sans être mesuré |
| Vulkan avec requêtes de rayons | requêtes de rayons ; tri par l'extension EXT si présente | carte ou `classify` | conçu sans être mesuré |
| Metal, Apple M3 et plus récents | requêtes d'intersection dans les noyaux de calcul | `classify` | conçu sans être mesuré |
| Metal, Apple M1 et M2 | requêtes d'intersection ; l'interface tourne sans unité de rayons | `classify` | **mesuré sur la M2 Max**, publié « sans unité de rayons » |
| toute carte sans interface de rayons ; WebGPU | troisième chemin de `gi_trace.slang` : traversée **exacte des triangles** en calcul, portée par `022` (D-022-2) ; jamais le champ de distance, qui n'est pas exact | `classify` | conçu ; mesuré sur M2 en forçant le chemin |
| plusieurs cartes | lots répartis par une file de lots partagée ; les plans se somment dans l'ordre des échantillons | par carte | conçu sans être mesuré (une carte ici) |
| processeur seul (serveur de rendu sans carte) | bloqué : aucun chemin processeur ; dit par `pathtrace.status` | — | — |

**Plusieurs cartes.** Chaque carte prend des lots dans une file commune. Chaque carte a sa copie de la
scène tracée de `022` (`010` §3.19). Les plans d'une carte se rapatrient une fois par image, puis s'ajoutent
dans l'ordre des échantillons. Le résultat est le même qu'avec une carte, sur des cartes de même famille.
Les plages de `367` (plusieurs machines) restent la voie du film long.
