# P1 — Cœur

| | |
|---|---|
| **But** | Mémoire, ordonnanceur conscient de la topologie, ECS en SoA, document de scène, pipelining de frames, pas fixe, et le socle de commande. Tout le reste du moteur s'appuie dessus. |
| **Specs d'entrée** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (chapeau), `core-memoire-conteneurs.md`, `core-taches-threads.md`, `core-boucle-de-frame.md`, `core-modele-objet.md`, `pilotage-et-automatisation.md` ; à connaître pour `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : `assets-registre-et-cook.md`, `assets-chargement-et-streaming.md` ; pour `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (D12) : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; reçu de P0 : `modules-et-build.md` et le design `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (voir « Reçu de P0 ») |
| **Références Trillion3D** | `trillion3d-actions-et-mcp.md` (pour `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), `trillion3d-niveaux-de-rendu.md` (pour `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| **Designs à produire** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. Aucun code avant `Statut : VALIDÉ`. Le brief demande explicitement de soumettre le design de P1 avant toute implémentation. |
| **Dépend de** | P0 validé |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-p1-socle-memoire.md` | allocateur par cible, gros blocs rendus au système, pré-chauffage, option `deterministic`, bancs B1 à B7 (T-CPU-9 à T-CPU-16, T-BUILD-4) |
| `etude-p1-ordonnanceur-frame.md` | attente précise par plateforme, domaines de cache, cale de conseil de performance, crochets de l'horloge de présentation, mode `follow_sim` (T-CPU-17 à T-CPU-24, T-LAT-8) |
| `etude-p1-ecs.md` | relations, opérations en masse, `group_by`, `World::extract`, déterminisme entre architectures (T-ECS-1 à T-ECS-10, DEC-151) |
| `etude-p1-commandes-reglages-scene.md` | texte « non fiable », serveur MCP derrière un trait, fusion de scènes, fichiers d'or, lecture des réglages sans coût (T-PIL-4 à T-PIL-9, T-REG-4, T-REG-5, T-DOC-5 à T-DOC-8, DEC-152) |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | l'identité d'asset indépendante du chemin, à trancher avec P4 (T-IO-3, DEC-145) |
| `etude-affichage-latence.md` | les crochets de l'horloge de présentation et des marqueurs de latence (T-LAT-8, T-LAT-13) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | file sans attente un-à-un au socle, classe de fil temps réel déclarée, commande datée en échantillons, horloge audio comme source extérieure, réglages audio par plateforme (T-AUD-2 à T-AUD-4 ; DEC-185) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | arbre d'interface en relation de première classe, suivi de changement par composant, étape « interface » à budget et hors de la photo, espace `ui.*`, portée de réglages « utilisateur », modules `ui*` (T-UI-1, T-UI-2, T-UI-7, T-UI-9 ; DEC-192) |
| `etude-monde-ouvert.md` | clé de cellule entière, origine de lot « cellule déterministe » qui ne monte pas le plancher, générateur aléatoire à compteur identique entre architectures, conversion `f64` vers relatif caméra unique dans `t3dd_math`, identités d'objets générés (T-MON-1, T-MON-5, T-MON-7 ; DEC-195, DEC-196) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | graine d'effet par hachage (graine, indice de naissance) à un seul endroit du socle, pas de temps fixe d'effet avec accumulateur et horloge d'effet (pause, échelle, saut) dans la boucle, effet = entité avec graine, aucune particule dans l'ECS ni dans la sauvegarde (T-EFX-2, T-EFX-25 ; DEC-202) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | demandes de l'étude aux designs de P1 : nom stable d'un type jamais `TypeId`, photo de rechargement par le chemin « tout le bloc », sérialisation en mémoire et pas de migration communs au fichier et au rechargement, sauvegarde de partie comme seconde classe de document de `persist`, `stop` qui rend tout et `declare` rejouable, échange du code dans le lot de service entre deux pas, commandes retirées puis reposées au rechargement, panique attrapée par système dans l'ordonnanceur (T-JEU-4 à T-JEU-6, T-JEU-8, T-JEU-17, T-JEU-25 ; DEC-203, DEC-204) |
| `etude-editeur.md` | auteur dans le contexte de commande, classe de commandes « geste », entrées d'annulation par différences, niveau d'accès par classe d'effet, hôte distant qui peut refuser une commande, drapeaux de réflexion pour l'édition multiple, présence jamais écrite dans un document (T-EDI-3, T-EDI-4, T-EDI-5, T-EDI-12 ; DEC-208, DEC-210) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | pour les deux chemins : analyse statique `wasm32-unknown-unknown` et profil web `panic = "abort"`, ordonnanceur à zéro fil de travail, boucle de frame appelée par l'hôte, interface de stockage, budgets de mémoire, aucun blocage du fil principal ; chemin 2 seul : réserve de Workers (T-WEB-1 à T-WEB-7, T-NON-62 à T-NON-64 ; DEC-215) |

## Designs et crates

| Design | Contenu | Crates | Specs principales |
|--------|---------|--------|-------------------|
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | Vue d'ensemble de P1, le socle commun et la place de chaque besoin partagé, mémoire (allocateur global, arènas de frame, pools, allocateur de test), types de base (handles générationnels, identifiants, temps, erreurs, journal), les maths communes et le choix mesuré de ce qu'il y a dessous (DEC-072), façade du moteur | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` | `core-memoire-conteneurs` |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | Détection de la topologie, placement des threads, workers, vol de travail, graphe de dépendances par frame, attente sans blocage | `t3dd_topology`, `t3dd_tasks` | `core-taches-threads` |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | Archétypes, stockage SoA, requêtes, détection de changement, command buffers différés, réflexion à la compilation, prévision de la réplication et des coordonnées `f64` | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | `core-modele-objet` |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | Le document de scène (DEC-066) : ce que l'éditeur ouvre et enregistre et que le jeu charge ; son modèle, sa sérialisation par la réflexion, ses versions et leur migration, sa projection dans l'ECS, les compositions réutilisables, et ce que les commandes et l'annulation y modifient | `t3dd_scene` | `core-modele-objet`, `pilotage-et-automatisation` |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | Pipelining simulation N+1 ‖ préparation du rendu N ‖ GPU N-1, pas fixe, interpolation des transformations, scène immobile | `t3dd_frame` | `core-boucle-de-frame` |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | Registre de commandes, schémas, terminal, serveur MCP, manuel UTCP, événements, test de parité, mode sans fenêtre | `t3dd_command`, `t3dd_command_macros`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` | `pilotage-et-automatisation` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | Registre de réglages (règle n°4) : déclaration unique, défauts et bornes, portées et priorité, prise d'effet à chaud, lecture sans coût dans les systèmes, profils nommés, schéma dont l'éditeur tire ses formulaires, contrôle des valeurs en dur | `t3dd_settings` | `pilotage-et-automatisation` ; `docs/regles/10-tout-reglable.md` |

Ordre conseillé : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` d'abord (les autres en dépendent), puis
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` après `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`. Les designs peuvent
être rédigés en parallèle ; ils sont validés un par un.

## Reçu de P0

Ce que le rapport de P0 demande d'inscrire ici (`docs/specs/000-suivi/RAPPORT-P0.md`, section 9 ;
accord du mainteneur, DEC-091). Chaque point nomme le design de P1 qui le porte.

| Reçu de P0 | Design de P1 |
|------------|--------------|
| Prendre en entrée la spec `docs/specs/000-etudes/008-modules-et-build/etude-reference.md` et le design `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | tous, d'abord `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| L'ordre de démarrage tiré du graphe de crates et l'arrêt inverse (EX-4, `BLD-F10`) ; l'hôte, la phase et les plateformes déclarés par données (EX-3) ; les dépendances publiques et privées (EX-2) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (façade du moteur) |
| La première mesure « socle » et les seuils du build à froid, du socle et du « sans changement » (EX-10) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, section des mesures ; rapport de P1 |
| Une charge de mesure qui relie un exécutable du moteur : C-1 ne voit pas l'éditeur de liens aujourd'hui | rapport de P1, avec l'exemple `p1-simulation` |
| C-1 refait avec du vrai code, sur une machine au repos (DEC-092) | rapport de P1 |
| La décision du cache de build partagé entre arbres de travail, chiffres à l'appui, avant P2 (EX-11) | rapport de P1 |
| La version expérimentale du compilateur remesurée avec du vrai code : le mainteneur redécide sur ces chiffres (DEC-097) | rapport de P1 |
| `tools/check.sh conformity` traduit en anglais, dans un commit qui ne fait que cela (DEC-098) ; fait, puis le script est remplacé par `tools/conformity` (core-LT4, `workspace.md` amendement [`014-ce-que-le-code-de-lt4-conformite-en-rust-precise`](../008-modules-et-compilation/amendements/014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md)) | un lot à part, relu comme toute livraison de code ; il n'attend aucun design |
| Les exceptions de l'instrumentation sont admises pour les builds instrumentés (DEC-093) : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` les prennent comme un fait, et disent ce que le client du profileur devient avec l'ordonnanceur | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| Les mesures à refaire avec du code : éditeur de liens, Cranelift, liaison dynamique des crates du moteur, profil dev (dont le niveau des crates de macros), frontal parallèle, gain d'exécution de `apple-m2`, coût d'un build `profiling` | rapport de P1 |
| L'outillage de P0 (`cargo xtask build-time`, `crate-graph`, les contrôles) et l'état de l'instrumentation exposés par commande ; ses options passées au registre de réglages ; la logique de la commande du banc (`bench/temps-de-build/measure.sh`) portée en Rust dans `cargo xtask` (DEC-100) | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, lot d'outillage de P1 |
| Le contrôle « aucune de nos crates n'a de script de build sans justification dans son design » (règle écrite, DEC-094) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, puis `crate-graph` |
| La clé `paths` de la configuration de Cargo, que `crate-graph` ne voit pas | amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, lot d'outillage de P1 |
| Dans un résultat de mesure, le champ `toolchain.linker` ne reflète pas un éditeur de liens passé par `-C linker=` ; la couleur des builds mesurés est laissée à l'environnement | amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, lot d'outillage de P1 ; les mesures se reprennent après |
| Une option « enregistrer seulement quand un profileur est connecté » pour un build instrumenté | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ou amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` |

Plus loin, hors de P1 : le coût des verrous du client Tracy avec de vraies zones GPU (P2) ;
la sélection du niveau de CPU et les chemins de sources du build livré (P7).

## Le socle commun : tout a une place (DEC-072)

Ce qui sert à tout le monde vit à un seul endroit, dans la couche 0, et ne se réécrit
nulle part ailleurs. `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` dit, pour chaque besoin commun, quelle crate le porte ;
un besoin commun qui apparaît plus tard s'y ajoute par un amendement, il ne naît pas dans
une crate de rendu ou de jeu.

| Besoin commun | Crate prévue | Ce que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` établit |
|---------------|--------------|--------------------------|
| Maths : vecteurs, matrices, quaternions, positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à graine | `t3dd_math` | l'interface commune ; ce qu'il y a dessous, par la mesure (voir ci-dessous) ; les lots de calcul par SIMD (T-CPU-2) |
| Handles générationnels, identifiants, temps, types d'erreur, journal | `t3dd_base` | les types ; le journal interrogeable par commande (PIL-4), sans allocation sur un chemin chaud |
| Allocateur global, arènas de frame, pools, allocateur de test | `t3dd_alloc` | voir « Du Rust propre » |
| Zones et compteurs de profilage | `t3dd_profiling` | livré en P0 |
| Topologie du processeur, placement des threads | `t3dd_topology` | dans `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` |
| Hachage et adressage par contenu, chaînes et noms internés, conteneurs propres au moteur | à placer par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | une crate existante du socle ou une nouvelle, demandée dans le design |

**Les maths.** Aucune crate autre que `t3dd_math` ne dépend d'une bibliothèque de maths
(`docs/regles/07-conventions-rust.md`). Deux candidates pour ce qu'il y a dessous : `glam`,
imposée par le brief, et la bibliothèque de maths de Trillion3D, proposée par le
mainteneur pour ne pas refaire ce qui existe. La lecture du 2026-11-16 établit que cette
dernière est faite pour donner les mêmes résultats au bit près que le moteur web : elle
calcule en scalaire, surtout en `f64`, sans voie SIMD en natif, et sans `unsafe`
(`docs/regles/04-stack-imposee.md`, « Les maths »). `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` mesure les deux sur la
machine de référence, boucle chaude par boucle chaude, et écrit laquelle sert où. Le
résultat attendu n'est pas un compromis : le plus rapide là où la vitesse compte, le plus
exact là où l'identité des résultats compte. La vitesse ne suffit pas (DEC-102) : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
dresse d'abord ce dont le moteur aura besoin en maths, chantiers à venir compris, et ce
que chaque candidate offre ou non ; et il garde le choix réversible — le reste du moteur
ne voit que l'interface de `t3dd_math`, et le design dit ce qu'un changement de
bibliothèque toucherait.

## Des modules que le projet choisit (DEC-101)

Décision du mainteneur au lancement de P1 : chaque fonctionnalité du moteur est un module ;
un projet choisit ses modules ; ce qu'il ne choisit pas n'est pas dans le jeu livré ; ce
qu'il choisit mais éteint pendant le jeu ne coûte rien. Son exemple : un projet sans
lumière indirecte ne l'embarque pas. Son complément : « il y a des modules actifs par
défaut, pour ne pas avoir à tout activer à chaque nouveau projet ; on doit être
intelligent ».

Ce que les designs de P1 doivent établir, parce que tout le reste du moteur s'y pliera :

| Design | Ce qu'il établit |
|--------|------------------|
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | ce qui est le socle, toujours présent, et ce qui est un module au choix ; comment un projet déclare ses modules, par des données (EX-3) ; le jeu de modules actifs par défaut dans un nouveau projet, d'où l'auteur retire au lieu de tout activer ; comment le moteur aide — il dit quels modules pris ne servent à rien dans le projet, et lequel manque quand une scène en a besoin ; comment la façade du moteur n'assemble que les modules choisis, sans dépendre de ceux qui ne le sont pas ; l'ordre de démarrage tiré du graphe des modules présents (EX-4) ; le contrôle automatique qui prouve qu'un module non choisi n'est pas dans l'exécutable |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | un module éteint pendant le jeu n'a aucun système ordonnancé, ne prend aucune mémoire et ne fait aucun travail (D16) ; l'allumer et l'éteindre se fait par commande, sans redémarrer quand c'est possible, et le design dit quand ce ne l'est pas |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | les commandes et les réglages d'un module absent n'existent pas dans le registre, et l'appelant reçoit une raison lisible ; ceux d'un module éteint existent et disent qu'il est éteint ; la liste des modules, leur état et ce qui les a allumés ou éteints se lisent par commande |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | ce que devient un document de scène qui nomme les composants d'un module que le projet n'a pas : rien n'est perdu en silence |

Mesures : la taille d'un jeu livré avec et sans un module se publie en P7
(`bench/build-application`) ; en P1, l'exemple `p1-simulation` montre qu'un module non
choisi n'est pas lié, et qu'un module éteint ne coûte rien (C-5, scène immobile).

Le moteur web de Trillion3D a des modules qu'on éteint
(`docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/trillion3d-niveaux-de-rendu.md`, « Modules ») : une notion à connaître,
pas un mécanisme à reprendre.

## Le document de scène (DEC-066)

Aucun design ne possédait le format de scène. Le mainteneur l'a placé ici, avec l'ECS :
le premier éditeur en a besoin juste après P3 (DEC-063), et les commandes, l'annulation
et le rejeu en dépendent dès P1. Tous les exemples chargent ainsi de vraies scènes.

Ce que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` doit établir :

- le document est la vérité, le monde de l'ECS en est la projection : ce que cela garantit
  et ce que cela coûte, mesure à l'appui (l'étude `trillion3d-actions-et-mcp.md` décrit
  ce modèle dans Trillion3D ; c'est une notion, pas une forme à reprendre) ;
- le format de la scène en source : lisible, comparable ligne à ligne, versionné, avec sa
  migration d'une version à la suivante ; le format cuit, lisible sans désérialisation,
  est conçu en P4 (`docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`) à partir de celui-ci ;
- la sérialisation vient de la réflexion à la compilation de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, sans code écrit à
  la main par composant (D5) ;
- les compositions réutilisables et leurs variantes, comme de la donnée et non du code ;
- les identités stables : ce qui permet à une référence de survivre à un enregistrement,
  à un renommage et à une fusion de versions ;
- le chargement sans blocage (D13) et l'absence de travail quand rien ne change (D16) ;
- les noms sont à nous : le vocabulaire de la scène ne reprend ni celui de l'app de référence, ni
  celui de Trillion3D (DEC-060) ; la conversion vers le document de niveau de Trillion3D
  est l'affaire de l'export web (P8b).

## Commandes et réglages : partir de Trillion3D

L'éditeur de Trillion3D a déjà un registre d'actions dont dérivent les boutons, les menus
et les outils MCP (`docs/specs/000-etudes/007-pilotage-et-automatisation/etudes/trillion3d-actions-et-mcp.md`). `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` en
reprend les idées qui ont fait leurs preuves, et corrige ses manques relevés par l'étude :

- à reprendre : une porte d'exécution unique qui ne lève jamais et rend soit un résultat,
  soit une erreur ; une raison lisible quand une action est indisponible ; un pas
  d'annulation par action ; le document comme vérité, la scène comme projection ;
- à corriger : pas de schéma de sortie, pas de code d'erreur stable, pas d'événements
  poussés, pas d'essai à blanc général, niveaux de risque incohérents, aucun test global
  de parité entre interface et actions, catalogue très lourd.

**Nos noms (DEC-060).** `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` fixe la convention de nommage des commandes de
Trillion3D Desktop sans s'aligner sur Trillion3D : une bonne part du vocabulaire d'actions
de son éditeur vient de l'app de référence, l'étude le signale, et il ne se reprend pas (T3D-10). La
table qui relie nos commandes aux actions de Trillion3D appartient à l'export web (T3D-7).

**Pas de crate UTCP (DEC-061).** `rs-utcp` tire une dépendance sous MPL-2.0, refusée. Le
manuel UTCP est généré directement à partir du registre : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` dit quelle
version de la spécification il vise et comment la conformité du manuel est vérifiée.

`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` conçoit le registre de réglages avec celui des commandes : chaque réglage
se lit et s'écrit par commande. Il prévoit les profils nommés dont les niveaux de rendu
de P3 se serviront.

## Du Rust propre dès le socle (DEC-042)

Mémoire, ECS, ordonnanceur et files sans verrou sont les endroits où un moteur écrit
d'ordinaire du `unsafe`. Ici, non : ces designs tiennent en Rust sûr, et s'appuient pour
le reste sur des bibliothèques éprouvées qui offrent une interface sûre. Chaque design
cite ces bibliothèques, et **mesure** ce que ce choix coûte ou non sur les bancs de P1.

Trois points demandent un appel au système ou un trait que Rust marque `unsafe`, et ne
se font donc pas en Rust sûr écrit de notre main : la classe de qualité de service d'un
thread sur macOS, la lecture des niveaux de cœurs performance et efficacité, et
l'allocateur de test qui compte les allocations (un allocateur global s'écrit par un
trait `unsafe`). Pour chacun, le design cherche d'abord une bibliothèque éprouvée qui
l'enveloppe ; à défaut, il demande une crate-frontière, section « Frontières non Rust »,
que l'agent qui conduit le chantier inscrit une fois le dossier fait (DEC-086). Les deux premiers sont des appels au système, cas
ordinaire d'une crate-frontière ; le troisième est admis par DEC-076, pour ce seul point
(`docs/regles/07-conventions-rust.md`). Hors de ces trois points, aucune crate-frontière
n'est attendue en P1 : en demander une autre se justifie par une mesure. De même,
faire tourner sur les workers une tâche qui emprunte des données de l'ECS repose sur une
bibliothèque qui garantit cette portée : le design la nomme, et C-4 mesure ce qu'elle
coûte.

## Défauts visés

| Défaut | Ce que P1 doit montrer |
|--------|------------------------|
| D1 | ECS par archétypes, handles générationnels, aucune référence comptée dans les données de jeu, aucun ramasse-miettes. |
| D2 | Systèmes parallèles par défaut ; le parallélisme se déduit des accès déclarés, pas d'un choix par système. |
| D3 | Le pipelining à trois étages est conçu ici, même si le rendu n'arrive qu'en P2. |
| D4 | Zéro allocation dans les systèmes chauds, prouvé par l'allocateur de test. |
| D5 | Réflexion par macros dérivées ; métadonnées émises seulement pour les outils. |
| D12 | L'ECS prévoit dès maintenant la réplication et les positions en `f64`. |
| D15 | Pas fixe et interpolation ; aucune attente bloquante sur le chemin d'une frame. |
| D16 | Détection de changement native : un système sans entrée modifiée ne tourne pas. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-CPU-1, T-CPU-2, T-CPU-3, T-CPU-4, T-CPU-5, T-CPU-6, T-LAT-6, T-PIL-1, T-PIL-2, T-PIL-3, T-REG-1, T-REG-3 | T-CPU-7, T-CPU-8 |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-1 build incrémental | outillage de P0 | première mesure avec du vrai code |
| C-2 zéro allocation | `bench/alloc-frame` | test bloquant, pas seulement banc |
| C-4 scaling 1→8 cœurs | `bench/ecs-scaling` | sur les cœurs performance de la machine de mesure du moment (8 sur le M2 Max) : le banc lit leur nombre sur la machine, il ne le suppose pas (DEC-105, DEC-148) |
| C-5 scène immobile, côté CPU | `bench/scene-immobile-cpu` | seuil proposé dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| C-8 couverture de commande | test de parité | 100 % |
| C-9 couverture des réglages | test dédié | 100 % : chaque réglage a un défaut, des bornes, une description, et se lit et s'écrit par les trois surfaces |

Exemple : `examples/p1-simulation` — une simulation ECS sans fenêtre, chargée depuis un
document de scène, lancée, pilotée et interrogée entièrement par commandes.

## Surface de commande minimale

À préciser dans chaque design. Au minimum :

- monde : créer, détruire, lister des entités ; lire et écrire un composant ; interroger
  par requête ;
- scène : créer, ouvrir, enregistrer, fermer un document ; lire sa version ; le migrer ;
  comparer deux documents ;
- systèmes : lister, activer, désactiver, lire le graphe d'ordonnancement ;
- frame : avancer d'un pas, mettre en pause, régler le pas fixe ;
- mémoire et tâches : lire les compteurs d'allocation, l'occupation des arènas, l'état des
  workers ;
- commandes : lister les commandes, obtenir leur schéma, s'abonner aux événements.

## Machine de mesure du moment

Faits de la machine de mesure (un MacBook Pro M2 Max), relus sur elle le 2026-11-17
(`docs/specs/000-etudes/005-core-taches-threads/etude-reference.md`, 6.9, où chaque fait porte sa source : en-tête du SDK,
page de manuel, ou constaté). Ce sont des faits de cette machine, pas des hypothèses du
moteur : les designs les lisent au démarrage et ne supposent aucune machine (DEC-105), le
moteur visant toutes les plateformes et tous les matériels à égalité (DEC-148) :

- 8 cœurs performance et 4 cœurs efficacité : dire, par règle lue sur la machine, ce que font les cœurs d'un niveau plus économe (DEC-105).
  Les cœurs performance forment deux groupes de 4 qui partagent chacun un cache L2 de
  16 Mio ; les 4 cœurs efficacité partagent un L2 de 4 Mio ; le système n'annonce aucun
  cache de niveau 3.
- Les valeurs de cache se lisent par niveau de cœurs : les clés non qualifiées du système
  donnent celles du niveau efficacité, et les nombres de cœurs non qualifiés mêlent les
  deux niveaux.
- macOS n'expose aucun épinglage strict des threads sur Apple Silicon (lu dans les
  en-têtes et les manuels, pas essayé) : un thread peut migrer. Les classes de qualité de
  service sont le seul levier documenté ; elles déclarent une intention (priorité,
  latence, énergie), jamais un cœur. Leur effet sur le choix des cœurs performance ou
  efficacité n'est écrit nulle part : il se mesure (sept mesures listées dans la spec).
- Fixer la priorité d'un thread par l'interface POSIX lui retire sa classe de qualité de
  service pour de bon : c'est l'un ou l'autre, par thread.
- Ligne de cache de 128 octets ; pages de 16 Kio ; grandes pages probablement
  indisponibles (non relu).

## Points d'attention tirés des specs

Constats de lecture de l'app de référence que le design doit dépasser, pas contourner.

**Mémoire**
- L'allocateur général est le défaut pour toutes les durées de vie, y compris les données
  qui ne vivent qu'une frame. Des allocateurs de frame existent, concentrés dans le rendu
  (de l'ordre de 600 usages comptés dans le texte) et plus rares ailleurs (de l'ordre de
  140 dans le module du moteur : animation, réplication, mise à jour du monde), face à
  plusieurs milliers de tableaux alloués sur le tas. La barre à dépasser est celle du
  rendu : une durée de vie de frame qui a son allocateur partout, pas par endroits.
- Le sort d'un tableau réutilisé à chaque frame dépend de l'opération employée : la
  remise à zéro qui garde la capacité ne libère rien, le vidage libère tout sans
  condition, et seuls les retraits d'éléments et la réduction de taille appliquent les
  seuils de rétrécissement.
  Rien n'empêche de choisir la mauvaise.
- Sur Mac, une grande allocation est un couple d'appels système, sans cache.
- Le suivi mémoire par étiquette est absent des versions finales.
- Un bloc de mémoire entièrement libre retourne au système tout de suite. Mais le vidage
  des caches de mémoire (ceux des threads, ceux du recyclage) n'a lieu qu'à la fin d'une
  purge du ramasse-miettes et aux changements de niveau ; rien ne réagit à la pression
  mémoire du système, et aucune commande ne le déclenche.

**Tâches**
- Les threads nommés ont leurs propres files, en dehors de l'ordonnanceur : deux mondes
  de planification.
- Une attente bloquante d'un worker fait apparaître un thread de réserve.
- La localité prime sur la priorité : un worker épuise ses files proches, toutes
  priorités confondues, avant de voler ; pendant le vol, les priorités ne sont pas
  comparées d'une file à l'autre.
- Un réglage peut déclarer une valeur que le démarrage n'applique pas : d'après la
  lecture, le sondage du thread de rendu est déclaré à une milliseconde et reste coupé
  tant qu'on n'y touche pas (la spec garde un `[à vérifier]` sur un chemin de démarrage
  non lu). La règle n°4 exige l'inverse : la valeur déclarée est la valeur effective.
- Sur macOS, un jeu est plafonné à quatre workers par défaut (l'éditeur ne l'est pas) :
  la machine de référence a huit cœurs performance.
- Aucune lecture des niveaux de cœurs performance et efficacité, aucune classe de qualité
  de service sur macOS.
- Bien fait chez l'app de référence, donc barre à dépasser : les files locales avec vol de travail, et les tâches prises dans un pool
  à cache par thread.

**Boucle de frame**
- La frame est séquentielle sur le thread de jeu ; le parallélisme est une option par
  fonction de tick.
- l'app de référence recouvre déjà ses étages : par défaut le jeu a une frame d'avance sur le rendu,
  et le rendu sur la soumission au GPU. `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ne peut donc pas présenter le
  recouvrement comme son gain. Ce qui est à dépasser : des étages liés par des jalons
  d'attente bloquants en fin de frame (la profondeur, elle, se règle), des attentes qui
  se répercutent sur le pas de temps, une simulation dont la cadence suit celle du rendu,
  une latence d'entrée de plus d'une frame d'après la lecture (elle n'est pas mesurée),
  pas de pas fixe par défaut pour le gameplay (il existe en option globale, et la
  physique peut tourner à pas fixe à part). Le gain se montre sur C-6 et C-7.
- Scène immobile : tout ce qui est actif est simulé, dessiné et synchronisé à chaque
  frame. Seul l'éditeur a des vues redessinées à la demande ; le jeu n'a rien d'équivalent.
- Le marquage du ramasse-miettes n'est pas étalé par défaut : il se fait d'un bloc dans
  une frame, environ une fois par minute en jeu ; seule la destruction est étalée. C'est
  un pic de frame périodique, que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` n'ont pas le droit d'avoir.
- Deux échéances égales n'ont pas d'ordre garanti (minuteries, mises à jour à intervalle).
- Bien fait chez l'app de référence, donc barre à dépasser : les mises à jour de fin de frame ne traitent déjà que les composants
  modifiés.

**Modèle objet**
- Le ramasse-miettes refait tout le marquage à chaque cycle ; la création d'un objet
  traverse plusieurs verrous globaux.
- La hiérarchie de scène est un graphe de pointeurs.
- Bien fait chez l'app de référence, donc barre à dépasser : les références faibles par index et numéro de série sont déjà des
  identifiants générationnels.
- l'app de référence contourne son propre modèle objet avec Mass pour le volume : c'est un aveu utile.

**Réseau et monde, pour `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (D12)**
- L'origine déplacée change la position stockée de tout objet à chaque déplacement de
  l'origine : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` tranche entre une position absolue en `f64` et une position
  relative à une origine, et dit ce que le réseau en reçoit (les machines d'une même
  partie partagent un repère d'origine zéro).
- La détection de ce qui a changé dans un objet répliqué se fait par marquage explicite ou
  par sondage, avec un masque par membre. La détection de changement de l'ECS doit
  servir aussi la réplication, sans second mécanisme (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`, flux 6,
  EX-22 à EX-28).

**Modules, pour `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**
- l'app de référence n'a aucun graphe d'ordre de démarrage : neuf phases jouées, à gros grain, et dans une
  phase l'ordre vient de l'écriture d'un descripteur ou d'une table de hachage. Un module
  qui a besoin d'un autre le charge lui-même (`docs/specs/000-etudes/008-modules-et-build/etude-reference.md`, §4.2).

## Déroulé

1. **Relire les specs.** Lever les `[à vérifier]` qui touchent une décision de design
   (un agent lecteur-spec amende la spec). Compléter les lectures que la relecture du
   2026-11-16 a trouvées manquantes, listées en section 15 des specs et dans `ETAT.md` :
   pour `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, les versions d'un document et leur migration, les compositions
   réutilisables, les identités stables ; pour `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, les profils nommés, la
   hiérarchie des fichiers de configuration, les bornes d'un réglage ; pour
   `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, la topologie et la qualité de service de macOS, dans la
   documentation Apple.
2. **Rédiger les designs** selon le gabarit, y compris les seize lignes « Défauts
   évités », les techniques, la surface de commande, les alternatives rejetées, le
   découpage en lots.
3. **Relecture de conformité** de chaque design.
4. **STOP-design.** Statut `SOUMIS`, mise à jour de `ETAT.md`, arrêt. Le mainteneur
   répond aux questions des designs, puis valide chaque design **après ses bancs
   préparatoires** (DEC-107) : bancs écrits, relus, mesurés un à un ; `[à mesurer]`
   amendés par l'architecte ; design représenté avec ses résultats.
5. Après validation : **implémenter par lots**, un agent par lot, sans fichier partagé. Le
   code ne démarre pas partout dès la validation d'un design : `core-L0b` et `commandes-L1`
   attendent les sept validations, et tout lot qui en dépend aussi (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`,
   §2.1, « Ce que chaque validation ouvre »).
6. **Mesurer** : bancs, tests d'allocation, test de parité.
7. **Rapport** `docs/specs/000-suivi/RAPPORT-P1.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les sept designs portent `Statut : VALIDÉ`, et l'amendement 1 de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`
  (le lot d'outillage LT) est validé par le mainteneur.
- [ ] Une scène s'enregistre, se recharge et redonne le même monde, test à l'appui.
- [ ] C-2 et C-8 sont tenus par des tests bloquants ; C-4 et C-5 sont mesurés.
- [ ] L'exemple tourne sans fenêtre et se pilote par commandes.
- [ ] `tools/check.sh` et la CI passent ; le rapport est déposé.
