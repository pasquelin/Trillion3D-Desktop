# Ombres, ciel et image — 2. Exigences reprises et réponses aux questions (partie 1/11)
Index : [Sommaire et validation](008-ombres-ciel-et-image-sommaire-et-validation.md)

Cette partie reprend chaque exigence `EX-#` et chaque question `Q-#` de la spec d'entrée
(`001-etude-reference.md`, §14), puis les décisions du mainteneur qui les précisent. Chaque ligne
renvoie à la section du design qui la tient. Les sections §3.x vivent dans les parties suivantes :

| Sections | Partie |
|----------|--------|
| §3.1 à §3.9 | [010-architecture-existant-et-frontieres.md](010-architecture-existant-et-frontieres.md) |
| §3.10 à §3.21 | [011-ombres-classiques.md](011-ombres-classiques.md) |
| §3.22 à §3.31 | [012-ciel-atmosphere-astres-et-lumiere-du-ciel.md](012-ciel-atmosphere-astres-et-lumiere-du-ciel.md) |
| §3.32 à §3.45 | [013-nuages-et-meteo.md](013-nuages-et-meteo.md) |
| §3.46 à §3.57 | [014-brouillard-et-transparence.md](014-brouillard-et-transparence.md) |
| §3.58 à §3.69 | [015-image-finale-exposition-tonalite-et-sortie.md](015-image-finale-exposition-tonalite-et-sortie.md) |
| §4, §5, §6 | [016-api-publique-execution-et-memoire.md](016-api-publique-execution-et-memoire.md) |
| §9 (détail), réglages | [017-surface-de-commande-et-reglages.md](017-surface-de-commande-et-reglages.md) |
| §10, §12 | [018-stack-tests-et-bancs.md](018-stack-tests-et-bancs.md) |
| §13, §14 | [019-ecarts-demandes-questions-et-lots.md](019-ecarts-demandes-questions-et-lots.md) |

Les marques des sources suivent la règle de DEC-323 : **source** (lien daté, ou fichier du dépôt),
**inférence** (raisonnement de ce design), **à mesurer** (avec son banc). Les identifiants `[S#]` et
`[P#]` renvoient à la liste de l'étude, partie 5 (`007-etudes-…-brevets-bancs-et-non-verifie.md`, §6).
Les identifiants `[W#]` sont les sources ajoutées par ce design (partie 018, §10.4).

## 2. Exigences reprises des specs

### 2.1 Les vingt exigences de la spec (`001-etude-reference.md` §14)

| Exigence | Ce que la spec demande, en bref | Prise en compte | Section |
|----------|----------------------------------|-----------------|---------|
| `EX-1` | toute lumière visible peut porter une ombre ; coût plafonné ; repli ordonné | budget en temps de carte **et** réserve de mémoire ; échelle de méthodes par lumière ; repli rang par rang, jamais un facteur commun ; chaque baisse est un événement | §3.11, §3.12 |
| `EX-2` | aucune boucle processeur par primitive | les vues d'ombre réutilisent l'élimination de la carte de `014` ; le processeur ne touche que des lumières et des versions ; les tuiles sales sont trouvées par la carte | §3.10, §3.13, §3.15 |
| `EX-3` | soleil, décor, caméra immobiles : aucune passe d'ombre ; un décor qui change ne salit que sa région | compteur de version par lumière et par cascade ; rectangle sale par cascade et par case ; aucune passe quand rien ne bouge | §3.14 |
| `EX-4` | cache des lumières locales : statique et mobile, plafond, garde contre le va-et-vient, expiration | atlas à cases : couche statique, case mobile à la demande, réserve plafonnée, hystérésis de taille, expiration | §3.15 |
| `EX-5` | cascades réglables, défauts par niveau, densité cible par tranche | densité de texels par pixel à atteindre ; chaque tranche calcule sa taille ; netteté égale de près et de loin (DEC-326 Q-3) | §3.13 |
| `EX-6` | une seule question de visibilité pour surfaces, brouillard, nuages, translucides, ciel | une fonction de visibilité unique en Slang, une table des ombres unique | §3.10 |
| `EX-7` | méthode par lumière et par distance ; changement sans hoquet | échelle de méthodes par lumière ; seuils en distance ; fondu sur quelques images, les deux méthodes lues pendant le fondu | §3.11 |
| `EX-8` | ombre de contact = repli plafonné, jamais oublié | contact en pleine définition, plafonné en nombre de lumières et en pas ; dernier barreau de l'échelle avant « aucune » | §3.16 |
| `EX-9` | tables du milieu au changement du milieu ; tables de vue au changement du soleil, de l'altitude ou du milieu | versions du milieu, du soleil quantifié, de l'altitude par paliers ; recalcul d'un coup au seuil (DEC-331) ; la table de vue ne dépend pas de l'orientation de la caméra | §3.24, §3.25 |
| `EX-10` | perspective aérienne adaptée au monde ; un seul arbitre du voile lointain | table du voile lointain indexée par direction du monde et distance non linéaire ; portée tirée de la visibilité et de la taille du monde ; brouillard de hauteur dans le même milieu (DEC-326 Q-8) | §3.26, §3.47 |
| `EX-11` | nuages : qualité par niveau, historique rejeté si trop rapide, ombre au sol, plusieurs couches | couches 2,5D, volume aux niveaux hauts (DEC-334) ; valeurs par niveau ; rejet par vitesse apparente ; ombre au sol lue dans la carte de couverture | §3.32 à §3.38 |
| `EX-12` | brouillard volumétrique : ombres, lumières locales, historique, gel ; rayons de lumière tirés de lui | un seul volume de froxels ; visibilité unique ; arbre de lumières de `015` (DEC-350) ; gel après convergence ; rayons de lumière = diffusion du volume | §3.46 à §3.51 |
| `EX-13` | transparence sans ordre activée d'office, coût nul sans transparent ; masque de réactivité et vecteur de mouvement | quatre méthodes derrière une interface (trois écrites ici, `extinction_grid` par `026`) ; aucune passe sans surface transparente visible ; couche transparente au format de `032` ; vitesse de la couche dominante | §3.52 à §3.56 |
| `EX-14` | ombres et brouillard lus par les translucides à pleine qualité | le translucide appelle la même visibilité et lit le volume de froxels **par pixel** | §3.55 |
| `EX-15` | exposition calculée sur la carte ; pré-exposition connue dans l'image, sans copie vers le processeur ; banc de saut de lumière | état d'exposition de 16 octets sur la carte, lu par l'éclairage de l'image suivante ; aucune relecture ; banc `B-oci-4` | §3.58 à §3.60 |
| `EX-16` | grande plage de bout en bout ; crête lue de l'écran ; blanc du papier réglable ; table recalculée au changement | table d'étalonnage stable et courbe de sortie analytique dont la crête est un paramètre d'image ; crête lue à chaque image par `present` | §3.63, §3.64 |
| `EX-17` | flou de mouvement et profondeur de champ : modules éteints, coût nul, physiques en accumulation | module `camera_effects` non pris par défaut ; obturateur et ouverture physiques ; en accumulation, échantillons de temps et d'objectif | §3.66, §3.67 |
| `EX-18` | défaut par niveau, valeur lisible et modifiable, description exacte | chaque réglage déclaré une fois ; colonne « valeur par niveau » ; essai qui compare la description à la valeur | partie 017 |
| `EX-19` | passes déclarées au graphe, sans barrière à la main, sans allocation par image, sans compilation en jeu | toutes les passes passent par `SectionHook` et `PassSetBuilder` ; axes `Constant` des recettes ; C-2 et C-3 | §5, §6, §12 |
| `EX-20` | chaque matière déclare son ombre et si brouillard, nuages, atmosphère l'éclairent | quatre bits de la table des matières de `015` (DEC-325) : sorte d'ombre (complète, simplifiée, aucune), reçoit le voile, transmet en couleur | §3.10 ; demande `R-OCI-6` |

### 2.2 Les quatorze questions de la spec

| Question | Réponse | Section |
|----------|---------|---------|
| `Q-1` budget d'ombres | Deux plafonds tenus ensemble : un **temps de carte** par image (`shadows.budget.gpu_ms`) et une **réserve de mémoire** (`shadows.budget.memory_mib`). Au-delà, chaque lumière descend **sa propre** échelle, dans l'ordre de son rang d'importance : netteté (taille de case divisée par deux), fréquence (une mise à jour sur `k` images), méthode (contact seul), puis « aucune » dite. Jamais un facteur commun appliqué à toutes les cartes (brevet US 12,746,467, [P1]). (DEC-294 (1)) | §3.11, §3.12 |
| `Q-2` combien de méthodes, et le passage | Six barreaux : `cascades` (directionnelle), `atlas` (locale), `contact`, `far` (dernière tranche du soleil, en roulement), `pages` (réservé à P10, `025`), `none`. Une lumière change de barreau par un fondu de `shadows.method.blend_images` images où les deux barreaux sont lus et mélangés. (DEC-294 (2)) | §3.11 |
| `Q-3` texels par pixel par tranche | Une densité cible par niveau de rendu, `shadows.sun.texels_per_pixel` (défauts 0,5 à 2) ; chaque tranche en déduit sa taille, arrondie à la puissance de deux au-dessus, bornée. La pénombre est donnée en mètres. (DEC-326 Q-3) | §3.13 |
| `Q-4` soleil mobile en roulement, quantification | Direction quantifiée par pas `shadows.sun.direction_step_deg` (0,05° par défaut, à mesurer `B-oci-2`) ; à chaque pas, la tranche proche se refait tout de suite, les autres une par image en roulement (T-RND-34). | §3.14 |
| `Q-5` partage entre vues | Ombres du soleil **par vue** ; deux vues très proches (une paire stéréo) partagent les leurs ; atmosphère, ombre des nuages, atlas des lumières locales et champ météo **partagés** ; ciel composé, brouillard et exposition **par vue**. (DEC-326 Q-5 révisée par DEC-331) | §3.20, §3.29, §3.51, §3.60 |
| `Q-6` seuil de recalcul du ciel | Trois seuils réglables : direction du soleil (`sky.recompute.sun_step_deg`, 0,1°), altitude de la caméra (`sky.recompute.altitude_step_m`, 50 m), version du milieu (toute modification). Les tables se refont **d'un coup** au seuil ; seule la capture de la lumière du ciel est répartie sur plusieurs images (DEC-331). | §3.25, §3.30 |
| `Q-7` couches de nuages et représentation | Couches 2,5D pour le ciel lointain, nuages en volume pour les nuages proches aux niveaux hauts, tous deux dès P3 (DEC-334, qui révise DEC-326 Q-7). Jusqu'à quatre couches (réglable). | §3.32 à §3.38 |
| `Q-8` accord atmosphère, perspective aérienne, brouillard de hauteur | Un seul milieu décrit les trois ; le brouillard de hauteur lit couleur et densité dans l'atmosphère (DEC-326 Q-8) ; le voile lointain et le voile proche se raccordent par une seule formule, sans compter deux fois. | §3.23, §3.47 |
| `Q-9` transparence sans ordre : principal, repli, brevets | `auto` = mémoire de tuile exacte là où la capacité est lue, sinon WBOIT ; tri par objet pour le verre « héros » ; quatrième méthode `extinction_grid` (grille d'extinction, voie à nous inspirée d'AVBOIT, hors des revendications, DEC-341), écrite par `026` en fichiers neufs de `t3dd_transparency`. | §3.52, §3.53 |
| `Q-10` exposition avant l'éclairage sans lecture processeur, pompage | L'éclairage de l'image N lit l'état écrit par l'image N−1 dans un tampon de la carte ; une estimation a priori par le ciel peut le précéder (à mesurer) ; adaptation à deux échelles de temps ; banc de saut de lumière. | §3.58 à §3.61 |
| `Q-11` profondeur de champ et flou de mouvement : avant ou après l'agrandisseur | Après, à la définition de sortie (DEC-331 révise DEC-324 Q-4 ; DEC-326 Q-11). L'ordre « avant » reste possible pour le seul banc B7, sur l'ancre `before_upscale` de `032`. | §3.66, §3.67 |
| `Q-12` espace et courbe de base, adaptation à la crête | Espace de travail lu dans le fait `render.working_color_space` de `014` ; table d'étalonnage neutre à nous (T-RND-47) ; deux courbes prêtes : `neutral` (celle de `present`) et `peak_adaptive` (à nous, crête en paramètre). | §3.63, §3.64 |
| `Q-13` part de la lumière indirecte alimentée par le ciel, rafraîchissement de la capture | Le ciel donne à `lumiere-indirecte` : neuf coefficients d'harmoniques sphériques par canal, un cube filtré par rugosité, l'occlusion du ciel par les nuages. Recapture seulement au seuil (DEC-326 Q-13), répartie sur plusieurs images (DEC-331). Le reste de la lumière indirecte n'est pas de ce design. | §3.30 |
| `Q-14` éclairage précalculé | Hors de ce design : DEC-294 (7) le place derrière l'interface de la lumière indirecte. Ce design garantit seulement que le ciel « figé » (`sky.mode = baked`) donne les mêmes sorties sans passe. | §3.30 ; `lumiere-indirecte` |

### 2.3 Les décisions du mainteneur qui s'appliquent à la lettre

| Décision | Ce qu'elle impose ici | Où |
|----------|----------------------|----|
| DEC-160 | toutes les lumières portent une ombre, à coût plafonné ; atlas à cache puis rayon stochastique sous budget (le rayon : P10) ; contact en repli ; pages pour le soleil et un nombre borné de lumières (P10) | §3.11, §3.15, §3.16 |
| DEC-161, DEC-199 | les brevets d'ombres, d'effets et de transparence sont lus par un conseil ; d'ici là, la conception les évite | §3.12, §3.16, §3.53 ; partie 019, §13.3 |
| DEC-163 | base neutre à table 3D, deux courbes prêtes dont une adaptée à la crête ; flou, profondeur de champ, grain, éclats éteints ; exposition, bloom, tonalité actifs ; aucun rejet d'historique par moyenne ± écart-type | §3.62 à §3.68 ; §3.38, §3.50 |
| DEC-294 (1) | budget en temps et réserve mémoire ; repli ordonné (netteté, fréquence, méthode, contact) ; jamais une ombre qui disparaît sans être dite | §3.11, §3.12 |
| DEC-294 (2) | méthode par lumière et par distance, sans saut visible | §3.11 |
| DEC-294 (3) | soleil, ciel, nuages immobiles : aucune passe ; seuil réglable | §3.14, §3.25, §3.37 |
| DEC-294 (4) | plusieurs couches, valeurs par niveau, historique rejeté si trop rapide | §3.32 à §3.38 |
| DEC-294 (5) | exposition sur la carte, sans relecture en retard, banc de saut | §3.58 à §3.61 |
| DEC-294 (6) | crête lue sur l'écran, blanc du papier réglable | §3.64 |
| DEC-294 (7) | précalcul par l'interface de la lumière indirecte | §3.30 (renvoi) |
| DEC-313 | état de l'art vérifié sur internet à chaque design et à chaque lot qui écrit un algorithme | head §8 ; chaque lot (partie 019, §14) |
| DEC-326 | netteté égale par tranche ; atmosphère et ombre des nuages partagées ; couches 2,5D ; un seul calcul du voile lointain ; flou de mouvement après l'agrandissement ; lumière du ciel au seuil | §3.13, §3.20, §3.26, §3.32, §3.66, §3.30 |
| DEC-331 | ombres du soleil par vue, atmosphère et nuages partagés, vues très proches partagent aussi ; tables du ciel recalculées d'un coup au seuil, seule la capture répartie ; profondeur de champ après l'agrandissement | §3.20, §3.25, §3.30, §3.67 |
| DEC-332 | jamais une technique brevetée ; une autre voie, dite par brevet | §13.3 (partie 019) et chaque section concernée |
| DEC-334 | champ météo unique (couverture, type, pluie, vent, humidité du sol) dans le ciel ; lu par ciel, brouillard, sol, particules ; sol qui sèche ; changement par tuiles sans coût quand rien ne change ; couches et volume dès P3 ; brevets Take-Two à éviter | §3.39 à §3.45 |
| DEC-341 | la transparence sans ordre principale des effets est une voie à nous inspirée d'AVBOIT, hors des revendications : la méthode `extinction_grid`, écrite par `026` dans `t3dd_transparency` ; WBOIT reste le repli prêt | §3.52 |
| DEC-348 | cinq crates neuves ; cinq niveaux de rendu partout (`032` s'aligne) ; courbe `peak_adaptive` si `B-oci-10` la valide, `neutral` d'ici là ; arcs-en-ciel et éclairs dès P3 aux niveaux hauts ; Warner US 12,315,068 lu et évité par une voie hors de la revendication 1 | §3.2, partie 017, §3.63, §3.45, §3.15 |
| DEC-349 | 024 possède le soleil (direction, diamètre, éclairement, nombre de soleils), `LightShadow` et le nom `LightId` ; `015` lit ces valeurs | §3.4, §3.27, §4.1 |
| DEC-335 | données du ciel sous licences libres seulement (domaine public, CC0, CC BY, MIT) ; étoiles calculées en attendant | §3.28 |
| DEC-148, DEC-105 | aucune machine supposée ; toutes plateformes à égalité | §3.8, §3.9 |

### 2.4 Ce que le brief de P3 demande ici

Le brief (`../000-presentation-du-chantier/003-chantier-image-complete.md`) prévoit quatre designs.
Celui-ci en tient trois : ombres, ciel et atmosphère, image finale. La lumière indirecte garde son
design (`lumiere-indirecte`) ; ce design lui donne ce qu'elle attend du ciel et des ombres (§3.30, §3.10).

| Demande du brief | Prise en compte |
|------------------|-----------------|
| ombres pilotées par la carte, aucune boucle par objet (D7) | §3.10, §3.13 |
| scène, caméra, lumières immobiles : ombres, ciel, image finale non recalculés (D16) | §3.14, §3.25, §3.37, §3.51, §3.61 |
| pas d'explosion de permutations, zéro compilation après chargement (D6) | §3.9 ; axes `Constant` ; C-3 |
| passes déclarées au graphe (D8) ; aucune allocation par image (D4) | §5, §6 |
| moteur de ciel au moins égal au moteur web, plus puissant et moins cher | §3.22 à §3.31 ; table « Notions tirées de Trillion3D » (head §8) |
| options de réalisme comme réglages par niveau (T-REG-2) | partie 017 |
| surface de commande minimale (ombres, ciel, image, transparence) | head §9, partie 017 |
| lignes d'inspecteur d'une lumière, réglage du ciel dans la vue 3D, réglages d'image d'une scène | head §9, « Dans l'éditeur » |
| contrat de la passe finale de `present` à remplir | §3.63, §3.64 ; demande `R-OCI-9` |
| exemple `examples/p3-image` piloté par commandes | §12 (partie 018), lot `ombres-ciel-image-L19` |
| coût par passe publié par niveau de rendu | §12, banc `bench/image-complete` |
| C-10 et C-11 sur `cmp-*` en image complète | §12 |

### 2.5 Ce que les designs voisins demandent à celui-ci

| Demande | Venue de | Réponse | Section |
|---------|----------|---------|---------|
| état d'exposition de 16 octets dans l'image (pré-exposition courante, d'avant, exposition, version) | `032` R-U6 (`017-ecarts-…` ligne 44) | **accordé**, format repris tel quel | §3.58 |
| fait processeur `exposure_settle_images` | `032` R-U6 | **accordé** : nombre d'images après lequel l'exposition est posée, calculé des réglages | §3.61 |
| couche transparente RGBA16F, couleur prémultipliée, transmittance en A, pré-exposée | `032` §3.5 | **accordé** | §3.54 |
| profondeur de champ après l'agrandissement ; ordre « avant » sur l'ancre `before_upscale` pour B7 | `032` R-U6, DEC-331 | **accordé** | §3.67 |
| lire `upscale.fraction_changed` et `upscale.history_cut` ; ne pas redémarrer un historique sur un changement de fraction | `032` R-U7 | **accordé** : nuages et brouillard reprojettent à travers un changement de fraction, coupent sur `history_cut` | §3.38, §3.50 |
| interface de visibilité et compteur de version des ombres, réservés dès P3 | `014` §3.21, T-RND-29 | **rempli** | §3.10, §3.14 |
| section `Atmosphere` : nuages et brouillard après les opaques, avant le translucide ; perspective aérienne en une lecture ; historiques du graphe ; carte d'ombre des nuages et carte « dessus » | `014` §3.21 | **rempli** | §3.27, §3.37, §3.42, §3.47 |
| section `Translucent` | `014` §3.21 | **remplie** | §3.52 |
| base neutre et table de T-RND-47 ; choix de courbes ajoutés à `present.final.tone_curve` | `014` §3.20 (P-R3) | **rempli** | §3.63 |
| contrat de la passe finale (`presentation.md` §3.13) | brief, `present` | **rempli** pour la tonalité, l'étalonnage et la crête | §3.63, §3.64 |
| collision des effets par la « carte de hauteur du dessus » | T-EFX-4, `026` | **fournie** : la carte du dessus de la météo | §3.42 |
| météo, vent, humidité déterministes, champ unique pour végétation, tissu, particules, son | T-MON-13, `026` | **fournie** : champ météo à tuiles, graine et temps datés | §3.39 à §3.41 |

### 2.6 Défauts locaux de la spec : renvoi

Les dix-huit défauts `IMG-F1` à `IMG-F18` reçoivent leur réponse dans la tête du design (§7, table
« Défauts locaux »), avec leur vérification. Les invariants de la spec (`INV-1` à `INV-10`) décrivent
l'app de référence ; ce design pose les siens, plus forts :

| Invariant de ce design | Remplace ou dépasse | Vérification |
|------------------------|---------------------|--------------|
| `OCI-INV-1` une lumière sans ombre, ou une lumière dont rien n'a changé, n'enregistre **aucune** passe d'ombre | `INV-1` | `still_scene_records_no_shadow_pass` |
| `OCI-INV-2` chaque baisse d'ombre émet `shadows.light_degraded` avec sa raison ; aucune ombre ne disparaît en silence | `INV-2` (opacité sous 1/256 ignorée en silence) | `every_degradation_is_said` |
| `OCI-INV-3` les tailles de case de l'atlas sont des puissances de deux, la bordure est comprise dans la case | `INV-3` | `atlas_tiles_are_powers_of_two` |
| `OCI-INV-4` avec le module `pages` (P10), une lumière qui le prend n'a plus de cascade, sauf la tranche `far` si son réglage la garde ; la distance de raccord est la même pour les deux | `INV-4` | P10 ; `pages_slot_is_reserved` en P3 |
| `OCI-INV-5` les tables du milieu ne dépendent que de la version du milieu ; la table de vue ne dépend ni de l'orientation ni de la position horizontale de la caméra | `INV-5` | `sky_view_table_is_rotation_free` |
| `OCI-INV-6` le nombre de lumières d'atmosphère n'est pas fixé : soleil, lune et `sky.lights.max` autres | `INV-6` (deux au plus) | `three_suns_are_drawn` |
| `OCI-INV-7` une couche de nuages immobile ne trace **aucun** pixel ; un ciel lointain inchangé est lu dans sa table | `INV-7` (1/16 des pixels à chaque image) | `still_clouds_trace_nothing` |
| `OCI-INV-8` la transparence est en ordre exact là où la mémoire de tuile le permet ; ailleurs, WBOIT, sauf verre « héros » trié | `INV-8` | `tile_exact_matches_sorted_reference` |
| `OCI-INV-9` l'éclairage de l'image N lit une pré-exposition écrite par la carte à l'image N−1 ; aucune copie vers le processeur | `INV-9` | `exposure_never_reads_back` |
| `OCI-INV-10` la table d'étalonnage n'est refaite que si un réglage d'étalonnage change ; un changement de crête de l'écran ne la refait jamais | `INV-10` | `peak_change_keeps_the_grading_table` |
| `OCI-INV-11` une tuile météo sans cellule active et sèche ne coûte rien au processeur ni à la carte | (aucun équivalent) | `idle_weather_costs_nothing` |
| `OCI-INV-12` le même temps du monde et la même graine donnent le même champ météo sur deux machines | (aucun équivalent) | `weather_is_deterministic_across_machines` |

### 2.7 Cas limites de la spec : réponse

| Cas limite | Réponse | Section |
|------------|---------|---------|
| `CL-1` plusieurs lumières directionnelles | chacune peut porter des cascades ; le budget les range comme les autres ; aucune « lumière unique » | §3.11 |
| `CL-2` cache annoncé actif, éteint en vrai | cache allumé d'office ; essai qui compare la description du réglage à son effet (EX-18) | §3.14 ; partie 017 |
| `CL-3` un décor statique change, tout le cache d'une lumière jeté | rectangle sale par case et par tranche | §3.14, §3.15 |
| `CL-4` ciel avant ombres, ombre de l'image d'avant | aucune table de ciel n'échantillonne la carte du soleil ; l'ombre volumétrique vient du volume de froxels, dans l'image | §3.25, §3.48 |
| `CL-5` même taille pour chaque cascade | taille calculée par tranche | §3.13 |
| `CL-6` tables de ciel par vue | tables partagées ; la table de vue ne dépend que de l'altitude, mise en paliers | §3.25, §3.29 |
| `CL-7` perspective aérienne limitée à 96 km, tranches de 3 à 12 km | portée tirée du monde et de la visibilité ; tranches non linéaires | §3.26 |
| `CL-8` brouillard et atmosphère se superposent | un seul milieu ; raccord proche et lointain sans double compte | §3.47 |
| `CL-9` nuages absents sur les translucides | nuages composés avant le translucide ; le translucide lit le voile par pixel | §3.37, §3.55 |
| `CL-10` nuages rapides, traînées | rejet de l'historique par vitesse apparente, repli spatial | §3.38 |
| `CL-11` pré-exposition en retard | une image de retard au plus, sur la marge seulement | §3.59 |
| `CL-12` aides de réglage fausses | essai `every_setting_description_matches_its_effect` | partie 017 |
| `CL-13` plateforme sans ombres virtuelles | ce design **est** le chemin de toutes les plateformes ; P10 s'ajoute par-dessus | §3.9 |
| `CL-14` crêtes HDR figées | crête lue à chaque image | §3.64 |
| `CL-15` flou de mouvement calé sur 30 Hz | obturateur physique sur la durée réelle de l'image | §3.66 |
| `CL-16` ombre des nuages floue (150 m par texel) | lue dans la carte de couverture de la météo et dans la grille de lumière du volume, sans carte de rayon fixe | §3.36 |
| `CL-17` filtrage identique dans toutes les tranches | pénombre en mètres, convertie en texels par tranche | §3.17 |
| `CL-18` teinte du soleil identique partout | transmittance du soleil par pixel, en trois canaux | §3.27 |
| `CL-19` ombre des translucides en niveaux de gris | transmittance colorée | §3.18 |
| `CL-20` le dernier nuage gagne | plusieurs couches déclarées ; une couche en trop est refusée avec sa raison | §3.33 |

### 2.8 Lecture de contrôle dans la spec

Les choix structurants de ce design s'appuient sur trois affirmations de la spec. Elles ont été relues
dans le texte de la spec, sans rouvrir le source de l'app de référence (rôle architecte, règle
« Vérifier avant d'affirmer ») :

| Affirmation | Où dans la spec | Ce que ce design en tire |
|-------------|-----------------|--------------------------|
| la table de vue du ciel est tournée selon l'avant de la caméra et refaite à chaque image et par vue | §4.5, point 2 | l'indexation en azimut du monde supprime ce coût (§3.25) |
| le cache des cascades est éteint dans le code | §4.3, `CL-2` | le gain « zéro passe à l'arrêt » se compare à un redessin complet (`B-oci-1`) |
| la pré-exposition passe par le processeur avec jusqu'à quatre copies en attente | §4.9 | l'état d'exposition reste sur la carte (§3.58) |

L'article de Hillaire (2020) confirme qu'une table de vue peut être « orientée selon la verticale
locale de la caméra », l'horizon restant une ligne horizontale, et que la table « peut porter la
contribution de plusieurs soleils » (**source** : article, Eurographics Digital Library,
https://diglib.eg.org/server/api/core/bitstreams/f17c98cb-60c8-4a58-b459-181dd009ef4e/content, §5.3,
lu par extrait le 2026-12-18 ; diapositives du cours de 2020,
https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf,
diapositive 16). Ces deux faits fondent l'indexation en azimut du monde de §3.25.

### 2.9 Ce que deviennent les recommandations de l'étude du 2026-12-18

L'étude (`002-etudes-…` §2 et §5) propose huit techniques et une liste de points pour chaque design. Ce
design en fait ceci :

| Recommandation de l'étude | Ce que le design en fait | Section |
|---------------------------|--------------------------|---------|
| 1. gel total à l'arrêt (cache de cascade d'office, région sale, grille de lumière des nuages, froxels convergés, exposition) | **retenue**, étendue à la météo et à la transparence | §3.14, §3.37, §3.50, §3.61, §3.40 |
| 2. nuages : grille de lumière, saut du vide, profils 2,5D | **retenue** ; 2,5D par défaut, volume aux niveaux hauts (DEC-334) | §3.34 à §3.39 |
| 3. ciel : transmittance par pixel en couleur, tables étalées, Mie, voile non linéaire, un seul milieu | **retenue**, sauf « tables étalées » : DEC-331 les veut refaites d'un coup ; seule la capture est répartie | §3.23 à §3.30 |
| 4. ombres : budget par priorité, pénombre en mètres, contact de Bend | **retenue** ; contact écrit d'après la présentation, code d'origine en étalon | §3.12, §3.16, §3.17 |
| 5. HDR : crête lue, courbe à crête, exposition dans un tampon | **retenue** ; la crête passe par `present` | §3.58, §3.64 |
| 6. brouillard : un seul volume, grille de l'ordre de 160 × 90 × 64 | **retenue** au niveau `haut`, autres tailles par niveau | §3.48 |
| 7. transparence : mémoire de tuile exacte, WBOIT ailleurs, voile et ombres par pixel | **retenue** ; le tri reste pour le verre « héros » | §3.52 à §3.55 |
| 8. bloom pyramidal normalisé, bruit bleu CC0 | **retenue** | §3.65, §3.69 |
| ombres à moments pour le lointain | **candidate** seulement, départagée par `B-oci-3` | §3.17 |
| ombres colorées des translucides | **retenue** | §3.18 |
| table de vue indépendante de l'orientation (« inférence, non vérifié ») | **vérifiée** dans l'article (§5.3, figure 4) et **retenue** | §3.25 |
| harmoniques calculées directement depuis les tables (aucune source trouvée) | **non retenue** : la capture au seuil suffit, sans coût à l'arrêt | §3.30 |
| lune, étoiles, Voie lactée derrière l'atmosphère, licence des données d'abord | **retenue** ; données refusées tant que la licence n'est pas lue (DEC-335) | §3.28 |
| écart avec DEC-294 (6) sur Mac (blanc du papier du système, crête relative) | **retenu** dans la courbe : `peak_ratio` | §3.64 |
| écart avec `EX-15` (une image de retard sur la marge) | **accepté et dit** : l'image affichée n'a aucun retard ; la marge en a une | §3.58 |
| demande à `presentation` : crête et blanc par écran, avec notification | `HdrCaps` l'offre déjà ; ce design demande seulement la valeur par image dans la passe finale (`R-OCI-9`) | §3.64 |

### 2.10 Ce que deviennent les techniques « à la mode » écartées par l'étude

| Technique | Verdict de l'étude | Verdict de ce design |
|-----------|--------------------|----------------------|
| nuages relumés par un réseau (PSNR de 22 dB, 3,7 ms, [S16]) | ne convient pas | écartée : qualité faible, lien avec l'édition coupé |
| inférence neuronale du transport de lumière (RTX 5090, [S17]) | ne convient pas | écartée : DEC-148, toutes les plateformes à égalité |
| cartes d'ombre échantillonnées par réservoirs ([S29]) | interdite (DEC-149) | écartée |
| RTX HDR (SDR converti après coup, [S42]) | ne convient pas | écartée : la chaîne est en grande plage de bout en bout |
| marche uniforme à travers brouillard et nuages (Snowdrop, [S45]) | ne convient pas | écartée : le gel et les colonnes sales deviennent impossibles |
| transparence neuronale ou stochastique pour les nuages de gaussiennes | ne convient pas | écartée : nous rendons des triangles |
| agrandissement du volume de froxels par réseau ([P7]) | couvert par un brevet | écarté |
| débruiteur d'ombre du fabricant | licence fermée | écarté (P10 écrit le sien, T-RND-37) |

### 2.11 Ce que ce design a tranché seul (DEC-090)

Le mainteneur n'était pas joignable pour ces points de détail. Chaque choix suit les specs, puis ce que
font les autres moteurs, et reste un réglage :

| Point | Choix | Pourquoi | Réversible par |
|-------|-------|----------|----------------|
| taille de tuile météo | 500 m | une averse de quelques kilomètres couvre plusieurs tuiles ; *RDR2* couvre 32 km de carte de nuages en 512 texels, soit 62,5 m par texel pour la forme ([W4]) : la forme fine vient du bruit de détail, pas de la tuile | `weather.tile_m` |
| pas de la météo | 1 s de temps du monde | assez fin pour une averse qui avance à 10 m/s (10 m par pas) | `weather.step_s` |
| part mobile des tranches | 25 % des carreaux | inférence ; à mesurer | `shadows.sun.dynamic_tile_share` |
| bascule de méthode | fondu de 8 images | inférence ; `B-oci-15` | `shadows.method.blend_images` |
| nombre de couches de nuages | 4 au plus | une couche basse, une moyenne, un cirrus, une de réserve | `sky.clouds.max_layers` |
| capteur de la caméra | 36 × 24 mm | le plein format est la convention du cinéma et de la photographie ; un auteur la change | `CameraLens::sensor_mm` |

### 2.12 Les études d'entrée obligatoires du brief (DEC-150)

| Étude | Ce qu'elle impose | Prise en compte |
|-------|-------------------|-----------------|
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | toutes les lumières portent une ombre à coût plafonné, atlas à cache, soleil mobile, visibilité en trois segments (T-RND-29 à T-RND-31, T-RND-34, T-RND-35, T-RND-38, T-RND-40, DEC-160) | §3.10 à §3.21 ; le segment « rayon » est à P10 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` | chaîne finale, flou, profondeur de champ, grain, éclats (T-RND-46 à T-RND-48, DEC-163) | §3.58 à §3.69 ; le réseau (T-RND-42, T-RND-46) est à `032` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | transparence sans ordre à voxels adaptatifs, vernis d'eau, décalques, brouillard local (T-RND-17, T-RND-26, T-RND-27) | §3.49, §3.52 ; la grille d'extinction est la voie de DEC-341, écrite par `026` dans `transparency` ; vernis d'eau à `015` (`R-OCI-5`) ; décalques à `015` |
| `etude-gpu-shaders.md` | structures d'accélération comme ressource du graphe (T-GPU-17) | sans objet ici : aucun rayon matériel en P3 |
| `etude-affichage-latence.md` | sortie HDR par profil (T-LAT-12) | §3.64 ; profils et transfert à `present` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | règles « à ne pas faire » de la transparence, du tirage de lumières, de l'agrandissement (T-NON-5, T-NON-6) | §13.3 (partie 019) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | vecteurs de mouvement par os et passes de skinning dans l'image finale (T-ANI-11) | le flou de mouvement lit la vitesse dilatée de `032`, qui lit celle de `014`, qui porte les os |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | accumulation (obturateur, ouverture), couleurs et HDR, incrustation, unités photométriques, IES (T-FILM-2, T-FILM-5, T-FILM-10, T-PV-9, T-CAO-9) | §3.66, §3.67 (accumulation) ; §3.63 (couleurs, OpenColorIO plus tard) ; incrustation : la couleur de vue garde son alpha jusqu'à `present` (sans objet ici) ; unités : l'exposition est en VE100 et les lumières en unités de `015` |
| `etude-monde-ouvert.md` | précision en double pour la reprojection, ombres lointaines relatives à la caméra, vernis d'humidité par cellule, météo déterministe (T-MON-2, T-MON-13) | §3.13 (tranches relatives à la caméra), §3.40 (tuiles en entiers de 64 bits, déterminisme), §3.43 (humidité par tuile) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | transparence avec WBOIT prêt, masque de réactivité et vecteurs des effets, carte du dessus pour la collision, ombre des effets par les froxels (T-EFX-4, T-EFX-6, T-EFX-7, T-EFX-8, DEC-199) | §3.42, §3.48, §3.52, §3.54, §3.56 |

### 2.13 Les actions et états de la spec (§16) : où ils se trouvent ici

La spec relève ce que l'app de référence expose (§16). Chaque ligne a ici sa commande ou son réglage
(détail : partie 017).

| Action ou état de la spec | Ici |
|---------------------------|-----|
| méthode d'ombre du projet | `LightShadow::ladder` par lumière ; aucun choix global |
| distance, nombre de tranches, exposant, fondu du soleil | `shadows.sun.distance_m`, `.cascades.count`, `.split_blend`, `.fade_fraction` |
| niveau de qualité d'ombre | réglages par niveau (partie 017) |
| biais, pente, netteté, échelle de résolution | `LightShadow::bias`, `penumbra_m`, `shadows.atlas.texels_per_pixel` |
| longueur et intensité du contact | `LightShadow::contact_length_m`, `shadows.contact.*` |
| activer le cache des tranches | `shadows.cache.enabled` (vrai) |
| plafond mémoire et budget de mises à jour | `shadows.budget.memory_mib`, `.gpu_ms`, `shadows.atlas.redraw_tiles_max` |
| visualiser les ombres | `shadows.debug.view` |
| position, couleur, disque du soleil et de la lune | `sky.time.set`, `sky.sun.set`, `CelestialLight` |
| paramètres de l'atmosphère | `sky.medium.set`, `sky.medium.get` |
| résolution et échantillons des tables | `sky.tables.*`, `sky.aerial.*` |
| teinte du soleil par scène ou par pixel | toujours par pixel (§3.27) ; aucun réglage nécessaire |
| angle minimal d'élévation du soleil | sans objet : la transmittance par pixel couvre l'horizon |
| méthode de contact | une seule méthode, stable (§3.16) |
| version d'ACES | sans objet : courbes `neutral` et `peak_adaptive`, ACES 2.0 plus tard par OpenColorIO |
| plage de luminance étendue | `image.exposure.ev_min`, `.ev_max` (une seule plage, sans aide contradictoire) |
| désactiver le versionnement des tables | sans objet : la version vient de la détection de changement |
| capture du ciel en temps réel, faces par image | `sky.light.spread_images`, `sky.ambient.capture` |
| couche, hauteur, distance, échantillons des nuages | `CloudLayer`, `sky.clouds.*`, `sky.cloud_layer.set` |
| mode de la cible des nuages, remontée | `sky.clouds.trace.scale`, `.pixel_share` |
| cartes d'ombre et d'occlusion des nuages | sans carte : `cloud_transmittance` (§3.36) ; diagnostic `sky.debug.view cloud_shadow` |
| brouillard de hauteur | couches `height_fog` de `SkyMedium` |
| brouillard volumétrique | `fog.volume.*`, `fog.status` |
| volumes locaux | composant `FogVolume` |
| rayons de lumière | sans réglage à part : diffusion du volume |
| tri des translucides, priorité, résolution séparée | `transparency.method`, classe de la matière |
| transparence sans ordre | `transparency.method`, `transparency.methods.list` |
| exposition (méthode, bornes, vitesses, biais) | `image.exposure.*` |
| exposition locale, bloom, éclats, vignette, grain, franges | `image.local_exposure.*`, `image.bloom.*`, `camera_effects.flare.*`, `camera_effects.grain.*`, `camera_effects.vignette.*`, `camera_effects.fringe.*` (module `camera_effects`, éteints) |
| profondeur de champ | `CameraLens`, `camera_effects.dof.*` |
| flou de mouvement | `camera_effects.motion_blur.*`, `camera_effects.shutter_angle_deg` |
| table de couleurs | `ImageGrading`, `image.grading.set` |
| périphérique de sortie | `present.hdr.profile` (P2) ; la crête est lue |
| lire l'exposition mesurée | `image.exposure.measured` (relue en différé, jamais attendue) |
| capturer l'image avant et après la chaîne | `image.capture` |
| passes de visualisation | `shadows.debug.view`, `sky.debug.view`, `weather.debug.view`, `transparency.debug.view`, `image.debug.view` |
