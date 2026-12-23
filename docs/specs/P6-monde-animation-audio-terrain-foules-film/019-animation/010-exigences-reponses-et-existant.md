# Animation — 2. Exigences reprises des specs … 2.6 Qui possède quoi
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

## 2. Exigences reprises des specs

Chaque exigence de la spec d'entrée (`001-etude-reference.md`, §14, §17.9, §18.6) reçoit ici sa
réponse et la section qui la tient. Les sections citées sont celles de ce design (§3.x à §3.40,
parties 011 à 017). « Unreal » désigne l'app de référence, lue dans son source (spec d'entrée) ; il
est le concurrent à battre, jamais un modèle (DEC-323).

### 2.1 Exigences EX-1 à EX-32 (spec §14)

| Exigence | Prise en compte | Section |
|----------|-----------------|---------|
| `EX-1` évaluation sans le thread principal ; entrées copiées | les entrées d'un personnage sont des colonnes du monde (paramètres, cibles, sol) écrites **avant** l'évaluation par des systèmes ordinaires ; l'évaluation ne lit que ses colonnes ; aucune lecture du monde, aucune requête, aucun verrou | §3.4, §3.6, §3.21 |
| `EX-2` petit nombre de tâches par lots | un nœud par famille et par phase ; son plan découpe par **lots de personnages qui partagent squelette et programme** (`group_by` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) ; aucune tâche par personnage, aucune complétion par personnage | §3.5, §3.6 |
| `EX-3` poses en simple précision, contiguës, SIMD | pose locale `f32` en tableaux par composante et par voie (`PoseBatch`, 40 octets par os et par personnage) ; la double précision reste au placement du monde (`WorldPosition`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12) | §3.9 |
| `EX-4` zéro allocation, arène de frame | registres de pose pris dans l'arène du worker (`t3dd_alloc`), réserve par lot calculée à la cuisson ; test d'allocation par système | §3.9, §12 |
| `EX-5` squelette ordonné, index 16 bits, conversions une fois | os rangés parents avant enfants **et** par niveau de détail : le niveau `l` est un **préfixe** `[0, n_l)` ; aucune table de conversion à refaire au changement de niveau | §3.8 |
| `EX-6` décompression sélective, erreur en distance de sommet, cuisson asynchrone adressée par contenu | codec à nous (DEC-179) : pistes par os, préfixe de niveau décodé seul, erreur mesurée sur une coque virtuelle avec l'arithmétique de l'exécution ; cuisson par le cuiseur à part (DEC-332), clé `ContentHash` | §3.10, §3.11 |
| `EX-7` mélange par poids, par os, additif, espace composant ; courbes sans texte | opérations du programme compilé ; courbes en cases denses de 16 bits | §3.15, §3.13 |
| `EX-8` machines d'état en données ou en Rust ; fondu, inertialisation, fonction ; requêtes bornées et expirables | `StateTable` cuite ; conditions en données ou règle Rust enregistrée ; transitions `inertial` (défaut), `dead_blend`, `crossfade`, `custom` ; file de requêtes bornée, expirée en pas | §3.16 |
| `EX-9` synchronisation et miroir | liens de phase (meneur, suiveurs, marques cuites) ; miroir par table d'os cuite | §3.16 |
| `EX-10` événements en messages typés triés | `AnimEventRecord` de 48 octets, événement de présentation d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5 (`PresentationKey` : `StableIdentity`, `TickIndex`, rang), émis par intervalle de pas, triés par clé, rendus à un seul point du pas | §3.14 |
| `EX-11` solveurs avec alpha, seuil de niveau, coût déclaré | enveloppe commune des solveurs (`SolverEnvelope`) | §3.19, §3.20 |
| `EX-12` reciblage compatible et de proportions différentes, à l'exécution et hors ligne, un modèle | `RetargetMap` unique : correction de pose de repos et chaînes ; cuisson pour la foule, exécution pour les héros (DEC-335) | §3.24 |
| `EX-13` peau sur GPU, tampons persistants par plages, mise à jour seulement au changement, vecteurs de mouvement sans calcul CPU | une passe de calcul unique ; pose en plages de `RangeBuffer` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; pose inchangée détectée ; positions précédentes gardées par échange | §3.30, §3.31 |
| `EX-14` morphs creux, mise à jour au changement, visages sans coût proportionnel au total | poids creux ; passe de morphs sautée si rien ne change ; formes factorisées et quantifiées à la cuisson | §3.27, §3.32 |
| `EX-15` 8 influences, aucune limite par section, indices 16 bits | peau compacte à 8 influences (DEC-335), indices `u16`, aucune section | §3.30 |
| `EX-16` animation avant physique, physique, mélange ; contrat de retard | zéro pas de retard près du joueur, un pas au loin, réglable (DEC-335) ; mélange par corps calculé par le module Jolt partagé (DEC-296), lu seulement par l'animation | §3.25 |
| `EX-17` économies par défaut ; pas stable et interpolation ; budget sur tous les fils ; pose inchangée gratuite | quatre niveaux d'animation actifs par défaut ; cadence 120, 60 ou 30 Hz à pas fixe, interpolation à l'instant affiché sur GPU ; budget de famille (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9) mesuré sur les workers et le GPU | §3.6, §3.7, §3.17 |
| `EX-18` partage de pose, clones, niveau synchronisé | `PoseLeader` (meneur, suiveurs) ; seaux de phase de la foule | §3.18 |
| `EX-19` foule GPU avec mélanges, couches, masques, bornes justes, continuité | même clip, même décodeur sur GPU ; bornes cuites par clip ; passage d'un niveau à l'autre par inertialisation | §3.33, §3.34 |
| `EX-20` bornes dépendantes de la pose ou conservatrices prouvées | bornes cuites par clip et par squelette, avec marge (DEC-335) ; union des clips actifs ; essai qui prouve l'enveloppe | §3.12 |
| `EX-21` toute action est une commande | §9 | §9 |
| `EX-22` aucun script visuel ; besoins du graphe couverts | programme d'animation en données compilées ou en Rust ; table de couverture des besoins en §2.3 | §3.15, §2.3 |
| `EX-23` solveurs : deux os, chaîne, limites, jambe, regard, corps entier ; précision visuelle | précision en pixels (DEC-339) ; liste complète des solveurs | §3.19, §3.20 |
| `EX-24` objectifs données du personnage, espace composant | colonnes `GoalSet` écrites avant l'évaluation | §3.19 |
| `EX-25` aucune réinitialisation au milieu d'une résolution | un changement de structure (jeu d'objectifs, chaîne de reciblage) est un enregistrement différé appliqué au point d'application du pas, jamais dans le solveur | §3.19, §3.24 |
| `EX-26` un seul modèle de reciblage, même résultat en ligne et hors ligne | les opérations à état avancent au pas du clip, pas au pas du jeu : même résultat bit à bit à l'exécution et à la cuisson | §3.24 |
| `EX-27` reciblage sans couplage d'ordre | la source est un clip échantillonné, pas la pose d'un autre personnage ; une source vivante arrive par message du pas précédent, retard déclaré | §3.24 |
| `EX-28` visages : contrôles normalisés, creux, niveau, vectorisés, demi-précision, tables cuites | module `anim_face` | §3.27 |
| `EX-29` recherche de mouvement cuite, coût borné, espacement, qualité dite, miroir, inertialisation | module `anim_match` | §3.28 |
| `EX-30` déformation de racine et retouches de foulée, orientation, pente, pieds | opérations de solveurs, chacune avec coût et seuil de niveau | §3.22 |
| `EX-31` os virtuels calculés à la cuisson, incohérence détectée à la cuisson | os virtuels cuits en pistes ordinaires ; empreinte du jeu d'os virtuels vérifiée | §3.8 |
| `EX-32` mélange vectorisé sur toutes les plateformes, absence signalée | séries de `t3dd_math` (SIMD par la crate enveloppée) ; largeur lue au démarrage, scalaire signalé par `anim.status` | §3.9, §3.3 |

### 2.2 Exigences EX-33 à EX-52 (spec §17.9, §18.6)

Les exigences EX-33 à EX-45 portent sur le séquenceur. **Le document de séquence, le transport,
l'auto-clé, l'éditeur de courbes, les plans et le rendu d'une séquence sont au design du
séquenceur** (`docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/`,
pas encore écrit) : ce design ne les réécrit pas. Il répond à ce qui touche l'animation d'un
personnage, et il demande le reste (§13.3).

| Exigence | Prise en compte | Section |
|----------|-----------------|---------|
| `EX-33` temps entier | les clips, événements, marques et fenêtres sont en ticks entiers d'une `Rate` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) | §3.10, §3.14 |
| `EX-34` document extensible | ce design enregistre **un genre de section** « clip de squelette » dans le registre du séquenceur ; le document est au séquenceur | §3.36 |
| `EX-35` mélange de sections | le mélange des sections d'animation de squelette passe par le même programme compilé que le jeu | §3.36 |
| `EX-36` l'éditeur n'écrit jamais l'état animé | évaluation sur une copie de la scène (DEC-335) : le séquenceur la possède ; l'animation y écrit sa pose comme ailleurs | §3.36 |
| `EX-37`, `EX-38`, `EX-39`, `EX-43`, `EX-44`, `EX-45` | au design du séquenceur ; l'évaluateur des courbes à clés est écrit une seule fois (DEC-349) | §13.3 |
| `EX-40` couches d'animation, cuisson d'un clip en clés de contrôles | les couches (additif, forçage, poids animé) sont des sections du même document ; la cuisson d'un clip en clés réduit les clés sous la tolérance de coque, en tâche de fond | §3.36, §3.37 |
| `EX-41` un seul modèle d'édition | un clip est une section de séquence (DEC-335) ; un clip importé apparaît comme un **bloc source**, les couches au-dessus | §3.36 |
| `EX-42` enregistrement | à la cadence du moteur, puis réduction des clés (DEC-335) ; réécriture qui garde événements, courbes et marques ; une commande, une transaction | §3.37 |
| `EX-46` sol par copie avant l'évaluation | colonne de sol par pied, remplie avant l'évaluation (DEC-339) | §3.21 |
| `EX-47` limites du chemin GPU déclarées, vérifiées à la cuisson, repli visible | limites lues sur l'appareil, vérifiées à la cuisson pour chaque squelette ; repli processeur visible, jamais silencieux (DEC-335) ; échelle non uniforme gérée | §3.33 |
| `EX-48` parallélisme interne par l'ordonnanceur et dans le budget | les réseaux appris d'un visage et les contrôleurs appris passent par des nœuds enfants du nœud de la famille, comptés dans son budget | §3.27, §3.29 |
| `EX-49` même codec pour un clip enregistré | l'enregistrement garde les clés brutes, puis cuit par le même codec, même critère | §3.37 |
| `EX-50` interactions par messages entre lots | après la première version (DEC-335) ; la forme est réservée : une interaction est un lot à part, nourri par messages | §3.28 |
| `EX-51` une option dont dépendent d'autres est active ou bloque visiblement | la peau calculée une fois est le seul chemin ; une fonction qui manque de matériel est bloquée et nommée par `anim.status` | §3.30, §3.3 |
| `EX-52` peau calculée une fois pour toutes les passes | oui, y compris pour la géométrie virtualisée de P10 : elle lira les sommets déformés de la table réservée par `014-rendu-de-la-scene` §3.21 | §3.31 |

### 2.3 Besoins du graphe d'animation d'Unreal (spec §14) : où chacun est couvert

| Besoin | Forme chez nous | Section |
|--------|-----------------|---------|
| lecture et position de clips | opération `Sample` | §3.15 |
| mélange à deux ou N voies, par os, par masque | `Blend2`, `BlendN`, `MaskBlend` | §3.15 |
| additif local et en espace composant | `AddLocal`, `AddModel` | §3.15 |
| espaces de mélange 1D, 2D, lissage | `BlendField` (triangulation de Delaunay, coordonnées barycentriques, entrée bornée à l'enveloppe) | §3.15 |
| décalages de visée | `BlendField` additif | §3.15 |
| machines d'état, conduits | `StateTable` (un conduit est un état sans pose) | §3.16 |
| emplacements pour actions jouées à la demande | `ActionLayer` | §3.16 |
| synchronisation | `PhaseLink` | §3.16 |
| cache de poses partagées | registre de pose nommé dans le programme | §3.15 |
| sous-graphes réutilisables | sous-programme inclus à la cuisson (aplati) | §3.15 |
| contrôles squelettiques | appels de solveurs | §3.19 |
| courbes et attributs | cases de courbes | §3.13 |
| événements | `ClipEvent` cuits, messages | §3.14 |
| reciblage, miroir | `RetargetMap`, table de miroir | §3.24, §3.16 |
| entrées du jeu, sorties vers le jeu | colonnes de paramètres ; courbes, événements, déplacement de racine | §3.6 |
| post-traitement après un premier graphe | second programme attaché au maillage, même machine | §3.15 |

### 2.4 Questions Q-1 à Q-31

| Question | Réponse | Section |
|----------|---------|---------|
| `Q-1` unité de travail | le **lot de personnages** qui partagent squelette et programme ; largeur du lot = largeur SIMD lue (4, 8 ou 16) ; plusieurs lots par tâche | §3.5 |
| `Q-2` frontière CPU et GPU | classe A et héros sur le CPU ; foule (niveau 2) sur le GPU ; **même clip, même décodeur**, deux réalisations ; écart borné par test, jamais relu dans l'image (DEC-173, DEC-335) | §3.7, §3.33 |
| `Q-3` machines d'état en données sans récursion | tables cuites, évaluées par colonnes ; l'éditeur les montre comme un graphe (vue), le fichier reste une table | §3.16 |
| `Q-4` contrat de latence avec la physique | zéro pas près du joueur, un pas au loin, réglable (DEC-335) ; os cinématiques au même pas | §3.25 |
| `Q-5` finalisation parallèle | aucune finalisation par personnage : bornes cuites, points d'attache écrits par lot en placement local, propagation par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | §3.12, §3.26 |
| `Q-6` bornes | cuites par clip, avec marge (DEC-335) | §3.12 |
| `Q-7` courbes | trois niveaux d'identité (DEC-339) | §3.13 |
| `Q-8` événements | messages triés par intervalle de pas (DEC-339) | §3.14 |
| `Q-9` unifier remappage et chaînes, y compris GPU | un seul `RetargetMap` ; le GPU ne recible pas : la foule lit des clips reciblés à la cuisson | §3.24 |
| `Q-10` continuum foule et héros | quatre niveaux ; même format ; inertialisation au changement de niveau | §3.7, §3.34 |
| `Q-11` influences illimitées | non : 8 influences, un seul chemin (DEC-335) ; au-delà, la cuisson réduit et mesure l'écart | §3.30 |
| `Q-12` format de pose GPU | pose locale en VQS `f32` (quaternion, translation, échelle 3D), matrices 3 × 4 en sortie de la passe (DEC-335) | §3.31 |
| `Q-13` mesure du coût pour le budget | durée des nœuds de la famille sur les workers (ordonnanceur) et temps GPU par horodatage (DEC-173) ; régulateur de quota de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | §3.17 |
| `Q-14` place du rig procédural et du visage | rig procédural : suite d'opérations cuite, en lots sur le CPU ; visage : module creux séparé, CPU en lots, GPU pour la foule (DEC-339) | §3.23, §3.27 |
| `Q-15` poses CPU pour physique et jeu sans relecture GPU | la pose CPU est la vérité de la classe A et des niveaux 0 et 1 ; le GPU n'évalue que le niveau 2, cosmétique, jamais relu | §3.7 |
| `Q-16` un modèle d'objectifs | oui, cuit, partagé par programme, reciblage et rig procédural ; solveurs séparés sans état (DEC-339) | §3.19 |
| `Q-17` précision visuellement exacte | tolérance d'un pixel par défaut, plancher en millimètres pour un pied posé, arrêt dès la tolérance (DEC-339) | §3.20 |
| `Q-18` reciblage en ligne ou hors ligne | cuisson pour la foule et les PNJ, exécution pour les héros (DEC-335) ; même code et même pas de clip | §3.24 |
| `Q-19` où évaluer le visage, quelle part apprise | CPU en lots pour les héros, GPU pour les visages de foule ; comportements appris par l'interface d'inférence, module éteint | §3.27 |
| `Q-20` combien de personnages en recherche de mouvement | autant que le budget de la famille `anim_match` le permet (DEC-171) ; cible chiffrée de §3.28, à mesurer | §3.28 |
| `Q-21` montrer l'appariement du reciblage | panneau d'appariement : confiance par chaîne, couleur, chaîne douteuse signalée | §3.24, §9 |
| `Q-22` un seul outil ; clip importé | un seul outil (DEC-335) ; bloc source, couches au-dessus | §3.36 |
| `Q-23` résolution de tick | au séquenceur ; un clip garde sa cadence source en `Rate` | §3.10 |
| `Q-24` scène vivante ou copie | copie (DEC-335), possédée par le séquenceur | §3.36 |
| `Q-25` cadence d'enregistrement | à la cadence du moteur, puis réduction des clés (DEC-335) | §3.37 |
| `Q-26` rendu de séquence | au séquenceur (DEC-182) | §13.3 |
| `Q-27` biais hiérarchique | priorité par ordre des pistes (DEC-335) | §3.36 |
| `Q-28` prises | versions d'une sous-séquence (DEC-335), au séquenceur | §13.3 |
| `Q-29` sol sans requête | colonne de sol remplie avant le calcul ; terrain par `GroundQuery` de `030` en lot ; rayons groupés de la porte de `027` pour les objets ; un pas de retard (DEC-339) | §3.21 |
| `Q-30` squelette hors limites GPU | repli CPU visible (DEC-335) ; les limites sont lues sur l'appareil | §3.33 |
| `Q-31` recherche à plusieurs rôles | après la première version (DEC-335) | §3.28 |

### 2.5 Décisions du mainteneur appliquées à la lettre

| Décision | Ce qu'elle impose | Section |
|----------|-------------------|---------|
| DEC-024 | animation complète et avancée | tout le design |
| DEC-133, DEC-134, DEC-362 | poupée active : réflexes **de la bibliothèque `Trillion3D-Physics`** (DEC-362, qui précise DEC-133) ; l'animation choisit seulement les actes (`RAGDOLL_ACT`) et les profils par partie (`RAGDOLL_DRIVE`, par `part_profile`) ; modes de `027` : `Animated`, `Driven`, `Limp`, `Asleep` ; défauts de Trillion3D au moment du chantier ; banc qui rejoue les mêmes scènes | §3.25 |
| DEC-171 | budget en temps, le pas ne ralentit jamais | §3.17 |
| DEC-173 | répartiteur CPU et GPU ; jamais de relecture GPU dans l'image | §3.7, §3.33 |
| DEC-178, DEC-339 | bases 100STYLE, CMU, ACCAD admises avec mention ; jamais redistribuées brutes ; licence relue avant usage | §3.28, §3.29 |
| DEC-179 | codec à nous, ACL en étalon | §3.10 |
| DEC-180 | recherche de mouvement en module ; classes A et B ; visèmes cuits ; foules GPU même format ; textures cuites en repli | §3.4, §3.27, §3.28, §3.35 |
| DEC-181 | temps rationnel, code temporel | §3.10 |
| DEC-296 | mélange animation-physique par corps dans le module de physique partagé | §3.25 |
| DEC-313 | état de l'art vérifié sur internet | §8 |
| DEC-332 | cuiseur à part ; aucune technique brevetée | §3.11, §13.2 |
| DEC-335 | calcul par lots, même format ; aucun retard près du joueur ; bornes cuites ; reciblage mixte ; peau compacte à 8 influences ; un seul outil ; montage recommandé | §3.5, §3.12, §3.24, §3.25, §3.30, §3.36 |
| DEC-339 | courbes en trois niveaux ; événements triés ; solveurs sans état par lots ; visage séparé ; un pixel ; sol avant le calcul ; codec à deux niveaux ; interface des contrôleurs appris dès P6 ; importeur OpenRigLogic facultatif ; secondaires à 30 ou 60 Hz lissés à 120 Hz | §3.10, §3.13, §3.14, §3.19 à §3.21, §3.27, §3.29, §3.6 |
| DEC-346 | mélange animation-physique par corps dans le module Jolt partagé | §3.25 |
| DEC-349 | courbes à clés dans `t3dd_scene` par un lot de ce design ; quaternions duaux actifs par défaut, réglables ; pose partagée des figurants éteinte ; pas lointains remplacés par une ambiance de foule ; décalques sur personnages dans l'animation | §3.41, §3.30, §3.18, §3.35.6, §3.35.7 |

### 2.6 Ce qui existe déjà et que ce design réutilise

Rien de cette table n'est réécrit ici. Un manque se demande au design qui possède la chose (§13.3).

| Existant | Où | Ce que ce design en prend |
|----------|----|---------------------------|
| formes stockées `Vec3`, `Quat`, `Mat3`, `Aabb`, `Sphere`, `Frustum` ; formes d'opération `Vec3A`, `Affine` | `crates/t3dd_math` (`core.md` §3.11) | toutes les valeurs des formats ; aucune maths écrite dans les crates d'animation |
| séries sans allocation (`lanes`), dont `spheres_in_frustum`, `transform_boxes`, `normalize` | `t3dd_math::lanes` | visibilité du personnage, bornes ; les séries de pose manquantes sont **ajoutées à `t3dd_math`** par le lot `animation-series-de-maths` (§14), pas écrites ailleurs |
| demi-flottants (`half::to_half`, `from_half`), code octaédrique, générateur Philox (`draw`), option `deterministic` | `t3dd_math` | traits de recherche en 16 bits, normales déformées, phase tirée de la graine, classe A identique entre machines |
| `name_head` (BLAKE3, 64 bits), `ContentHash`, `NameId`, `BitSet`, `BoundedQueue`, `InlineVec`, `FastMap` | `crates/t3dd_collections` | `AnimCurveId`, `ClipEventId`, `BoneKey` (32 bits bas de `name_head`) ; clés de cuisson ; files bornées |
| `FrameBuffer`, arènes par worker | `crates/t3dd_alloc` | registres de pose, tampons d'événements |
| composants `predicted`, `replicated`, `cosmetic` ; refus du graphe `cosmetic_never_reaches_predicted` ; colonnes de largeur fixe ; `group_by` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 (partie `009-operations-en-masse-et-plateformes.md`), §3.9 | classes A et B, lots par squelette |
| `Placement`, `GlobalPlacement`, hiérarchie en ordre de parcours, règle « un PNJ de foule n'a pas d'entités attachées » | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 | racine du personnage ; points d'attache comme entités enfants seulement pour les niveaux 0 et 1 |
| canal d'événements du monde ; événements de présentation `#[event(presentation)]` et `PresentationKey` | `crates/t3dd_ecs/src/event` ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5 (partie 011, ligne de `#[event(presentation)]`) | sortie des `AnimEventRecord` et `AnimContactRecord`, dédoublonnage au retour en arrière |
| `SystemFamily`, `FamilyCadence` (`OneIn(n)`, `Rate`, phase par graine), budget `frame.family.<famille>.budget_permille`, quota relevé | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9 | familles `anim_pose`, `anim_solve`, `anim_match`, `anim_crowd` |
| phases du pas `simulate`, `react`, `publish` ; canaux d'un module `ChannelValue`, `ChannelOut`, `PublishSince` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, §3.9 (A57) | publication des échantillons de pose vers le rendu |
| instant affiché τ par vue, interpolation sur la carte | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9, `014-rendu-de-la-scene` §3.6 | la pose est interpolée au même τ |
| nœud à version GPU (`gpu_variant`), `Determinism`, enfants d'un nœud | `ordonnanceur.md` §3.23 (DEC-173) | lots de personnages à deux versions ; réseaux appris en enfants |
| `Rate`, `RationalTime`, code temporel | `core.md` §3.15 | temps des clips, des événements, des sections |
| pistes `[[object.track]]`, courbes `step`, `linear`, `hermite`, `bezier`, `event` en ticks entiers | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20 | clés éditées d'un clip (couches, os) |
| registre des réglages, macros de déclaration | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `t3dd_settings` | domaine `anim` réservé (`reglages.md` §3.3) |
| registre des commandes, domaine réservé `anim` | `commandes.md` §9.3 | toutes les commandes de §9 |
| réserve « déformation » : drapeau « déformé après coup », borne de déplacement, table creuse des plages de sommets déformés (actuels et précédents) | `014-rendu-de-la-scene` §3.21 (partie `005-…`) | sortie de la passe de peau |
| `SceneIntake`, réserve des mobiles, `RangeBuffer` par blocs | `014-rendu-de-la-scene` §3.5, §3.6 ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | la racine du personnage est un mobile comme un autre ; les plages de pose sont des `RangeBuffer` |
| contribution de passes (`ContributionSink`, `PassSet`) | `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` §4 | passes `anim_pose_upload`, `anim_crowd_sample`, `anim_deform` |
| chaîne Slang, pipelines compilés au chargement, recettes | `013-shaders-et-pipelines` | shaders de l'animation, zéro compilation en jeu (C-3) |
| moitié d'exécution du contrat par type `RuntimeKind`, `AssetHandle`, chargement en continu, décodeur zstd choisi par banc | `017-chargement-des-assets-en-continu` §4 ; DEC-329, DEC-338 | squelettes, clips, peaux, visages, bases de recherche ; transcodage du niveau d'archive |
| cuiseur en programme à part, cuisson par paquet, octet pour octet ; table des sortes `KindTable` et contrat de cuisson `CookKind` (entrées tracées `CookInputs`, domaines `render`, `audio`, `animation`, `physics`, `keep_on_platform_without(animation)` pour le mouvement de racine) ; nœuds d'import « squelette » et « animation » | DEC-328, DEC-332 ; `018-registre-et-preparation-des-assets` (brouillon du 2026-12-18 : parties 013 §3.29, 014, 015 §4) | moitié de cuisson des types d'animation (§3.11) |
| asset de poupée, modes `Animated`, `Driven`, `Limp`, `RagdollTargets`, `RagdollState`, contrat de retard (`physics.ragdoll.near_distance_m`, `physics.ragdoll.far_lag_steps`), porte de requêtes `QueryGate` et `QueryBatch`, `CharacterState` (appui au sol) | `027-physique` §3.13, §3.14, partie 017 (brouillon du 2026-12-18), DEC-296, DEC-330 | §3.21, §3.25 : ce design ne les écrit pas |
| requête de sol du terrain `GroundQuery`, en lot, un pas de retard (ligne `R-TV-12`) | `030-terrain-et-vegetation` §3.36 (brouillon du 2026-12-18) | §3.21 |
| trois chemins de produit de matrices en Slang, mêmes poids | `032-image-temporelle-et-montee-en-resolution` §3.33 (brouillon) | chemin GPU de l'interface d'inférence par lots (§3.29) |

### 2.7 Qui possède quoi

| Chose | Possesseur | Ce que fait l'animation |
|-------|------------|-------------------------|
| squelette, clip, peau, visage, base de recherche, carte de reciblage (formats) | **ce design** | les définit, les cuit (moitié de cuisson), les installe (moitié d'exécution) |
| contrat par type, registre, cuiseur, paquets | `018` (cuisson), `017` (exécution) | fournit ses deux moitiés |
| état de classe A (`AnimAuthority`, `AnimParams`) | **ce design** (types) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (photo, réplication) | écrit par les systèmes `predicted` de l'animation |
| pose locale, cases de courbes, poses du niveau 2 | **ce design** | possède ses magasins hors des entités (lignes de lot) |
| placement de la racine | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`Placement`) ; mouvement de personnage (`027`) | lit ; ne l'écrit que si le personnage suit son déplacement de racine sans mouvement physique (§3.22) |
| entités attachées à un os | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (hiérarchie) | écrit leur `Placement` local, par lot (§3.26) |
| corps de la poupée, modes, moteurs, poids par corps, contrat de retard, requêtes | `027-physique` (DEC-296, DEC-330) | écrit `RagdollTargets` ; **lit** `RagdollBlendedPose`, la pose mélangée par corps que calcule le module Jolt partagé (DEC-296, écrite par `physics.collect`) ; ne la calcule jamais ; écrit `CombatBones`, composant défini par `t3dd_physics` (DEC-360) |
| réflexes de la poupée (équilibre, appui, pas, chute, saisie, visée, relevé, réaction aux coups) | bibliothèque `Trillion3D-Physics` (DEC-362), par `027` | **choisit** les actes (`RAGDOLL_ACT`) et les profils par partie (`RAGDOLL_DRIVE`) ; aucun réflexe à elle (§3.25) |
| scène de la carte, mobiles, culling, vecteurs de vitesse | `014-rendu-de-la-scene` | publie la pose ; écrit les sommets déformés dans les plages réservées |
| passe de peau, passe de morphs, échantillonnage de foule | **ce design** | contributions au graphe de rendu |
| document de séquence, transport, éditeur de courbes, rendu de séquence | design du séquenceur (`367`) | enregistre le genre de section « clip de squelette » |
| évaluateur des courbes à clés de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | une seule écriture, dans `t3dd_scene` (DEC-349) | l'appelle |
| sol du terrain | design du terrain (`030`, `GroundQuery`) | le lit en lot (§3.21) |
| niveaux d'IA, intentions des PNJ | chantier P6 (PNJ, navigation, foules) | quatre niveaux d'animation alignés (§3.7) |
| noyaux de produit de matrices sur la carte | `032` §3.33 | chemin GPU de l'inférence par lots |

### 2.8 Face à Unreal, choix par choix

Forme de chaque ligne (DEC-323) : ce que fait Unreal (lu dans son source, spec d'entrée, ou dans les
sources datées des études 006 à 008) ; ce que nous faisons ; le gain attendu ; le banc qui le
montrera. **Aucun gain de cette table n'est mesuré** : chacun est une cible, jugée par son banc
(§12). « À mesurer » marque un chiffre que seule la mesure fixera.

| Sujet | Unreal fait | Nous faisons | Gain attendu | Banc |
|-------|-------------|--------------|--------------|------|
| unité de travail | une tâche d'évaluation et une complétion épinglée au thread de jeu **par personnage** (ANI-F1) | un nœud par famille ; lots de 4, 8 ou 16 personnages par squelette, plusieurs lots par tâche | coût d'ordonnancement constant par lot, pas par personnage ; aucun fil principal | `bench/animation-foule`, `prep-anim-eval-lots` |
| précision de la pose | `f64`, 96 octets par os, jusqu'à cinq copies (ANI-F4) | `f32`, 40 octets par os, une pose locale et un registre de travail par lot | mémoire de pose divisée par 2,4 par copie, et moins de copies | `prep-anim-eval-lots` (octets par personnage publiés) |
| vectorisation | chemin vectorisé **éteint** sur macOS et iOS (ANI-F22) | séries de `t3dd_math` sur toutes les cibles, largeur lue au démarrage | même code rapide partout, absence dite | `prep-anim-eval-lots` sur deux architectures |
| graphe | arbre d'objets évalué par récursion, appels virtuels (ANI-F10) | programme compilé en liste plate d'opérations, registres de pose | aucun appel virtuel par nœud, pile bornée | `prep-anim-eval-lots` |
| transitions | inertialisation et nœud de « dead blending » expérimental | inertialisation par défaut, « dead blending » en option, choix du défaut par banc | une seule pose évaluée pendant une transition | `prep-anim-melange` |
| courbes | clés par nom fusionnées à chaque mélange ; tableau dense de tous les morphs (ANI-F6, ANI-F20) | cases denses de 16 bits, présence par bit, poids de morphs creux | coût proportionnel aux courbes actives, pas au total | `prep-anim-courbes` |
| événements | objets à rappels, tirés sur le thread de jeu ; tir manqué si le pas saute ou si le maillage n'est pas rendu (étude 008 §16.1) | messages triés émis par intervalle de pas, quel que soit le niveau ou la visibilité | **zéro événement perdu** de 0,1 à 8 fois la vitesse ; ordre identique entre machines | `prep-anim-evenements` |
| réduction de fréquence | éteinte par défaut par composant ; temps accumulé rejoué d'un coup ; interpolation coupée au-delà d'un taux de 4 (ANI-F7, ANI-F9) | quatre niveaux actifs par défaut ; pas fixes à 120, 60 ou 30 Hz ; interpolation à τ sur la carte | 2 à 4 fois moins d'évaluations par secondaire sans pas visibles (DEC-339) | `prep-anim-interp-rendu`, `bench/animation-foule` |
| visibilité | « rendu récemment » dans la dernière seconde ; tout évaluer même invisible par défaut | test des sphères de bornes cuites contre les volumes des vues, au pas, sur le CPU, sans relecture | un personnage hors champ coûte sa seule classe A | `bench/animation-foule` (cas « dos tourné ») |
| budget | greffon **éteint**, mesure le seul thread de jeu | budget de famille actif, mesuré sur les workers et le GPU, quota relevé | le pas ne ralentit jamais (DEC-171) | `prep-anim-budget` |
| envoi au GPU | écriture CPU des matrices de chaque maillage visible à chaque image ; matrices précédentes recalculées (ANI-F5) | pose locale envoyée par plages seulement quand elle change ; matrices précédentes gardées par échange sur la carte | zéro octet envoyé pour un personnage immobile ; aucun recalcul « précédent » | `prep-skin-gpu` |
| chemins de peau | quatre à cinq chemins, cache de sommets **non compilé** par défaut (ANI-F11, ANI-F33) | un chemin de calcul, une fois par image pour toutes les passes | une seule déformation par image, quel que soit le nombre de passes et de lumières | `prep-skin-gpu` |
| peau dans la géométrie virtualisée | recalculée dans chaque passe, courant et précédent (ANI-F36) | sommets déformés lus dans la table réservée par le rendu | coût de peau indépendant du nombre de passes | `prep-skin-gpu` (passes 1 à 6) |
| influences | 4 par flux, 8 avec un flux de plus, ou illimitées avec permutations | 8, peau compacte à deux classes (≤ 4, 5 à 8), une seule variante de shader | aucune permutation, aucune compilation en jeu (C-3) | `prep-skin-gpu` |
| foule | textures d'animation cuites « recommandées » (forum, 2025-08-05) ; 10 + 20 personnages complets et 500 maillages animés par sommets dans la ville de démonstration (étude 006 §14.5) | même clip compressé lu sur GPU, mélanges et couches, une graine de phase | mémoire = clips compressés, pas clips × images × os ; mélange possible ; cible 10 000 figurants **à mesurer** | `prep-foule-vs-textures`, `bench/animation-foule` |
| limites GPU | 1 024 os, 4 couches, 3 échantillons, échelle uniforme (ANI-F35) | limites lues sur l'appareil, vérifiées à la cuisson, échelle 3D, repli visible | un héros passe à la foule sans changer de données | `prep-anim-gpu-arbre` |
| hiérarchie sur GPU | un fil par os, remontée de ses parents | un fil par os feuille qui remonte sa chaîne (Remedy, 137 envois → 8) ou préfixes par blocs au-delà d'une profondeur (arXiv 2505.06703) | nombre d'envois fixe, indépendant du nombre de personnages | `prep-anim-gpu-arbre` |
| bornes | bornes du maillage ou de l'asset physique, coefficient à régler à la main (CL-11) | bornes cuites par clip, marge réglée, union des clips actifs | aucun personnage coupé par le culling, aucun réglage manuel | essai `clip_bounds_enclose_every_sample` |
| solveurs | distance absolue en unités du monde, 10 à 20 itérations, même coût près et loin (ANI-F19) | tolérance d'un pixel, plancher en millimètres pour un pied posé, arrêt anticipé, départ à chaud | moins d'itérations au loin, à qualité vue égale ; facteur **à mesurer** à 10, 30, 100 m | `prep-ik-solveurs` |
| sol | balayage de sphère par pied, depuis le worker, sous verrou (ANI-F30) | colonne de sol remplie avant le calcul ; champ de hauteurs lu sans rayon ; rayons groupés | aucun verrou, coût plafonné | `prep-ik-sol` |
| rig procédural | machine virtuelle, verrou par instance, copie de pose, coût du poids plein à poids partiel | suite d'opérations cuite, par lots ; poids partiel sur la sortie | aucun verrou, aucune copie | `prep-ik-solveurs` (rig cuit contre une machine écrite par nous) |
| réinitialisation | au milieu d'une résolution (ANI-F17) | changement de structure appliqué au point d'application du pas | aucun à-coup, aucune allocation | essai `goal_set_change_applies_between_steps` |
| reciblage | double évaluation par image, source évaluée avant la cible, résultat hors ligne différent dès que le pas diffère (ANI-F18) | cuit pour la foule ; à l'exécution pour les héros depuis le clip source, opérations à état au pas du clip | 0 µs pour la foule ; identité en ligne et hors ligne | essai `retarget_runtime_equals_cooked` |
| reciblage avec contacts | contact pied-sol amélioré en 5.7 | optimisation sous contraintes de contact au cuiseur (ReConForM : 70 % de pénétration du sol en moins que l'état de l'art) | moins de pieds dans le sol, sans coût d'exécution | `prep-anim-reciblage-contacts` |
| visage | bibliothèque séparée, contrôles lus par nom, 700 à 800 os et 710 formes, 3 à 6 ms GPU par héros (source secondaire, étude 006) | module creux, formes factorisées et quantifiées (QMF-Blend : jusqu'à 100 fois moins d'octets que des formes creuses), contrôles en cases | mémoire des formes divisée par 3 à 4 face à la meilleure décomposition, **à reproduire** | `prep-face-qmf` |
| recherche de mouvement | par personnage, à chaque mise à jour, espacement nul par défaut (ANI-F21) | famille à 10 Hz par défaut, recherche exacte SIMD avec boîtes à deux niveaux (Clavet, Bergamin, Holden, GDC 2020 : 20 fois plus rapide que la force brute) ; lots de personnages | coût par personnage plafonné ; cible ≤ 10 µs de recherche par personnage et par appel, **à mesurer** | `prep-mm-recherche` |
| contrôleurs appris | greffon expérimental : environ 1 ms de CPU par personnage et par image au meilleur niveau (étude 006 §14.5, lue en traduction) | interface d'inférence par lots, poids partagés, CPU SIMD ou GPU ; décodeur unique | au moins 4 fois moins de CPU par personnage avant le lot (213 µs publiés pour un apprentissage de recherche à réseaux pleins) | `prep-anim-appris-lot` |
| codec | ACL (parité visée en mémoire) | format d'exécution à accès direct, plus un niveau d'archive prédictif compressé par zstd (DEC-339) | parité avec ACL 2.2 en mémoire ; octets sur disque **à mesurer** contre ACL 2.2 | `prep-anim-codec`, `prep-anim-codec-disque` |
| clips GPU | rééchantillonnés à 30 Hz au plus | cadence source gardée ; même octets sur GPU | aucune perte de cadence pour la foule rapprochée | `prep-foule-vs-textures` |
| poupée | mélange par corps sous verrou de lecture, retard d'une image, finalisation repoussée (ANI-F14) | zéro pas de retard près du joueur, un pas au loin (contrat de `027` §3.14.5, DEC-335) ; cibles en colonne, mélange une fois après la physique | pose finale du même pas pour ce que voit le joueur | `prep-anim-physique-retard` |
| enregistrement | 30 images par seconde, clés linéaires, codec ancien (ANI-F29, ANI-F32) | cadence du moteur, réduction de clés sous tolérance de coque, même codec | fidélité des mouvements rapides ; mêmes octets qu'un clip importé | essai `recorded_clip_uses_the_clip_codec` |
| édition | deux outils et deux modèles (clip, séquence) (ANI-F23) | un seul outil, clip = section | aucun choix d'outil pour trouver ses clés | au séquenceur |

### 2.9 Brevets : jamais la technique brevetée, une autre voie

Revendication 1 lue par l'étude 007 §15.1 (2026-12-18). Ce n'est pas un avis juridique : le conseil de
DEC-172 relit les revendications complètes ; chaque ligne rejoint sa liste (DEC-332).

| Brevet | Ce qu'il couvre | Notre voie | Section |
|--------|-----------------|------------|---------|
| US 12,403,400 B2 (Electronic Arts) | recherche sur une variété de phases, par canaux locaux | recherche sur traits de pose et de trajectoire, sans phase (DEC-180) | §3.28 |
| US 11,562,523 B1 (Electronic Arts) | phases d'os liées aux contacts, recherche par phase | contacts annotés au cuiseur pour le verrouillage d'orteil et les sondes de sol, jamais pour la recherche | §3.21, §3.28 |
| demande US 2026/0260388 A1 (Tencent) | décodeur à sous-réseaux combinés, mélange d'experts | un seul décodeur à poids partagés, par lots | §3.29 |
| US 12,154,204 B2, US 12,518,455 B2 (Samsung) | lèvres par réseau, traits dissociés | visèmes cuits par alignement de phonèmes et dictionnaire, sans réseau | §3.27 |
| US 8,786,610 B1 (Lucasfilm) | compression d'animation par sommets pondérés | erreur sur une coque virtuelle par os, sans poids posés sur des sommets | §3.10 |
| US 10,403,018 B1 (Electronic Arts) | foule par tableaux et règles à poids de tenue et d'animation | variation tirée d'une graine, tirage uniforme dans des listes, aucune règle à poids | §3.34 |
| US 9,652,879 B2 (NaturalMotion) | point hors d'un espace de mélange projeté puis déplacé par une fonction | entrée bornée à l'enveloppe convexe par le point le plus proche, coordonnées barycentriques, aucune fonction de déplacement | §3.15 |
| US 8,228,336 B2 (Lucasfilm) | collisions d'une branche coupées puis réactivées pour sortir d'une pénétration | sortie par limites d'articulation et contacts mous ; aucune branche coupée | §3.25 |
| demande US 2021/0405739 A1 (Sony) | au plus N capteurs sur le corps, cadre le plus proche dans une base de squelettes complets | **hors de ce design**, à lire avant P9 (réalité virtuelle) ; la recherche de mouvement de jeu n'emploie pas de capteurs | — |
| US 8,284,197 (AMD) | filtrage d'instances sur GPU par niveaux | hors de ce design : la visibilité est au rendu ; signalé au conseil | — |
| EP 1 392 556 B1 (NaturalMotion) | marcheur à oscillateurs couplés | expiré (échéance 2022-01-25 d'après Google) : libre | §3.25 |

### 2.10 Défauts locaux de la spec (ANI-F1 à ANI-F36)

Cette table est la seconde table de §7 (« Défauts locaux relevés par les specs ») ; la tête y renvoie.

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `ANI-F1` deux tâches par personnage, complétion sur le thread de jeu | lots par squelette dans un nœud de famille ; aucune complétion | `no_task_per_character` (compte des tâches à 1 et 10 000 personnages) |
| `ANI-F2` finalisation sur le thread de jeu | bornes cuites ; attaches écrites par lot ; propagation d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `attachments_written_in_batches` |
| `ANI-F3` mise à jour qui quitte le parallélisme | aucune voie « thread de jeu » : le déplacement de racine, un delta nul, le débogage passent par le même nœud | `root_travel_stays_in_batches` |
| `ANI-F4` pose `f64` recopiée | `f32`, une pose locale et un registre | `prep-anim-eval-lots` (octets) |
| `ANI-F5` envoi sans détection d'inchangé | comparaison au bit de l'échantillon avant envoi | `still_character_uploads_nothing` |
| `ANI-F6` poids de morphs denses | poids creux, liste des non nuls | `prep-face-qmf`, `morph_pass_skipped_when_weights_still` |
| `ANI-F7` visibilité et niveau en retard | test des bornes au pas sur les vues du pas précédent ; niveau choisi au pas | `offscreen_character_costs_class_a_only` |
| `ANI-F8` changement de niveau synchrone | niveaux en préfixe d'os : rien à reconstruire | `lod_change_rebuilds_nothing` |
| `ANI-F9` réduction par accumulation | pas fixes plus lents, événements par intervalle, interpolation à τ | `prep-anim-interp-rendu`, `prep-anim-evenements` |
| `ANI-F10` graphe récursif, courbes par nom | programme plat ; cases de courbes | `prep-anim-eval-lots`, `prep-anim-courbes` |
| `ANI-F11` quatre à cinq chemins de peau | un seul | revue ; `prep-skin-gpu` |
| `ANI-F12` fossé héros et foule | même format, quatre niveaux, inertialisation au passage | `lod_switch_has_no_pop` |
| `ANI-F13` événements à rappels | messages triés, aucune mutation pendant le pas | `events_never_mutate_during_step` |
| `ANI-F14` mélange physique sous verrou, un pas de retard | zéro pas près du joueur ; aucun verrou | `prep-anim-physique-retard` |
| `ANI-F15` deux reciblages | un `RetargetMap` | revue ; `retarget_runtime_equals_cooked` |
| `ANI-F16` deux cadres d'animation | un seul | revue |
| `ANI-F17` réinitialisation au milieu d'une résolution | changement au point d'application | `goal_set_change_applies_between_steps` |
| `ANI-F18` reciblage à double évaluation et ordre | cuit, ou depuis le clip source ; source vivante datée | `retarget_has_no_order_coupling` |
| `ANI-F19` précision absolue | tolérance en pixels | `prep-ik-solveurs` |
| `ANI-F20` visage par noms | cases de contrôles, cuites | `face_reads_no_name` |
| `ANI-F21` recherche non plafonnée | famille à quota | `prep-mm-recherche`, `prep-anim-budget` |
| `ANI-F22` SIMD absent sur Apple | même code partout | `prep-anim-eval-lots` sur arm64 |
| `ANI-F23` deux outils d'édition | un outil | au séquenceur ; `clip_is_a_sequence_section` |
| `ANI-F24` séquence dans le monde vivant | copie de scène (au séquenceur) | au séquenceur |
| `ANI-F25` deux jeux de défauts | un registre de réglages | C-9 |
| `ANI-F26` bascule d'éditeur écrite dans le document | réglages d'utilisateur hors du document | revue (au séquenceur) |
| `ANI-F27` trois rendus de séquence | au séquenceur | — |
| `ANI-F28` rendu sans l'état non enregistré | au séquenceur | — |
| `ANI-F29` enregistrement à 30 Hz linéaire | cadence du moteur, réduction sous tolérance | `recording_keeps_fast_motion` |
| `ANI-F30` requêtes du monde depuis le worker | sol en colonnes avant le calcul | `solvers_issue_no_query` |
| `ANI-F31` parallélisme imbriqué hors budget | enfants du nœud de famille, comptés | `nested_work_counts_in_family_budget` |
| `ANI-F32` codec de l'enregistreur différent | même codec | `recorded_clip_uses_the_clip_codec` |
| `ANI-F33` cache de sommets non compilé | un seul chemin, compilé au chargement | C-3 ; revue |
| `ANI-F34` barrières entre personnages en interaction | messages entre lots, après la première version | revue de la forme réservée |
| `ANI-F35` limites dures du chemin GPU | limites lues, vérifiées à la cuisson, échelle 3D, repli visible | `gpu_limits_checked_at_cook`, `prep-anim-gpu-arbre` |
| `ANI-F36` peau virtualisée par passe | sommets déformés une fois | `prep-skin-gpu` |
